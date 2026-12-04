//! Realtek RTL8169 / RTL8111 / RTL8168 / RTL8125 / RTL8126 (and the RTL810x
//! fast-Ethernet relatives), Phase 7c, ADR 0016: the "r8169" family.
//!
//! Written from the documented register layout and the start-up sequence of
//! Linux's r8169 driver (r8169_main.c, read 2026-12-04; facts only, no code),
//! without its per-revision ePHY/PHY tables. LAPTOP-VEGA (RTL8168H) is the only
//! chip of the family run so far (ADR 0025).
//!
//! Descriptor rings of 256 entries (one page each, as Linux), 2 KiB buffers,
//! polled. The receive ring has a zeroed guard page behind it: a chip that
//! writes past the ring shows up in `net.diag`. The chip revision (XID) is
//! read from TxConfig and decides the few differences handled here:
//! RTL8125/8126 interrupt/poll registers and receive config, PHY access
//! through MDIO (old) or the OCP window (8168G and later), and the 8168G
//! family's start sequence.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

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
/// Config2 bit 7: CLKREQ enable; Config5 bit 0: ASPM enable (Linux ClkReqEn, ASPM_en).
const CONFIG2: u64 = 0x53;
const CONFIG5: u64 = 0x56;
const CLKREQ_EN: u8 = 1 << 7;
const ASPM_EN: u8 = 1 << 0;
const PHYAR: u64 = 0x60;
const PHY_STATUS: u64 = 0x6C;
const GPHY_OCP: u64 = 0xB8;
const RX_MAX_SIZE: u64 = 0xDA;
/// 8168E and later: misc. control; bit 19 gates the receive path (Linux `MISC`).
const MISC: u64 = 0xF0;
const RXDV_GATED_EN: u32 = 1 << 19;
const CPLUS_CMD: u64 = 0xE0;
/// Linux CPCMD_MASK: Normal_mode | RxVlan | RxChkSum | INTT_MASK.
const CPCMD_MASK: u16 = 0x2063;
const RX_DESC_LO: u64 = 0xE4;
const RX_DESC_HI: u64 = 0xE8;

const CMD_RESET: u8 = 0x10;
const CMD_RX: u8 = 0x08;
const CMD_TX: u8 = 0x04;

/// Interrupt status: receive descriptor unavailable (Linux RxOverflow) and
/// receive FIFO overflow.
const INT_RDU: u32 = 1 << 4;
const INT_FIFO_OVER: u32 = 1 << 6;

const OWN: u32 = 1 << 31;
const EOR: u32 = 1 << 30;
const FS: u32 = 1 << 29;
const LS: u32 = 1 << 28;
const RX_RES: u32 = 1 << 21;

/// Descriptors per ring: 256 x 16 bytes, one whole page, as Linux's
/// NUM_RX_DESC/NUM_TX_DESC (ADR 0025).
const N: usize = 256;
const BUF: usize = 2048;
const PAGE: usize = 4096;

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
const ERIAR_MASK_0001: u32 = 0x1 << 12;
const ERIAR_MASK_0011: u32 = 0x3 << 12;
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
    /// `mask`: which bytes to write (ERIAR_MASK_*).
    fn eri_write_mask(&self, addr: u32, mask: u32, val: u32) {
        self.w32(ERIDR, val);
        self.w32(ERIAR, ERIAR_FLAG | mask | addr);
        wait(10, || self.r32(ERIAR) & ERIAR_FLAG == 0);
    }
    /// Linux rtl_w0w1_eri: clear `clear`, set `set` (whole dword).
    fn eri_modify(&self, addr: u32, clear: u32, set: u32) {
        if let Some(v) = self.eri_read(addr) {
            self.eri_write_mask(addr, ERIAR_MASK_1111, (v & !clear) | set);
        }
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

const MAX_TX_PACKET_SIZE: u64 = 0xEC;
const INTR_MITIGATE: u64 = 0xE2;
/// TxConfig: the chip sizes its transmit FIFO itself (Linux TXCFG_AUTO_FIFO,
/// set for every 8168E-VL and later).
const TXCFG_AUTO_FIFO: u32 = 1 << 7;

/// The chip-specific part of Linux `rtl_hw_start` for the 8168G family
/// (`rtl_hw_start_8168` + `rtl_hw_start_8168g` / `rtl_hw_start_8168h_1`), as far
/// as it sets up the MAC: FIFO sizes, pause thresholds, packet filter, MAC OCP
/// settings. Left out: the ePHY table. `h`: the 8168H/M (XID 0x541, 0x6c0).
fn start_8168g_family(r: Regs, h: bool, ocp_phy_read: impl Fn(u32) -> Option<u16>) {
    // rtl_hw_start_8168: 8168E-VL and later.
    r.w8(MAX_TX_PACKET_SIZE, 0x27); // EarlySize
    r.w16(INTR_MITIGATE, 0);
    // rtl_set_fifo_size(tp, 0x08, 0x10, 0x02, 0x06)
    r.eri_write_mask(0xC8, ERIAR_MASK_1111, 0x08 << 16 | 0x02);
    r.eri_write_mask(0xE8, ERIAR_MASK_1111, 0x10 << 16 | 0x06);
    // rtl8168g_set_pause_thresholds(tp, 0x38, 0x48)
    r.eri_write_mask(0xCC, ERIAR_MASK_0001, 0x38);
    r.eri_write_mask(0xD0, ERIAR_MASK_0001, 0x48);
    // rtl_reset_packet_filter
    r.eri_modify(0xDC, 1, 0);
    r.eri_modify(0xDC, 0, 1);
    if h {
        r.eri_modify(0xDC, 0, 0x001C);
        r.eri_write_mask(0x5F0, ERIAR_MASK_0011, 0x4F87);
    } else {
        r.eri_write_mask(0x2F8, ERIAR_MASK_0011, 0x1D8F);
    }
    r.w32(MISC, r.r32(MISC) & !RXDV_GATED_EN);
    r.eri_write_mask(0xC0, ERIAR_MASK_0011, 0x0000);
    r.eri_write_mask(0xB8, ERIAR_MASK_0011, 0x0000);
    if !h {
        // rtl_w0w1_eri(tp, 0x2fc, 0x01, 0x06): set 0x01, clear 0x06
        r.eri_modify(0x2FC, 0x06, 0x01);
    }
    r.eri_modify(0x1B0, 1 << 12, 0);
    if h {
        // The PHY's sawtooth counter sets the MAC's 1 ms timer.
        if let Some(saw) = ocp_phy_read(0xC426).map(|v| v & 0x3FFF)
            && saw > 0
        {
            r.mac_ocp_modify(0xD412, 0x0FFF, ((16_000_000 / saw as u32) & 0x0FFF) as u16);
        }
        r.mac_ocp_modify(0xE056, 0x00F0, 0x0000);
        r.mac_ocp_modify(0xE052, 0x6000, 0x8008);
        r.mac_ocp_modify(0xE0D6, 0x01FF, 0x017F);
        r.mac_ocp_modify(0xD420, 0x0FFF, 0x047F);
        r.mac_ocp_write(0xE63E, 0x0001);
        r.mac_ocp_write(0xE63E, 0x0000);
        r.mac_ocp_write(0xC094, 0x0000);
        r.mac_ocp_write(0xC09E, 0x0000);
    }
}

// ---------------------------------------------------------------- PCIe

/// MaxPayload supported/set, MaxReadRequest, LnkCtl and L1 PM Substates
/// Control 1 of one PCIe function, for the log.
fn pcie_state(d: &pci::Device) -> String {
    let Some(cap) = d.pcie_cap() else { return format!("{:02x}:{:02x}.{}: no PCIe capability", d.bus, d.dev, d.func) };
    let devcap = d.read32(cap + 4);
    let devctl = d.read32(cap + 8) & 0xFFFF;
    let lnkctl = d.read32(cap + 0x10) & 0xFFFF;
    let l1ss = d.ext_capability(0x1E).map(|o| format!("{:#x}", d.read32(o + 8))).unwrap_or_else(|| "none".into());
    format!(
        "{:02x}:{:02x}.{} MaxPayload {} (supports {}) MaxReadReq {} DevCtl {devctl:#06x} LnkCtl {lnkctl:#06x} (ASPM {}) L1SS-Ctl1 {l1ss}",
        d.bus,
        d.dev,
        d.func,
        128 << ((devctl >> 5) & 7),
        128 << (devcap & 7),
        128 << ((devctl >> 12) & 7),
        ["off", "L0s", "L1", "L0s+L1"][(lnkctl & 3) as usize]
    )
}

/// The root port above `d` (PCIe port type 4), walking up through switches.
fn root_port(d: &pci::Device) -> Option<&'static pci::Device> {
    let mut up = d.upstream()?;
    for _ in 0..8 {
        if let Some(cap) = up.pcie_cap()
            && (up.read32(cap) >> 20) & 0xF == 4
        {
            return Some(up);
        }
        up = up.upstream()?;
    }
    None
}

/// ASPM and L1 substates off on the NIC and the port above it, downstream
/// first (as Linux disables link states), and logged before and after.
fn link_power_off(d: &pci::Device) -> Vec<String> {
    let mut log = Vec::new();
    let up = d.upstream();
    let pair: Vec<&pci::Device> = core::iter::once(d).chain(up).collect();
    for f in &pair {
        log.push(format!("before: {}", pcie_state(f)));
    }
    // L1 substates first, then ASPM in the Link Control register.
    for f in &pair {
        if let Some(o) = f.ext_capability(0x1E) {
            let v = f.read32(o + 8);
            if v & 0xF != 0 {
                f.write32(o + 8, v & !0xF);
            }
        }
    }
    for f in &pair {
        if let Some(cap) = f.pcie_cap() {
            let v = f.read32(cap + 0x10);
            if v & 3 != 0 {
                // Link Status (upper half) is RW1C: write it as 0.
                f.write32(cap + 0x10, v & 0xFFFF & !3);
            }
        }
    }
    for f in &pair {
        log.push(format!("after: {}", pcie_state(f)));
    }
    if let Some(rp) = root_port(d)
        && up.is_none_or(|u| !core::ptr::eq(u, rp))
    {
        log.push(format!("root port: {}", pcie_state(rp)));
    }
    log
}

// ---------------------------------------------------------------- device

struct Rings {
    /// Receive ring (page 0) and its guard page (page 1, stays zero).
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
    /// Completed frames whose buffer held no Ethernet header (all zero),
    /// dropped.
    rx_empty: AtomicU64,
    /// Polls that found "receive descriptor unavailable" / "FIFO overflow".
    rdu: AtomicU64,
    fifo_over: AtomicU64,
    /// Interrupt status bits seen (and acknowledged) since start.
    intr_seen: AtomicU64,
    /// What the start-up found and did, for the log.
    setup: String,
}

/// Counters for tests and the log (`net::rxtest`).
pub struct Counters {
    pub rx_ok: u64,
    pub rx_bad: u64,
    pub rx_empty: u64,
    pub rdu: u64,
    pub fifo_over: u64,
    /// Non-zero dwords in the receive ring's guard page, first offset.
    pub guard: (usize, Option<usize>),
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

    /// Acknowledges latched interrupt status (interrupts stay masked) and
    /// counts the receive-overrun conditions.
    fn ack_status(&self) {
        let st = if self.is_8125 { self.regs.r32(INTR_STATUS_8125) } else { self.regs.r16(INTR_STATUS) as u32 };
        if st == 0 {
            return;
        }
        if self.is_8125 {
            self.regs.w32(INTR_STATUS_8125, st);
        } else {
            self.regs.w16(INTR_STATUS, st as u16);
        }
        self.intr_seen.fetch_or(st as u64, Ordering::Relaxed);
        if st & INT_RDU != 0 {
            self.rdu.fetch_add(1, Ordering::Relaxed);
        }
        if st & INT_FIFO_OVER != 0 {
            self.fifo_over.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn guard(r: &Rings) -> (usize, Option<usize>) {
        let dirty: Vec<usize> = (PAGE..2 * PAGE).step_by(4).filter(|&o| r.rx.read_u32(o) != 0).collect();
        (dirty.len(), dirty.first().map(|o| o - PAGE))
    }

    pub fn counters(&self) -> Counters {
        self.ack_status();
        Counters {
            rx_ok: self.rx_ok.load(Ordering::Relaxed),
            rx_bad: self.rx_bad.load(Ordering::Relaxed),
            rx_empty: self.rx_empty.load(Ordering::Relaxed),
            rdu: self.rdu.load(Ordering::Relaxed),
            fifo_over: self.fifo_over.load(Ordering::Relaxed),
            guard: Self::guard(&self.rings.lock()),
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
        core::sync::atomic::fence(Ordering::Release);
        r.tx.write_u32(d, OWN | FS | LS | if i == N - 1 { EOR } else { 0 } | len as u32);
        r.tx_next = (i + 1) % N;
        core::sync::atomic::fence(Ordering::SeqCst);
        if self.is_8125 {
            self.regs.w16(TX_POLL_8125, 1);
        } else {
            self.regs.w8(TX_POLL, 0x40); // normal-priority queue
        }
        self.tx_ok.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    /// One received frame; the stack calls this until it returns None, so
    /// every completed descriptor is taken in one poll.
    fn recv(&self, buf: &mut [u8]) -> Option<usize> {
        self.ack_status();
        let mut r = self.rings.lock();
        loop {
            let i = r.rx_next;
            let d = i * 16;
            let opts = r.rx.read_u32(d);
            if opts & OWN != 0 {
                return None;
            }
            core::sync::atomic::fence(Ordering::Acquire);
            let len = (opts & 0x3FFF) as usize;
            let mut good = opts & (FS | LS) == FS | LS && opts & RX_RES == 0 && len > 4;
            let p = r.rx_bufs.virt().wrapping_add(i * BUF);
            if good {
                let mut head = [0u8; 14];
                // SAFETY: slot i owns BUF >= 14 bytes.
                unsafe { core::ptr::copy_nonoverlapping(p, head.as_mut_ptr(), 14) };
                if head.iter().all(|&b| b == 0) {
                    self.rx_empty.fetch_add(1, Ordering::Relaxed);
                    good = false;
                }
            }
            let n = if good { (len - 4).min(buf.len()).min(BUF) } else { 0 };
            // SAFETY: the chip wrote `len` bytes into slot i (n is 0 if not good).
            unsafe { core::ptr::copy_nonoverlapping(p, buf.as_mut_ptr(), n) };
            // Linux rtl8169_mark_to_asic: opts2 cleared, then ownership back.
            r.rx.write_u32(d + 4, 0);
            core::sync::atomic::fence(Ordering::Release);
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
        self.ack_status();
        let (unsent, rx_free, rx_next, guard, at) = {
            let g = self.rings.lock();
            (
                (0..N).filter(|&i| g.tx.read_u32(i * 16) & OWN != 0).count(),
                (0..N).filter(|&i| g.rx.read_u32(i * 16) & OWN != 0).count(),
                g.rx_next,
                Self::guard(&g),
                (g.rx.phys(), g.tx.phys(), g.rx_bufs.phys(), g.tx_bufs.phys()),
            )
        };
        format!(
            "frames rx {} (bad {}, empty {}) tx {} (ring full {}, unsent {unsent}); rx ring {rx_free}/{N} free, next {rx_next}; descriptor unavailable {} FIFO overflow {}; guard page: {}; interrupt status seen {:#06x}; PHYstatus {:#04x} ChipCmd {:#04x} RxConfig {:#010x} TxConfig {:#010x} CPlusCmd {:#06x} MCU {:#04x} MISC {:#010x}; rings at {:#x}/{:#x} (chip: {:#x}), buffers at {:#x}/{:#x}; {}",
            self.rx_ok.load(Ordering::Relaxed),
            self.rx_bad.load(Ordering::Relaxed),
            self.rx_empty.load(Ordering::Relaxed),
            self.tx_ok.load(Ordering::Relaxed),
            self.tx_busy.load(Ordering::Relaxed),
            self.rdu.load(Ordering::Relaxed),
            self.fifo_over.load(Ordering::Relaxed),
            match guard {
                (0, _) => String::from("clean"),
                (n, first) => format!("DIRTY, {n} dwords, first at +{:#x}", first.unwrap_or(0)),
            },
            self.intr_seen.load(Ordering::Relaxed),
            r.r8(PHY_STATUS),
            r.r8(CHIP_CMD),
            r.r32(RX_CONFIG),
            r.r32(TX_CONFIG),
            r.r16(CPLUS_CMD),
            r.r8(MCU),
            r.r32(MISC),
            at.0,
            at.1,
            r.r32(RX_DESC_LO) as u64 | (r.r32(RX_DESC_HI) as u64) << 32,
            at.2,
            at.3,
            self.setup,
        )
    }
}

fn init_device(n: usize, dev: &'static pci::Device) -> Result<R8169, String> {
    let Some(Bar::Memory { addr, .. }) = dev.bars.iter().copied().find(|b| matches!(b, Bar::Memory { addr, .. } if *addr != 0)) else {
        return Err("no memory BAR".into());
    };
    dev.write32(0x04, dev.read32(0x04) | 0x6);
    let mut setup: Vec<String> = Vec::new();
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
    // Receive ring in the first page, a guard page behind it that must stay zero.
    let rx = DmaBuf::new(2 * PAGE, PAGE as u64, false).ok_or("no memory")?;
    let rx_bufs = DmaBuf::new(N * BUF, PAGE as u64, false).ok_or("no memory")?;
    let tx = DmaBuf::new(N * 16, PAGE as u64, false).ok_or("no memory")?;
    let tx_bufs = DmaBuf::new(N * BUF, PAGE as u64, false).ok_or("no memory")?;
    for i in 0..N {
        rx.write_u64(i * 16 + 8, rx_bufs.phys() + (i * BUF) as u64);
        rx.write_u32(i * 16 + 4, 0);
        rx.write_u32(i * 16, OWN | if i == N - 1 { EOR } else { 0 } | BUF as u32);
        tx.write_u32(i * 16, if i == N - 1 { EOR } else { 0 });
    }
    // Linux rtl_hw_start order: unlock; ASPM/CLKREQ off; CPlusCmd; chip start
    // sequence; RxMaxSize; descriptor addresses; lock; TE|RE; RxConfig; TxConfig.
    r.w8(CFG9346, 0xC0);
    let (c2, c5) = (r.r8(CONFIG2), r.r8(CONFIG5));
    r.w8(CONFIG2, c2 & !CLKREQ_EN);
    r.w8(CONFIG5, c5 & !ASPM_EN);
    setup.push(format!("Config2 {c2:#04x} -> {:#04x}, Config5 {c5:#04x} -> {:#04x}", r.r8(CONFIG2), r.r8(CONFIG5)));
    let cplus = r.r16(CPLUS_CMD);
    let cp = (cplus & CPCMD_MASK) | if xid < 0x100 { 1 << 3 } else { 0 }; // PCI multiple read/write on the PCI 8169
    r.w16(CPLUS_CMD, cp);
    setup.push(format!("CPlusCmd {cplus:#06x} -> {:#06x}", r.r16(CPLUS_CMD)));
    if g_family {
        let h = matches!(xid, 0x541 | 0x6c0);
        start_8168g_family(r, h, |addr| {
            r.w32(GPHY_OCP, addr << 15);
            wait(10, || r.r32(GPHY_OCP) & (1 << 31) != 0).then(|| r.r32(GPHY_OCP) as u16)
        });
        setup.push(if h { "8168H start sequence" } else { "8168G start sequence" }.into());
    } else if is_8125 {
        // rtl_hw_start_8125_common opens the receive gate as well.
        r.w32(MISC, r.r32(MISC) & !RXDV_GATED_EN);
    }
    r.w16(RX_MAX_SIZE, BUF as u16);
    r.w32(TX_DESC_HI, (tx.phys() >> 32) as u32);
    r.w32(TX_DESC_LO, tx.phys() as u32);
    r.w32(RX_DESC_HI, (rx.phys() >> 32) as u32);
    r.w32(RX_DESC_LO, rx.phys() as u32);
    r.w8(CFG9346, 0x00);
    r.r8(CHIP_CMD); // PCI commit (Linux rtl_pci_commit)
    r.w8(CHIP_CMD, CMD_TX | CMD_RX);
    // Linux rtl_init_rxcfg: 8125/8126 default fetch count; 8168G..: 128-byte
    // interrupt, multi-descriptor fetch, early-off; 8168C..F without
    // early-off; PCI 8169 FIFO threshold. Unlimited DMA burst for all.
    let rxcfg = if is_8125 {
        8 << 27 | 7 << 8
    } else if xid >= 0x4c0 {
        1 << 15 | 1 << 14 | 1 << 11 | 7 << 8
    } else if xid >= 0x280 {
        1 << 15 | 1 << 14 | 7 << 8
    } else {
        7 << 13 | 7 << 8
    };
    // Linux rtl_set_rx_mode: broadcast, own address, multicast through the
    // hash filter, which is empty (the stack joins no multicast group).
    let accept = (1 << 3) | (1 << 2) | (1 << 1);
    r.w32(RX_CONFIG, rxcfg | accept);
    r.w32(MAR0, 0);
    r.w32(MAR0 + 4, 0);
    // Transmit: standard inter-frame gap, unlimited DMA burst; automatic FIFO
    // from the 8168E-VL on (Linux rtl_set_tx_config_registers).
    r.w32(TX_CONFIG, 3 << 24 | 7 << 8 | if g_family || is_8125 { TXCFG_AUTO_FIFO } else { 0 });
    // PCIe: link power states off (Linux leaves ASPM off on these chips
    // unless the platform allows it), all values logged.
    for line in link_power_off(dev) {
        kprintln!("r8169.pcie: r8169-{n}: {line}");
    }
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
        rx_empty: AtomicU64::new(0),
        rdu: AtomicU64::new(0),
        fifo_over: AtomicU64::new(0),
        intr_seen: AtomicU64::new(0),
        setup: setup.join(", "),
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

/// Every r8169 device, for the receive test (`net::rxtest`).
static DEVICES: Mutex<Vec<Arc<R8169>>> = Mutex::new(Vec::new());

pub fn devices() -> Vec<Arc<R8169>> {
    DEVICES.lock().clone()
}

pub fn init() {
    // r8169 family: 8161/8168 (PCIe GbE), 8169/8167 (PCI GbE), 8136 (810x), 8125/3000 (2.5G), 8126/5000 (5G).
    let ids = [0x8161, 0x8168, 0x8169, 0x8167, 0x8136, 0x8125, 0x3000, 0x8126, 0x5000];
    let devs = pci::devices().iter().filter(|d| d.vendor == 0x10EC && ids.contains(&d.device));
    for (n, d) in devs.enumerate() {
        match init_device(n, d) {
            Ok(x) => {
                let x = Arc::new(x);
                DEVICES.lock().push(x.clone());
                super::register(x);
            }
            Err(e) => kprintln!("net: r8169-{n} {d}: {e}"),
        }
    }
}
