//! xHCI host controller driver (Phase 3b), per the xHCI 1.2 specification.
//!
//! - Controller: BIOS→OS handoff (USB legacy support capability), reset,
//!   device context array + scratchpad buffers, one command ring, one event
//!   ring (interrupter 0), run.
//! - Events are processed by `process_events` into a completion table keyed by
//!   the physical address of the TRB they complete. Synchronous operations
//!   (commands, control transfers) poll for their entry, so enumeration works
//!   without interrupts. Interrupt-IN endpoints (HID, Phase 3c) get callbacks.
//! - Enumeration: root ports (USB 2 ports are reset, USB 3 ports train by
//!   themselves), Enable Slot, Address Device, device/config/string
//!   descriptors, Set Configuration; USB 2 hubs recursively (route string,
//!   transaction translator for low/full-speed devices behind high-speed hubs).
//!   USB 3 hubs are not configured as such yet; devices on them are still found
//!   through the hub's USB 2 half (every USB 3 hub contains one).

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use spin::Mutex;

use super::desc::{self, ConfigDesc, DeviceDesc};
use crate::dma::DmaBuf;
use crate::sync::IrqMutex;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};
use crate::{kprintln, time};

// TRB types.
const TRB_NORMAL: u32 = 1;
const TRB_SETUP: u32 = 2;
const TRB_DATA: u32 = 3;
const TRB_STATUS: u32 = 4;
const TRB_LINK: u32 = 6;
const TRB_ENABLE_SLOT: u32 = 9;
const TRB_ADDRESS_DEVICE: u32 = 11;
const TRB_CONFIGURE_EP: u32 = 12;
const TRB_EVALUATE_CTX: u32 = 13;
const TRB_RESET_EP: u32 = 14;
const TRB_SET_TR_DEQUEUE: u32 = 16;
const TRB_STOP_EP: u32 = 15;
const TRB_NOOP_CMD: u32 = 23;
const EV_TRANSFER: u32 = 32;
const EV_COMMAND: u32 = 33;
const EV_PORT: u32 = 34;

// Completion codes.
pub const CC_SUCCESS: u8 = 1;
pub const CC_STALL: u8 = 6;
pub const CC_SHORT_PACKET: u8 = 13;
/// Endpoint state "halted" in the endpoint context.
const EP_HALTED: u32 = 2;

const TRB_IOC: u32 = 1 << 5;
const TRB_IDT: u32 = 1 << 6;

// Port status and control bits.
const PORT_CCS: u32 = 1 << 0;
const PORT_PED: u32 = 1 << 1;
const PORT_PR: u32 = 1 << 4;
const PORT_PP: u32 = 1 << 9;
const PORT_PRC: u32 = 1 << 21;
const PORT_WPR: u32 = 1 << 31;
/// RW1C change bits (17..=23) plus PED (writing 1 disables the port): never write back.
const PORT_WRITE_MASK: u32 = !(0x00FE_0000 | PORT_PED);

pub const SPEED_FULL: u8 = 1;
pub const SPEED_LOW: u8 = 2;
pub const SPEED_HIGH: u8 = 3;
pub const SPEED_SUPER: u8 = 4;

pub fn speed_name(s: u8) -> &'static str {
    match s {
        SPEED_FULL => "full",
        SPEED_LOW => "low",
        SPEED_HIGH => "high",
        SPEED_SUPER => "super",
        5 => "super+",
        _ => "?",
    }
}

const RING_TRBS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbError {
    Timeout,
    /// xHCI completion code.
    Completion(u8),
    NoMemory,
    NoDevice,
    BadDescriptor,
}

pub type Result<T> = core::result::Result<T, UsbError>;

// ---------------------------------------------------------------- MMIO

struct Mmio(u64);

impl Mmio {
    fn r32(&self, off: u64) -> u32 {
        // SAFETY: inside the controller's mapped register BAR.
        unsafe { ((self.0 + off) as *const u32).read_volatile() }
    }
    fn w32(&self, off: u64, v: u32) {
        // SAFETY: as above.
        unsafe { ((self.0 + off) as *mut u32).write_volatile(v) }
    }
    fn w64(&self, off: u64, v: u64) {
        // 64-bit registers as two 32-bit writes, low first (works with and without AC64 quirks).
        self.w32(off, v as u32);
        self.w32(off + 4, (v >> 32) as u32);
    }
}

// ---------------------------------------------------------------- rings

/// Producer ring (command ring or a transfer ring): 255 TRBs + a link TRB back to the start.
pub struct Ring {
    buf: DmaBuf,
    enq: usize,
    cycle: bool,
}

impl Ring {
    fn new(below_4g: bool) -> Result<Ring> {
        let buf = DmaBuf::new(RING_TRBS * 16, 4096, below_4g).ok_or(UsbError::NoMemory)?;
        buf.write_u64((RING_TRBS - 1) * 16, buf.phys());
        Ok(Ring { buf, enq: 0, cycle: true })
    }

    pub fn phys(&self) -> u64 {
        self.buf.phys()
    }

    /// Where the next TRB goes, with the cycle state (for Set TR Dequeue Pointer).
    fn enqueue_ptr(&self) -> u64 {
        (self.buf.phys() + self.enq as u64 * 16) | self.cycle as u64
    }

    /// Queue one TRB; returns its physical address. The cycle bit (control word)
    /// is written last, which hands the TRB to the controller.
    fn push(&mut self, param: u64, status: u32, control: u32) -> u64 {
        let off = self.enq * 16;
        self.buf.write_u64(off, param);
        self.buf.write_u32(off + 8, status);
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        self.buf.write_u32(off + 12, (control & !1) | self.cycle as u32);
        let phys = self.buf.phys() + off as u64;
        self.enq += 1;
        if self.enq == RING_TRBS - 1 {
            // Link TRB: toggle-cycle bit set, handed over with the current cycle.
            let lo = (RING_TRBS - 1) * 16;
            core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
            self.buf.write_u32(lo + 12, (TRB_LINK << 10) | (1 << 1) | self.cycle as u32);
            self.enq = 0;
            self.cycle = !self.cycle;
        }
        phys
    }
}

struct EventRing {
    buf: DmaBuf,
    erst: DmaBuf,
    deq: usize,
    cycle: bool,
}

#[derive(Clone, Copy, Debug)]
struct Event {
    param: u64,
    status: u32,
    control: u32,
}

impl EventRing {
    fn new(below_4g: bool) -> Result<EventRing> {
        let buf = DmaBuf::new(RING_TRBS * 16, 4096, below_4g).ok_or(UsbError::NoMemory)?;
        let erst = DmaBuf::new(64, 64, below_4g).ok_or(UsbError::NoMemory)?;
        erst.write_u64(0, buf.phys());
        erst.write_u32(8, RING_TRBS as u32);
        Ok(EventRing { buf, erst, deq: 0, cycle: true })
    }

    fn next(&mut self) -> Option<Event> {
        let off = self.deq * 16;
        let control = self.buf.read_u32(off + 12);
        if (control & 1 != 0) != self.cycle {
            return None;
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
        let ev = Event { param: self.buf.read_u64(off), status: self.buf.read_u32(off + 8), control };
        self.deq += 1;
        if self.deq == RING_TRBS {
            self.deq = 0;
            self.cycle = !self.cycle;
        }
        Some(ev)
    }

    fn dequeue_phys(&self) -> u64 {
        self.buf.phys() + (self.deq * 16) as u64
    }
}

// ---------------------------------------------------------------- devices

/// Called for every completed transfer on an interrupt-IN endpoint registered
/// with `Controller::start_interrupt_in`: (controller, slot, device context
/// index of the endpoint, completion code, received bytes).
pub type InterruptHandler = fn(&'static Controller, u8, u8, u8, &[u8]);

struct EndpointState {
    ring: Ring,
    /// Interrupt IN: buffer, transfer size, TRB in flight, handler.
    buf: Option<DmaBuf>,
    size: usize,
    pending: u64,
    handler: Option<InterruptHandler>,
}

struct Slot {
    out_ctx: DmaBuf,
    in_ctx: DmaBuf,
    /// Indexed by device context index (1 = EP0).
    eps: BTreeMap<u8, EndpointState>,
}

#[derive(Clone, Debug)]
pub struct UsbDevice {
    pub slot: u8,
    pub root_port: u8,
    /// Hub ports below the root port, outermost first.
    pub path: Vec<u8>,
    pub route: u32,
    pub speed: u8,
    pub desc: DeviceDesc,
    pub config: ConfigDesc,
    pub product: Option<String>,
    pub manufacturer: Option<String>,
    /// Ports, if this device is a hub.
    pub hub_ports: Option<u8>,
}

pub struct Controller {
    pub pci: &'static pci::Device,
    #[allow(dead_code)] // kept for diagnostics / future extended capabilities
    cap: Mmio,
    op: Mmio,
    rt: Mmio,
    db: Mmio,
    pub version: u16,
    pub max_slots: u8,
    pub max_ports: u8,
    csz: usize,
    ac64: bool,
    /// USB major revision (2 or 3) of each root port (index = port - 1).
    port_major: Vec<u8>,
    _dcbaa: DmaBuf,
    _scratch: Vec<DmaBuf>,
    cmd: Mutex<Ring>,
    // The boot CPU's timer interrupt runs `process_events`, which takes these
    // three (and calls HID handlers): `IrqMutex`, or a CPU holding one when
    // its timer fires waits for itself (storage test hang, 2026-12-06).
    events: IrqMutex<EventRing>,
    /// TRB physical address → (completion code, slot, residual length).
    done: IrqMutex<BTreeMap<u64, (u8, u8, u32)>>,
    slots: IrqMutex<BTreeMap<u8, Slot>>,
    pub devices: Mutex<Vec<UsbDevice>>,
    pub handoff: &'static str,
}

impl Controller {
    fn doorbell(&self, slot: u8, target: u32) {
        self.db.w32(slot as u64 * 4, target);
    }

    fn portsc(&self, port: u8) -> u32 {
        self.op.r32(0x400 + 0x10 * (port as u64 - 1))
    }

    fn set_portsc(&self, port: u8, v: u32) {
        self.op.w32(0x400 + 0x10 * (port as u64 - 1), v);
    }

    pub fn below_4g(&self) -> bool {
        !self.ac64
    }

    /// Move completed events from the event ring into the completion table and
    /// run interrupt-endpoint handlers. Safe to call from any context; if another
    /// CPU is already processing, returns immediately.
    pub fn process_events(&'static self) {
        let Some(mut ring) = self.events.try_lock() else { return };
        let mut any = false;
        let mut irq_done: Vec<(u8, u8, u8, u64)> = Vec::new();
        while let Some(ev) = ring.next() {
            any = true;
            let kind = (ev.control >> 10) & 0x3F;
            let code = (ev.status >> 24) as u8;
            let slot = (ev.control >> 24) as u8;
            match kind {
                EV_COMMAND => {
                    self.done.lock().insert(ev.param, (code, slot, 0));
                }
                EV_TRANSFER => {
                    let ep = ((ev.control >> 16) & 0x1F) as u8;
                    let is_irq = self.slots.lock().get(&slot).and_then(|s| s.eps.get(&ep)).is_some_and(|e| e.handler.is_some() && e.pending == ev.param);
                    if is_irq {
                        irq_done.push((slot, ep, code, ev.param));
                    } else {
                        self.done.lock().insert(ev.param, (code, slot, ev.status & 0x00FF_FFFF));
                    }
                }
                EV_PORT => {}
                _ => {}
            }
        }
        if any {
            let deq = ring.dequeue_phys();
            self.rt.w64(0x20 + 0x18, deq | (1 << 3)); // ERDP, clear Event Handler Busy
        }
        drop(ring);
        for (slot, ep, code, _) in irq_done {
            self.complete_interrupt(slot, ep, code);
        }
    }

    fn wait(&'static self, trb: u64, timeout_ms: u64) -> Result<(u8, u8, u32)> {
        let end = time::now_ns() + timeout_ms * 1_000_000;
        loop {
            self.process_events();
            if let Some(v) = self.done.lock().remove(&trb) {
                return Ok(v);
            }
            if time::now_ns() > end {
                return Err(UsbError::Timeout);
            }
            core::hint::spin_loop();
        }
    }

    fn command(&'static self, param: u64, status: u32, control: u32) -> Result<u8> {
        let trb = self.cmd.lock().push(param, status, control);
        self.doorbell(0, 0);
        let (code, slot, _) = self.wait(trb, 1000)?;
        if code != CC_SUCCESS {
            return Err(UsbError::Completion(code));
        }
        Ok(slot)
    }

    /// For tests: queues a No-Op command and holds the completion table for
    /// `ms` with whatever interrupt state its lock gives, so the No-Op's
    /// completion event arrives while the boot CPU's 1 kHz timer keeps
    /// calling `process_events`, which needs that table. Then waits for the
    /// No-Op; returns its completion code and whether interrupts were on
    /// while the table was held. A lock that leaves them on hangs here: the
    /// storage test hang of 2026-12-06 (`sync::IrqMutex`).
    pub fn noop_while_completions_held(&'static self, ms: u64) -> Result<(u8, bool)> {
        let (trb, on) = {
            let _held = self.done.lock();
            let on = x86_64::instructions::interrupts::are_enabled();
            let trb = self.cmd.lock().push(0, 0, TRB_NOOP_CMD << 10);
            self.doorbell(0, 0);
            let end = time::now_ns() + ms * 1_000_000;
            while time::now_ns() < end {
                core::hint::spin_loop();
            }
            (trb, on)
        };
        let (code, _, _) = self.wait(trb, 1000)?;
        Ok((code, on))
    }

    // ------------------------------------------------------------ contexts

    fn ctx_off(&self, index: usize) -> usize {
        index * self.csz
    }

    /// Input context: index 0 = input control, 1 = slot, 2.. = endpoint DCI 1..
    fn input_reset(&self, slot: &Slot, add: u32) {
        let total = 33 * self.csz;
        for off in (0..total).step_by(4) {
            slot.in_ctx.write_u32(off, 0);
        }
        slot.in_ctx.write_u32(4, add);
    }

    // ------------------------------------------------------------ transfers

    /// The state of an endpoint in the controller's output context (xHCI
    /// 6.2.3): 0 disabled, 1 running, 2 halted, 3 stopped, 4 error.
    fn ep_state(&self, slot_id: u8, dci: u8) -> Option<u32> {
        let slots = self.slots.lock();
        let s = slots.get(&slot_id)?;
        Some(s.out_ctx.read_u32(self.ctx_off(dci as usize)) & 7)
    }

    /// After a timeout: the TD is still queued and the controller may still
    /// write into its buffer. Stop the endpoint, then move its dequeue pointer
    /// past everything queued (xHCI 4.6.9, 4.6.10). True if the endpoint no
    /// longer points at the old TD, i.e. its buffer may be freed.
    ///
    /// Set TR Dequeue Pointer works only on a stopped endpoint (or one in the
    /// error state). Stop Endpoint does not leave a halted one: that needs
    /// Reset Endpoint first. And an endpoint may be running again by the time
    /// the command comes (a doorbell in between): then it is stopped once more.
    /// `trbs`: the TD's TRBs, whose late events (Stopped) are thrown away so
    /// that a later TD in the same place of the ring isn't taken for done.
    fn abort_queued(&'static self, slot_id: u8, dci: u8, trbs: &[u64]) -> bool {
        let ep = (dci as u32) << 16 | (slot_id as u32) << 24;
        let code = |r: Result<u8>| match r {
            Ok(_) => CC_SUCCESS,
            Err(UsbError::Completion(c)) => c,
            Err(_) => 0, // the command itself timed out
        };
        let mut steps: Vec<(&str, u8, Option<u32>)> = Vec::new();
        let mut fine = false;
        for _ in 0..2 {
            // A stopped or halted endpoint answers Context State Error: fine.
            let c = code(self.command(0, 0, (TRB_STOP_EP << 10) | ep));
            steps.push(("stop", c, self.ep_state(slot_id, dci)));
            if self.ep_state(slot_id, dci) == Some(EP_HALTED) {
                let c = code(self.command(0, 0, (TRB_RESET_EP << 10) | ep));
                steps.push(("reset", c, self.ep_state(slot_id, dci)));
            }
            let deq = {
                let slots = self.slots.lock();
                let Some(e) = slots.get(&slot_id).and_then(|s| s.eps.get(&dci)) else { return false };
                e.ring.enqueue_ptr()
            };
            let c = code(self.command(deq, 0, (TRB_SET_TR_DEQUEUE << 10) | ep));
            steps.push(("set dequeue", c, self.ep_state(slot_id, dci)));
            if c == CC_SUCCESS {
                fine = true;
                break;
            }
        }
        {
            let mut done = self.done.lock();
            for t in trbs {
                done.remove(t);
            }
        }
        if !fine || steps.len() > 2 {
            // What the controller said, step by step: completion code (1 = success,
            // 19 = context state error, 0 = no answer) and the state after it.
            let said: Vec<String> = steps.iter().map(|(what, c, s)| alloc::format!("{what} {c} -> state {}", s.map_or(9, |s| s))).collect();
            kprintln!("usb: slot {slot_id} endpoint {dci}: taking off a timed-out transfer: {}", said.join(", "));
        }
        fine
    }

    /// Control transfer on EP0. `data`: IN buffer to fill (len = wLength) or OUT data.
    pub fn control(&'static self, slot_id: u8, request_type: u8, request: u8, value: u16, index: u16, data: Option<&mut [u8]>, out: bool) -> Result<usize> {
        let len = data.as_ref().map_or(0, |d| d.len());
        let buf = if len > 0 { Some(DmaBuf::new(len, 4096, self.below_4g()).ok_or(UsbError::NoMemory)?) } else { None };
        if let (Some(b), Some(d), true) = (&buf, &data, out) {
            // SAFETY: b has at least len bytes.
            unsafe { core::ptr::copy_nonoverlapping(d.as_ptr(), b.virt(), len) };
        }
        let setup = request_type as u64 | (request as u64) << 8 | (value as u64) << 16 | (index as u64) << 32 | (len as u64) << 48;
        let trt = if len == 0 { 0 } else if out { 2 } else { 3 };
        let (setup_trb, data_trb, status_trb) = {
            let mut slots = self.slots.lock();
            let s = slots.get_mut(&slot_id).ok_or(UsbError::NoDevice)?;
            let ring = &mut s.eps.get_mut(&1).ok_or(UsbError::NoDevice)?.ring;
            let setup_trb = ring.push(setup, 8, (TRB_SETUP << 10) | TRB_IDT | (trt << 16));
            let data_trb = buf.as_ref().map(|b| ring.push(b.phys(), len as u32, (TRB_DATA << 10) | if out { 0 } else { 1 << 16 }));
            // Status stage: direction opposite to the data stage (IN if no data).
            let status_in = len == 0 || out;
            (setup_trb, data_trb, ring.push(0, 0, (TRB_STATUS << 10) | TRB_IOC | if status_in { 1 << 16 } else { 0 }))
        };
        self.doorbell(slot_id, 1);
        let (code, _, _) = match self.wait(status_trb, 1000) {
            Ok(v) => v,
            Err(e) => {
                // The TD may still be live on EP0: take it off before `buf`
                // is freed; if that fails, never free `buf`.
                let trbs: Vec<u64> = [Some(setup_trb), data_trb, Some(status_trb)].into_iter().flatten().collect();
                if !self.abort_queued(slot_id, 1, &trbs)
                    && let Some(b) = buf
                {
                    kprintln!("usb: slot {slot_id}: control transfer timed out and could not be stopped; its buffer is kept");
                    core::mem::forget(b);
                }
                return Err(e);
            }
        };
        if code != CC_SUCCESS && code != CC_SHORT_PACKET {
            return Err(UsbError::Completion(code));
        }
        if let (Some(b), Some(d), false) = (&buf, data, out) {
            d.copy_from_slice(&b.as_slice()[..len]);
        }
        Ok(len)
    }

    /// True while something is plugged into the root port (PORTSC, Current
    /// Connect Status). For a device behind a hub this is the hub.
    pub fn root_port_connected(&self, root_port: u8) -> bool {
        self.portsc(root_port) & 1 != 0
    }

    /// After a transfer on EP0 failed with an error that halts the endpoint
    /// (STALL, transaction error, babble): Reset Endpoint and move the dequeue
    /// pointer past the failed TD (xHCI 4.6.8, 4.6.10). A device clears a halt
    /// of its control endpoint itself with the next SETUP. Without this, every
    /// later control transfer to the device would time out.
    fn recover_ep0(&'static self, slot_id: u8) {
        // An endpoint that is not halted answers Context State Error: fine.
        let _ = self.command(0, 0, (TRB_RESET_EP << 10) | 1 << 16 | (slot_id as u32) << 24);
        let deq = {
            let slots = self.slots.lock();
            let Some(e) = slots.get(&slot_id).and_then(|s| s.eps.get(&1)) else { return };
            e.ring.enqueue_ptr()
        };
        let _ = self.command(deq, 0, (TRB_SET_TR_DEQUEUE << 10) | 1 << 16 | (slot_id as u32) << 24);
    }

    /// A control transfer for drivers of vendor devices (the IEC bridges). It
    /// differs from `control`, which enumeration uses and which stays as it was:
    ///
    /// - the time limit is the caller's;
    /// - the result is the number of bytes the device really sent;
    /// - an error in any stage ends the wait at once and leaves EP0 usable.
    #[allow(clippy::too_many_arguments)]
    pub fn control_timed(&'static self, slot_id: u8, request_type: u8, request: u8, value: u16, index: u16, data: Option<&mut [u8]>, out: bool, timeout_ms: u64) -> Result<usize> {
        let len = data.as_ref().map_or(0, |d| d.len());
        let buf = if len > 0 { Some(DmaBuf::new(len, 4096, self.below_4g()).ok_or(UsbError::NoMemory)?) } else { None };
        if let (Some(b), Some(d), true) = (&buf, &data, out) {
            // SAFETY: b has at least len bytes.
            unsafe { core::ptr::copy_nonoverlapping(d.as_ptr(), b.virt(), len) };
        }
        let setup = request_type as u64 | (request as u64) << 8 | (value as u64) << 16 | (index as u64) << 32 | (len as u64) << 48;
        let trt = if len == 0 { 0 } else if out { 2 } else { 3 };
        // Interrupt on Short Packet: an IN data stage that ends early reports
        // it by an event of its own, whose residue is the only place that
        // tells how much came. The status stage follows as always.
        let isp = if out { 0 } else { 1 << 2 };
        let (setup_trb, data_trb, status_trb) = {
            let mut slots = self.slots.lock();
            let s = slots.get_mut(&slot_id).ok_or(UsbError::NoDevice)?;
            let ring = &mut s.eps.get_mut(&1).ok_or(UsbError::NoDevice)?.ring;
            let setup_trb = ring.push(setup, 8, (TRB_SETUP << 10) | TRB_IDT | (trt << 16));
            let data_trb = buf.as_ref().map(|b| ring.push(b.phys(), len as u32, (TRB_DATA << 10) | isp | if out { 0 } else { 1 << 16 }));
            // Status stage: direction opposite to the data stage (IN if no data).
            let status_in = len == 0 || out;
            (setup_trb, data_trb, ring.push(0, 0, (TRB_STATUS << 10) | TRB_IOC | if status_in { 1 << 16 } else { 0 }))
        };
        self.doorbell(slot_id, 1);
        let fine = |code: u8| code == CC_SUCCESS || code == CC_SHORT_PACKET;
        let end = time::now_ns() + timeout_ms * 1_000_000;
        let mut residual = 0;
        // An error is reported on the TRB of the stage it happened in (QEMU:
        // on the first TRB), and nothing comes after it.
        let failed = loop {
            self.process_events();
            let mut done = self.done.lock();
            let early = [Some(setup_trb), data_trb].into_iter().flatten().filter_map(|t| done.remove(&t)).fold(None, |bad, (code, _, r)| {
                if code == CC_SHORT_PACKET {
                    residual = r;
                }
                if fine(code) { bad } else { Some(code) }
            });
            if let Some(code) = early {
                break Some(code);
            }
            if let Some((code, _, _)) = done.remove(&status_trb) {
                break (!fine(code)).then_some(code);
            }
            drop(done);
            if time::now_ns() > end {
                // The TD may still be live on EP0: take it off before `buf`
                // is freed; if that fails, never free `buf`.
                let trbs: Vec<u64> = [Some(setup_trb), data_trb, Some(status_trb)].into_iter().flatten().collect();
                if !self.abort_queued(slot_id, 1, &trbs)
                    && let Some(b) = buf
                {
                    kprintln!("usb: slot {slot_id}: control transfer timed out and could not be stopped; its buffer is kept");
                    core::mem::forget(b);
                }
                return Err(UsbError::Timeout);
            }
            core::hint::spin_loop();
        };
        if let Some(code) = failed {
            self.recover_ep0(slot_id);
            return Err(UsbError::Completion(code));
        }
        let got = len.saturating_sub(residual as usize);
        if let (Some(b), Some(d), false) = (&buf, data, out) {
            d.copy_from_slice(&b.as_slice()[..len]);
        }
        Ok(got)
    }

    pub fn get_descriptor(&'static self, slot: u8, kind: u8, index: u8, lang: u16, len: usize) -> Result<Vec<u8>> {
        let mut v = alloc::vec![0u8; len];
        self.control(slot, 0x80, 6, (kind as u16) << 8 | index as u16, lang, Some(&mut v), false)?;
        Ok(v)
    }

    pub fn get_string(&'static self, slot: u8, index: u8) -> Option<String> {
        if index == 0 {
            return None;
        }
        let head = self.get_descriptor(slot, desc::DESC_STRING, index, 0x0409, 2).ok()?;
        let len = head[0] as usize;
        if len < 2 {
            return None;
        }
        let full = self.get_descriptor(slot, desc::DESC_STRING, index, 0x0409, len).ok()?;
        desc::parse_string(&full)
    }

    // ------------------------------------------------------------ enumeration

    fn default_mps(speed: u8) -> u16 {
        match speed {
            SPEED_LOW | SPEED_FULL => 8,
            SPEED_HIGH => 64,
            _ => 512,
        }
    }

    /// Enable a slot and address the device at `route` (below `root_port`).
    fn address_device(&'static self, root_port: u8, route: u32, speed: u8, tt: Option<(u8, u8)>) -> Result<u8> {
        let slot_id = self.command(0, 0, TRB_ENABLE_SLOT << 10)?;
        if slot_id == 0 || slot_id > self.max_slots {
            return Err(UsbError::NoDevice);
        }
        let out_ctx = DmaBuf::new(32 * self.csz, 64, self.below_4g()).ok_or(UsbError::NoMemory)?;
        let in_ctx = DmaBuf::new(33 * self.csz, 64, self.below_4g()).ok_or(UsbError::NoMemory)?;
        let ep0 = Ring::new(self.below_4g())?;
        self._dcbaa.write_u64(slot_id as usize * 8, out_ctx.phys());

        let slot = Slot { out_ctx, in_ctx, eps: BTreeMap::new() };
        self.input_reset(&slot, 0b11); // A0 (slot) + A1 (EP0)
        let sc = self.ctx_off(1);
        slot.in_ctx.write_u32(sc, route | (speed as u32) << 20 | 1 << 27);
        slot.in_ctx.write_u32(sc + 4, (root_port as u32) << 16);
        if let Some((hub_slot, hub_port)) = tt {
            slot.in_ctx.write_u32(sc + 8, hub_slot as u32 | (hub_port as u32) << 8);
        }
        let e0 = self.ctx_off(2);
        slot.in_ctx.write_u32(e0 + 4, (3 << 1) | (4 << 3) | (Self::default_mps(speed) as u32) << 16);
        slot.in_ctx.write_u64(e0 + 8, ep0.phys() | 1);
        slot.in_ctx.write_u32(e0 + 16, 8);
        let in_phys = slot.in_ctx.phys();
        let mut slot = slot;
        slot.eps.insert(1, EndpointState { ring: ep0, buf: None, size: 0, pending: 0, handler: None });
        self.slots.lock().insert(slot_id, slot);
        self.command(in_phys, 0, (TRB_ADDRESS_DEVICE << 10) | (slot_id as u32) << 24)?;
        Ok(slot_id)
    }

    /// Full-speed devices may have a different EP0 max packet size than the
    /// 8 bytes used for addressing: fix it with Evaluate Context.
    fn fix_ep0_mps(&'static self, slot_id: u8, mps: u16) -> Result<()> {
        let in_phys = {
            let slots = self.slots.lock();
            let s = slots.get(&slot_id).ok_or(UsbError::NoDevice)?;
            self.input_reset(s, 0b10); // A1 only
            let e0 = self.ctx_off(2);
            let cur = s.out_ctx.read_u32(self.ctx_off(1) + 4); // EP0 output ctx dword1
            s.in_ctx.write_u32(e0 + 4, (cur & 0xFFFF) | (mps as u32) << 16);
            s.in_ctx.phys()
        };
        self.command(in_phys, 0, (TRB_EVALUATE_CTX << 10) | (slot_id as u32) << 24).map(|_| ())
    }

    fn enumerate(&'static self, root_port: u8, path: Vec<u8>, route: u32, speed: u8, tt: Option<(u8, u8)>) -> Result<()> {
        let slot = self.address_device(root_port, route, speed, tt)?;
        let head = self.get_descriptor(slot, desc::DESC_DEVICE, 0, 0, 8)?;
        let mps0 = if speed >= SPEED_SUPER { 1u16 << head[7].min(9) } else { head[7] as u16 };
        if speed == SPEED_FULL && mps0 != 8 && mps0 != 0 {
            self.fix_ep0_mps(slot, mps0)?;
        }
        let dd = DeviceDesc::parse(&self.get_descriptor(slot, desc::DESC_DEVICE, 0, 0, 18)?).ok_or(UsbError::BadDescriptor)?;
        let mut config = self.read_config(slot, 0)?;
        // Devices with several configurations (USB network adapters: RNDIS first,
        // CDC ECM/NCM second): prefer one with a standard CDC networking interface.
        if dd.num_configs > 1 && !has_cdc_net(&config) {
            for i in 1..dd.num_configs.min(4) {
                if let Ok(c) = self.read_config(slot, i)
                    && has_cdc_net(&c)
                {
                    config = c;
                    break;
                }
            }
        }
        self.control(slot, 0x00, 9, config.value as u16, 0, None, true)?; // SET_CONFIGURATION
        let product = self.get_string(slot, dd.product_str);
        let manufacturer = self.get_string(slot, dd.manufacturer_str);
        let is_hub = dd.class == desc::CLASS_HUB;
        let dev = UsbDevice {
            slot,
            root_port,
            path: path.clone(),
            route,
            speed,
            desc: dd,
            config,
            product,
            manufacturer,
            hub_ports: None,
        };
        let index = {
            let mut d = self.devices.lock();
            d.push(dev);
            d.len() - 1
        };
        if is_hub && path.len() < 5 {
            match self.setup_hub(slot, root_port, &path, route, speed, tt) {
                Ok(n) => self.devices.lock()[index].hub_ports = Some(n),
                Err(e) => kprintln!("usb: hub at slot {slot}: {e:?}"),
            }
        }
        Ok(())
    }

    fn read_config(&'static self, slot: u8, index: u8) -> Result<ConfigDesc> {
        let ch = self.get_descriptor(slot, desc::DESC_CONFIG, index, 0, 9)?;
        let total = u16::from_le_bytes([ch[2], ch[3]]) as usize;
        ConfigDesc::parse(&self.get_descriptor(slot, desc::DESC_CONFIG, index, 0, total.max(9))?).ok_or(UsbError::BadDescriptor)
    }

    /// USB 2 hub: tell the controller it's a hub, power its ports, enumerate what's attached.
    fn setup_hub(&'static self, slot: u8, root_port: u8, path: &[u8], route: u32, speed: u8, tt: Option<(u8, u8)>) -> Result<u8> {
        if speed >= SPEED_SUPER {
            return Err(UsbError::BadDescriptor); // USB 3 hub: not handled yet (see module docs)
        }
        let mut hd = [0u8; 9];
        self.control(slot, 0xA0, 6, (desc::DESC_HUB as u16) << 8, 0, Some(&mut hd), false)?;
        let ports = hd[2];
        let pwr_wait_ms = (hd[5] as u64 * 2).max(20);
        // Slot context: Hub = 1, number of ports, TT think time (Configure Endpoint, slot only).
        let in_phys = {
            let slots = self.slots.lock();
            let s = slots.get(&slot).ok_or(UsbError::NoDevice)?;
            self.input_reset(s, 0b01);
            let sc = self.ctx_off(1);
            let out0 = s.out_ctx.read_u32(0);
            let out1 = s.out_ctx.read_u32(4);
            let out2 = s.out_ctx.read_u32(8);
            s.in_ctx.write_u32(sc, (out0 & !(1 << 26)) | 1 << 26);
            s.in_ctx.write_u32(sc + 4, (out1 & 0x00FF_FFFF) | (ports as u32) << 24);
            let ttt = ((u16::from_le_bytes([hd[3], hd[4]]) >> 5) & 3) as u32;
            s.in_ctx.write_u32(sc + 8, (out2 & !(3 << 16)) | ttt << 16);
            s.in_ctx.phys()
        };
        self.command(in_phys, 0, (TRB_CONFIGURE_EP << 10) | (slot as u32) << 24)?;

        for p in 1..=ports {
            self.control(slot, 0x23, 3, 8, p as u16, None, true)?; // SET_FEATURE(PORT_POWER)
        }
        time::busy_wait_us(pwr_wait_ms * 1000);
        let depth = path.len() as u32;
        for p in 1..=ports {
            let st = self.hub_port_status(slot, p)?;
            if st & 1 == 0 {
                continue; // nothing connected
            }
            self.control(slot, 0x23, 3, 4, p as u16, None, true)?; // SET_FEATURE(PORT_RESET)
            let end = time::now_ns() + 500_000_000;
            let st = loop {
                let st = self.hub_port_status(slot, p)?;
                if st & (1 << 20) != 0 && st & (1 << 4) == 0 {
                    break st; // C_PORT_RESET set, reset finished
                }
                if time::now_ns() > end {
                    return Err(UsbError::Timeout);
                }
                time::busy_wait_us(1000);
            };
            self.control(slot, 0x23, 1, 20, p as u16, None, true)?; // CLEAR_FEATURE(C_PORT_RESET)
            self.control(slot, 0x23, 1, 16, p as u16, None, true)?; // CLEAR_FEATURE(C_PORT_CONNECTION)
            time::busy_wait_us(10_000); // reset recovery
            let child_speed = if st & (1 << 9) != 0 {
                SPEED_LOW
            } else if st & (1 << 10) != 0 {
                SPEED_HIGH
            } else {
                SPEED_FULL
            };
            // Low/full-speed devices behind a high-speed hub use that hub's TT.
            let child_tt = if speed == SPEED_HIGH && child_speed <= SPEED_LOW { Some((slot, p)) } else { tt };
            let child_route = route | (p as u32 & 0xF) << (4 * depth);
            let mut child_path = path.to_vec();
            child_path.push(p);
            if let Err(e) = self.enumerate(root_port, child_path, child_route, child_speed, child_tt) {
                kprintln!("usb: device on hub slot {slot} port {p}: {e:?}");
            }
        }
        Ok(ports)
    }

    /// wPortStatus | wPortChange << 16.
    fn hub_port_status(&'static self, slot: u8, port: u8) -> Result<u32> {
        let mut st = [0u8; 4];
        self.control(slot, 0xA3, 0, 0, port as u16, Some(&mut st), false)?;
        Ok(u32::from_le_bytes(st))
    }

    /// Reset a root port if needed; returns the speed of the attached device.
    fn reset_root_port(&self, port: u8) -> Option<u8> {
        let major = self.port_major.get(port as usize - 1).copied().unwrap_or(2);
        let ps = self.portsc(port);
        if ps & PORT_CCS == 0 {
            return None;
        }
        if major < 3 || ps & PORT_PED == 0 {
            // USB 2: port reset. USB 3 that didn't train: warm reset.
            let bit = if major >= 3 { PORT_WPR } else { PORT_PR };
            self.set_portsc(port, (ps & PORT_WRITE_MASK) | bit);
            let end = time::now_ns() + 500_000_000;
            while self.portsc(port) & PORT_PRC == 0 {
                if time::now_ns() > end {
                    return None;
                }
                core::hint::spin_loop();
            }
            let ps = self.portsc(port);
            self.set_portsc(port, (ps & PORT_WRITE_MASK) | PORT_PRC); // clear PRC
            time::busy_wait_us(10_000); // reset recovery
        }
        let ps = self.portsc(port);
        (ps & PORT_PED != 0).then_some(((ps >> 10) & 0xF) as u8)
    }

    fn enumerate_root_ports(&'static self) {
        for port in 1..=self.max_ports {
            if let Some(speed) = self.reset_root_port(port) {
                if let Err(e) = self.enumerate(port, Vec::new(), 0, speed, None) {
                    kprintln!("usb: root port {port}: {e:?}");
                }
            }
        }
    }

    // ------------------------------------------------------------ interrupt endpoints

    /// Configure an interrupt-IN endpoint and keep a transfer pending on it; each
    /// completed transfer calls `handler` and queues the next one (Phase 3c).
    pub fn start_interrupt_in(&'static self, slot_id: u8, ep: &desc::EndpointDesc, handler: InterruptHandler) -> Result<()> {
        let dci = ep.number() * 2 + 1; // IN endpoints: odd device context index
        let dev_speed = self.devices.lock().iter().find(|d| d.slot == slot_id).map(|d| d.speed).ok_or(UsbError::NoDevice)?;
        // Interval: frames (low/full) → 2^n * 125 us exponent; high/super already an exponent.
        // xHCI interval n: period = 2^n x 125 us.
        let interval = match dev_speed {
            // bInterval in ms (frames): n = log2(ms * 8), within 3..=10 (1 ms .. 128 ms).
            SPEED_LOW | SPEED_FULL => (31 - (ep.interval.max(1) as u32 * 8).leading_zeros()).clamp(3, 10),
            // High/super speed: bInterval is already an exponent (2^(b-1) microframes).
            _ => ep.interval.clamp(1, 16) as u32 - 1,
        };
        let mps = (ep.max_packet & 0x7FF) as u32;
        let ring = Ring::new(self.below_4g())?;
        let buf = DmaBuf::new(mps as usize, 64, self.below_4g()).ok_or(UsbError::NoMemory)?;
        let in_phys = {
            let mut slots = self.slots.lock();
            let s = slots.get_mut(&slot_id).ok_or(UsbError::NoDevice)?;
            self.input_reset(s, 1 | (1 << dci));
            // Slot context: copy, raise Context Entries to cover this endpoint.
            let sc = self.ctx_off(1);
            for d in 0..4 {
                s.in_ctx.write_u32(sc + d * 4, s.out_ctx.read_u32(d * 4));
            }
            let entries = (s.out_ctx.read_u32(0) >> 27).max(dci as u32);
            s.in_ctx.write_u32(sc, (s.out_ctx.read_u32(0) & !(0x1F << 27)) | entries << 27);
            let ec = self.ctx_off(dci as usize + 1);
            s.in_ctx.write_u32(ec, interval << 16);
            s.in_ctx.write_u32(ec + 4, (3 << 1) | (7 << 3) | mps << 16); // CErr 3, Interrupt IN
            s.in_ctx.write_u64(ec + 8, ring.phys() | 1);
            s.in_ctx.write_u32(ec + 16, mps | mps << 16); // avg TRB length, max ESIT payload
            s.eps.insert(dci, EndpointState { ring, buf: Some(buf), size: mps as usize, pending: 0, handler: Some(handler) });
            s.in_ctx.phys()
        };
        self.command(in_phys, 0, (TRB_CONFIGURE_EP << 10) | (slot_id as u32) << 24)?;
        self.queue_interrupt(slot_id, dci);
        Ok(())
    }

    // ------------------------------------------------------------ bulk endpoints

    /// Configure bulk endpoints (Phase 4b, USB mass storage), all in one
    /// Configure Endpoint command.
    pub fn configure_bulk(&'static self, slot_id: u8, eps: &[&desc::EndpointDesc]) -> Result<()> {
        let in_phys = {
            let mut slots = self.slots.lock();
            let s = slots.get_mut(&slot_id).ok_or(UsbError::NoDevice)?;
            let mut add = 1u32;
            let mut max_dci = 0u8;
            let mut rings = Vec::new();
            for ep in eps {
                let dci = ep.number() * 2 + ep.is_in() as u8;
                add |= 1 << dci;
                max_dci = max_dci.max(dci);
                rings.push((dci, ep, Ring::new(self.below_4g())?));
            }
            self.input_reset(s, add);
            let sc = self.ctx_off(1);
            for d in 0..4 {
                s.in_ctx.write_u32(sc + d * 4, s.out_ctx.read_u32(d * 4));
            }
            let entries = (s.out_ctx.read_u32(0) >> 27).max(max_dci as u32);
            s.in_ctx.write_u32(sc, (s.out_ctx.read_u32(0) & !(0x1F << 27)) | entries << 27);
            for (dci, ep, ring) in rings {
                let mps = (ep.max_packet & 0x7FF) as u32;
                let ty = if ep.is_in() { 6 } else { 2 }; // bulk IN / bulk OUT
                let ec = self.ctx_off(dci as usize + 1);
                s.in_ctx.write_u32(ec, 0);
                s.in_ctx.write_u32(ec + 4, (3 << 1) | (ty << 3) | mps << 16); // CErr 3
                s.in_ctx.write_u64(ec + 8, ring.phys() | 1);
                s.in_ctx.write_u32(ec + 16, 3072); // average TRB length (bulk)
                s.eps.insert(dci, EndpointState { ring, buf: None, size: 0, pending: 0, handler: None });
            }
            s.in_ctx.phys()
        };
        self.command(in_phys, 0, (TRB_CONFIGURE_EP << 10) | (slot_id as u32) << 24)?;
        Ok(())
    }

    /// One bulk transfer of `len` bytes at `phys` (one TRB: at most 64 KiB, not
    /// crossing a 64 KiB boundary). Returns the bytes actually transferred.
    pub fn bulk(&'static self, slot_id: u8, dci: u8, phys: u64, len: usize, timeout_ms: u64) -> Result<usize> {
        debug_assert!(len <= 65536 && (phys & 0xFFFF) as usize + len <= 65536);
        let trb = {
            let mut slots = self.slots.lock();
            let e = slots.get_mut(&slot_id).and_then(|s| s.eps.get_mut(&dci)).ok_or(UsbError::NoDevice)?;
            e.ring.push(phys, len as u32, (TRB_NORMAL << 10) | TRB_IOC | (1 << 2))
        };
        self.doorbell(slot_id, dci as u32);
        let (code, _, residual) = match self.wait(trb, timeout_ms) {
            Ok(v) => v,
            Err(e) => {
                // The caller frees or reuses its buffer after an error: the
                // TD must not stay queued. Logged either way, so a silent
                // stretch in a log is a hang, not a run of timeouts.
                let stopped = self.abort_queued(slot_id, dci, &[trb]);
                kprintln!(
                    "usb: slot {slot_id} endpoint {dci}: bulk transfer of {len} B timed out after {timeout_ms} ms ({})",
                    if stopped { "stopped" } else { "could not be stopped" }
                );
                return Err(e);
            }
        };
        if code != CC_SUCCESS && code != CC_SHORT_PACKET {
            return Err(UsbError::Completion(code));
        }
        Ok(len.saturating_sub(residual as usize))
    }

    /// Starts a bulk transfer without waiting (one TRB, as `bulk`). Returns a
    /// ticket for `bulk_poll`.
    pub fn bulk_submit(&'static self, slot_id: u8, dci: u8, phys: u64, len: usize) -> Result<u64> {
        debug_assert!(len <= 65536 && (phys & 0xFFFF) as usize + len <= 65536);
        let trb = {
            let mut slots = self.slots.lock();
            let e = slots.get_mut(&slot_id).and_then(|s| s.eps.get_mut(&dci)).ok_or(UsbError::NoDevice)?;
            e.ring.push(phys, len as u32, (TRB_NORMAL << 10) | TRB_IOC | (1 << 2))
        };
        self.doorbell(slot_id, dci as u32);
        Ok(trb)
    }

    /// The result of a `bulk_submit`, if it has completed: bytes transferred
    /// (`len` minus the residue).
    pub fn bulk_poll(&'static self, ticket: u64, len: usize) -> Option<Result<usize>> {
        self.process_events();
        let (code, _, residual) = self.done.lock().remove(&ticket)?;
        Some(if code == CC_SUCCESS || code == CC_SHORT_PACKET { Ok(len.saturating_sub(residual as usize)) } else { Err(UsbError::Completion(code)) })
    }

    /// After a STALL: Reset Endpoint, move the dequeue pointer past the failed
    /// TRB, and CLEAR_FEATURE(ENDPOINT_HALT) on the device.
    pub fn clear_halt(&'static self, slot_id: u8, dci: u8, ep_address: u8) -> Result<()> {
        self.command(0, 0, (TRB_RESET_EP << 10) | (dci as u32) << 16 | (slot_id as u32) << 24)?;
        let deq = {
            let slots = self.slots.lock();
            slots.get(&slot_id).and_then(|s| s.eps.get(&dci)).ok_or(UsbError::NoDevice)?.ring.enqueue_ptr()
        };
        self.command(deq, 0, (TRB_SET_TR_DEQUEUE << 10) | (dci as u32) << 16 | (slot_id as u32) << 24)?;
        self.control(slot_id, 0x02, 1, 0, ep_address as u16, None, true)?;
        Ok(())
    }

    fn queue_interrupt(&self, slot_id: u8, dci: u8) {
        let mut slots = self.slots.lock();
        let Some(e) = slots.get_mut(&slot_id).and_then(|s| s.eps.get_mut(&dci)) else { return };
        let Some(b) = &e.buf else { return };
        let (phys, size) = (b.phys(), e.size as u32);
        e.pending = e.ring.push(phys, size, (TRB_NORMAL << 10) | TRB_IOC | (1 << 2)); // ISP: short packets complete too
        drop(slots);
        self.doorbell(slot_id, dci as u32);
    }

    fn complete_interrupt(&'static self, slot_id: u8, dci: u8, code: u8) {
        let (handler, data) = {
            let slots = self.slots.lock();
            let Some(e) = slots.get(&slot_id).and_then(|s| s.eps.get(&dci)) else { return };
            let data: Vec<u8> = e.buf.as_ref().map(|b| b.as_slice().to_vec()).unwrap_or_default();
            (e.handler, data)
        };
        if let Some(h) = handler {
            h(self, slot_id, dci, code, &data);
        }
        if code == CC_SUCCESS || code == CC_SHORT_PACKET {
            self.queue_interrupt(slot_id, dci);
        }
    }
}

/// A configuration with a CDC Ethernet (ECM, subclass 06) or NCM (0D) interface.
fn has_cdc_net(c: &ConfigDesc) -> bool {
    c.interfaces.iter().any(|i| i.class == 0x02 && (i.subclass == 0x06 || i.subclass == 0x0D))
}

// ---------------------------------------------------------------- bring-up

fn wait_until(ms: u64, cond: impl Fn() -> bool) -> bool {
    let end = time::now_ns() + ms * 1_000_000;
    while time::now_ns() < end {
        if cond() {
            return true;
        }
        core::hint::spin_loop();
    }
    cond()
}

/// BIOS → OS handoff (USB Legacy Support extended capability). Returns what happened.
fn bios_handoff(cap: &Mmio, xecp: u64) -> &'static str {
    let mut off = xecp;
    while off != 0 {
        let v = cap.r32(off);
        if v & 0xFF == 1 {
            if v & (1 << 16) == 0 {
                return "not BIOS-owned";
            }
            cap.w32(off, v | (1 << 24)); // OS owned semaphore
            let ok = wait_until(1000, || cap.r32(off) & (1 << 16) == 0);
            // Disable SMIs, clear their status (RW1C bits 29..31).
            let ctl = cap.r32(off + 4);
            cap.w32(off + 4, (ctl & !((1 << 0) | (1 << 4) | (1 << 13) | (1 << 14) | (1 << 15))) | (7 << 29));
            return if ok { "handed over by BIOS" } else { "BIOS did not release (forced)" };
        }
        let next = (v >> 8) & 0xFF;
        off = if next == 0 { 0 } else { off + next as u64 * 4 };
    }
    "no legacy-support capability"
}

/// USB major revision for each root port, from the Supported Protocol capabilities.
fn port_protocols(cap: &Mmio, xecp: u64, max_ports: u8) -> Vec<u8> {
    let mut major = alloc::vec![2u8; max_ports as usize];
    let mut off = xecp;
    while off != 0 {
        let v = cap.r32(off);
        if v & 0xFF == 2 {
            let rev = (v >> 24) as u8;
            let ports = cap.r32(off + 8);
            let (first, count) = ((ports & 0xFF) as usize, ((ports >> 8) & 0xFF) as usize);
            for p in first..first + count {
                if (1..=max_ports as usize).contains(&p) {
                    major[p - 1] = rev;
                }
            }
        }
        let next = (v >> 8) & 0xFF;
        off = if next == 0 { 0 } else { off + next as u64 * 4 };
    }
    major
}

pub fn init_controller(dev: &'static pci::Device) -> core::result::Result<&'static Controller, &'static str> {
    let Bar::Memory { addr, size, .. } = dev.bars[0] else { return Err("BAR0 is not memory") };
    if addr == 0 {
        return Err("BAR0 not assigned");
    }
    // Memory space + bus master.
    dev.set_command(0x6, 0); // memory space + bus master (status half untouched: review C3)
    let base = map_mmio(addr, size.max(0x1000));
    let cap = Mmio(base);
    let caplen = cap.r32(0) & 0xFF;
    let version = (cap.r32(0) >> 16) as u16;
    let hcs1 = cap.r32(0x04);
    let hcs2 = cap.r32(0x08);
    let hcc1 = cap.r32(0x10);
    let op = Mmio(base + caplen as u64);
    let rt = Mmio(base + (cap.r32(0x18) & !0x1F) as u64);
    let db = Mmio(base + (cap.r32(0x14) & !0x3) as u64);
    let max_slots = (hcs1 & 0xFF) as u8;
    let max_ports = (hcs1 >> 24) as u8;
    let ac64 = hcc1 & 1 != 0;
    let csz = if hcc1 & (1 << 2) != 0 { 64 } else { 32 };
    let xecp = ((hcc1 >> 16) & 0xFFFF) as u64 * 4;
    let below_4g = !ac64;

    let handoff = if xecp != 0 { bios_handoff(&cap, xecp) } else { "no extended capabilities" };

    // Stop and reset.
    if !wait_until(1000, || op.r32(0x04) & (1 << 11) == 0) {
        return Err("controller not ready (CNR)");
    }
    op.w32(0x00, op.r32(0x00) & !1);
    if !wait_until(1000, || op.r32(0x04) & 1 != 0) {
        return Err("controller did not halt");
    }
    op.w32(0x00, op.r32(0x00) | (1 << 1));
    if !wait_until(1000, || op.r32(0x00) & (1 << 1) == 0 && op.r32(0x04) & (1 << 11) == 0) {
        return Err("controller reset timed out");
    }

    // Device context base address array (+ scratchpad buffers in entry 0).
    let dcbaa = DmaBuf::new(256 * 8, 64, below_4g).ok_or("no memory for DCBAA")?;
    let scratch_n = (((hcs2 >> 21) & 0x1F) << 5 | (hcs2 >> 27) & 0x1F) as usize;
    let mut scratch = Vec::new();
    if scratch_n > 0 {
        let arr = DmaBuf::new(scratch_n * 8, 64, below_4g).ok_or("no memory for scratchpad array")?;
        for i in 0..scratch_n {
            let page = DmaBuf::new(4096, 4096, below_4g).ok_or("no memory for scratchpad")?;
            arr.write_u64(i * 8, page.phys());
            scratch.push(page);
        }
        dcbaa.write_u64(0, arr.phys());
        scratch.push(arr);
    }
    op.w32(0x38, max_slots as u32); // CONFIG: MaxSlotsEn
    op.w64(0x30, dcbaa.phys());

    let cmd = Ring::new(below_4g).map_err(|_| "no memory for command ring")?;
    op.w64(0x18, cmd.phys() | 1); // CRCR: ring cycle state 1

    let events = EventRing::new(below_4g).map_err(|_| "no memory for event ring")?;
    let ir0 = 0x20u64;
    rt.w32(ir0 + 0x08, 1); // ERSTSZ
    rt.w64(ir0 + 0x18, events.buf.phys()); // ERDP
    rt.w64(ir0 + 0x10, events.erst.phys()); // ERSTBA (last, per spec)

    // Run.
    op.w32(0x00, op.r32(0x00) | 1);
    if !wait_until(1000, || op.r32(0x04) & 1 == 0) {
        // Halt it again before the rings and contexts are freed.
        op.w32(0x00, op.r32(0x00) & !1);
        wait_until(1000, || op.r32(0x04) & 1 != 0);
        return Err("controller did not start");
    }

    let port_major = if xecp != 0 { port_protocols(&cap, xecp, max_ports) } else { alloc::vec![2; max_ports as usize] };
    let c: &'static Controller = alloc::boxed::Box::leak(alloc::boxed::Box::new(Controller {
        pci: dev,
        cap,
        op,
        rt,
        db,
        version,
        max_slots,
        max_ports,
        csz,
        ac64,
        port_major,
        _dcbaa: dcbaa,
        _scratch: scratch,
        cmd: Mutex::new(cmd),
        events: IrqMutex::new(events),
        done: IrqMutex::new(BTreeMap::new()),
        slots: IrqMutex::new(BTreeMap::new()),
        devices: Mutex::new(Vec::new()),
        handoff,
    }));

    // Power the ports if the controller has port power control, then wait for links.
    if hcc1 & (1 << 3) != 0 {
        for p in 1..=max_ports {
            let ps = c.portsc(p);
            if ps & PORT_PP == 0 {
                c.set_portsc(p, (ps & PORT_WRITE_MASK) | PORT_PP);
            }
        }
    }
    time::busy_wait_us(100_000); // connect debounce / link training
    c.enumerate_root_ports();
    Ok(c)
}
