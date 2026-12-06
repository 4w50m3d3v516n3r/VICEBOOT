//! Realtek RTL8169 / RTL8111 / RTL8168 / RTL8125 / RTL8126 (and the RTL810x
//! fast-Ethernet relatives), Phase 7c, ADR 0016: the "r8169" family.
//!
//! Written from the documented register layout and the start-up sequence of
//! Linux's r8169 driver (r8169_main.c, read 2026-12-04; facts only, no code),
//! without its per-revision ePHY/PHY tables. LAPTOP-VEGA (RTL8168H) is the only
//! chip of the family run so far (ADR 0025).
//!
//! Polled; the chip revision (XID) is read from TxConfig and decides the few
//! differences handled here: RTL8125/8126 interrupt/poll registers and
//! receive config, PHY access through MDIO (old) or the OCP window (8168G and
//! later), and the 8168G family's start sequence.
//!
//! Round 9 diagnostics (ADR 0025 addendum 8): every receive buffer is filled
//! with 0xA5 and every completion classified (intact / untouched / zeroed /
//! partial); a "landing zone" of armed descriptors behind the ring, all
//! pointing at one sink buffer, shows whether the chip runs past the end of
//! its ring; and a variant matrix (`VARIANTS`) re-initialises the chip with
//! different settings while `tools/rx_blaster.py --loop` sends (command-line
//! word `r8169.matrix` only).
//!
//! Review M3 (ADR 0028): the full checks cost a 2 KiB fill and a scan of
//! every frame, so they run only with `r8169.diag` (or `r8169.matrix`):
//! whole-buffer fill and `classify`, the once-a-second sweep of the landing
//! zone and guard areas, the stray-buffer scan. Always on: the descriptor
//! status checks, zone descriptor 0 before every completion, and a 16-byte
//! 0xA5 head per buffer (`classify_head`), which is what the automatic
//! restart needs to see a completion whose buffer was never written.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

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
/// MISC bit 22 (Linux PWM_EN): set here after start-up, clear under Linux.
const PWM_EN: u32 = 1 << 22;
const CPLUS_CMD: u64 = 0xE0;
/// Linux CPCMD_MASK: Normal_mode | RxVlan | RxChkSum | INTT_MASK.
const CPCMD_MASK: u16 = 0x2063;
/// CPlusCmd receive checksum offload (on under Linux).
const RX_CHKSUM: u16 = 1 << 5;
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


// ------------------------------------------- Linux-order start (r8169.boot=linux)

const EPHYAR: u64 = 0x80;
const DLLPR: u64 = 0xD0;
const PFM_EN: u8 = 1 << 6;
const TX_10M_PS_EN: u8 = 1 << 7;
const MISC_1: u64 = 0xF2;
const PFM_D3COLD_EN: u8 = 1 << 6;
const CONFIG3: u64 = 0x54;
const RDY_TO_L23: u8 = 1 << 1;
const TXCFG_EMPTY: u32 = 1 << 11;
const RXTX_EMPTY: u8 = 0x30;
/// RxConfig accept bits (Linux RX_CONFIG_ACCEPT_MASK).
const RX_ACCEPT_MASK: u32 = 0x3F;
/// Linux `e_info_8168h_1`: (ePHY register, bits cleared, bits set).
const EPHY_8168H: [(u32, u16, u16); 6] = [(0x1E, 0x0800, 0x0001), (0x1D, 0x0000, 0x0800), (0x05, 0xFFFF, 0x2089), (0x06, 0xFFFF, 0x5881), (0x04, 0xFFFF, 0x854A), (0x01, 0xFFFF, 0x068B)];

impl Regs {
    fn ephy_read(&self, reg: u32) -> Option<u16> {
        self.w32(EPHYAR, (reg & 0x1F) << 16);
        wait(2, || self.r32(EPHYAR) & (1 << 31) != 0).then(|| self.r32(EPHYAR) as u16)
    }
    fn ephy_write(&self, reg: u32, v: u16) -> bool {
        self.w32(EPHYAR, 1 << 31 | (reg & 0x1F) << 16 | v as u32);
        let ok = wait(2, || self.r32(EPHYAR) & (1 << 31) == 0);
        time::busy_wait_us(10);
        ok
    }
}

/// Linux `rtl8169_cleanup` for VER_40 and later, before `rtl_hw_reset`:
/// accept bits off, receive gate closed, 2 ms, TX FIFO empty and RX/TX empty
/// (each up to 4.2 ms), 2 ms more. Returns what the waits saw.
fn linux_cleanup(r: Regs) -> String {
    r.w32(RX_CONFIG, r.r32(RX_CONFIG) & !RX_ACCEPT_MASK);
    r.w32(MISC, r.r32(MISC) | RXDV_GATED_EN);
    time::busy_wait_us(2000);
    let tx = wait(5, || r.r32(TX_CONFIG) & TXCFG_EMPTY != 0);
    let rxtx = wait(5, || r.r8(MCU) & RXTX_EMPTY == RXTX_EMPTY);
    time::busy_wait_us(2000);
    format!("Linux cleanup: TX FIFO {}, RX/TX {}", if tx { "empty" } else { "NOT empty" }, if rxtx { "empty" } else { "NOT empty" })
}

/// The 8168H steps of Linux `rtl_hw_start_8168h_1` / `rtl_hw_start` that the
/// plain start leaves out. `when`: before (ePHY, ASPM entry latency) or
/// after the receive gate opens (power-management bits).
fn linux_8168h_extra(r: Regs, pci: &pci::Device, after_gate: bool, out: &mut Vec<String>) {
    if !after_gate {
        let mut bad = 0;
        for (reg, clear, set) in EPHY_8168H {
            match r.ephy_read(reg) {
                Some(v) if r.ephy_write(reg, (v & !clear) | set) => {}
                _ => bad += 1,
            }
        }
        out.push(format!("ePHY table {}", if bad == 0 { "written".into() } else { format!("{bad} of 6 FAILED") }));
        // rtl_set_def_aspm_entry_latency: config byte 0x70F = 0x27 (only
        // reachable through ECAM; Linux then falls back to CSI, not here).
        if pci::access_kind(pci.bus) == "ecam" {
            let v = pci.read32(0x70C);
            pci.write32(0x70C, (v & 0x00FF_FFFF) | 0x27 << 24);
            out.push(format!("ASPM entry latency {:#04x} -> {:#04x}", v >> 24, pci.read32(0x70C) >> 24));
        } else {
            out.push("ASPM entry latency not set (no ECAM)".into());
        }
        // rtl_set_eee_txidle_timer: MTU + Ethernet header + 0x20.
        r.mac_ocp_write(0xE048, 1500 + 14 + 0x20);
    } else {
        let (d, m, c3) = (r.r8(DLLPR), r.r8(MISC_1), r.r8(CONFIG3));
        r.w8(DLLPR, d & !(PFM_EN | TX_10M_PS_EN));
        r.w8(MISC_1, m & !PFM_D3COLD_EN);
        r.w8(CONFIG3, c3 & !RDY_TO_L23);
        out.push(format!("DLLPR {d:#04x} -> {:#04x}, MISC_1 {m:#04x} -> {:#04x}, Config3 {c3:#04x} -> {:#04x}", r.r8(DLLPR), r.r8(MISC_1), r.r8(CONFIG3)));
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

// ---------------------------------------------------------------- variants

const PAGE: usize = 4096;
/// Transmit buffers (every variant).
const TX_BUF: usize = 2048;
/// Pages of armed descriptors behind the receive ring (the landing zone).
const ZONE_PAGES: usize = 15;
/// What the receive buffers are filled with before the chip gets them.
const FILL: u8 = 0xA5;
const FILL64: u64 = 0xA5A5_A5A5_A5A5_A5A5;
/// Without `r8169.diag`: bytes at the start of each receive buffer filled
/// with 0xA5 and checked on every completion. A frame's first 16 bytes
/// (two MAC addresses, EtherType, 2 more) are never all 0xA5 or all zero.
const HEAD: usize = 16;
/// Full receive diagnostics: command-line word `r8169.diag` or
/// `r8169.matrix` (review M3).
static DIAG: AtomicBool = AtomicBool::new(false);

fn diag_on() -> bool {
    DIAG.load(Ordering::Relaxed)
}
/// Non-intact completions logged in detail (per boot; plus 2 per variant).
const LOG_NONINTACT: u32 = 8;
/// Completions of blaster frame sizes (346/1046/1518 bytes with CRC) that
/// start the variant matrix, only with the command-line word `r8169.matrix`.
const MATRIX_TRIGGER: u64 = 50;
/// Automatic restarts per boot before the chip stays off (ADR 0025 addendum 11).
const MAX_RESTARTS: u32 = 3;
/// Memory for variant V6/V8: at or above 256 MiB.
const HIGH_MIN: u64 = 256 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RxCfgMode {
    /// Linux rtl_init_rxcfg for the chip.
    Linux,
    /// As Linux without bit 14 (RX_MULTI_EN, multi-descriptor fetch).
    NoMulti,
    /// 7 << 13 | 7 << 8: the PCI 8169 value, none of bits 15/14/11.
    Plain,
}

#[derive(Clone, Copy)]
pub struct Variant {
    k: u8,
    name: &'static str,
    /// Descriptors per ring.
    n: usize,
    /// Receive buffer bytes, the descriptor size field, RxMaxSize.
    buf: usize,
    size_field: u32,
    rx_max: u16,
    rxcfg: RxCfgMode,
    /// Reset, rings, receive gate, TE|RE, RxConfig only.
    minimal: bool,
    /// Rings and buffers at or above HIGH_MIN.
    high: bool,
    /// MISC bit 22 off and receive checksum on, as the Linux register dump.
    linux_regs: bool,
    run_ms: u64,
}

const V0: Variant = Variant {
    k: 0,
    name: "current settings",
    n: 256,
    buf: 2048,
    size_field: 2048,
    rx_max: 2048,
    rxcfg: RxCfgMode::Linux,
    minimal: false,
    high: false,
    linux_regs: false,
    run_ms: 4000,
};
const V3_GEOMETRY: Variant = Variant { k: 3, name: "16 KiB buffers, size 0x3FFF, RxMaxSize 0x4000", buf: 16384, size_field: 0x3FFF, rx_max: 0x4000, ..V0 };

/// The variant matrix (ADR 0025 addendum 8). V5 runs longer: two laps of
/// 1024 descriptors take > 4 s at the blaster's 500 frames/s.
const VARIANTS: [Variant; 9] = [
    V0,
    Variant { k: 1, name: "RxConfig without bit 14 (multi-descriptor fetch off)", rxcfg: RxCfgMode::NoMulti, ..V0 },
    Variant { k: 2, name: "RxConfig 7<<13 | 7<<8 (no bits 15/14/11)", rxcfg: RxCfgMode::Plain, ..V0 },
    V3_GEOMETRY,
    Variant { k: 4, name: "minimal init (no firmware hand-over, no 8168H sequence)", minimal: true, ..V0 },
    Variant { k: 5, name: "1024-entry rings", n: 1024, run_ms: 6000, ..V0 },
    Variant { k: 6, name: "rings and buffers above 256 MiB", high: true, ..V0 },
    Variant { k: 7, name: "Linux register values (MISC bit 22 off, receive checksum on)", linux_regs: true, ..V0 },
    Variant { k: 8, name: "as Linux: V3 + V6 + V7", high: true, linux_regs: true, ..V3_GEOMETRY },
];

/// What a completed receive buffer holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    /// A plausible Ethernet frame, written to the end (CRC not 0xA5).
    Intact,
    /// Still all 0xA5: the chip wrote nothing.
    Untouched,
    /// All zero.
    Zeroed,
    /// Anything else.
    Partial,
}

/// `data`: the `len` bytes (with CRC) the descriptor reports, `mac` the
/// card's address.
pub fn classify(data: &[u8], mac: [u8; 6]) -> Class {
    if !data.is_empty() && data.iter().all(|&b| b == FILL) {
        return Class::Untouched;
    }
    if !data.is_empty() && data.iter().all(|&b| b == 0) {
        return Class::Zeroed;
    }
    if data.len() < 18 {
        return Class::Partial;
    }
    let dst_ok = data[..6] == [0xFF; 6] || data[..6] == mac || data[0] & 1 != 0;
    let src_ok = data[6] & 1 == 0 && data[6..12] != [0; 6] && data[6..12] != [FILL; 6];
    let et = u16::from_be_bytes([data[12], data[13]]);
    let et_ok = et >= 0x0600 || (et as usize) <= data.len();
    let tail_ok = data[data.len() - 4..] != [FILL; 4];
    if dst_ok && src_ok && et_ok && tail_ok { Class::Intact } else { Class::Partial }
}

/// Without `r8169.diag`: only the first `HEAD` bytes, which are 0xA5 again
/// after every completion. Untouched and zeroed as `classify`; anything else
/// counts as intact (`classify` also checks the addresses, the EtherType and
/// the end of the frame, so it can say `Partial`).
pub fn classify_head(data: &[u8]) -> Class {
    let h = &data[..data.len().min(HEAD)];
    if !h.is_empty() && h.iter().all(|&b| b == FILL) {
        Class::Untouched
    } else if !h.is_empty() && h.iter().all(|&b| b == 0) {
        Class::Zeroed
    } else {
        Class::Intact
    }
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 3);
    for (i, x) in b.iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            s.push(' ');
        }
        s.push_str(&format!("{x:02x}"));
    }
    s
}

/// Per-variant counts.
#[derive(Clone, Copy, Default)]
struct Stats {
    completions: u64,
    intact: u64,
    untouched: u64,
    zeroed: u64,
    partial: u64,
    bad_status: u64,
    zone_hits: u64,
    laps: u64,
    blaster: u64,
    logged: u32,
}

// ---------------------------------------------------------------- device

#[derive(Clone, Copy)]
struct Chip {
    regs: Regs,
    xid: u32,
    is_8125: bool,
    g_family: bool,
    h: bool,
    /// `r8169.boot=linux`: Linux's cleanup before the reset and the full
    /// 8168H start (ADR 0025 addendum 11).
    linux: bool,
    /// The PCI function (bus mastering on/off).
    pci: &'static pci::Device,
}

struct Rings {
    v: Variant,
    /// Receive ring, then ZONE_PAGES of armed descriptors (the landing zone).
    rx: DmaBuf,
    ring_bytes: usize,
    zone_descs: usize,
    /// Where every landing-zone descriptor points.
    sink: DmaBuf,
    rx_bufs: DmaBuf,
    rx_next: usize,
    tx: DmaBuf,
    /// Transmit ring bytes (a zero guard page follows).
    tx_ring_bytes: usize,
    tx_bufs: DmaBuf,
    tx_next: usize,
    st: Stats,
    rdu0: u64,
    fifo0: u64,
}

fn alloc(len: usize, high: bool) -> Result<DmaBuf, String> {
    let b = if high { DmaBuf::new_above(len, PAGE as u64, HIGH_MIN) } else { DmaBuf::new(len, PAGE as u64, false) };
    b.ok_or_else(|| format!("no memory for {len} bytes"))
}

fn fill(p: *mut u8, len: usize) {
    // SAFETY: callers pass a buffer they own of at least `len` bytes.
    unsafe { core::ptr::write_bytes(p, FILL, len) };
}

impl Rings {
    fn new(v: Variant) -> Result<Rings, String> {
        let ring_bytes = (v.n * 16).next_multiple_of(PAGE);
        let zone_descs = ZONE_PAGES * PAGE / 16;
        let rx = alloc(ring_bytes + ZONE_PAGES * PAGE, v.high)?;
        let sink_len = v.buf.max(PAGE);
        let sink = alloc(sink_len, v.high)?;
        // One guard buffer before and one after the receive buffers (0xA5),
        // a zero guard page after the transmit ring: any write there means
        // the chip wrote outside its memory.
        let rx_bufs = alloc((v.n + 2) * v.buf, v.high)?;
        let tx_ring_bytes = (v.n * 16).next_multiple_of(PAGE);
        let tx = alloc(tx_ring_bytes + PAGE, v.high)?;
        let tx_bufs = alloc(v.n * TX_BUF, v.high)?;
        fill(sink.virt(), sink_len);
        if diag_on() {
            fill(rx_bufs.virt(), (v.n + 2) * v.buf);
        } else {
            // Only the heads (`classify_head`); the guard buffers are
            // checked by the `r8169.diag` sweep only.
            for i in 0..v.n {
                fill(rx_bufs.virt().wrapping_add((i + 1) * v.buf), HEAD);
            }
        }
        for i in 0..v.n {
            rx.write_u64(i * 16 + 8, rx_bufs.phys() + ((i + 1) * v.buf) as u64);
            rx.write_u32(i * 16 + 4, 0);
            rx.write_u32(i * 16, OWN | if i == v.n - 1 { EOR } else { 0 } | v.size_field);
            tx.write_u32(i * 16, if i == v.n - 1 { EOR } else { 0 });
        }
        for j in 0..zone_descs {
            let o = ring_bytes + j * 16;
            rx.write_u64(o + 8, sink.phys());
            rx.write_u32(o + 4, 0);
            rx.write_u32(o, OWN | EOR | v.size_field);
        }
        Ok(Rings { v, rx, ring_bytes, zone_descs, sink, rx_bufs, rx_next: 0, tx, tx_ring_bytes, tx_bufs, tx_next: 0, st: Stats::default(), rdu0: 0, fifo0: 0 })
    }

    fn eor(&self, i: usize) -> u32 {
        if i == self.v.n - 1 { EOR } else { 0 }
    }

    /// DMA memory held (for the quarantine total).
    fn bytes(&self) -> usize {
        self.rx.len() + self.sink.len() + self.rx_bufs.len() + self.tx.len() + self.tx_bufs.len()
    }

    /// Offset of receive buffer `i` in `rx_bufs` (after the leading guard).
    fn buf_at(&self, i: usize) -> usize {
        (i + 1) * self.v.buf
    }

    /// The first changed guard area: before or after the receive buffers
    /// (not all 0xA5), or behind the transmit ring (not zero).
    fn guard_dirty(&self) -> Option<String> {
        let words = self.v.buf / 8;
        for (name, off) in [("guard buffer before the receive buffers", 0), ("guard buffer after the receive buffers", (self.v.n + 1) * self.v.buf)] {
            // SAFETY: inside rx_bufs ((n + 2) buffers), read as u64 words.
            let w0 = unsafe { self.rx_bufs.virt().add(off) as *const u64 };
            if let Some(w) = (0..words).find(|&w| unsafe { w0.add(w).read_volatile() } != FILL64) {
                // SAFETY: as above.
                let b = unsafe { core::slice::from_raw_parts(self.rx_bufs.virt().add(off + w * 8), 32.min(self.v.buf - w * 8)) };
                return Some(format!("{name} written at +{:#x}: {}", w * 8, hex(b)));
            }
        }
        for o in (self.tx_ring_bytes..self.tx_ring_bytes + PAGE).step_by(4) {
            let v = self.tx.read_u32(o);
            if v != 0 {
                return Some(format!("guard page behind the transmit ring written at +{:#x}: {v:#010x}", o - self.tx_ring_bytes));
            }
        }
        None
    }
}

/// Reset and start the chip with variant `v`: new rings (allocated before
/// the old ones are freed, after the reset), registers in Linux's
/// `rtl_hw_start` order. Returns the rings and what was done.
fn bring_up(c: Chip, v: Variant) -> Result<(Rings, Vec<String>), String> {
    let r = c.regs;
    let mut setup = Vec::new();
    if c.is_8125 {
        r.w32(INTR_MASK_8125, 0);
        r.w32(INTR_STATUS_8125, u32::MAX);
    } else {
        r.w16(INTR_MASK, 0);
        r.w16(INTR_STATUS, 0xFFFF);
    }
    r.w8(CHIP_CMD, r.r8(CHIP_CMD) & !(CMD_TX | CMD_RX));
    if !v.minimal && (c.g_family || c.is_8125) {
        setup.push(take_from_firmware(r, c.is_8125));
    }
    if c.linux && c.g_family {
        setup.push(linux_cleanup(r));
    }
    r.w8(CHIP_CMD, CMD_RESET);
    if !wait(100, || r.r8(CHIP_CMD) & CMD_RESET == 0) {
        return Err("reset does not complete".into());
    }
    let rings = Rings::new(v)?;
    r.w8(CFG9346, 0xC0);
    if v.minimal {
        if c.g_family || c.is_8125 {
            r.w32(MISC, r.r32(MISC) & !RXDV_GATED_EN);
        }
        setup.push("minimal: receive gate opened".into());
    } else {
        let (c2, c5) = (r.r8(CONFIG2), r.r8(CONFIG5));
        r.w8(CONFIG2, c2 & !CLKREQ_EN);
        r.w8(CONFIG5, c5 & !ASPM_EN);
        setup.push(format!("Config2 {c2:#04x} -> {:#04x}, Config5 {c5:#04x} -> {:#04x}", r.r8(CONFIG2), r.r8(CONFIG5)));
        let cplus = r.r16(CPLUS_CMD);
        let cp = (cplus & CPCMD_MASK) | if c.xid < 0x100 { 1 << 3 } else { 0 } | if v.linux_regs { RX_CHKSUM } else { 0 };
        r.w16(CPLUS_CMD, cp);
        setup.push(format!("CPlusCmd {cplus:#06x} -> {:#06x}", r.r16(CPLUS_CMD)));
        if c.g_family && c.h && c.linux {
            linux_8168h_extra(r, c.pci, false, &mut setup);
        }
        if c.g_family {
            start_8168g_family(r, c.h, |addr| {
                r.w32(GPHY_OCP, addr << 15);
                wait(10, || r.r32(GPHY_OCP) & (1 << 31) != 0).then(|| r.r32(GPHY_OCP) as u16)
            });
            setup.push(if c.h { "8168H start sequence" } else { "8168G start sequence" }.into());
            if c.h && c.linux {
                linux_8168h_extra(r, c.pci, true, &mut setup);
            }
        } else if c.is_8125 {
            r.w32(MISC, r.r32(MISC) & !RXDV_GATED_EN);
        }
        if v.linux_regs {
            r.w32(MISC, r.r32(MISC) & !PWM_EN);
        }
    }
    r.w16(RX_MAX_SIZE, v.rx_max);
    r.w32(TX_DESC_HI, (rings.tx.phys() >> 32) as u32);
    r.w32(TX_DESC_LO, rings.tx.phys() as u32);
    r.w32(RX_DESC_HI, (rings.rx.phys() >> 32) as u32);
    r.w32(RX_DESC_LO, rings.rx.phys() as u32);
    r.w8(CFG9346, 0x00);
    r.r8(CHIP_CMD); // PCI commit (Linux rtl_pci_commit)
    // Rings and descriptor addresses are set: only now may the chip master
    // the bus (it was switched off in init_device; ADR 0026).
    c.pci.write32(0x04, (c.pci.read32(0x04) & 0xFFFF) | 0x6);
    setup.push("rings set, bus master on, then TE|RE".into());
    r.w8(CHIP_CMD, CMD_TX | CMD_RX);
    // Linux rtl_init_rxcfg: 8125/8126 default fetch count; 8168G..: 128-byte
    // interrupt, multi-descriptor fetch, early-off; 8168C..F without
    // early-off; PCI 8169 FIFO threshold. Unlimited DMA burst for all.
    let linux = if c.is_8125 {
        8 << 27 | 7 << 8
    } else if c.xid >= 0x4c0 {
        1 << 15 | 1 << 14 | 1 << 11 | 7 << 8
    } else if c.xid >= 0x280 {
        1 << 15 | 1 << 14 | 7 << 8
    } else {
        7 << 13 | 7 << 8
    };
    let rxcfg = match v.rxcfg {
        RxCfgMode::Linux => linux,
        RxCfgMode::NoMulti => linux & !(1 << 14),
        RxCfgMode::Plain => 7 << 13 | 7 << 8,
    };
    // Linux rtl_set_rx_mode: broadcast, own address, multicast through the
    // (empty) hash filter.
    r.w32(RX_CONFIG, rxcfg | (1 << 3) | (1 << 2) | (1 << 1));
    r.w32(MAR0, 0);
    r.w32(MAR0 + 4, 0);
    r.w32(TX_CONFIG, 3 << 24 | 7 << 8 | if c.g_family || c.is_8125 { TXCFG_AUTO_FIFO } else { 0 });
    setup.push(format!(
        "V{} rings at {:#x} (landing zone {:#x}, sink {:#x}), buffers at {:#x}, RxConfig {:#010x} MISC {:#010x} CPlusCmd {:#06x} RxMaxSize {:#06x}",
        v.k,
        rings.rx.phys(),
        rings.rx.phys() + rings.ring_bytes as u64,
        rings.sink.phys(),
        rings.rx_bufs.phys(),
        r.r32(RX_CONFIG),
        r.r32(MISC),
        r.r16(CPLUS_CMD),
        r.r16(RX_MAX_SIZE)
    ));
    Ok((rings, setup))
}

/// Chip registers 0x00..0xFF as `ethtool -d` prints them.
fn reg_dump(r: Regs) -> Vec<String> {
    (0..16u64)
        .map(|row| {
            let mut s = format!("{:#06x}:", row * 16);
            for w in 0..4 {
                for b in r.r32(row * 16 + w * 4).to_le_bytes() {
                    s.push_str(&format!(" {b:02x}"));
                }
            }
            s
        })
        .collect()
}

pub struct R8169 {
    name: String,
    model: String,
    chip: Chip,
    mac: [u8; 6],
    rings: Mutex<Option<Rings>>,
    /// Frames handed to the stack / completions with error status, sent,
    /// refused (ring full).
    rx_ok: AtomicU64,
    rx_bad: AtomicU64,
    tx_ok: AtomicU64,
    tx_busy: AtomicU64,
    /// Completions by class (intact ones are rx_ok plus bad-status ones).
    untouched: AtomicU64,
    zeroed: AtomicU64,
    partial: AtomicU64,
    /// Statuses written into the landing zone.
    zone_hits: AtomicU64,
    /// Completions with a blaster frame size, data or not: 346, 1046 or
    /// 1518 bytes with CRC, so 3 of every 4 blaster frames. The fourth
    /// (18-byte payload) is a 64-byte minimum frame like ARP and is not
    /// counted; `rxtest` counts the stream itself.
    blaster: AtomicU64,
    nonintact_logged: AtomicU32,
    /// Polls that found "receive descriptor unavailable" / "FIFO overflow".
    rdu: AtomicU64,
    fifo_over: AtomicU64,
    intr_seen: AtomicU64,
    /// Receive switched off (zone hit outside the matrix, or no variant passed).
    rx_off: AtomicBool,
    /// The variant matrix owns the receive ring (the stack gets nothing).
    in_matrix: AtomicBool,
    matrix_done: AtomicBool,
    /// Stopped for good: the chip wrote outside its memory (bus master off).
    stopped: AtomicBool,
    /// In the matrix: the current variant was stopped for the same reason.
    variant_halted: AtomicBool,
    /// Automatic restarts done (ADR 0025 addendum 11), and the reason of a
    /// requested one (the timer does it).
    restarts: AtomicU32,
    restart_why: Mutex<Option<String>>,
    /// Rings the chip has owned: never freed (it writes to addresses it
    /// cached), and their size.
    quarantine: Mutex<Vec<Rings>>,
    quarantined: AtomicU64,
    /// Intact completions since the last (re)start, and whether the healthy
    /// line was logged for it.
    since_start: AtomicU64,
    health_logged: AtomicBool,
    /// `r8169.boot=link`: not started yet; when the link was first seen (ms).
    deferred: AtomicBool,
    link_seen_ms: AtomicU64,
    boot_mode: &'static str,
    setup: Mutex<String>,
}

/// Counters for tests and the log (`net::rxtest`), atomics only (callable
/// from the timer interrupt).
pub struct Counters {
    pub intact: u64,
    pub untouched: u64,
    pub zeroed: u64,
    pub partial: u64,
    pub zone_hits: u64,
    pub blaster: u64,
    pub rdu: u64,
    pub fifo_over: u64,
}

impl R8169 {
    fn regs(&self) -> Regs {
        self.chip.regs
    }

    fn phy_write(&self, ocp: bool, reg: u32, val: u16) {
        let r = self.regs();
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
        let r = self.regs();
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
        let r = self.regs();
        let st = if self.chip.is_8125 { r.r32(INTR_STATUS_8125) } else { r.r16(INTR_STATUS) as u32 };
        if st == 0 {
            return;
        }
        if self.chip.is_8125 {
            r.w32(INTR_STATUS_8125, st);
        } else {
            r.w16(INTR_STATUS, st as u16);
        }
        self.intr_seen.fetch_or(st as u64, Ordering::Relaxed);
        if st & INT_RDU != 0 {
            self.rdu.fetch_add(1, Ordering::Relaxed);
        }
        if st & INT_FIFO_OVER != 0 {
            self.fifo_over.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn counters(&self) -> Counters {
        let l = |a: &AtomicU64| a.load(Ordering::Relaxed);
        Counters {
            intact: l(&self.rx_ok),
            untouched: l(&self.untouched),
            zeroed: l(&self.zeroed),
            partial: l(&self.partial),
            zone_hits: l(&self.zone_hits),
            blaster: l(&self.blaster),
            rdu: l(&self.rdu),
            fifo_over: l(&self.fifo_over),
        }
    }

    /// Looks for statuses written into the landing zone: descriptor 0 only
    /// (`full` = false, every receive), or all of it. Logs the first hits,
    /// re-arms the descriptor, and outside the matrix switches receive off.
    fn check_zone(&self, r: &mut Rings, full: bool) {
        let count = if full { r.zone_descs } else { 1 };
        for j in 0..count {
            let o = r.ring_bytes + j * 16;
            let opts = r.rx.read_u32(o);
            if opts & OWN != 0 {
                continue;
            }
            let opts2 = r.rx.read_u32(o + 4);
            r.st.zone_hits += 1;
            let total = self.zone_hits.fetch_add(1, Ordering::Relaxed) + 1;
            if total <= 4 || r.st.zone_hits == 1 {
                let last = (r.v.n - 1) * 16;
                // SAFETY: the sink is at least one page.
                let sink = unsafe { core::slice::from_raw_parts(r.sink.virt(), 64) };
                kprintln!(
                    "r8169.zone: {} V{}: status written behind the ring, zone descriptor {j} (ring entry {}): opts1 {opts:#010x} opts2 {opts2:#010x} addr {:#x}; sink: {}; last ring descriptor {}: opts1 {:#010x} opts2 {:#010x} addr {:#x}; driver at {} after {} laps",
                    self.name,
                    r.v.k,
                    r.v.n + j,
                    r.rx.read_u64(o + 8),
                    hex(sink),
                    r.v.n - 1,
                    r.rx.read_u32(last),
                    r.rx.read_u32(last + 4),
                    r.rx.read_u64(last + 8),
                    r.rx_next,
                    r.st.laps
                );
            }
            fill(r.sink.virt(), r.v.buf.max(PAGE));
            r.rx.write_u32(o + 4, 0);
            core::sync::atomic::fence(Ordering::Release);
            r.rx.write_u32(o, OWN | EOR | r.v.size_field);
            self.violation(&format!("status written behind the receive ring (landing-zone descriptor {j})"));
        }
    }

    /// The chip wrote outside its ring and buffers. In the variant matrix the
    /// chip is stopped and the variant ends (the next one resets it);
    /// otherwise it is stopped for good: receive and transmit off, bus
    /// mastering off, network marked off (ADR 0026).
    fn violation(&self, why: &str) {
        let r = self.regs();
        if self.in_matrix.load(Ordering::Relaxed) {
            if !self.variant_halted.swap(true, Ordering::Relaxed) {
                r.w8(CHIP_CMD, 0);
                kprintln!("r8169.dma: {}: {why}: chip stopped, this variant ends", self.name);
            }
            return;
        }
        self.request_restart(why);
    }

    /// Stops the chip at once (ChipCmd 0, bus master off, receive off) and
    /// asks the timer for a full restart; after MAX_RESTARTS it stays off
    /// (ADR 0025 addendum 11, review C1).
    fn request_restart(&self, why: &str) {
        if self.stopped.load(Ordering::Relaxed) {
            return;
        }
        let mut want = self.restart_why.lock();
        if want.is_some() {
            return;
        }
        let r = self.regs();
        r.w8(CHIP_CMD, 0);
        let p = self.chip.pci;
        p.write32(0x04, (p.read32(0x04) & 0xFFFF) & !0x4);
        self.rx_off.store(true, Ordering::Relaxed);
        let done = self.restarts.load(Ordering::Relaxed);
        if done < MAX_RESTARTS {
            kprintln!("r8169.restart: {}: {why}: chip stopped, restart {} of {MAX_RESTARTS} requested", self.name, done + 1);
            *want = Some(why.into());
            WORK.store(true, Ordering::Relaxed);
            crate::logsave::request();
            return;
        }
        drop(want);
        self.stop_for_good(&format!("{why}, after {done} restarts"));
    }

    fn stop_for_good(&self, why: &str) {
        if self.stopped.swap(true, Ordering::Relaxed) {
            return;
        }
        self.regs().w8(CHIP_CMD, 0);
        let p = self.chip.pci;
        p.write32(0x04, (p.read32(0x04) & 0xFFFF) & !0x4);
        self.rx_off.store(true, Ordering::Relaxed);
        kprintln!("r8169.dma: {}: {why}: chip stopped for good (ChipCmd 0, PCI command {:#06x}, bus master off)", self.name, p.read32(0x04) & 0xFFFF);
        super::set_off(&format!("{} stopped: {why}", self.name));
    }

    /// Timer: a requested restart, done as a full start with new rings (the
    /// old ones quarantined). False: rings busy, try at the next tick.
    fn restart(&self) -> bool {
        let Some(why) = self.restart_why.lock().clone() else { return true };
        match self.reinit(V0) {
            None => false,
            Some(Ok(())) => {
                let n = self.restarts.fetch_add(1, Ordering::Relaxed) + 1;
                self.rx_off.store(false, Ordering::Relaxed);
                *self.restart_why.lock() = None;
                kprintln!(
                    "r8169.restart: {}: restart {n} of {MAX_RESTARTS} done at {} ms ({why}); {} KiB of old rings quarantined so far; {}",
                    self.name,
                    time::fast_now_ns() / 1_000_000,
                    self.quarantined.load(Ordering::Relaxed) / 1024,
                    self.setup.lock()
                );
                crate::logsave::request();
                true
            }
            Some(Err(e)) => {
                *self.restart_why.lock() = None;
                self.stop_for_good(&format!("restart after \"{why}\" failed: {e}"));
                true
            }
        }
    }

    /// `r8169.boot=link`: the first start, once the PHY has had link for 1 s.
    fn deferred_start(&self, now_ms: u64) {
        if self.regs().r8(PHY_STATUS) & 0x02 == 0 {
            self.link_seen_ms.store(0, Ordering::Relaxed);
            return;
        }
        let seen = self.link_seen_ms.load(Ordering::Relaxed);
        if seen == 0 {
            self.link_seen_ms.store(now_ms.max(1), Ordering::Relaxed);
            return;
        }
        if now_ms < seen + 1000 {
            return;
        }
        match self.reinit(V0) {
            None => {}
            Some(Ok(())) => {
                self.deferred.store(false, Ordering::Relaxed);
                kprintln!("r8169.order: {}: started at {now_ms} ms, link up since {seen} ms (r8169.boot=link): {}", self.name, self.setup.lock());
                crate::logsave::request();
            }
            Some(Err(e)) => {
                self.deferred.store(false, Ordering::Relaxed);
                self.stop_for_good(&format!("deferred start failed: {e}"));
            }
        }
    }

    /// Once a second and at the end of a matrix variant: landing zone and
    /// guard areas.
    fn sweep(&self, r: &mut Rings) {
        self.check_zone(r, true);
        if let Some(why) = r.guard_dirty() {
            self.violation(&why);
        }
    }

    /// Receive buffers the chip still owns that are not all 0xA5: data no
    /// completion accounts for. Logs up to `max_lines`, returns the count.
    fn stray(&self, r: &Rings, max_lines: usize) -> usize {
        let mut found = 0;
        for s in 0..r.v.n {
            if r.rx.read_u32(s * 16) & OWN == 0 {
                continue; // completed, not yet taken: accounted for
            }
            let base = r.buf_at(s);
            let words = r.v.buf / 8;
            // SAFETY: inside rx_bufs; read as u64 words.
            let w0 = unsafe { r.rx_bufs.virt().add(base) as *const u64 };
            let Some(w) = (0..words).find(|&w| unsafe { w0.add(w).read_volatile() } != FILL64) else { continue };
            found += 1;
            if found <= max_lines {
                // SAFETY: inside slot s.
                let b = unsafe { core::slice::from_raw_parts(r.rx_bufs.virt().add(base), r.v.buf) };
                let off = w * 8 + b[w * 8..].iter().position(|&x| x != FILL).unwrap_or(0);
                let end = (off + 32).min(r.v.buf);
                kprintln!("r8169.stray: {} V{}: buffer {s} (chip-owned) offset {off:#x}: {}", self.name, r.v.k, hex(&b[off..end]));
            }
        }
        found
    }

    fn log_nonintact(&self, r: &mut Rings, i: usize, opts: u32, opts2: u32, class: Class, data: &[u8]) {
        let global = self.nonintact_logged.load(Ordering::Relaxed);
        let in_matrix = self.in_matrix.load(Ordering::Relaxed);
        if global >= LOG_NONINTACT && !(in_matrix && r.st.logged < 2) {
            return;
        }
        r.st.logged += 1;
        let nr = self.nonintact_logged.fetch_add(1, Ordering::Relaxed) + 1;
        let d = i * 16;
        kprintln!(
            "r8169.rx: {} V{} non-intact #{nr} slot {i}: {class:?}, opts1 {opts:#010x} opts2 {opts2:#010x} addr {:#x} (buffer {:#x}): {}",
            self.name,
            r.v.k,
            r.rx.read_u64(d + 8),
            r.rx_bufs.phys() + r.buf_at(i) as u64,
            hex(&data[..data.len().min(64)])
        );
        if nr == LOG_NONINTACT {
            // Needs whole buffers of 0xA5 (`r8169.diag`).
            if diag_on() {
                let n = self.stray(r, 16);
                kprintln!("r8169.stray: {} V{}: {n} chip-owned buffers hold data", self.name, r.v.k);
            }
            crate::logsave::request();
        }
    }

    /// Takes one completion from the ring (classifying it, refilling the
    /// buffer with 0xA5); returns the length of an intact frame copied to
    /// `out`, None when the ring has no completion (or is busy).
    fn take(&self, out: &mut [u8]) -> Option<usize> {
        self.ack_status();
        let mut g = self.rings.try_lock()?;
        let r = g.as_mut()?;
        loop {
            self.check_zone(r, false);
            if self.rx_off.load(Ordering::Relaxed) {
                return None;
            }
            let i = r.rx_next;
            let d = i * 16;
            let opts = r.rx.read_u32(d);
            if opts & OWN != 0 {
                return None;
            }
            core::sync::atomic::fence(Ordering::Acquire);
            let opts2 = r.rx.read_u32(d + 4);
            let len = (opts & 0x3FFF) as usize;
            let status_ok = opts & (FS | LS) == FS | LS && opts & RX_RES == 0 && len > 4;
            let p = r.rx_bufs.virt().wrapping_add(r.buf_at(i));
            // SAFETY: slot i owns v.buf bytes; the chip handed it back.
            let data = unsafe { core::slice::from_raw_parts(p, len.min(r.v.buf)) };
            let class = if diag_on() { classify(data, self.mac) } else { classify_head(data) };
            r.st.completions += 1;
            if matches!(len, 346 | 1046 | 1518) {
                r.st.blaster += 1;
                self.blaster.fetch_add(1, Ordering::Relaxed);
            }
            match class {
                Class::Intact => r.st.intact += 1,
                Class::Untouched => {
                    r.st.untouched += 1;
                    self.untouched.fetch_add(1, Ordering::Relaxed);
                }
                Class::Zeroed => {
                    r.st.zeroed += 1;
                    self.zeroed.fetch_add(1, Ordering::Relaxed);
                }
                Class::Partial => {
                    r.st.partial += 1;
                    self.partial.fetch_add(1, Ordering::Relaxed);
                }
            }
            if !status_ok {
                r.st.bad_status += 1;
                self.rx_bad.fetch_add(1, Ordering::Relaxed);
            }
            if class != Class::Intact {
                self.log_nonintact(r, i, opts, opts2, class, data);
            }
            let in_matrix = self.in_matrix.load(Ordering::Relaxed);
            // The boot-start signature: a good status, but the buffer never
            // written (the data went elsewhere). Restart (ADR 0025 addendum 11).
            if !in_matrix && status_ok && class == Class::Untouched {
                let after = self.since_start.load(Ordering::Relaxed);
                self.request_restart(&format!("completion in slot {i} with a good status (length {len}) but an untouched buffer, after {after} intact ones"));
                return None;
            }
            // Healthy once the ring has wrapped: the first completion of the
            // second lap is intact. The RTL8168H's other fault came at the end
            // of the first lap (statuses behind the ring, ADR 0025 addenda 6,
            // 9), and `check_zone` runs before every completion, so a bad wrap
            // shows before this line can (ADR 0025 addendum 12).
            if !in_matrix && class == Class::Intact {
                let k = self.since_start.fetch_add(1, Ordering::Relaxed) + 1;
                if k > r.v.n as u64 && !self.health_logged.swap(true, Ordering::Relaxed) {
                    kprintln!(
                        "r8169.health: {}: healthy: the ring of {} wrapped, {k} intact completions without an untouched one since the {} (start mode {}, {} restarts)",
                        self.name,
                        r.v.n,
                        if self.restarts.load(Ordering::Relaxed) == 0 { "boot start" } else { "last restart" },
                        self.boot_mode,
                        self.restarts.load(Ordering::Relaxed)
                    );
                    crate::logsave::request();
                }
            }
            let deliver = status_ok && class == Class::Intact;
            let n = if deliver { (len - 4).min(out.len()) } else { 0 };
            out[..n].copy_from_slice(&data[..n]);
            fill(p, if diag_on() { r.v.buf } else { HEAD });
            // Linux rtl8169_mark_to_asic: opts2 cleared, then ownership back.
            r.rx.write_u32(d + 4, 0);
            core::sync::atomic::fence(Ordering::Release);
            r.rx.write_u32(d, OWN | r.eor(i) | r.v.size_field);
            r.rx_next = (i + 1) % r.v.n;
            if r.rx_next == 0 {
                r.st.laps += 1;
            }
            if deliver {
                self.rx_ok.fetch_add(1, Ordering::Relaxed);
                return Some(n);
            }
        }
    }

    /// Re-initialises the chip with `v` (None: rings busy, try again).
    fn reinit(&self, v: Variant) -> Option<Result<(), String>> {
        let mut g = self.rings.try_lock()?;
        let res = bring_up(self.chip, v);
        // The chip was reset in bring_up, but it has written to addresses it
        // cached from old rings: their memory is never reused (quarantine,
        // ADR 0025 addendum 11).
        if let Some(old) = g.take() {
            self.quarantined.fetch_add(old.bytes() as u64, Ordering::Relaxed);
            self.quarantine.lock().push(old);
        }
        self.since_start.store(0, Ordering::Relaxed);
        self.health_logged.store(false, Ordering::Relaxed);
        Some(match res {
            Ok((mut rings, setup)) => {
                rings.rdu0 = self.rdu.load(Ordering::Relaxed);
                rings.fifo0 = self.fifo_over.load(Ordering::Relaxed);
                *g = Some(rings);
                self.variant_halted.store(false, Ordering::Relaxed);
                *self.setup.lock() = setup.join(", ");
                Ok(())
            }
            Err(e) => {
                self.regs().w8(CHIP_CMD, 0);
                *g = None;
                Err(e)
            }
        })
    }

    /// The finished variant's matrix line and counts (None: rings busy).
    fn variant_result(&self) -> Option<(String, Stats)> {
        let mut g = self.rings.try_lock()?;
        let Some(r) = g.as_mut() else { return Some((String::from("no rings"), Stats::default())) };
        self.sweep(r);
        let stray = self.stray(r, 4);
        let st = r.st;
        let rdu = self.rdu.load(Ordering::Relaxed) - r.rdu0;
        let fifo = self.fifo_over.load(Ordering::Relaxed) - r.fifo0;
        let line = format!(
            "completions {} / intact {} / untouched {} / zeroed {} / zone hits {} / laps {} / RDU {rdu} / FOVW {fifo} (partial {}, bad status {}, blaster-size 346/1046/1518 {}, stray buffers {stray})",
            st.completions, st.intact, st.untouched, st.zeroed, st.zone_hits, st.laps, st.partial, st.bad_status, st.blaster
        );
        Some((line, st))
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
    /// Down while the variant matrix runs or receive is off: the stack
    /// restarts DHCP when it comes up again.
    fn link_up(&self) -> bool {
        self.regs().r8(PHY_STATUS) & 0x02 != 0
            && !self.in_matrix.load(Ordering::Relaxed)
            && !self.rx_off.load(Ordering::Relaxed)
            && !self.deferred.load(Ordering::Relaxed)
    }
    fn send(&self, frame: &[u8]) -> Result<(), NetError> {
        if self.stopped.load(Ordering::Relaxed) || self.rx_off.load(Ordering::Relaxed) {
            return Err(NetError::Busy);
        }
        if frame.len() > MTU_FRAME {
            return Err(NetError::TooBig);
        }
        let Some(mut g) = self.rings.try_lock() else { return Err(NetError::Busy) };
        let Some(r) = g.as_mut() else { return Err(NetError::Busy) };
        let i = r.tx_next;
        let d = i * 16;
        if r.tx.read_u32(d) & OWN != 0 {
            self.tx_busy.fetch_add(1, Ordering::Relaxed);
            return Err(NetError::Busy);
        }
        let len = frame.len().max(60);
        // SAFETY: slot i owns TX_BUF bytes.
        unsafe {
            let p = r.tx_bufs.virt().add(i * TX_BUF);
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p, frame.len());
            core::ptr::write_bytes(p.add(frame.len()), 0, len - frame.len());
        }
        r.tx.write_u64(d + 8, r.tx_bufs.phys() + (i * TX_BUF) as u64);
        r.tx.write_u32(d + 4, 0);
        core::sync::atomic::fence(Ordering::Release);
        r.tx.write_u32(d, OWN | FS | LS | r.eor(i) | len as u32);
        r.tx_next = (i + 1) % r.v.n;
        core::sync::atomic::fence(Ordering::SeqCst);
        if self.chip.is_8125 {
            self.regs().w16(TX_POLL_8125, 1);
        } else {
            self.regs().w8(TX_POLL, 0x40); // normal-priority queue
        }
        self.tx_ok.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    /// One intact frame; the stack calls this until it returns None. Nothing
    /// while the variant matrix owns the ring or receive is off.
    fn recv(&self, buf: &mut [u8]) -> Option<usize> {
        if self.in_matrix.load(Ordering::Relaxed) || self.rx_off.load(Ordering::Relaxed) {
            return None;
        }
        self.take(buf)
    }
    fn restarts(&self) -> u32 {
        self.restarts.load(Ordering::Relaxed)
    }
    fn diag(&self) -> String {
        let r = self.regs();
        self.ack_status();
        let ring = match self.rings.try_lock() {
            Some(g) => match g.as_ref() {
                Some(g) => format!(
                    "V{} ring {}/{} free, next {}, laps {}, tx unsent {}",
                    g.v.k,
                    (0..g.v.n).filter(|&i| g.rx.read_u32(i * 16) & OWN != 0).count(),
                    g.v.n,
                    g.rx_next,
                    g.st.laps,
                    (0..g.v.n).filter(|&i| g.tx.read_u32(i * 16) & OWN != 0).count()
                ),
                None => String::from("no rings"),
            },
            None => String::from("rings busy"),
        };
        let c = self.counters();
        format!(
            "{}{}{}frames rx {} (untouched {}, zeroed {}, partial {}, bad status {}; blaster-size 346/1046/1518 {}) tx {} (ring full {}); {ring}; landing-zone hits {}; descriptor unavailable {} FIFO overflow {}; interrupt status seen {:#06x}; PHYstatus {:#04x} ChipCmd {:#04x} RxConfig {:#010x} CPlusCmd {:#06x} MCU {:#04x} MISC {:#010x}; {}",
            if self.rx_off.load(Ordering::Relaxed) { "RECEIVE OFF; " } else { "" },
            if self.in_matrix.load(Ordering::Relaxed) { "variant matrix running; " } else { "" },
            if diag_on() { "" } else { "16-byte head checks (no r8169.diag: partial not counted, no sweep); " },
            c.intact,
            c.untouched,
            c.zeroed,
            c.partial,
            self.rx_bad.load(Ordering::Relaxed),
            c.blaster,
            self.tx_ok.load(Ordering::Relaxed),
            self.tx_busy.load(Ordering::Relaxed),
            c.zone_hits,
            c.rdu,
            c.fifo_over,
            self.intr_seen.load(Ordering::Relaxed),
            r.r8(PHY_STATUS),
            r.r8(CHIP_CMD),
            r.r32(RX_CONFIG),
            r.r16(CPLUS_CMD),
            r.r8(MCU),
            r.r32(MISC),
            self.setup.try_lock().map(|s| s.clone()).unwrap_or_default(),
        )
    }
}

fn init_device(n: usize, dev: &'static pci::Device) -> Result<R8169, String> {
    let Some(Bar::Memory { addr, .. }) = dev.bars.iter().copied().find(|b| matches!(b, Bar::Memory { addr, .. } if *addr != 0)) else {
        return Err("no memory BAR".into());
    };
    // Memory space on, bus master OFF until the rings are set up (any DMA
    // the firmware left running stops here; ADR 0026).
    let cmd0 = dev.read32(0x04) & 0xFFFF;
    dev.write32(0x04, (cmd0 | 0x2) & !0x4);
    let cmd1 = dev.read32(0x04) & 0xFFFF;
    let r = Regs(map_mmio(addr, 0x1000));
    // Linux: (TxConfig >> 20) & 0x7cf, matched against its chip table.
    let xid = (r.r32(TX_CONFIG) >> 20) & 0x7CF;
    let is_8125 = matches!(xid, 0x609 | 0x641 | 0x688 | 0x689 | 0x649 | 0x64a);
    // 8168G/GU/H/M, 8411B, 8168EP/FP (Linux VER_40..52). (8168EP/FP: Linux
    // first stops the management controller, rtl8168ep_stop_cmac; not here.)
    let g_family = matches!(xid, 0x4c0 | 0x509 | 0x5c8 | 0x541 | 0x6c0 | 0x502 | 0x54b | 0x54a);
    let chip = Chip { regs: r, xid, is_8125, g_family, h: matches!(xid, 0x541 | 0x6c0), linux: false, pci: dev };
    let gated = (g_family || is_8125) && r.r32(MISC) & RXDV_GATED_EN != 0;
    let chip_cmd0 = r.r8(CHIP_CMD);
    r.w8(CHIP_CMD, chip_cmd0 & !(CMD_TX | CMD_RX));
    // PCIe link power states off BEFORE the chip is started, as Linux does
    // (pci_disable_link_state at probe): started with ASPM L1 / L1 substates
    // on, the RTL8168H wrote received data into other buffers; started with
    // them off it received cleanly (ADR 0025 addenda 9, 10).
    for line in link_power_off(dev) {
        kprintln!("r8169.pcie: r8169-{n}: {line}");
    }
    // Boot start mode (ADR 0025 addenda 11, 12): plain, twice, link, linux.
    // The 8168H family starts twice by default: its first start after the
    // firmware loses the second received frame (LAPTOP-VEGA: 5 of 5 boots in
    // plain, link and linux), a second start before any traffic did not
    // (6 of 6, one with 312 ring laps). Other chips: plain, until tested.
    let default_mode = if chip.h { "twice" } else { "plain" };
    let (mode, mode_from) = match crate::boot::info().cmdline.split_whitespace().find_map(|w| w.strip_prefix("r8169.boot=")) {
        Some("plain") => ("plain", "command line"),
        Some("twice") => ("twice", "command line"),
        Some("link") => ("link", "command line"),
        Some("linux") => ("linux", "command line"),
        Some(other) => {
            kprintln!("r8169: r8169-{n}: unknown r8169.boot={other}, using the default {default_mode}");
            (default_mode, "default for this chip")
        }
        None => (default_mode, "default for this chip"),
    };
    let chip = Chip { linux: mode == "linux", ..chip };
    // Before the first rings are made: they are filled for the checks in use.
    DIAG.store(crate::boot::cmdline_has("r8169.diag") || crate::boot::cmdline_has("r8169.matrix"), Ordering::Relaxed);
    let checks = if diag_on() { "full (r8169.diag)" } else { "16-byte head, zone descriptor 0 (r8169.diag: full)" };
    let deferred = mode == "link";
    if deferred {
        WORK.store(true, Ordering::Relaxed);
    }
    let mut early_quarantine = Vec::new();
    let mut early_bytes = 0u64;
    let (rings, setup) = if deferred {
        (None, alloc::vec![String::from("start deferred until link up + 1 s (r8169.boot=link)")])
    } else {
        let (first, mut setup) = bring_up(chip, V0)?;
        if mode == "twice" {
            // Review V9: a second full start at once, no traffic, no wait
            // (the default on the 8168H, ADR 0025 addendum 12).
            let (second, setup2) = bring_up(chip, V0)?;
            early_bytes += first.bytes() as u64;
            early_quarantine.push(first);
            setup.push(String::from("then a second start (r8169.boot=twice)"));
            setup.extend(setup2);
            (Some(second), setup)
        } else {
            (Some(first), setup)
        }
    };
    // The start order, for a photo of the debug screen (ADR 0026).
    kprintln!(
        "r8169.order: r8169-{n} (start mode {mode}, {mode_from}), receive checks {checks}: 1 PCI command {cmd0:#06x} -> {cmd1:#06x} (bus master off), 2 ChipCmd {chip_cmd0:#04x} -> receive/transmit off, 3 ASPM/L1SS off, 4 {}",
        setup.join(", ")
    );
    let mut mac = [0u8; 6];
    for (i, b) in mac.iter_mut().enumerate() {
        *b = r.r8(MAC0 + i as u64);
    }
    for line in reg_dump(r) {
        kprintln!("r8169.regs: r8169-{n} {line}");
    }
    let d = R8169 {
        name: format!("r8169-{n}"),
        model: format!("Realtek {} (XID {xid:03x}, {:04x}{})", chip_name(xid), dev.device, if gated { ", receive gate was closed" } else { "" }),
        chip,
        mac,
        rings: Mutex::new(rings),
        rx_ok: AtomicU64::new(0),
        rx_bad: AtomicU64::new(0),
        tx_ok: AtomicU64::new(0),
        tx_busy: AtomicU64::new(0),
        untouched: AtomicU64::new(0),
        zeroed: AtomicU64::new(0),
        partial: AtomicU64::new(0),
        zone_hits: AtomicU64::new(0),
        blaster: AtomicU64::new(0),
        nonintact_logged: AtomicU32::new(0),
        rdu: AtomicU64::new(0),
        fifo_over: AtomicU64::new(0),
        intr_seen: AtomicU64::new(0),
        rx_off: AtomicBool::new(false),
        in_matrix: AtomicBool::new(false),
        matrix_done: AtomicBool::new(false),
        stopped: AtomicBool::new(false),
        variant_halted: AtomicBool::new(false),
        restarts: AtomicU32::new(0),
        restart_why: Mutex::new(None),
        quarantine: Mutex::new(early_quarantine),
        quarantined: AtomicU64::new(early_bytes),
        since_start: AtomicU64::new(0),
        health_logged: AtomicBool::new(false),
        deferred: AtomicBool::new(deferred),
        link_seen_ms: AtomicU64::new(0),
        boot_mode: mode,
        setup: Mutex::new(setup.join(", ")),
    };
    // The PHY keeps the firmware's setup across the MAC reset, but may be
    // powered down (no network boot): then power it up and restart
    // auto-negotiation. A PHY that is on with auto-negotiation is left alone:
    // restarting it dropped a working link for ~3 s at every boot, and the
    // first DHCP DISCOVER went nowhere (ADR 0025).
    let ocp_phy = xid >= 0x4c0;
    if let Some(bmcr) = d.phy_read(ocp_phy, 0)
        && (bmcr & (1 << 11) != 0 || bmcr & (1 << 12) == 0)
    {
        d.phy_write(ocp_phy, 0, (bmcr & !(1 << 11)) | 1 << 12 | 1 << 9);
    }
    Ok(d)
}

// ---------------------------------------------------------------- matrix

struct Matrix {
    dev: Arc<R8169>,
    k: usize,
    started: bool,
    since_ms: u64,
    results: Vec<Option<Stats>>,
    scratch: Vec<u8>,
}

static MATRIX: Mutex<Option<Matrix>> = Mutex::new(None);
/// Every matrix line so far (reprinted with the receive test's status).
static MATRIX_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LAST_SLOW_MS: AtomicU64 = AtomicU64::new(0);
/// A device has a restart or a deferred start pending.
static WORK: AtomicBool = AtomicBool::new(false);

pub fn matrix_lines() -> Vec<String> {
    MATRIX_LINES.try_lock().map(|g| g.clone()).unwrap_or_default()
}

fn matrix_line(s: String) {
    kprintln!("{s}");
    if let Some(mut g) = MATRIX_LINES.try_lock() {
        g.push(s);
    }
    crate::logsave::request();
}

fn passes(st: &Stats) -> bool {
    st.completions > 0 && st.intact * 100 >= st.completions * 99 && st.laps >= 2 && st.zone_hits == 0
}

/// Timer tick (I/O CPU): requested restarts, with `r8169.diag` the
/// landing-zone and guard sweep once a second, the matrix trigger, and the
/// matrix itself.
pub fn poll() {
    let now = time::fast_now_ns() / 1_000_000;
    // Requested restarts and deferred starts (ADR 0025 addendum 11).
    if WORK.load(Ordering::Relaxed)
        && let Some(devs) = DEVICES.try_lock().map(|g| g.clone())
    {
        let mut left = false;
        for d in &devs {
            if d.restart_why.try_lock().is_some_and(|w| w.is_some()) && !d.restart() {
                left = true;
            }
            if d.deferred.load(Ordering::Relaxed) {
                d.deferred_start(now);
                left |= d.deferred.load(Ordering::Relaxed);
            }
        }
        WORK.store(left, Ordering::Relaxed);
    }
    if now.saturating_sub(LAST_SLOW_MS.load(Ordering::Relaxed)) >= 1000 {
        LAST_SLOW_MS.store(now, Ordering::Relaxed);
        let Some(devs) = DEVICES.try_lock().map(|g| g.clone()) else { return };
        if diag_on() {
            for d in &devs {
                if let Some(mut g) = d.rings.try_lock()
                    && let Some(r) = g.as_mut()
                {
                    d.sweep(r);
                }
            }
        }
        if let Some(mut m) = MATRIX.try_lock()
            && m.is_none()
            && let Some(d) = devs.iter().find(|d| {
                !d.matrix_done.load(Ordering::Relaxed) && crate::boot::cmdline_has("r8169.matrix") && d.blaster.load(Ordering::Relaxed) >= MATRIX_TRIGGER
            })
        {
            d.in_matrix.store(true, Ordering::Relaxed);
            matrix_line(format!(
                "r8169.matrix: {}: starting at {now} ms ({} blaster-size 346/1046/1518 completions seen): {} variants, 4 s each (V5 6 s); the IP stack gets no frames meanwhile",
                d.name,
                d.blaster.load(Ordering::Relaxed),
                VARIANTS.len()
            ));
            *m = Some(Matrix { dev: d.clone(), k: 0, started: false, since_ms: now, results: Vec::new(), scratch: alloc::vec![0; 16384] });
        }
    }
    let Some(mut g) = MATRIX.try_lock() else { return };
    let Some(m) = g.as_mut() else { return };
    if step(m, now) {
        *g = None;
    }
}

/// One tick of the matrix; true when it is finished.
fn step(m: &mut Matrix, now: u64) -> bool {
    let v = VARIANTS[m.k];
    if !m.started {
        match m.dev.reinit(v) {
            None => return false,
            Some(Ok(())) => {
                m.started = true;
                m.since_ms = now;
                return false;
            }
            Some(Err(e)) => {
                matrix_line(format!("r8169.matrix: V{} {}: could not start: {e}", v.k, v.name));
                m.results.push(None);
                m.k += 1;
            }
        }
    } else {
        while m.dev.take(&mut m.scratch).is_some() {}
        if now.saturating_sub(m.since_ms) < v.run_ms && !m.dev.variant_halted.load(Ordering::Relaxed) {
            return false;
        }
        let Some((line, st)) = m.dev.variant_result() else { return false };
        matrix_line(format!("r8169.matrix: V{} {}: {line}", v.k, v.name));
        m.results.push(Some(st));
        m.k += 1;
        m.started = false;
    }
    if m.k < VARIANTS.len() {
        return false;
    }
    finish(m);
    true
}

fn finish(m: &mut Matrix) {
    let d = &m.dev;
    let pick = m.results.iter().position(|r| r.as_ref().is_some_and(passes));
    match pick {
        Some(k) => match d.reinit(VARIANTS[k]) {
            Some(Ok(())) => matrix_line(format!("r8169.matrix: using V{k} ({}); DHCP starts again", VARIANTS[k].name)),
            other => {
                let e = match other {
                    Some(Err(e)) => e,
                    _ => String::from("rings busy"),
                };
                d.rx_off.store(true, Ordering::Relaxed);
                d.regs().w8(CHIP_CMD, d.regs().r8(CHIP_CMD) & !CMD_RX);
                matrix_line(format!("r8169.matrix: V{k} passed but could not be started again ({e}): receive stays off"));
            }
        },
        None => {
            d.rx_off.store(true, Ordering::Relaxed);
            d.regs().w8(CHIP_CMD, d.regs().r8(CHIP_CMD) & !CMD_RX);
            matrix_line(String::from("r8169.matrix: no variant passed (>= 99 % intact, >= 2 laps, no landing-zone hits): receive stays OFF"));
        }
    }
    for line in reg_dump(d.regs()) {
        kprintln!("r8169.regs: {} after the matrix {line}", d.name);
    }
    d.in_matrix.store(false, Ordering::Relaxed);
    d.matrix_done.store(true, Ordering::Relaxed);
}

/// Every r8169 device, for the receive test (`net::rxtest`).
static DEVICES: Mutex<Vec<Arc<R8169>>> = Mutex::new(Vec::new());

pub fn devices() -> Vec<Arc<R8169>> {
    DEVICES.try_lock().map(|g| g.clone()).unwrap_or_default()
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
