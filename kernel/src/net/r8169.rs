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

use core::sync::atomic::{AtomicU64, Ordering};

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

// 8168G and later (Linux r8169_main.c, ADR 0025).
/// Embedded microcontroller state: bit 7 = the chip is in out-of-band mode
/// (owned by its firmware, e.g. for Wake-on-LAN), bit 1 = link list ready.
const MCU: u64 = 0xD3;
const NOW_IS_OOB: u8 = 1 << 7;
const LINK_LIST_RDY: u8 = 1 << 1;
/// MAC OCP window: flag | register << 15 | data.
const OCPDR: u64 = 0xB0;
/// Extended registers (ERI): data, then address/command.
const ERIDR: u64 = 0x70;
const ERIAR: u64 = 0x74;
const ERIAR_FLAG: u32 = 1 << 31;
const ERIAR_MASK_1111: u32 = 0xF << 12;

impl Regs {
    fn mac_ocp_read(&self, reg: u32) -> u16 {
        self.w32(OCPDR, reg << 15);
        self.r32(OCPDR) as u16
    }
    fn mac_ocp_write(&self, reg: u32, data: u16) {
        self.w32(OCPDR, 1 << 31 | reg << 15 | data as u32);
    }
    fn mac_ocp_modify(&self, reg: u32, clear: u16, set: u16) {
        let v = self.mac_ocp_read(reg);
        self.mac_ocp_write(reg, (v & !clear) | set);
    }
    fn eri_read(&self, addr: u32) -> Option<u32> {
        self.w32(ERIAR, ERIAR_MASK_1111 | addr);
        wait(10, || self.r32(ERIAR) & ERIAR_FLAG != 0).then(|| self.r32(ERIDR))
    }
    fn eri_write(&self, addr: u32, val: u32) {
        self.w32(ERIDR, val);
        self.w32(ERIAR, ERIAR_FLAG | ERIAR_MASK_1111 | addr);
        wait(10, || self.r32(ERIAR) & ERIAR_FLAG == 0);
    }
    /// Linux `r8168g_wait_ll_share_fifo_ready`: up to 42 x 100 us.
    fn wait_link_list_ready(&self) -> bool {
        for _ in 0..42 {
            if self.r8(MCU) & LINK_LIST_RDY != 0 {
                return true;
            }
            time::busy_wait_us(100);
        }
        false
    }
}

/// Linux `rtl_hw_initialize` for the 8168G family (and later) and the 8125:
/// take the chip from its firmware (out-of-band mode, e.g. left by Windows for
/// Wake-on-LAN: then the firmware, not the driver, gets the received frames)
/// and let the shared FIFO come up. Returns what was found, for the log.
fn take_from_firmware(r: Regs, is_8125: bool) -> String {
    let mcu = r.r8(MCU);
    r.w32(MISC, r.r32(MISC) | RXDV_GATED_EN);
    time::busy_wait_us(2000);
    r.w8(CHIP_CMD, r.r8(CHIP_CMD) & !(CMD_TX | CMD_RX));
    time::busy_wait_us(1000);
    r.w8(MCU, r.r8(MCU) & !NOW_IS_OOB);
    r.mac_ocp_modify(0xE8DE, 1 << 14, 0);
    let a = r.wait_link_list_ready();
    if is_8125 {
        r.mac_ocp_write(0xC0AA, 0x07D0);
        r.mac_ocp_write(0xC0A6, 0x0150);
        r.mac_ocp_write(0xC01E, 0x5555);
    } else {
        r.mac_ocp_modify(0xE8DE, 0, 1 << 15);
    }
    let b = r.wait_link_list_ready();
    format!("MCU {mcu:#04x}{}{}", if mcu & NOW_IS_OOB != 0 { " (was out-of-band)" } else { "" }, if a && b { "" } else { ", FIFO not ready" })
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
    /// Frames received (good / dropped as bad), sent, refused (ring full).
    rx_ok: AtomicU64,
    rx_bad: AtomicU64,
    tx_ok: AtomicU64,
    tx_busy: AtomicU64,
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
            self.tx_busy.fetch_add(1, Ordering::Relaxed);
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
        self.tx_ok.fetch_add(1, Ordering::Relaxed);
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
                self.rx_ok.fetch_add(1, Ordering::Relaxed);
                return Some(n);
            }
            self.rx_bad.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn diag(&self) -> String {
        let r = self.regs;
        // Transmit descriptors the chip still owns: frames not sent (yet).
        let unsent = {
            let g = self.rings.lock();
            (0..N).filter(|&i| g.tx.read_u32(i * 16) & OWN != 0).count()
        };
        format!(
            "frames rx {} (bad {}) tx {} (ring full {}, unsent {unsent}); PHYstatus {:#04x} ChipCmd {:#04x} RxConfig {:#010x} MCU {:#04x} MISC {:#010x}",
            self.rx_ok.load(Ordering::Relaxed),
            self.rx_bad.load(Ordering::Relaxed),
            self.tx_ok.load(Ordering::Relaxed),
            self.tx_busy.load(Ordering::Relaxed),
            r.r8(PHY_STATUS),
            r.r8(CHIP_CMD),
            r.r32(RX_CONFIG),
            r.r8(MCU),
            r.r32(MISC),
        )
    }
}

fn init_device(n: usize, dev: &'static pci::Device) -> Result<R8169, String> {
    let Some(Bar::Memory { addr, .. }) = dev.bars.iter().copied().find(|b| matches!(b, Bar::Memory { addr, .. } if *addr != 0)) else {
        return Err("no memory BAR".into());
    };
    dev.write32(0x04, dev.read32(0x04) | 0x6);
    let r = Regs(map_mmio(addr, 0x1000));
    // Linux: (TxConfig >> 20) & 0x7cf, matched against its chip table.
    let xid = (r.r32(TX_CONFIG) >> 20) & 0x7CF;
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
    // 8168G/GU/H/M, 8411B, 8168EP/FP (Linux VER_40..52) and the 8125/8126.
    // (8168EP/FP: Linux first stops the management controller, rtl8168ep_stop_cmac;
    // its registers are not implemented here.)
    let g_family = matches!(xid, 0x4c0 | 0x509 | 0x5c8 | 0x541 | 0x6c0 | 0x502 | 0x54b | 0x54a);
    let gated = (g_family || is_8125) && r.r32(MISC) & RXDV_GATED_EN != 0;
    let fw = if g_family || is_8125 { take_from_firmware(r, is_8125) } else { String::new() };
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
    // (no DHCP answer): a suspect for LAPTOP-VEGA (RTL8168, ADR 0025).
    if g_family {
        // Linux rtl_reset_packet_filter (rtl_hw_start_8168g/_8168h_1).
        if let Some(v) = r.eri_read(0xDC) {
            r.eri_write(0xDC, v & !1);
            r.eri_write(0xDC, v | 1);
        }
    }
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
        model: format!(
            "Realtek {} (XID {xid:03x}, {:04x}{}{})",
            chip_name(xid),
            dev.device,
            if fw.is_empty() { String::new() } else { format!(", {fw}") },
            if gated { ", receive gate was closed" } else { "" }
        ),
        regs: r,
        is_8125,
        mac,
        rings: Mutex::new(Rings { rx, rx_bufs, rx_next: 0, tx, tx_bufs, tx_next: 0 }),
        rx_ok: AtomicU64::new(0),
        rx_bad: AtomicU64::new(0),
        tx_ok: AtomicU64::new(0),
        tx_busy: AtomicU64::new(0),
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
