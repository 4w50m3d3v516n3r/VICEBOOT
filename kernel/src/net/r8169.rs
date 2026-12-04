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

/// Descriptors per ring: 256 x 16 bytes, one whole page, as Linux's
/// NUM_RX_DESC/NUM_TX_DESC (ADR 0025 addendum 6). With 64, LAPTOP-VEGA's
/// RTL8168H did not wrap at the end-of-ring bit and wrote statuses (and
/// frames, to the addresses it found there) past the ring.
const N: usize = 256;
const BUF: usize = 2048;
/// Receive completions logged in detail at start (ADR 0025 addendum 4).
const TRACE_DESCS: usize = 80;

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

/// Writes back and drops the CPU cache lines of `len` bytes at `p`, then
/// fences (ADR 0025 addendum 3). A no-op for correctness on coherent DMA; on
/// a chip whose DMA is not snooped it makes our writes (descriptors, transmit
/// data) visible to it and its writes (receive data, descriptor status)
/// visible to us. Every descriptor is flushed right after we write it, so a
/// flush before a read never writes back stale data over the chip's.
fn flush(p: *const u8, len: usize) {
    let start = p as usize & !63;
    let end = p as usize + len;
    let mut a = start;
    while a < end {
        // SAFETY: clflush on mapped memory (our DMA buffers).
        unsafe { core::arch::x86_64::_mm_clflush(a as *const u8) };
        a += 64;
    }
    // SAFETY: plain fence.
    unsafe { core::arch::x86_64::_mm_mfence() };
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
/// settings. Left out: the ePHY table and PCIe power settings (ASPM, L2/L3),
/// which change the PCIe link, not the data path. `h`: the 8168H/M (XID 0x541,
/// 0x6c0). Values from r8169_main.c, read 2026-12-04 (ADR 0025).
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

fn desc_r32(base: u64, off: usize) -> u32 {
    assert!(off + 4 <= N * 16);
    // SAFETY: inside the uncached ring mapping.
    unsafe { ((base + off as u64) as *const u32).read_volatile() }
}

fn desc_w32(base: u64, off: usize, v: u32) {
    assert!(off + 4 <= N * 16);
    // SAFETY: as above.
    unsafe { ((base + off as u64) as *mut u32).write_volatile(v) }
}

fn desc_w64(base: u64, off: usize, v: u64) {
    desc_w32(base, off, v as u32);
    desc_w32(base, off + 4, (v >> 32) as u32);
}

struct Rings {
    rx: DmaBuf,
    rx_bufs: DmaBuf,
    rx_next: usize,
    /// Receive completions logged so far, and the first 8 bytes of every
    /// buffer at the last one (to see which buffer the data went to).
    traced: usize,
    snap: [u64; N],
    tx: DmaBuf,
    tx_bufs: DmaBuf,
    tx_next: usize,
    /// The descriptor rings mapped uncached (`map_mmio`): the chip and the
    /// CPU see the same bytes whether or not its DMA is snooped (Linux
    /// `dma_alloc_coherent`). The cached HHDM alias is not touched after init.
    rx_uc: u64,
    tx_uc: u64,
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
    /// Interrupt status bits seen (and acknowledged) since start.
    intr_seen: AtomicU64,
    /// Received frames whose cached first bytes differed from memory (DMA not snooped).
    rx_stale: AtomicU64,
    /// Received frames whose data arrived after the descriptor said done.
    rx_late: AtomicU64,
    /// Received frames that stayed all zero (data never arrived where expected).
    rx_zero: AtomicU64,
    /// What the start-up found and did, for the log (PCIe, FIFO).
    setup: String,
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
        if desc_r32(r.tx_uc, d) & OWN != 0 {
            self.tx_busy.fetch_add(1, Ordering::Relaxed);
            return Err(NetError::Busy);
        }
        let len = frame.len().max(60);
        // SAFETY: slot i owns BUF bytes.
        unsafe {
            let p = r.tx_bufs.virt().add(i * BUF);
            core::ptr::copy_nonoverlapping(frame.as_ptr(), p, frame.len());
            core::ptr::write_bytes(p.add(frame.len()), 0, len - frame.len());
            flush(p, len);
        }
        desc_w64(r.tx_uc, d + 8, r.tx_bufs.phys() + (i * BUF) as u64);
        desc_w32(r.tx_uc, d + 4, 0);
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        desc_w32(r.tx_uc, d, OWN | FS | LS | if i == N - 1 { EOR } else { 0 } | len as u32);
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
        // Interrupts are off, but the chip still latches events (receive
        // descriptors unavailable, FIFO overflow, ...): acknowledge them as
        // Linux's interrupt handler does, and keep them for the log.
        let st = if self.is_8125 { self.regs.r32(INTR_STATUS_8125) } else { self.regs.r16(INTR_STATUS) as u32 };
        if st != 0 {
            if self.is_8125 {
                self.regs.w32(INTR_STATUS_8125, st);
            } else {
                self.regs.w16(INTR_STATUS, st as u16);
            }
            self.intr_seen.fetch_or(st as u64, Ordering::Relaxed);
        }
        loop {
            let i = r.rx_next;
            let d = i * 16;
            let opts = desc_r32(r.rx_uc, d);
            // ADR 0025 addendum 4: the first completions in detail — the
            // descriptor as the chip left it (opts2, the buffer address read
            // back) and which buffers' first bytes changed since the last
            // completion (where the data really went).
            if opts & OWN == 0 && r.traced < TRACE_DESCS {
                r.traced += 1;
                let opts2 = desc_r32(r.rx_uc, d + 4);
                let addr = desc_r32(r.rx_uc, d + 8) as u64 | (desc_r32(r.rx_uc, d + 12) as u64) << 32;
                let mut changed = alloc::vec::Vec::new();
                for k in 0..N {
                    let p = r.rx_bufs.virt().wrapping_add(k * BUF);
                    flush(p, 8);
                    // SAFETY: slot k owns BUF >= 8 bytes.
                    let v = unsafe { (p as *const u64).read_volatile() };
                    if v != r.snap[k] {
                        changed.push(k);
                        r.snap[k] = v;
                    }
                }
                let want = r.rx_bufs.phys() + (i * BUF) as u64;
                kprintln!(
                    "r8169.rx slot {i}: opts1 {opts:#010x} opts2 {opts2:#010x} addr {addr:#x}{} buffers changed {changed:?} first {:016x}",
                    if addr == want { String::new() } else { format!(" (WRONG, ours {want:#x})") },
                    r.snap[i].swap_bytes()
                );
            }
            if opts & OWN != 0 {
                return None;
            }
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            let len = (opts & 0x3FFF) as usize;
            let mut good = opts & (FS | LS) == FS | LS && opts & RX_RES == 0 && len > 4;
            let mut n = if good { (len - 4).min(buf.len()).min(BUF) } else { 0 };
            if good {
                let p = r.rx_bufs.virt().wrapping_add(i * BUF);
                // What the CPU cache holds before the flush: if it differs from
                // memory afterwards, the chip's DMA was not snooped.
                let mut before = [0u8; 16];
                // SAFETY: slot i owns BUF >= 16 bytes.
                unsafe { core::ptr::copy_nonoverlapping(p, before.as_mut_ptr(), 16) };
                flush(p, len);
                let mut after = [0u8; 16];
                // SAFETY: as above.
                unsafe { core::ptr::copy_nonoverlapping(p, after.as_mut_ptr(), 16) };
                if before != after {
                    self.rx_stale.fetch_add(1, Ordering::Relaxed);
                }
                // Data still all zero where an Ethernet header must be: look
                // again for up to 200 us (data written after the descriptor).
                if after[..14].iter().all(|&b| b == 0) {
                    let t = time::now_ns();
                    let mut late = false;
                    while time::now_ns() - t < 200_000 {
                        flush(p, 64);
                        // SAFETY: as above.
                        unsafe { core::ptr::copy_nonoverlapping(p, after.as_mut_ptr(), 16) };
                        if after[..14].iter().any(|&b| b != 0) {
                            late = true;
                            break;
                        }
                    }
                    if late {
                        flush(p, len);
                        self.rx_late.fetch_add(1, Ordering::Relaxed);
                    } else {
                        // Garbage: never hand it to the stack.
                        self.rx_zero.fetch_add(1, Ordering::Relaxed);
                        good = false;
                        n = 0;
                    }
                }
                // SAFETY: the chip wrote `len` bytes into slot i (n is 0 if not good).
                unsafe { core::ptr::copy_nonoverlapping(p, buf.as_mut_ptr(), n) };
            }
            // Linux rtl8169_mark_to_asic: opts2 cleared before ownership goes back.
            desc_w32(r.rx_uc, d + 4, 0);
            // The buffer address again on every refill: robust if the chip
            // wrote anything into it (it is logged above for the first ones).
            desc_w64(r.rx_uc, d + 8, r.rx_bufs.phys() + (i * BUF) as u64);
            core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
            desc_w32(r.rx_uc, d, OWN | if i == N - 1 { EOR } else { 0 } | BUF as u32);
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
        // Receive descriptors the chip owns (free for it), and where we read next.
        let (unsent, rx_free, rx_next, (rings, beyond)) = {
            let g = self.rings.lock();
            let at = (g.rx.phys(), g.tx.phys(), g.rx_bufs.phys(), g.tx_bufs.phys());
            // Completed descriptors that are not next in line: a chip that
            // writes statuses out of order (or past a missed wrap) shows here.
            let run = (0..N).take_while(|&k| desc_r32(g.rx_uc, ((g.rx_next + k) % N) * 16) & OWN == 0).count();
            let done = (0..N).filter(|&k| desc_r32(g.rx_uc, k * 16) & OWN == 0).count();
            let beyond: alloc::vec::Vec<usize> = alloc::vec![0; done - run];
            ((0..N).filter(|&i| desc_r32(g.tx_uc, i * 16) & OWN != 0).count(), (0..N).filter(|&i| desc_r32(g.rx_uc, i * 16) & OWN != 0).count(), g.rx_next, (at, beyond))
        };
        format!(
            "frames rx {} (bad {}, data: stale in cache {} late {} never {}) tx {} (ring full {}, unsent {unsent}); rx ring {rx_free}/{N} free, next {rx_next}, completed out of order: {}{}; interrupt status seen {:#06x}; PHYstatus {:#04x} ChipCmd {:#04x} RxConfig {:#010x} TxConfig {:#010x} MCU {:#04x} MISC {:#010x}; rings at {:#x}/{:#x} (chip: {:#x}), buffers at {:#x}/{:#x}; {}",
            self.rx_ok.load(Ordering::Relaxed),
            self.rx_bad.load(Ordering::Relaxed),
            self.rx_stale.load(Ordering::Relaxed),
            self.rx_late.load(Ordering::Relaxed),
            self.rx_zero.load(Ordering::Relaxed),
            self.tx_ok.load(Ordering::Relaxed),
            self.tx_busy.load(Ordering::Relaxed),
            beyond.len(),
            "",
            self.intr_seen.load(Ordering::Relaxed),
            r.r8(PHY_STATUS),
            r.r8(CHIP_CMD),
            r.r32(RX_CONFIG),
            r.r32(TX_CONFIG),
            r.r8(MCU),
            r.r32(MISC),
            rings.0,
            rings.1,
            r.r32(RX_DESC_LO) as u64 | (r.r32(RX_DESC_HI) as u64) << 32,
            rings.2,
            rings.3,
            self.setup,
        )
    }
}

fn init_device(n: usize, dev: &'static pci::Device) -> Result<R8169, String> {
    let Some(Bar::Memory { addr, .. }) = dev.bars.iter().copied().find(|b| matches!(b, Bar::Memory { addr, .. } if *addr != 0)) else {
        return Err("no memory BAR".into());
    };
    dev.write32(0x04, dev.read32(0x04) | 0x6);
    let mut setup: alloc::vec::Vec<String> = alloc::vec::Vec::new();
    // PCIe Device Control: "Enable No Snoop" (bit 11, on after reset) lets the
    // chip mark its DMA as not needing cache coherence; our rings and buffers
    // live in normal cached memory, so every access must be snooped.
    // Relaxed Ordering (bit 4) lets its data writes overtake the descriptor
    // write that says they are done. Both off; the value found is logged.
    if let Some(&(_, cap)) = dev.capability_offsets().iter().find(|(id, _)| *id == 0x10) {
        let devctl = dev.read32(cap + 8) & 0xFFFF;
        let want = devctl & !(1 << 11) & !(1 << 4);
        if want != devctl {
            dev.write32(cap + 8, want);
        }
        setup.push(format!("PCIe DevCtl {devctl:#06x} -> {:#06x}", dev.read32(cap + 8) & 0xFFFF));
    } else {
        setup.push("no PCIe capability".into());
    }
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
    for b in [&rx, &rx_bufs, &tx, &tx_bufs] {
        flush(b.virt(), b.len());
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
        let h = matches!(xid, 0x541 | 0x6c0);
        start_8168g_family(r, h, |addr| {
            r.w32(GPHY_OCP, addr << 15);
            wait(10, || r.r32(GPHY_OCP) & (1 << 31) != 0).then(|| r.r32(GPHY_OCP) as u16)
        });
        setup.push(if h { "8168H start sequence" } else { "8168G start sequence" }.into());
    }
    if xid >= 0x4c0 {
        r.w32(MISC, r.r32(MISC) & !RXDV_GATED_EN);
    }
    r.w8(CHIP_CMD, CMD_TX | CMD_RX);
    // Receive: broadcast + multicast + own address, unlimited DMA burst; per family:
    // 8125/8126 default fetch count, PCIe 8168 128-byte interrupt + multi-queue
    // fetch (+ early-off from the 8168G on, as Linux's rtl_init_rxcfg), PCI 8169
    // FIFO threshold.
    // Broadcast + own address. No multicast (ADR 0025 addendum 5): IPv4
    // DHCP/ARP/UDP/TCP do not need it, and on LAPTOP-VEGA most completions came
    // without data while broadcast and unicast frames arrived whole.
    let accept = (1 << 3) | (1 << 1);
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
    r.w32(MAR0, 0);
    r.w32(MAR0 + 4, 0);
    // Transmit: standard inter-frame gap, unlimited DMA burst.
    // Linux rtl_set_tx_config_registers: + automatic FIFO from the 8168E-VL on.
    r.w32(TX_CONFIG, 3 << 24 | 7 << 8 | if g_family || is_8125 { TXCFG_AUTO_FIFO } else { 0 });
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
        rings: Mutex::new(Rings { rx_uc: map_mmio(rx.phys(), rx.len() as u64), tx_uc: map_mmio(tx.phys(), tx.len() as u64), rx, rx_bufs, rx_next: 0, traced: 0, snap: [0; N], tx, tx_bufs, tx_next: 0 }),
        rx_ok: AtomicU64::new(0),
        rx_bad: AtomicU64::new(0),
        tx_ok: AtomicU64::new(0),
        tx_busy: AtomicU64::new(0),
        intr_seen: AtomicU64::new(0),
        rx_stale: AtomicU64::new(0),
        rx_late: AtomicU64::new(0),
        rx_zero: AtomicU64::new(0),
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
