//! Controller bring-up and codec commands (HDA spec §4.2–4.4).
//!
//! - Memory space + bus master on, BAR 0 mapped, controller reset (CRST low,
//!   high, then time for the codecs to request an address in STATESTS).
//! - Verbs go through CORB/RIRB (DMA command/response rings), polled. If the
//!   rings don't start, or the first codec doesn't answer through them, the
//!   driver stops them and uses the Immediate Command interface (ICOI/IRII/ICS)
//!   instead. `hda=immediate` on the kernel command line forces that (tests).
//!
//! TODO(interrupts): everything here is polled. Interrupt-driven operation
//! would enable MSI (capability 0x05) or the INTx line, set INTCTL.GIE/CIE and
//! RIRBCTL.RINTCTL, and take responses in the handler.
//! TODO(jack sense): unsolicited responses (RIRB extended bit 4) are skipped
//! today. Jack detection would enable them per pin (verb 0x708) and switch
//! outputs on plug/unplug; for now every analog output plays (ADR 0015).
//!
//! Intel (ADR 0024, following Linux `sound/hda/controllers/intel.c`): the
//! device is put into D0 and TCSEL cleared. Controllers with Intel's
//! multi-link capability (Skylake and later, including the audio DSP devices of
//! class 04.01 that carry the HDA link of laptops like LAPTOP-VEGA) also get DMA
//! snooping forced on, clock gating off during the reset, and link 0 powered
//! with a proper clock (`intel_init_lctl`). The DSP itself is never used.
//! TODO(other vendors' snoop bits): ATI/AMD and NVIDIA controllers have their
//! own snoop controls (Linux `azx_init_pci`); not set yet.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use spin::Mutex;

use super::regs::*;
use crate::dma::DmaBuf;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};
use crate::{boot, kprintln, time};

/// How long a codec may take to answer one verb.
const VERB_TIMEOUT_MS: u64 = 100;
/// How long a register takes to show a state change (reset, run bits).
pub(super) const REG_TIMEOUT_MS: u64 = 10;
/// How long the controller takes to enter or leave reset.
const RESET_TIMEOUT_MS: u64 = 100;
/// Time for codecs to request an address after reset (spec: 521 us; more is safe).
const CODEC_WAKE_US: u64 = 10_000;
/// The smallest BAR 0 window the registers need.
const MIN_BAR: u64 = 0x4000;

/// Polls `cond` until it holds or `ms` milliseconds passed.
pub(super) fn wait(ms: u64, cond: impl Fn() -> bool) -> bool {
    let end = time::now_ns() + ms * 1_000_000;
    loop {
        if cond() {
            return true;
        }
        if time::now_ns() > end {
            return cond();
        }
        core::hint::spin_loop();
    }
}

struct Rings {
    regs: Regs,
    corb: DmaBuf,
    rirb: DmaBuf,
    corb_entries: u16,
    rirb_entries: u16,
    wp: u16,
    rp: u16,
}

impl Drop for Rings {
    /// CORB/RIRB DMA off and the addresses away before the pages are freed
    /// (the fallback to the Immediate Command interface drops the rings).
    fn drop(&mut self) {
        let r = self.regs;
        stop_rings(r);
        r.w32(CORBLBASE, 0);
        r.w32(CORBUBASE, 0);
        r.w32(RIRBLBASE, 0);
        r.w32(RIRBUBASE, 0);
    }
}

enum Transport {
    Rings(Rings),
    Immediate,
}

/// Which interface carries the verbs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmdPath {
    Rings,
    Immediate,
}

pub struct Controller {
    pub pci: &'static pci::Device,
    pub(super) regs: Regs,
    pub version: (u8, u8),
    pub out_streams: u8,
    pub in_streams: u8,
    pub bidi_streams: u8,
    /// The controller can address DMA memory above 4 GiB (GCAP.64OK).
    pub addr64: bool,
    /// STATESTS after reset: which codec addresses answered.
    pub codec_mask: u16,
    transport: Mutex<Transport>,
    pub cmd_path: CmdPath,
    /// Why the Immediate Command interface is used (if it is).
    pub cmd_note: Option<String>,
    /// What was done for Intel controllers (power state, TCSEL, snoop, link).
    pub intel_notes: Vec<String>,
    pub codecs: Vec<hda::Codec>,
    pub plans: Vec<hda::Plan>,
    pub verb_timeouts: Mutex<u32>,
}

impl Controller {
    /// Sends one verb, returns the response.
    pub fn cmd(&self, verb: u32) -> Result<u32, String> {
        let mut t = self.transport.lock();
        let r = match &mut *t {
            Transport::Rings(rings) => cmd_rings(self.regs, rings, verb),
            Transport::Immediate => cmd_immediate(self.regs, verb),
        };
        if r.is_err() {
            *self.verb_timeouts.lock() += 1;
        }
        r
    }
}

fn cmd_rings(r: Regs, rings: &mut Rings, verb: u32) -> Result<u32, String> {
    rings.wp = (rings.wp + 1) % rings.corb_entries;
    rings.corb.write_u32(rings.wp as usize * CORB_ENTRY, verb);
    r.w16(CORBWP, rings.wp);
    let end = time::now_ns() + VERB_TIMEOUT_MS * 1_000_000;
    loop {
        let hw = r.r16(RIRBWP) % rings.rirb_entries;
        // Response interrupt flag + overrun (RW1C). A controller may stop
        // delivering responses after RINTCNT of them until this is cleared
        // (QEMU does).
        r.w8(RIRBSTS, RIRBSTS_RINTFL | RIRBSTS_OIS);
        while rings.rp != hw {
            rings.rp = (rings.rp + 1) % rings.rirb_entries;
            let resp = rings.rirb.read_u32(rings.rp as usize * RIRB_ENTRY);
            let ex = rings.rirb.read_u32(rings.rp as usize * RIRB_ENTRY + 4);
            if ex & RIRB_EX_UNSOL == 0 {
                return Ok(resp);
            }
        }
        if time::now_ns() > end {
            return Err(format!("verb {verb:#010x}: no response"));
        }
        core::hint::spin_loop();
    }
}

/// One verb through the Immediate Command interface (§3.4.3, §4.4.3). Only
/// used while the CORB/RIRB engines are stopped.
fn cmd_immediate(r: Regs, verb: u32) -> Result<u32, String> {
    if !wait(VERB_TIMEOUT_MS, || r.r16(ICS) & ICS_ICB == 0) {
        return Err(format!("verb {verb:#010x}: immediate command interface stays busy"));
    }
    r.w16(ICS, ICS_IRV); // clear an old result (RW1C; ICB written as 0 does nothing)
    r.w32(ICOI, verb);
    r.w16(ICS, ICS_ICB);
    if !wait(VERB_TIMEOUT_MS, || r.r16(ICS) & (ICS_ICB | ICS_IRV) == ICS_IRV) {
        return Err(format!("verb {verb:#010x}: no immediate response"));
    }
    let resp = r.r32(IRII);
    r.w16(ICS, ICS_IRV);
    Ok(resp)
}

fn stop_rings(r: Regs) {
    r.w8(CORBCTL, 0);
    r.w8(RIRBCTL, 0);
    wait(REG_TIMEOUT_MS, || r.r8(CORBCTL) & CORBCTL_RUN == 0 && r.r8(RIRBCTL) & RIRBCTL_RUN == 0);
}

/// (select value, entries) for the largest size in a CORBSIZE/RIRBSIZE capability.
fn ring_size(reg: u8) -> (u8, u16) {
    if reg & RINGSIZE_CAP_256 != 0 {
        (RINGSIZE_SEL_256, 256)
    } else if reg & RINGSIZE_CAP_16 != 0 {
        (RINGSIZE_SEL_16, 16)
    } else {
        (RINGSIZE_SEL_2, 2)
    }
}

/// Sets up and starts CORB and RIRB (§4.4.1.3, §4.4.2).
fn start_rings(r: Regs, below_4g: bool) -> Result<Rings, String> {
    stop_rings(r);
    let (cs, corb_entries) = ring_size(r.r8(CORBSIZE));
    let (rs, rirb_entries) = ring_size(r.r8(RIRBSIZE));
    r.w8(CORBSIZE, (r.r8(CORBSIZE) & !RINGSIZE_SEL_MASK) | cs);
    r.w8(RIRBSIZE, (r.r8(RIRBSIZE) & !RINGSIZE_SEL_MASK) | rs);
    // 256 entries: 1 KiB of CORB, 2 KiB of RIRB; one page each.
    let corb = DmaBuf::new(4096, DMA_ALIGN, below_4g).ok_or("no memory")?;
    let rirb = DmaBuf::new(4096, DMA_ALIGN, below_4g).ok_or("no memory")?;
    r.w32(CORBLBASE, corb.phys() as u32);
    r.w32(CORBUBASE, (corb.phys() >> 32) as u32);
    r.w32(RIRBLBASE, rirb.phys() as u32);
    r.w32(RIRBUBASE, (rirb.phys() >> 32) as u32);
    // CORB read pointer reset: set bit 15, wait for it to read back as 1, clear
    // it, wait for 0. Some controllers never read back 1; go on regardless.
    r.w16(CORBRP, CORBRP_RST);
    wait(REG_TIMEOUT_MS, || r.r16(CORBRP) & CORBRP_RST != 0);
    r.w16(CORBRP, 0);
    wait(REG_TIMEOUT_MS, || r.r16(CORBRP) & CORBRP_RST == 0);
    r.w16(CORBWP, 0);
    r.w16(RIRBWP, RIRBWP_RST);
    r.w16(RINTCNT, 0xFF);
    r.w8(CORBCTL, CORBCTL_RUN);
    r.w8(RIRBCTL, RIRBCTL_RUN);
    if !wait(REG_TIMEOUT_MS, || r.r8(CORBCTL) & CORBCTL_RUN != 0 && r.r8(RIRBCTL) & RIRBCTL_RUN != 0) {
        stop_rings(r);
        for reg in [CORBLBASE, CORBUBASE, RIRBLBASE, RIRBUBASE] {
            r.w32(reg, 0);
        }
        return Err("CORB/RIRB DMA engines do not start".into());
    }
    Ok(Rings { regs: r, corb, rirb, corb_entries, rirb_entries, wp: 0, rp: 0 })
}

fn cfg_read(dev: &pci::Device, off: u16, width: u8) -> u32 {
    pci::read(dev.bus, dev.dev, dev.func, off, width)
}

fn cfg_write(dev: &pci::Device, off: u16, width: u8, v: u32) {
    pci::write(dev.bus, dev.dev, dev.func, off, width, v)
}

/// Puts the function into D0: firmware may leave an unused audio device
/// (an audio DSP Windows drives with its own driver) in D3, where its
/// registers read as all ones.
fn power_d0(dev: &pci::Device, notes: &mut Vec<String>) {
    let Some(&(_, cap)) = dev.capability_offsets().iter().find(|(id, _)| *id == PCI_CAP_PM) else { return };
    let pmcsr = cfg_read(dev, cap + PCI_PMCSR, 2);
    if pmcsr & PCI_PMCSR_STATE != 0 {
        cfg_write(dev, cap + PCI_PMCSR, 2, pmcsr & !PCI_PMCSR_STATE & !PCI_PMCSR_PME_STATUS);
        // D3hot -> D0 needs 10 ms (PCI PM 1.2).
        time::busy_wait_us(10_000);
        notes.push(format!("power state D{} -> D{}", pmcsr & PCI_PMCSR_STATE, cfg_read(dev, cap + PCI_PMCSR, 2) & PCI_PMCSR_STATE));
    }
}

/// The multi-link capability in Intel's capability list (Skylake and later),
/// as Linux `snd_hdac_bus_parse_capabilities` walks it; `window` = mapped bytes.
fn find_ml_cap(r: Regs, window: u64) -> Option<u64> {
    let mut off = r.r16(LLCH) as u64;
    for _ in 0..MAX_CAPS {
        if off == 0 || off % 4 != 0 || off + ML_BASE + ML_LCTL + 4 > window {
            return None;
        }
        let hdr = r.r32(off);
        if hdr == 0 || hdr == u32::MAX {
            return None;
        }
        match (hdr >> CAP_HDR_ID_SHIFT) & CAP_HDR_ID_MASK {
            ML_CAP_ID => return Some(off),
            1..=5 => off = (hdr & CAP_HDR_NEXT_MASK) as u64, // other known Intel capabilities
            _ => return None,
        }
    }
    None
}

/// Sets link 0's SPA and waits for CPA to follow (Linux `intel_ml_lctl_set_power`).
fn link_power(r: Regs, ml: u64, on: bool) -> bool {
    let lctl = ml + ML_BASE + ML_LCTL;
    let v = r.r32(lctl);
    r.w32(lctl, if on { v | ML_LCTL_SPA } else { v & !ML_LCTL_SPA });
    wait(1, || (r.r32(lctl) & ML_LCTL_CPA != 0) == on)
}

/// Linux `intel_init_lctl`: if link 0 runs at the 6 MHz default clock (SCF 0)
/// and isn't changing power state, take it down, select a proper clock from
/// LCAP, and bring it up again. Returns what was done.
fn init_link(r: Regs, ml: u64) -> String {
    let lctl = ml + ML_BASE + ML_LCTL;
    let val = r.r32(lctl);
    let (spa, cpa) = (val & ML_LCTL_SPA != 0, val & ML_LCTL_CPA != 0);
    if val & ML_LCTL_SCF != 0 {
        return format!("link 0: clock select {} kept, power {}", val & ML_LCTL_SCF, if cpa { "on" } else { "off" });
    }
    if spa != cpa {
        return format!("link 0: power changing (LCTL {val:#010x}), left alone");
    }
    let down = link_power(r, ml, false);
    time::busy_wait_us(100);
    let mut scf = 0;
    if down {
        let lcap = r.r32(ml + ML_BASE + ML_LCAP);
        scf = ML_SCF_PREFERRED.into_iter().find(|&b| lcap & (1 << b) != 0).unwrap_or(0);
        r.w32(lctl, (val & !ML_LCTL_SCF) | scf);
    }
    let up = link_power(r, ml, true);
    time::busy_wait_us(100);
    format!(
        "link 0: clock select 0 -> {scf}{}, power {}",
        if down { "" } else { " (link did not go down)" },
        if up { "on" } else { "did not come on" }
    )
}

fn init_controller(dev: &'static pci::Device) -> Result<Controller, String> {
    let Bar::Memory { addr, size, .. } = dev.bars[0] else { return Err("BAR0 is not memory".into()) };
    if addr == 0 {
        return Err("BAR0 not assigned".into());
    }
    let intel = dev.vendor == PCI_VENDOR_INTEL;
    let mut notes = Vec::new();
    power_d0(dev, &mut notes);
    // Memory space + bus master. The status register (the upper 16 bits) is
    // write-1-to-clear: write zeros there, so nothing in it gets cleared.
    let command = dev.read32(PCI_COMMAND) & 0xFFFF;
    dev.write32(PCI_COMMAND, command | PCI_COMMAND_MEMORY | PCI_COMMAND_MASTER);
    let window = size.max(MIN_BAR);
    let r = Regs(map_mmio(addr, window));
    // A class 04.01 device is only taken if it has the HDA register set.
    let (vmaj, vmin) = (r.r8(VMAJ), r.r8(VMIN));
    if (vmaj, vmin) != (1, 0) {
        return Err(format!("BAR0 is not an HD Audio register set (version {vmaj}.{vmin})"));
    }
    let ml = if intel { find_ml_cap(r, window) } else { None };
    if intel {
        // Traffic class 0 for all DMA (Linux: every Intel controller).
        cfg_write(dev, INTEL_TCSEL, 1, cfg_read(dev, INTEL_TCSEL, 1) & !INTEL_TCSEL_MASK);
    }
    if let Some(ml) = ml {
        notes.push(format!("multi-link capability at {ml:#x}"));
        let devc = cfg_read(dev, INTEL_DEVC, 2);
        if devc & INTEL_DEVC_NOSNOOP != 0 {
            cfg_write(dev, INTEL_DEVC, 2, devc & !INTEL_DEVC_NOSNOOP);
            notes.push(String::from("DMA snooping switched on"));
        }
        cfg_write(dev, INTEL_CGCTL, 4, cfg_read(dev, INTEL_CGCTL, 4) & !INTEL_CGCTL_MISCBDCGE);
    }
    // Reset: CRST low, then high; codecs announce themselves in STATESTS.
    stop_rings(r);
    r.w16(STATESTS, STATESTS_MASK);
    r.w32(GCTL, r.r32(GCTL) & !GCTL_CRST);
    if !wait(RESET_TIMEOUT_MS, || r.r32(GCTL) & GCTL_CRST == 0) {
        return Err("controller does not enter reset".into());
    }
    time::busy_wait_us(1000);
    r.w32(GCTL, r.r32(GCTL) | GCTL_CRST);
    if !wait(RESET_TIMEOUT_MS, || r.r32(GCTL) & GCTL_CRST != 0) {
        return Err("controller does not leave reset".into());
    }
    if let Some(ml) = ml {
        cfg_write(dev, INTEL_CGCTL, 4, cfg_read(dev, INTEL_CGCTL, 4) | INTEL_CGCTL_MISCBDCGE);
        notes.push(init_link(r, ml));
    }
    time::busy_wait_us(CODEC_WAKE_US);
    r.w32(INTCTL, 0);
    let gcap = r.r16(GCAP);
    let oss = (gcap >> GCAP_OSS_SHIFT) as u8 & 0xF;
    let iss = (gcap >> GCAP_ISS_SHIFT) as u8 & 0xF;
    let bss = (gcap >> GCAP_BSS_SHIFT) as u8 & 0x1F;
    let addr64 = gcap & GCAP_64OK != 0;
    let mut codec_mask = r.r16(STATESTS) & STATESTS_MASK;
    // No codec, and the link is powered off: power it and look again (beyond
    // what Linux does; a firmware that left the DSP's link down).
    if codec_mask == 0
        && let Some(ml) = ml
        && r.r32(ml + ML_BASE + ML_LCTL) & ML_LCTL_CPA == 0
    {
        let up = link_power(r, ml, true);
        time::busy_wait_us(CODEC_WAKE_US);
        codec_mask = r.r16(STATESTS) & STATESTS_MASK;
        notes.push(format!("no codec with link 0 off: powered it ({}), codecs now {codec_mask:#06x}", if up { "on" } else { "failed" }));
    }

    // Command transport: CORB/RIRB, else the Immediate Command interface.
    let (transport, cmd_note) = if boot::cmdline_has("hda=immediate") {
        (Transport::Immediate, Some(String::from("forced by hda=immediate")))
    } else {
        match start_rings(r, !addr64) {
            Ok(rings) => (Transport::Rings(rings), None),
            Err(e) => (Transport::Immediate, Some(e)),
        }
    };
    let mut c = Controller {
        pci: dev,
        regs: r,
        version: (r.r8(VMAJ), r.r8(VMIN)),
        out_streams: oss,
        in_streams: iss,
        bidi_streams: bss,
        addr64,
        codec_mask,
        cmd_path: if matches!(transport, Transport::Rings(_)) { CmdPath::Rings } else { CmdPath::Immediate },
        transport: Mutex::new(transport),
        cmd_note,
        intel_notes: notes,
        codecs: Vec::new(),
        plans: Vec::new(),
        verb_timeouts: Mutex::new(0),
    };
    // Probe: the first codec must answer through the rings, else fall back.
    if let Some(first) = (0..15u8).find(|&a| codec_mask & (1 << a) != 0)
        && c.cmd_path == CmdPath::Rings
        && c.param(first, 0, hda::PARAM_VENDOR_ID).is_err()
    {
        stop_rings(r);
        *c.transport.lock() = Transport::Immediate;
        *c.verb_timeouts.lock() = 0;
        c.cmd_path = CmdPath::Immediate;
        c.cmd_note = Some(format!("codec {first} did not answer through CORB/RIRB"));
        if c.param(first, 0, hda::PARAM_VENDOR_ID).is_err() {
            return Err(format!("codec {first} answers neither through CORB/RIRB nor the Immediate Command interface"));
        }
    }
    for cad in 0..15u8 {
        if codec_mask & (1 << cad) == 0 {
            continue;
        }
        match c.read_codec(cad) {
            Ok(Some(codec)) => {
                let plan = hda::plan_outputs(&codec);
                c.codecs.push(codec);
                c.plans.push(plan);
            }
            Ok(None) => kprintln!("hda: codec {cad}: no audio function group"),
            Err(e) => kprintln!("hda: codec {cad}: {e}"),
        }
    }
    Ok(c)
}

/// Every HD Audio controller, brought up with its codecs read and output paths
/// planned: PCI class 04.03 of any vendor (Intel, AMD, NVIDIA, ...), plus
/// Intel's audio DSP devices (class 04.01), whose HDA link carries the
/// laptop's codec; those are driven as plain HDA, as Linux does (ADR 0024).
pub fn find_controllers() -> Vec<Controller> {
    let mut v = Vec::new();
    let wanted = |d: &&pci::Device| {
        d.class == PCI_CLASS_MULTIMEDIA && (d.subclass == PCI_SUBCLASS_HDA || (d.subclass == PCI_SUBCLASS_AUDIO && d.vendor == PCI_VENDOR_INTEL))
    };
    for d in pci::devices().iter().filter(wanted) {
        match init_controller(d) {
            Ok(c) => v.push(c),
            Err(e) => kprintln!("hda: {d}: {e}"),
        }
    }
    v
}
