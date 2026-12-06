//! Realtek RTL8139 (Phase 7c): the classic 10/100 chip (QEMU `rtl8139`).
//!
//! Receive: one 8 KiB ring buffer (+ room for a frame past the end, WRAP
//! mode), each frame prefixed by a 4-byte header. Transmit: four fixed slots
//! (TSAD/TSD). 32-bit DMA only, so all buffers are below 4 GiB. Polled.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;

use spin::Mutex;

use super::{MTU_FRAME, NetDevice, NetError};
use crate::dma::DmaBuf;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};
use crate::{kprintln, time};

const IDR0: u64 = 0x00;
const TSD0: u64 = 0x10;
const TSAD0: u64 = 0x20;
const RBSTART: u64 = 0x30;
const CR: u64 = 0x37;
const CAPR: u64 = 0x38;
const IMR: u64 = 0x3C;
const ISR: u64 = 0x3E;
const TCR: u64 = 0x40;
const RCR: u64 = 0x44;
const CONFIG1: u64 = 0x52;
const MSR: u64 = 0x58;

const CR_RST: u8 = 1 << 4;
const CR_RE: u8 = 1 << 3;
const CR_TE: u8 = 1 << 2;
const CR_BUFE: u8 = 1 << 0;
const TSD_OWN: u32 = 1 << 13;

const RX_RING: usize = 8192;
const RX_ALLOC: usize = RX_RING + 16 + 2048;
const TX_SLOT: usize = 2048;

#[derive(Clone, Copy)]
struct Regs(u64);

impl Regs {
    fn r8(&self, o: u64) -> u8 {
        // SAFETY: inside the mapped register BAR.
        unsafe { ((self.0 + o) as *const u8).read_volatile() }
    }
    fn w8(&self, o: u64, v: u8) {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *mut u8).write_volatile(v) }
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
}

struct State {
    rx: DmaBuf,
    rx_off: usize,
    tx: DmaBuf,
    tx_next: usize,
    tx_used: [bool; 4],
}

pub struct Rtl8139 {
    name: String,
    regs: Regs,
    mac: [u8; 6],
    st: Mutex<State>,
}

impl NetDevice for Rtl8139 {
    fn name(&self) -> &str {
        &self.name
    }
    fn model(&self) -> &str {
        "Realtek RTL8139"
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link_up(&self) -> bool {
        self.regs.r8(MSR) & (1 << 2) == 0 // LINKB: 1 = link failure
    }
    fn send(&self, frame: &[u8]) -> Result<(), NetError> {
        if frame.len() > MTU_FRAME {
            return Err(NetError::TooBig);
        }
        let mut s = self.st.lock();
        let i = s.tx_next;
        let tsd = TSD0 + 4 * i as u64;
        if s.tx_used[i] && self.regs.r32(tsd) & TSD_OWN == 0 {
            return Err(NetError::Busy); // still being sent
        }
        // SAFETY: slot i owns TX_SLOT bytes.
        unsafe {
            let p = s.tx.virt().add(i * TX_SLOT);
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p, frame.len());
            if frame.len() < 60 {
                core::ptr::write_bytes(p.add(frame.len()), 0, 60 - frame.len()); // minimum frame
            }
        }
        let len = frame.len().max(60) as u32;
        self.regs.w32(TSAD0 + 4 * i as u64, (s.tx.phys() + (i * TX_SLOT) as u64) as u32);
        self.regs.w32(tsd, len); // writing the size (OWN clear) starts the transmission
        s.tx_used[i] = true;
        s.tx_next = (i + 1) % 4;
        Ok(())
    }
    fn recv(&self, buf: &mut [u8]) -> Option<usize> {
        let mut s = self.st.lock();
        loop {
            if self.regs.r8(CR) & CR_BUFE != 0 {
                return None;
            }
            let off = s.rx_off;
            let base = s.rx.virt();
            // SAFETY: the header and frame lie inside the ring allocation (WRAP mode
            // writes past the 8 KiB end into the extra room instead of wrapping).
            let (status, len) = unsafe { ((base.add(off) as *const u16).read_volatile(), (base.add(off + 2) as *const u16).read_volatile() as usize) };
            let ok = status & 1 != 0 && (64..=MTU_FRAME + 4).contains(&len);
            let n = if ok { (len - 4).min(buf.len()) } else { 0 };
            if ok {
                // SAFETY: as above; len excludes nothing but the 4-byte CRC.
                unsafe { core::ptr::copy_nonoverlapping(base.add(off + 4), buf.as_mut_ptr(), n) };
            }
            let next = (off + len + 4 + 3) & !3;
            s.rx_off = next % RX_RING;
            // CAPR lags the read pointer by 16 (a quirk of the chip).
            self.regs.w16(CAPR, (s.rx_off as u16).wrapping_sub(16));
            self.regs.w16(ISR, 0xFFFF);
            if !ok {
                if status & 1 == 0 || len > MTU_FRAME + 4 {
                    // A broken header: resynchronise by restarting reception.
                    self.regs.w8(CR, CR_TE);
                    self.regs.w8(CR, CR_RE | CR_TE);
                    s.rx_off = 0;
                    self.regs.w16(CAPR, 0u16.wrapping_sub(16));
                    return None;
                }
                continue;
            }
            return Some(n);
        }
    }
}

fn init_device(n: usize, dev: &'static pci::Device) -> Result<Rtl8139, String> {
    // BAR1 is the memory-mapped register window (BAR0 the same in I/O space).
    let Some(Bar::Memory { addr, .. }) = dev.bars.iter().copied().find(|b| matches!(b, Bar::Memory { .. })) else {
        return Err("no memory BAR".into());
    };
    // Memory space only; bus mastering comes after reset and buffers (review C3).
    dev.set_command(0x2, 0x4);
    let r = Regs(map_mmio(addr, 0x100));
    r.w8(CONFIG1, 0); // power on
    r.w8(CR, CR_RST);
    let end = time::now_ns() + 100_000_000;
    while r.r8(CR) & CR_RST != 0 {
        if time::now_ns() > end {
            return Err("reset does not complete".into());
        }
        core::hint::spin_loop();
    }
    let rx = DmaBuf::new(RX_ALLOC, 4096, true).ok_or("no memory below 4 GiB")?;
    let tx = DmaBuf::new(4 * TX_SLOT, 4096, true).ok_or("no memory below 4 GiB")?;
    r.w32(RBSTART, rx.phys() as u32);
    let cmd = dev.set_command(0x4, 0);
    kprintln!("rtl8139-{n}: reset, buffers at {:#x}/{:#x}, then bus master on (PCI command {cmd:#06x})", rx.phys(), tx.phys());
    r.w16(IMR, 0);
    r.w8(CR, CR_RE | CR_TE);
    // Accept broadcast, multicast, own MAC; WRAP; 8 KiB ring; unlimited DMA burst; no FIFO threshold.
    r.w32(RCR, (1 << 3) | (1 << 2) | (1 << 1) | (1 << 7) | (7 << 8) | (7 << 13));
    // Standard inter-frame gap, 2 KiB DMA burst.
    r.w32(TCR, (3 << 24) | (7 << 8));
    r.w16(CAPR, 0u16.wrapping_sub(16));
    let mut mac = [0u8; 6];
    for (i, b) in mac.iter_mut().enumerate() {
        *b = r.r8(IDR0 + i as u64);
    }
    Ok(Rtl8139 { name: format!("rtl8139-{n}"), regs: r, mac, st: Mutex::new(State { rx, rx_off: 0, tx, tx_next: 0, tx_used: [false; 4] }) })
}

pub fn init() {
    let devs = pci::devices().iter().filter(|d| d.vendor == 0x10EC && d.device == 0x8139);
    for (n, d) in devs.enumerate() {
        match init_device(n, d) {
            Ok(x) => super::register(Arc::new(x)),
            Err(e) => kprintln!("net: rtl8139-{n} {d}: {e}"),
        }
    }
}
