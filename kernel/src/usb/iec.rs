//! Real disk drives on a USB adapter (Phase 11.1, ADR 0031): a ZoomFloppy or
//! another board with the xum1541 firmware, or an XU1541.
//!
//! The protocols live in `shared/iecbridge`; this file gives them the xHCI
//! controller and keeps the one adapter that `/dev/iec0` talks to
//! (`user/dev.rs`). Everything is at the level of the C64's KERNAL: no fast
//! loaders, nothing cycle-exact.
//!
//! Every call blocks until the adapter answers. For one byte that is a few
//! milliseconds; a drive that is busy stops the caller for as long as it takes
//! (the limits are in `iecbridge`).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU32, Ordering};

use iecbridge::xu1541::Xu1541;
use iecbridge::xum1541::Xum1541;
use iecbridge::{Bridge, Error, Kind, Usb, UsbError as E};
use spin::Mutex;

use super::desc::EndpointDesc;
use super::xhci::{CC_STALL, Controller, UsbDevice, UsbError};
use crate::dma::DmaBuf;
use crate::{kprintln, time};

/// Most bytes in one read or write through `/dev/iec0`.
pub const MAX_IO: usize = 4096;

/// Class request to the device, OUT and IN.
const CLASS_OUT: u8 = 0x20;
const CLASS_IN: u8 = 0xA0;

fn dci(ep: &EndpointDesc) -> u8 {
    ep.number() * 2 + ep.is_in() as u8
}

/// An adapter's USB side on an xHCI controller.
struct Xhci {
    c: &'static Controller,
    slot: u8,
    root_port: u8,
    /// Bulk IN and OUT; the XU1541 has none.
    bulk: Option<(EndpointDesc, EndpointDesc)>,
    buf: DmaBuf,
}

/// Failed control transfers logged so far: the first ones tell what went wrong with a real
/// adapter; later ones would only fill the log.
static LOGGED: AtomicU32 = AtomicU32::new(0);
const LOG_AT_MOST: u32 = 40;

/// Logs a failed control transfer: which request, how it failed, and when.
fn log_failure(request: u8, value: u16, len: usize, e: UsbError, started_ns: u64, ms: u32) {
    let n = LOGGED.fetch_add(1, Ordering::Relaxed);
    if n < LOG_AT_MOST {
        let took = (time::now_ns() - started_ns) / 1_000_000;
        kprintln!(
            "iec: control request {request} (value {value:#06x}, {len} B) failed after {took} ms of {ms}: {e:?}{}",
            if n + 1 == LOG_AT_MOST { "; no more of these are logged" } else { "" }
        );
        crate::logsave::request_drive();
    }
}

impl Xhci {
    /// What a failed transfer means. The kernel does not notice unplugging by
    /// itself (ADR 0021), so the port is asked.
    fn fail(&self, e: UsbError) -> E {
        if !self.c.root_port_connected(self.root_port) {
            return E::Gone;
        }
        match e {
            UsbError::Timeout => E::Timeout,
            UsbError::Completion(CC_STALL) => E::Stall,
            UsbError::NoDevice => E::Gone,
            _ => E::Other,
        }
    }

    /// One bulk transfer through `self.buf`. An error other than a stall or a
    /// timeout leaves the endpoint halted in the controller; clear that here.
    fn bulk(&mut self, ep: EndpointDesc, len: usize, ms: u32) -> Result<usize, E> {
        match self.c.bulk(self.slot, dci(&ep), self.buf.phys(), len, ms as u64) {
            Ok(n) => Ok(n),
            Err(e) => {
                let e = self.fail(e);
                if e == E::Other {
                    let _ = self.c.clear_halt(self.slot, dci(&ep), ep.address);
                }
                Err(e)
            }
        }
    }
}

impl Usb for Xhci {
    fn control_in(&mut self, request: u8, value: u16, index: u16, buf: &mut [u8], ms: u32) -> Result<usize, E> {
        let len = buf.len();
        let data = if buf.is_empty() { None } else { Some(buf) };
        let t0 = time::now_ns();
        self.c.control_timed(self.slot, CLASS_IN, request, value, index, data, false, ms as u64).map_err(|e| {
            log_failure(request, value, len, e, t0, ms);
            self.fail(e)
        })
    }

    fn control_out(&mut self, request: u8, value: u16, index: u16, data: &[u8], ms: u32) -> Result<(), E> {
        let mut copy = [0u8; iecbridge::xu1541::MAX_TRANSFER];
        let n = data.len().min(copy.len());
        copy[..n].copy_from_slice(&data[..n]);
        let data = if n == 0 { None } else { Some(&mut copy[..n]) };
        let t0 = time::now_ns();
        self.c.control_timed(self.slot, CLASS_OUT, request, value, index, data, true, ms as u64).map(|_| ()).map_err(|e| {
            log_failure(request, value, n, e, t0, ms);
            self.fail(e)
        })
    }

    fn bulk_out(&mut self, data: &[u8], ms: u32) -> Result<(), E> {
        let Some((_, out)) = self.bulk else { return Err(E::Other) };
        if data.len() > MAX_IO {
            return Err(E::Other);
        }
        // SAFETY: the buffer has MAX_IO bytes and no transfer is running on it.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), self.buf.virt(), data.len()) };
        let n = self.bulk(out, data.len(), ms)?;
        if n == data.len() { Ok(()) } else { Err(E::Other) }
    }

    fn bulk_in(&mut self, buf: &mut [u8], ms: u32) -> Result<usize, E> {
        let Some((inp, _)) = self.bulk else { return Err(E::Other) };
        let want = buf.len().min(MAX_IO);
        let n = self.bulk(inp, want, ms)?.min(want);
        buf[..n].copy_from_slice(&self.buf.as_slice()[..n]);
        Ok(n)
    }

    fn clear_halt(&mut self) -> Result<(), E> {
        let Some((inp, out)) = self.bulk else { return Ok(()) };
        for ep in [inp, out] {
            self.c.clear_halt(self.slot, dci(&ep), ep.address).map_err(|e| self.fail(e))?;
        }
        Ok(())
    }

    fn sleep_ms(&mut self, ms: u32) {
        // VICE may wait here in a system call for a long time; the log is saved meanwhile.
        // Safe: no transfer is pending, and nothing held here is needed for writing a file.
        crate::logsave::poll();
        time::busy_wait_us(ms as u64 * 1000);
    }
}

/// The adapter behind `/dev/iec0`, and what the menu shows for it.
struct State {
    bridge: Box<dyn Bridge + Send>,
    name: String,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Puts an adapter behind `/dev/iec0`, and the disks of its drives at `/real`
/// (`fs/realfs.rs`). Also the way in for the tests' simulated ones.
pub fn install(bridge: Box<dyn Bridge + Send>, name: &str) {
    *STATE.lock() = Some(State { bridge, name: name.into() });
    let _ = crate::fs::mount("/real", alloc::sync::Arc::new(crate::fs::realfs::RealFs));
}

/// Takes the adapter away again (tests).
pub fn remove() {
    let _ = crate::fs::unmount("/real");
    *STATE.lock() = None;
    CLAIMED.store(0, Ordering::Relaxed);
}

/// Drives (bit = number) whose disk `/real` has open.
static CLAIMED: AtomicU32 = AtomicU32::new(0);

/// Takes drive `device` for `/real`. False: it is taken already.
pub fn claim(device: u8) -> bool {
    let bit = 1u32 << (device & 31);
    CLAIMED.fetch_or(bit, Ordering::AcqRel) & bit == 0
}

pub fn release(device: u8) {
    CLAIMED.fetch_and(!(1u32 << (device & 31)), Ordering::AcqRel);
}

/// Is drive `device` taken by `/real`?
pub fn claimed(device: u8) -> bool {
    CLAIMED.load(Ordering::Acquire) & 1u32 << (device & 31) != 0
}

/// Is any drive taken by `/real`?
pub fn any_claimed() -> bool {
    CLAIMED.load(Ordering::Acquire) != 0
}

/// Is there an adapter?
pub fn present() -> bool {
    STATE.lock().is_some()
}

/// The adapter's name for the user, if there is one.
pub fn name() -> Option<String> {
    STATE.lock().as_ref().map(|s| s.name.clone())
}

/// Runs `f` with the adapter. `None`: there is none.
pub fn with<R>(f: impl FnOnce(&mut dyn Bridge) -> R) -> Option<R> {
    STATE.lock().as_mut().map(|s| f(&mut *s.bridge))
}

fn why(e: Error) -> String {
    match e {
        Error::Firmware(major, minor) => format!("its firmware {major}.{minor:02x} is too old"),
        Error::Mode => "it is in another mode (a tape drive is connected, or its boot loader runs)".into(),
        Error::Timeout => "it does not answer".into(),
        e => format!("{e:?}"),
    }
}

fn attach(c: &'static Controller, d: &UsbDevice, kind: Kind) -> Result<(), String> {
    let text = d.product.as_deref().unwrap_or("");
    let buf = DmaBuf::new(MAX_IO, 4096, c.below_4g()).ok_or("no memory")?;
    let mut usb = Xhci { c, slot: d.slot, root_port: d.root_port, bulk: None, buf };
    match kind {
        Kind::Xum1541 => {
            let eps = d.config.interfaces.iter().filter(|i| i.alternate == 0).flat_map(|i| i.endpoints.iter());
            let inp = eps.clone().find(|e| e.kind == 2 && e.is_in()).copied().ok_or("no bulk IN endpoint")?;
            let out = eps.clone().find(|e| e.kind == 2 && !e.is_in()).copied().ok_or("no bulk OUT endpoint")?;
            c.configure_bulk(d.slot, &[&inp, &out]).map_err(|e| format!("configure endpoints: {e:?}"))?;
            usb.bulk = Some((inp, out));
            let x = Xum1541::open(usb).map_err(|(e, _)| why(e))?;
            let info = x.info();
            let name = format!("{text}, firmware {}", info.firmware.1);
            kprintln!("iec: {name}: {}", if info.drive_seen { "a drive answers" } else { "no drive answers yet (switched off?)" });
            install(Box::new(x), &name);
        }
        Kind::Xu1541 => {
            let x = Xu1541::open(usb).map_err(|(e, _)| why(e))?;
            let info = x.info();
            let name = format!("XU1541, firmware {}.{:02x}", info.firmware.0, info.firmware.1);
            // ADR 0031 addendum 1: nobody has tried a real one with this driver.
            kprintln!("iec: {name} (this adapter is tested with a simulated one only)");
            install(Box::new(x), &name);
        }
    }
    Ok(())
}

/// Finds the first adapter and opens it (called from `usb::init`).
pub fn attach_all() {
    for c in super::controllers() {
        let devices = c.devices.lock().clone();
        for d in devices {
            let Some(kind) = iecbridge::identify(d.desc.vendor, d.desc.product, d.product.as_deref().unwrap_or("")) else { continue };
            if present() {
                kprintln!("iec: a second adapter (slot {}) is not used", d.slot);
                continue;
            }
            if let Err(e) = attach(c, &d, kind) {
                kprintln!("iec: {:04x}:{:04x} \"{}\" is not used: {e}", d.desc.vendor, d.desc.product, d.product.as_deref().unwrap_or(""));
            }
        }
    }
}
