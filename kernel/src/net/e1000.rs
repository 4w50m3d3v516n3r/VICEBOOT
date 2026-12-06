//! Intel gigabit Ethernet, e1000 family (Phase 7b, ADR 0016): one driver for
//!
//! - 8254x ("e1000": 82540EM, 82545EM, ...; QEMU `e1000`, VirtualBox's NICs),
//! - 82574L / 82583 ("e1000e"; QEMU `e1000e`),
//! - 82575 / 82576 / I210 / I211 ("igb"; QEMU `igb` = 82576).
//!
//! They share the register set and the legacy transmit descriptor. Family
//! differences: EEPROM read register layout; igb queues need an explicit
//! enable (RXDCTL/TXDCTL), and igb receives with advanced one-buffer
//! descriptors (SRRCTL DESCTYPE 1). Real igb chips also accept legacy ones,
//! QEMU's 82576 model doesn't (no legacy receive write-back).
//! Polled, 32 receive and 32 transmit descriptors of 2 KiB.
//!
//! Not here: I217/I218/I219 (PCH-integrated, need PHY/ULP handling, no test
//! hardware) and I225/I226 (igc, a different register set): ADR 0016.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;

use spin::Mutex;

use super::{MTU_FRAME, NetDevice, NetError};
use crate::dma::DmaBuf;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};
use crate::{kprintln, time};

const CTRL: u64 = 0x0000;
const STATUS: u64 = 0x0008;
const EERD: u64 = 0x0014;
const CTRL_EXT: u64 = 0x0018;
const MDIC: u64 = 0x0020;
const IMC: u64 = 0x00D8;
const RCTL: u64 = 0x0100;
const TCTL: u64 = 0x0400;
const TIPG: u64 = 0x0410;
const RDBAL: u64 = 0x2800;
const RDBAH: u64 = 0x2804;
const RDLEN: u64 = 0x2808;
const SRRCTL: u64 = 0x280C;
const RDH: u64 = 0x2810;
const RDT: u64 = 0x2818;
const RXDCTL: u64 = 0x2828;
const TDBAL: u64 = 0x3800;
const TDBAH: u64 = 0x3804;
const TDLEN: u64 = 0x3808;
const TDH: u64 = 0x3810;
const TDT: u64 = 0x3818;
const TXDCTL: u64 = 0x3828;
const MTA: u64 = 0x5200;
const RAL0: u64 = 0x5400;
const RAH0: u64 = 0x5404;

const CTRL_SLU: u32 = 1 << 6;
const CTRL_ASDE: u32 = 1 << 5;
const CTRL_LRST: u32 = 1 << 3;
const CTRL_ILOS: u32 = 1 << 7;
const CTRL_RST: u32 = 1 << 26;
const CTRL_PHY_RST: u32 = 1 << 31;
const STATUS_LU: u32 = 1 << 1;
const RCTL_EN: u32 = 1 << 1;
const RCTL_BAM: u32 = 1 << 15;
const RCTL_SECRC: u32 = 1 << 26;
const TCTL_EN: u32 = 1 << 1;
const TCTL_PSP: u32 = 1 << 3;
const QUEUE_ENABLE: u32 = 1 << 25;

const N: usize = 32;
const BUF: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// 8254x: EERD address at bit 8, done at bit 4.
    E1000,
    /// 82574/82583: EERD address at bit 2, done at bit 1.
    E1000e,
    /// 82575/82576/I210/I211: like e1000e, plus queue enables and SRRCTL.
    Igb,
}

fn family(device: u16) -> Option<(Family, &'static str)> {
    Some(match device {
        0x1000 => (Family::E1000, "82542"),
        0x1001 | 0x1004 | 0x1008 => (Family::E1000, "82543/82544"),
        0x100E | 0x1015 | 0x1016 | 0x1017 | 0x101E => (Family::E1000, "82540"),
        0x100F | 0x1011 | 0x1026 | 0x1027 | 0x1028 => (Family::E1000, "82545"),
        0x1010 | 0x1012 | 0x101D | 0x1079 | 0x107A | 0x107B => (Family::E1000, "82546"),
        0x1013 | 0x1018 | 0x1014 | 0x1078 => (Family::E1000, "82541"),
        0x1019 | 0x101A => (Family::E1000, "82547"),
        0x1076 | 0x1077 | 0x107C => (Family::E1000, "82541GI"),
        0x10D3 | 0x10F6 | 0x150C => (Family::E1000e, "82574L"),
        0x150B | 0x1505 => (Family::E1000e, "82583V"),
        0x10A7 | 0x10A9 | 0x10D6 => (Family::Igb, "82575"),
        0x10C9 | 0x10E6 | 0x10E7 | 0x10E8 | 0x1526 | 0x150A | 0x1518 | 0x150D => (Family::Igb, "82576"),
        0x1533 | 0x1536 | 0x1537 | 0x1538 | 0x157B | 0x157C | 0x15F1 => (Family::Igb, "I210"),
        0x1539 => (Family::Igb, "I211"),
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct Regs(u64);

impl Regs {
    fn r(&self, o: u64) -> u32 {
        // SAFETY: inside the mapped register BAR.
        unsafe { ((self.0 + o) as *const u32).read_volatile() }
    }
    fn w(&self, o: u64, v: u32) {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *mut u32).write_volatile(v) }
    }
}

fn wait(ms: u64, cond: impl Fn() -> bool) -> bool {
    let end = time::now_ns() + ms * 1_000_000;
    while time::now_ns() < end {
        if cond() {
            return true;
        }
        core::hint::spin_loop();
    }
    cond()
}

struct Rings {
    /// Receive descriptors in the advanced format (igb).
    adv_rx: bool,
    rx: DmaBuf,
    rx_bufs: DmaBuf,
    rx_next: usize,
    tx: DmaBuf,
    tx_bufs: DmaBuf,
    tx_tail: usize,
    tx_busy: [bool; N],
}

pub struct E1000 {
    name: String,
    model: String,
    regs: Regs,
    mac: [u8; 6],
    rings: Mutex<Rings>,
}

impl NetDevice for E1000 {
    fn name(&self) -> &str {
        &self.name
    }
    fn model(&self) -> &str {
        &self.model
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link_up(&self) -> bool {
        self.regs.r(STATUS) & STATUS_LU != 0
    }
    fn send(&self, frame: &[u8]) -> Result<(), NetError> {
        if frame.len() > MTU_FRAME {
            return Err(NetError::TooBig);
        }
        let mut r = self.rings.lock();
        let i = r.tx_tail;
        let d = i * 16;
        // A slot is free once the hardware set "descriptor done" (or never used).
        if r.tx_busy[i] {
            if r.tx.read_u32(d + 12) & 1 == 0 {
                return Err(NetError::Busy);
            }
            r.tx_busy[i] = false;
        }
        // SAFETY: slot i owns BUF bytes.
        unsafe { core::ptr::copy_nonoverlapping(frame.as_ptr(), r.tx_bufs.virt().add(i * BUF), frame.len()) };
        r.tx.write_u64(d, r.tx_bufs.phys() + (i * BUF) as u64);
        // length | CSO 0 | CMD = EOP | IFCS | RS; status/CSS/special 0.
        r.tx.write_u32(d + 8, frame.len() as u32 | (0x0B << 24));
        r.tx.write_u32(d + 12, 0);
        r.tx_busy[i] = true;
        r.tx_tail = (i + 1) % N;
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.regs.w(TDT, r.tx_tail as u32);
        Ok(())
    }
    fn recv(&self, buf: &mut [u8]) -> Option<usize> {
        let mut r = self.rings.lock();
        let i = r.rx_next;
        let d = i * 16;
        // Legacy write-back: length @8 (16 bit), status @12 (8 bit).
        // Advanced write-back: status/error @8 (32 bit), length @12 (16 bit).
        let (len, status) = if r.adv_rx {
            ((r.rx.read_u32(d + 12) & 0xFFFF) as usize, r.rx.read_u32(d + 8) & 0xFF)
        } else {
            ((r.rx.read_u32(d + 8) & 0xFFFF) as usize, r.rx.read_u32(d + 12) & 0xFF)
        };
        if status & 1 == 0 {
            return None; // not done
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
        // Frames that span descriptors (EOP clear) can't happen with 2 KiB
        // buffers and no jumbo frames; drop them if they do.
        let n = if status & 2 != 0 { len.min(buf.len()).min(BUF) } else { 0 };
        // SAFETY: slot i owns BUF bytes, the device wrote `len` of them.
        unsafe { core::ptr::copy_nonoverlapping(r.rx_bufs.virt().add(i * BUF), buf.as_mut_ptr(), n) };
        if r.adv_rx {
            // Re-arm: packet buffer address, no header buffer (clears DD).
            let a = r.rx_bufs.phys() + (i * BUF) as u64;
            r.rx.write_u64(d, a);
            r.rx.write_u64(d + 8, 0);
        } else {
            r.rx.write_u32(d + 8, 0);
            r.rx.write_u32(d + 12, 0);
        }
        r.rx_next = (i + 1) % N;
        self.regs.w(RDT, i as u32);
        if n == 0 { None } else { Some(n) }
    }
}

/// PHY register access over MDIO (MDIC), PHY address 1.
fn mdic(r: Regs, reg: u32, write: Option<u16>) -> Option<u16> {
    let op = if write.is_some() { 1 << 26 } else { 2 << 26 };
    r.w(MDIC, write.unwrap_or(0) as u32 | reg << 16 | 1 << 21 | op);
    if !wait(10, || r.r(MDIC) & (1 << 28) != 0) || r.r(MDIC) & (1 << 30) != 0 {
        return None;
    }
    Some(r.r(MDIC) as u16)
}

fn read_eeprom(r: Regs, f: Family, word: u32) -> Option<u16> {
    let (shift, done) = if f == Family::E1000 { (8, 1 << 4) } else { (2, 1 << 1) };
    r.w(EERD, (word << shift) | 1);
    if !wait(10, || r.r(EERD) & done != 0) {
        return None;
    }
    Some((r.r(EERD) >> 16) as u16)
}

fn init_device(n: usize, dev: &'static pci::Device, f: Family, chip: &str) -> Result<E1000, String> {
    let Bar::Memory { addr, size, .. } = dev.bars[0] else { return Err("BAR0 is not memory".into()) };
    if addr == 0 {
        return Err("BAR0 not assigned".into());
    }
    // Memory space only; bus mastering comes after reset and rings (review C3).
    dev.set_command(0x2, 0x4);
    let r = Regs(map_mmio(addr, size.max(0x20000)));
    // Interrupts off, reset, interrupts off again (reset re-enables nothing, but be sure).
    r.w(IMC, u32::MAX);
    r.w(RCTL, 0);
    r.w(TCTL, TCTL_PSP);
    time::busy_wait_us(10_000);
    r.w(CTRL, r.r(CTRL) | CTRL_RST);
    time::busy_wait_us(10_000);
    if !wait(100, || r.r(CTRL) & CTRL_RST == 0) {
        return Err("reset does not complete".into());
    }
    time::busy_wait_us(20_000); // EEPROM auto-read after reset
    r.w(IMC, u32::MAX);
    // Link: set link up, auto-speed; clear link reset, PHY reset, loss-of-signal invert.
    r.w(CTRL, (r.r(CTRL) | CTRL_SLU | CTRL_ASDE) & !(CTRL_LRST | CTRL_PHY_RST | CTRL_ILOS));
    if f != Family::E1000 {
        // "Driver loaded" (firmware/manageability hands over), and the PHY may
        // come out of reset powered down (igb): power up, restart auto-negotiation.
        r.w(CTRL_EXT, r.r(CTRL_EXT) | 1 << 28);
        if let Some(bmcr) = mdic(r, 0, None) {
            let _ = mdic(r, 0, Some((bmcr & !(1 << 11)) | 1 << 12 | 1 << 9));
        }
    }
    // MAC: receive address 0 (loaded from the EEPROM), else the EEPROM itself.
    let (lo, hi) = (r.r(RAL0), r.r(RAH0));
    let mut mac = [lo as u8, (lo >> 8) as u8, (lo >> 16) as u8, (lo >> 24) as u8, hi as u8, (hi >> 8) as u8];
    if mac == [0; 6] || mac == [0xFF; 6] {
        for w in 0..3 {
            let v = read_eeprom(r, f, w).ok_or("no MAC address (EEPROM read timed out)")?;
            mac[w as usize * 2] = v as u8;
            mac[w as usize * 2 + 1] = (v >> 8) as u8;
        }
        r.w(RAL0, u32::from_le_bytes([mac[0], mac[1], mac[2], mac[3]]));
        r.w(RAH0, u32::from_le_bytes([mac[4], mac[5], 0, 0]) | 1 << 31);
    }
    for i in 0..128 {
        r.w(MTA + i * 4, 0);
    }
    let rx = DmaBuf::new(N * 16, 128, false).ok_or("no memory")?;
    let rx_bufs = DmaBuf::new(N * BUF, 4096, false).ok_or("no memory")?;
    let tx = DmaBuf::new(N * 16, 128, false).ok_or("no memory")?;
    let tx_bufs = DmaBuf::new(N * BUF, 4096, false).ok_or("no memory")?;
    for i in 0..N {
        rx.write_u64(i * 16, rx_bufs.phys() + (i * BUF) as u64);
    }
    // Ring addresses first, then bus mastering (review C3, as r8169): a chip a
    // PXE ROM left running cannot DMA to stale addresses meanwhile.
    r.w(RDBAL, rx.phys() as u32);
    r.w(RDBAH, (rx.phys() >> 32) as u32);
    r.w(RDLEN, (N * 16) as u32);
    r.w(RDH, 0);
    r.w(TDBAL, tx.phys() as u32);
    r.w(TDBAH, (tx.phys() >> 32) as u32);
    r.w(TDLEN, (N * 16) as u32);
    r.w(TDH, 0);
    r.w(TDT, 0);
    let cmd = dev.set_command(0x4, 0);
    kprintln!("e1000-{n}: reset, rings at {:#x}/{:#x}, then bus master on (PCI command {cmd:#06x})", rx.phys(), tx.phys());
    // Before an error return: no DMA into the rings that are freed.
    let stop = || {
        r.w(RCTL, 0);
        r.w(TCTL, TCTL_PSP);
        dev.set_command(0, 0x4);
    };
    // Receive.
    if f == Family::Igb {
        r.w(SRRCTL, 2 | 1 << 25); // 2 KiB buffers, advanced one-buffer descriptors
        r.w(RXDCTL, r.r(RXDCTL) | QUEUE_ENABLE);
        if !wait(10, || r.r(RXDCTL) & QUEUE_ENABLE != 0) {
            stop();
            return Err("receive queue does not enable".into());
        }
    }
    r.w(RDT, (N - 1) as u32);
    r.w(RCTL, RCTL_EN | RCTL_BAM | RCTL_SECRC); // 2 KiB buffers (BSIZE 00)
    // Transmit.
    if f == Family::Igb {
        r.w(TXDCTL, r.r(TXDCTL) | QUEUE_ENABLE);
        if !wait(10, || r.r(TXDCTL) & QUEUE_ENABLE != 0) {
            stop(); // receive was on: off before the rings are freed
            return Err("transmit queue does not enable".into());
        }
    }
    r.w(TCTL, TCTL_EN | TCTL_PSP | (0x0F << 4) | (0x40 << 12));
    r.w(TIPG, 0x0060_200A);
    Ok(E1000 {
        name: format!("e1000-{n}"),
        model: format!("Intel {chip} ({:04x})", dev.device),
        regs: r,
        mac,
        rings: Mutex::new(Rings { adv_rx: f == Family::Igb, rx, rx_bufs, rx_next: 0, tx, tx_bufs, tx_tail: 0, tx_busy: [false; N] }),
    })
}

pub fn init() {
    let mut n = 0;
    for d in pci::devices().iter().filter(|d| d.vendor == 0x8086 && d.class == 0x02) {
        let Some((f, chip)) = family(d.device) else { continue };
        match init_device(n, d, f, chip) {
            Ok(e) => super::register(Arc::new(e)),
            Err(e) => kprintln!("net: e1000-{n} {d}: {e}"),
        }
        n += 1;
    }
}
