//! Realtek RTL8169 / RTL8111 / RTL8168 / RTL8125 / RTL8126 (and the RTL810x
//! fast-Ethernet relatives), Phase 7c, ADR 0016: the "r8169" family.
//!
//! **Not tested on hardware yet** (no emulator models these chips). Written
//! from the documented register layout and the general start-up sequence of
//! Linux's r8169 driver, without its per-revision tuning tables (ePHY/PHY
//! patches, power saving): those vary per chip revision and can only be added
//! with the chip at hand (LAPTOP-VEGA has an RTL8168, DESKTOP-ORION an RTL8125).
//!
//! Descriptor rings (64 receive, 64 transmit, 2 KiB buffers), polled. The
//! chip revision (XID) is read from TxConfig and decides the few differences
//! handled here: RTL8125/8126 interrupt/poll registers and receive config,
//! and PHY access through MDIO (old) or the OCP window (8168G and later).

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;

use spin::Mutex;

use super::{MTU_FRAME, NetDevice, NetError};
use crate::dma::DmaBuf;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};
use crate::{kprintln, time};

const MAC0: u64 = 0x00;
const MAR0: u64 = 0x08;
const TX_DESC_LO: u64 = 0x20;
const TX_DESC_HI: u64 = 0x24;
const CHIP_CMD: u64 = 0x37;
const TX_POLL: u64 = 0x38;
const INTR_MASK: u64 = 0x3C;
const INTR_STATUS: u64 = 0x3E;
const INTR_MASK_8125: u64 = 0x38;
const INTR_STATUS_8125: u64 = 0x3C;
const TX_POLL_8125: u64 = 0x90;
const TX_CONFIG: u64 = 0x40;
const RX_CONFIG: u64 = 0x44;
const CFG9346: u64 = 0x50;
const PHYAR: u64 = 0x60;
const PHY_STATUS: u64 = 0x6C;
const GPHY_OCP: u64 = 0xB8;
const RX_MAX_SIZE: u64 = 0xDA;
/// 8168E and later: misc. control; bit 19 gates the receive path (Linux `MISC`).
const MISC: u64 = 0xF0;
const RXDV_GATED_EN: u32 = 1 << 19;
const CPLUS_CMD: u64 = 0xE0;
const RX_DESC_LO: u64 = 0xE4;
const RX_DESC_HI: u64 = 0xE8;

const CMD_RESET: u8 = 0x10;
const CMD_RX: u8 = 0x08;
const CMD_TX: u8 = 0x04;

const OWN: u32 = 1 << 31;
const EOR: u32 = 1 << 30;
const FS: u32 = 1 << 29;
const LS: u32 = 1 << 28;
const RX_RES: u32 = 1 << 21;

const N: usize = 64;
const BUF: usize = 2048;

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
    fn r16(&self, o: u64) -> u16 {
        // SAFETY: as above.
        unsafe { ((self.0 + o) as *const u16).read_volatile() }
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

/// Chip name from the XID in TxConfig (bits 30:20 with the variant bits).
fn chip_name(xid: u32) -> &'static str {
    match xid {
        0x649 | 0x64a => "RTL8126",
        0x609 | 0x641 | 0x688 | 0x689 => "RTL8125",
        0x4c0.. => "RTL8168/8111 (G or later)",
        0x280.. => "RTL8168/8111 (C..F)",
        0x100.. => "RTL8168/8111 or RTL810x",
        _ => "RTL8169/8110",
    }
}

struct Rings {
    rx: DmaBuf,
    rx_bufs: DmaBuf,
    rx_next: usize,
    tx: DmaBuf,
    tx_bufs: DmaBuf,
    tx_next: usize,
}

pub struct R8169 {
    name: String,
    model: String,
    regs: Regs,
    is_8125: bool,
    mac: [u8; 6],
    rings: Mutex<Rings>,
}

impl R8169 {
    fn phy_write(&self, ocp: bool, reg: u32, val: u16) {
        let r = self.regs;
        if ocp {
            // Standard PHY registers appear at OCP 0xA400 + 2 * reg.
            r.w32(GPHY_OCP, 1 << 31 | ((0xA400 + reg * 2) >> 1) << 16 | val as u32);
            wait(10, || r.r32(GPHY_OCP) & (1 << 31) == 0);
        } else {
            r.w32(PHYAR, 1 << 31 | (reg & 0x1F) << 16 | val as u32);
            wait(10, || r.r32(PHYAR) & (1 << 31) == 0);
        }
    }
    fn phy_read(&self, ocp: bool, reg: u32) -> Option<u16> {
        let r = self.regs;
        if ocp {
            r.w32(GPHY_OCP, ((0xA400 + reg * 2) >> 1) << 16);
            wait(10, || r.r32(GPHY_OCP) & (1 << 31) != 0).then(|| r.r32(GPHY_OCP) as u16)
        } else {
            r.w32(PHYAR, (reg & 0x1F) << 16);
            wait(10, || r.r32(PHYAR) & (1 << 31) != 0).then(|| r.r32(PHYAR) as u16)
        }
    }
}

impl NetDevice for R8169 {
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
        self.regs.r8(PHY_STATUS) & 0x02 != 0
    }
    fn send(&self, frame: &[u8]) -> Result<(), NetError> {
        if frame.len() > MTU_FRAME {
            return Err(NetError::TooBig);
        }
        let mut r = self.rings.lock();
        let i = r.tx_next;
        let d = i * 16;
        if r.tx.read_u32(d) & OWN != 0 {
            return Err(NetError::Busy);
        }
        let len = frame.len().max(60);
        // SAFETY: slot i owns BUF bytes.
        unsafe {
            let p = r.tx_bufs.virt().add(i * BUF);
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p, frame.len());
            core::ptr::write_bytes(p.add(frame.len()), 0, len - frame.len());
        }
        r.tx.write_u64(d + 8, r.tx_bufs.phys() + (i * BUF) as u64);
        r.tx.write_u32(d + 4, 0);
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        r.tx.write_u32(d, OWN | FS | LS | if i == N - 1 { EOR } else { 0 } | len as u32);
        r.tx_next = (i + 1) % N;
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        if self.is_8125 {
            self.regs.w16(TX_POLL_8125, 1);
        } else {
            self.regs.w8(TX_POLL, 0x40); // normal-priority queue
        }
        Ok(())
    }
    fn recv(&self, buf: &mut [u8]) -> Option<usize> {
        let mut r = self.rings.lock();
        loop {
            let i = r.rx_next;
            let d = i * 16;
            let opts = r.rx.read_u32(d);
            if opts & OWN != 0 {
                return None;
            }
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            let len = (opts & 0x3FFF) as usize;
            let good = opts & (FS | LS) == FS | LS && opts & RX_RES == 0 && len > 4;
            let n = if good { (len - 4).min(buf.len()).min(BUF) } else { 0 };
            if good {
                // SAFETY: the chip wrote `len` bytes into slot i.
                unsafe { core::ptr::copy_nonoverlapping(r.rx_bufs.virt().add(i * BUF), buf.as_mut_ptr(), n) };
            }
            r.rx.write_u32(d, OWN | if i == N - 1 { EOR } else { 0 } | BUF as u32);
            r.rx_next = (i + 1) % N;
            if good {
                return Some(n);
            }
        }
    }
}

fn init_device(n: usize, dev: &'static pci::Device) -> Result<R8169, String> {
    let Some(Bar::Memory { addr, .. }) = dev.bars.iter().copied().find(|b| matches!(b, Bar::Memory { addr, .. } if *addr != 0)) else {
        return Err("no memory BAR".into());
    };
    dev.write32(0x04, dev.read32(0x04) | 0x6);
    let r = Regs(map_mmio(addr, 0x1000));
    let xid = (r.r32(TX_CONFIG) >> 20) & 0xFCF;
    let is_8125 = matches!(xid, 0x609 | 0x641 | 0x688 | 0x689 | 0x649 | 0x64a);
    let ocp_phy = xid >= 0x4c0;
    // Interrupts off.
    if is_8125 {
        r.w32(INTR_MASK_8125, 0);
        r.w32(INTR_STATUS_8125, u32::MAX);
    } else {
        r.w16(INTR_MASK, 0);
        r.w16(INTR_STATUS, 0xFFFF);
    }
    r.w8(CHIP_CMD, CMD_RESET);
    if !wait(100, || r.r8(CHIP_CMD) & CMD_RESET == 0) {
        return Err("reset does not complete".into());
    }
    let mut mac = [0u8; 6];
    for (i, b) in mac.iter_mut().enumerate() {
        *b = r.r8(MAC0 + i as u64);
    }
    let rx = DmaBuf::new(N * 16, 256, false).ok_or("no memory")?;
    let rx_bufs = DmaBuf::new(N * BUF, 4096, false).ok_or("no memory")?;
    let tx = DmaBuf::new(N * 16, 256, false).ok_or("no memory")?;
    let tx_bufs = DmaBuf::new(N * BUF, 4096, false).ok_or("no memory")?;
    for i in 0..N {
        rx.write_u64(i * 16 + 8, rx_bufs.phys() + (i * BUF) as u64);
        rx.write_u32(i * 16 + 4, 0);
        rx.write_u32(i * 16, OWN | if i == N - 1 { EOR } else { 0 } | BUF as u32);
        tx.write_u32(i * 16, if i == N - 1 { EOR } else { 0 });
    }
    r.w8(CFG9346, 0xC0); // unlock config registers
    r.w16(RX_MAX_SIZE, BUF as u16);
    let cplus = r.r16(CPLUS_CMD);
    r.w16(CPLUS_CMD, if xid < 0x100 { cplus | 1 << 3 } else { cplus }); // PCI multiple read/write on the PCI 8169
    r.w32(TX_DESC_HI, (tx.phys() >> 32) as u32);
    r.w32(TX_DESC_LO, tx.phys() as u32);
    r.w32(RX_DESC_HI, (rx.phys() >> 32) as u32);
    r.w32(RX_DESC_LO, rx.phys() as u32);
    // 8168G and later (and the 8125/8126): the receive path can be gated.
    // Linux closes the gate at probe and before every reset, and opens it in
    // rtl_hw_start_8168g/_8168h_1/_8168ep/_8125_common. Firmware or the OS
    // that ran before may leave it closed: then nothing is ever received
    // (no DHCP answer), which is what LAPTOP-VEGA (RTL8168) showed (ADR 0025).
    let gated = xid >= 0x4c0 && r.r32(MISC) & RXDV_GATED_EN != 0;
    if xid >= 0x4c0 {
        r.w32(MISC, r.r32(MISC) & !RXDV_GATED_EN);
    }
    r.w8(CHIP_CMD, CMD_TX | CMD_RX);
    // Receive: broadcast + multicast + own address, unlimited DMA burst; per family:
    // 8125/8126 default fetch count, PCIe 8168 128-byte interrupt + multi-queue
    // fetch (+ early-off from the 8168G on, as Linux's rtl_init_rxcfg), PCI 8169
    // FIFO threshold.
    let accept = (1 << 3) | (1 << 2) | (1 << 1);
    let rxcfg = if is_8125 {
        8 << 27 | 7 << 8
    } else if xid >= 0x4c0 {
        1 << 15 | 1 << 14 | 1 << 11 | 7 << 8
    } else if xid >= 0x280 {
        1 << 15 | 1 << 14 | 7 << 8
    } else {
        7 << 13 | 7 << 8
    };
    r.w32(RX_CONFIG, rxcfg | accept);
    r.w32(MAR0, u32::MAX);
    r.w32(MAR0 + 4, u32::MAX);
    // Transmit: standard inter-frame gap, unlimited DMA burst.
    r.w32(TX_CONFIG, 3 << 24 | 7 << 8);
    r.w8(CFG9346, 0x00);
    let d = R8169 {
        name: format!("r8169-{n}"),
        model: format!("Realtek {} (XID {xid:03x}, {:04x}{})", chip_name(xid), dev.device, if gated { ", receive gate was closed" } else { "" }),
        regs: r,
        is_8125,
        mac,
        rings: Mutex::new(Rings { rx, rx_bufs, rx_next: 0, tx, tx_bufs, tx_next: 0 }),
    };
    // The PHY keeps the firmware's setup across the MAC reset, but may be
    // powered down (no network boot): then power it up and restart
    // auto-negotiation. A PHY that is on with auto-negotiation is left alone:
    // restarting it dropped a working link for ~3 s at every boot, and the
    // first DHCP DISCOVER went nowhere (ADR 0025).
    if let Some(bmcr) = d.phy_read(ocp_phy, 0)
        && (bmcr & (1 << 11) != 0 || bmcr & (1 << 12) == 0)
    {
        d.phy_write(ocp_phy, 0, (bmcr & !(1 << 11)) | 1 << 12 | 1 << 9);
    }
    Ok(d)
}

pub fn init() {
    // r8169 family: 8161/8168 (PCIe GbE), 8169/8167 (PCI GbE), 8136 (810x), 8125/3000 (2.5G), 8126/5000 (5G).
    let ids = [0x8161, 0x8168, 0x8169, 0x8167, 0x8136, 0x8125, 0x3000, 0x8126, 0x5000];
    let devs = pci::devices().iter().filter(|d| d.vendor == 0x10EC && ids.contains(&d.device));
    for (n, d) in devs.enumerate() {
        match init_device(n, d) {
            Ok(x) => super::register(Arc::new(x)),
            Err(e) => kprintln!("net: r8169-{n} {d}: {e}"),
        }
    }
}
