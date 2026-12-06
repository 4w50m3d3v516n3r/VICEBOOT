//! virtio-net (Phase 7a), virtio 1.0+ "modern" PCI interface (spec v1.2:
//! §4.1 PCI transport, §2.7 split virtqueues, §5.1 network device).
//!
//! Polled, one receive and one transmit queue, no offloads: features are
//! VERSION_1, MAC and STATUS only. Every buffer is one descriptor of 2 KiB
//! (a 12-byte virtio-net header + up to 1514 bytes of frame).

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{Ordering, fence};

use spin::Mutex;

use super::{MTU_FRAME, NetDevice, NetError};
use crate::dma::DmaBuf;
use crate::kprintln;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};

const BUF: usize = 2048;
const HDR: usize = 12;
const MAX_QUEUE: u16 = 128;

const STATUS_ACK: u8 = 1;
const STATUS_DRIVER: u8 = 2;
const STATUS_DRIVER_OK: u8 = 4;
const STATUS_FEATURES_OK: u8 = 8;
const STATUS_FAILED: u8 = 128;

const F_MAC: u64 = 1 << 5;
const F_STATUS: u64 = 1 << 16;
const F_VERSION_1: u64 = 1 << 32;

// Common configuration structure offsets.
const C_DFSELECT: u64 = 0;
const C_DF: u64 = 4;
const C_GFSELECT: u64 = 8;
const C_GF: u64 = 12;
const C_STATUS: u64 = 20;
const C_QSELECT: u64 = 22;
const C_QSIZE: u64 = 24;
const C_QENABLE: u64 = 28;
const C_QNOTIFYOFF: u64 = 30;
const C_QDESC: u64 = 32;
const C_QDRIVER: u64 = 40;
const C_QDEVICE: u64 = 48;

const DESC_F_WRITE: u16 = 2;

#[derive(Clone, Copy)]
struct Mmio(u64);

impl Mmio {
    fn r8(&self, o: u64) -> u8 {
        // SAFETY: inside the mapped capability region.
        unsafe { ((self.0 + o) as *const u8).read_volatile() }
    }
    fn w8(&self, o: u64, v: u8) {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *mut u8).write_volatile(v) }
    }
    fn r16(&self, o: u64) -> u16 {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *const u16).read_volatile() }
    }
    fn w16(&self, o: u64, v: u16) {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *mut u16).write_volatile(v) }
    }
    fn r32(&self, o: u64) -> u32 {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *const u32).read_volatile() }
    }
    fn w32(&self, o: u64, v: u32) {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *mut u32).write_volatile(v) }
    }
    fn w64(&self, o: u64, v: u64) {
        self.w32(o, v as u32);
        self.w32(o + 4, (v >> 32) as u32);
    }
}

fn w16(buf: &DmaBuf, off: usize, v: u16) {
    assert!(off + 2 <= buf.len().next_multiple_of(4096));
    // SAFETY: inside the buffer.
    unsafe { (buf.virt().add(off) as *mut u16).write_volatile(v) }
}

fn r16(buf: &DmaBuf, off: usize) -> u16 {
    // SAFETY: inside the buffer.
    unsafe { (buf.virt().add(off) as *const u16).read_volatile() }
}

/// A split virtqueue: descriptor table, available ring, used ring (one DMA
/// allocation), plus its buffers.
struct Queue {
    index: u16,
    size: u16,
    mem: DmaBuf,
    avail_off: usize,
    used_off: usize,
    bufs: DmaBuf,
    avail_idx: u16,
    last_used: u16,
    notify: u64,
    /// Transmit queue: descriptors not in flight.
    free: Vec<u16>,
}

impl Queue {
    fn new(common: Mmio, notify_base: u64, notify_mult: u32, index: u16) -> Result<Queue, String> {
        common.w16(C_QSELECT, index);
        let max = common.r16(C_QSIZE);
        if max == 0 {
            return Err(format!("queue {index} not available"));
        }
        let size = max.min(MAX_QUEUE);
        if !size.is_power_of_two() {
            return Err(format!("queue {index}: size {size} is not a power of two"));
        }
        common.w16(C_QSIZE, size);
        let n = size as usize;
        let avail_off = n * 16;
        let used_off = (avail_off + 6 + 2 * n).next_multiple_of(4096);
        let mem = DmaBuf::new(used_off + 6 + 8 * n, 4096, false).ok_or("no memory")?;
        let bufs = DmaBuf::new(n * BUF, 4096, false).ok_or("no memory")?;
        common.w64(C_QDESC, mem.phys());
        common.w64(C_QDRIVER, mem.phys() + avail_off as u64);
        common.w64(C_QDEVICE, mem.phys() + used_off as u64);
        let notify = notify_base + common.r16(C_QNOTIFYOFF) as u64 * notify_mult as u64;
        common.w16(C_QENABLE, 1);
        Ok(Queue { index, size, mem, avail_off, used_off, bufs, avail_idx: 0, last_used: 0, notify, free: Vec::new() })
    }

    fn set_desc(&self, i: u16, len: u32, flags: u16) {
        let d = i as usize * 16;
        self.mem.write_u64(d, self.bufs.phys() + i as u64 * BUF as u64);
        self.mem.write_u32(d + 8, len);
        self.mem.write_u32(d + 12, flags as u32); // flags (16) + next (16) = 0
    }

    /// Makes descriptor `i` available to the device (does not notify).
    fn offer(&mut self, i: u16) {
        w16(&self.mem, self.avail_off + 4 + 2 * (self.avail_idx % self.size) as usize, i);
        fence(Ordering::Release);
        self.avail_idx = self.avail_idx.wrapping_add(1);
        w16(&self.mem, self.avail_off + 2, self.avail_idx);
    }

    fn kick(&self) {
        fence(Ordering::SeqCst);
        // SAFETY: the notify address lies in the mapped notify region.
        unsafe { (self.notify as *mut u16).write_volatile(self.index) };
    }

    /// The next used element: (descriptor, bytes written).
    fn take_used(&mut self) -> Option<(u16, u32)> {
        let idx = r16(&self.mem, self.used_off + 2);
        if idx == self.last_used {
            return None;
        }
        fence(Ordering::Acquire);
        let e = self.used_off + 4 + 8 * (self.last_used % self.size) as usize;
        let id = self.mem.read_u32(e) as u16;
        let len = self.mem.read_u32(e + 4);
        self.last_used = self.last_used.wrapping_add(1);
        Some((id, len))
    }

    fn buf(&self, i: u16) -> *mut u8 {
        // SAFETY: descriptor i owns BUF bytes at i * BUF.
        unsafe { self.bufs.virt().add(i as usize * BUF) }
    }
}

struct Queues {
    rx: Queue,
    tx: Queue,
}

pub struct VirtioNet {
    name: String,
    mac: [u8; 6],
    device_cfg: Option<Mmio>,
    has_status: bool,
    q: Mutex<Queues>,
}

impl NetDevice for VirtioNet {
    fn name(&self) -> &str {
        &self.name
    }
    fn model(&self) -> &str {
        "virtio-net"
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link_up(&self) -> bool {
        match (self.has_status, self.device_cfg) {
            (true, Some(c)) => c.r16(6) & 1 != 0,
            _ => true, // no STATUS feature: the link is always up
        }
    }
    fn send(&self, frame: &[u8]) -> Result<(), NetError> {
        if frame.len() > MTU_FRAME {
            return Err(NetError::TooBig);
        }
        let mut q = self.q.lock();
        while let Some((id, _)) = q.tx.take_used() {
            q.tx.free.push(id);
        }
        let i = q.tx.free.pop().ok_or(NetError::Busy)?;
        let p = q.tx.buf(i);
        // SAFETY: the buffer holds HDR + MTU_FRAME bytes.
        unsafe {
            core::ptr::write_bytes(p, 0, HDR);
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p.add(HDR), frame.len());
        }
        q.tx.set_desc(i, (HDR + frame.len()) as u32, 0);
        q.tx.offer(i);
        q.tx.kick();
        Ok(())
    }
    fn recv(&self, buf: &mut [u8]) -> Option<usize> {
        let mut q = self.q.lock();
        let (id, len) = q.rx.take_used()?;
        let n = (len as usize).saturating_sub(HDR).min(buf.len()).min(BUF - HDR);
        // SAFETY: the device wrote `len` bytes into descriptor `id`'s buffer.
        unsafe { core::ptr::copy_nonoverlapping(q.rx.buf(id).add(HDR), buf.as_mut_ptr(), n) };
        q.rx.set_desc(id, BUF as u32, DESC_F_WRITE);
        q.rx.offer(id);
        q.rx.kick();
        Some(n)
    }
}

/// The region a virtio PCI capability points to, mapped.
fn cap_region(dev: &pci::Device, off: u16) -> Result<(Mmio, u32), String> {
    let bar = dev.read8(off + 4) as usize;
    let offset = dev.read32(off + 8);
    let length = dev.read32(off + 12);
    let Some(Bar::Memory { addr, .. }) = dev.bars.get(bar).copied() else { return Err(format!("capability BAR {bar} is not memory")) };
    if addr == 0 {
        return Err(format!("BAR {bar} not assigned"));
    }
    Ok((Mmio(map_mmio(addr + offset as u64, (length as u64).max(4096))), length))
}

fn init_device(n: usize, dev: &'static pci::Device) -> Result<VirtioNet, String> {
    // Memory space only; bus mastering comes after reset and queues (review C3).
    dev.set_command(0x2, 0x4);
    let (mut common, mut notify, mut device_cfg, mut mult) = (None, None, None, 0u32);
    for (id, off) in dev.capability_offsets() {
        if id != 0x09 {
            continue;
        }
        match dev.read8(off + 3) {
            1 if common.is_none() => common = Some(cap_region(dev, off)?.0),
            2 if notify.is_none() => {
                notify = Some(cap_region(dev, off)?.0);
                mult = dev.read32(off + 16);
            }
            4 if device_cfg.is_none() => device_cfg = Some(cap_region(dev, off)?.0),
            _ => {}
        }
    }
    let (Some(c), Some(nt)) = (common, notify) else { return Err("no virtio 1.0 capabilities (legacy-only device)".into()) };
    // Reset, acknowledge, negotiate.
    c.w8(C_STATUS, 0);
    let mut spins = 0;
    while c.r8(C_STATUS) != 0 && spins < 1_000_000 {
        spins += 1;
        core::hint::spin_loop();
    }
    c.w8(C_STATUS, STATUS_ACK | STATUS_DRIVER);
    c.w32(C_DFSELECT, 0);
    let lo = c.r32(C_DF) as u64;
    c.w32(C_DFSELECT, 1);
    let hi = c.r32(C_DF) as u64;
    let offered = lo | hi << 32;
    if offered & F_VERSION_1 == 0 {
        c.w8(C_STATUS, STATUS_FAILED);
        return Err("device does not offer VIRTIO_F_VERSION_1".into());
    }
    let want = offered & (F_VERSION_1 | F_MAC | F_STATUS);
    c.w32(C_GFSELECT, 0);
    c.w32(C_GF, want as u32);
    c.w32(C_GFSELECT, 1);
    c.w32(C_GF, (want >> 32) as u32);
    c.w8(C_STATUS, STATUS_ACK | STATUS_DRIVER | STATUS_FEATURES_OK);
    if c.r8(C_STATUS) & STATUS_FEATURES_OK == 0 {
        c.w8(C_STATUS, STATUS_FAILED);
        return Err("features not accepted".into());
    }
    let mut rx = Queue::new(c, nt.0, mult, 0)?;
    let mut tx = Queue::new(c, nt.0, mult, 1)?;
    for i in 0..rx.size {
        rx.set_desc(i, BUF as u32, DESC_F_WRITE);
        rx.offer(i);
    }
    tx.free = (0..tx.size).collect();
    // Queues set up: now bus mastering, before DRIVER_OK lets the device use them.
    let cmd = dev.set_command(0x4, 0);
    kprintln!("virtio{n}: reset, queues set up, then bus master on (PCI command {cmd:#06x})");
    c.w8(C_STATUS, STATUS_ACK | STATUS_DRIVER | STATUS_FEATURES_OK | STATUS_DRIVER_OK);
    rx.kick();
    let mut mac = [0u8; 6];
    if want & F_MAC != 0
        && let Some(d) = device_cfg
    {
        for (i, b) in mac.iter_mut().enumerate() {
            *b = d.r8(i as u64);
        }
    } else {
        // No MAC from the device: a locally administered one, fixed per device slot.
        mac = [0x02, 0x56, 0x49, 0x43, dev.bus, dev.dev << 3 | dev.func];
    }
    Ok(VirtioNet { name: format!("virtio{n}"), mac, device_cfg, has_status: want & F_STATUS != 0, q: Mutex::new(Queues { rx, tx }) })
}

pub fn init() {
    // 1AF4:1041 = modern virtio-net, 1AF4:1000 = transitional (has the modern caps too).
    let devs = pci::devices().iter().filter(|d| d.vendor == 0x1AF4 && (d.device == 0x1041 || d.device == 0x1000));
    for (n, d) in devs.enumerate() {
        match init_device(n, d) {
            Ok(v) => super::register(Arc::new(v)),
            Err(e) => kprintln!("net: virtio{n} {d}: {e}"),
        }
    }
}
