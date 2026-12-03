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
//! TODO(Intel PCH quirks): Linux clears TCSEL (PCI config 0x44, bits 2:0) to
//! traffic class 0 on Intel controllers and forces snooping on some (SCH:
//! DEVC 0x78 bit 11; ATI/NVIDIA have their own snoop bits). Not done yet: none
//! of the emulators need it. Check on real hardware first if audio crackles or
//! plays stale data there.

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
    corb: DmaBuf,
    rirb: DmaBuf,
    corb_entries: u16,
    rirb_entries: u16,
    wp: u16,
    rp: u16,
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
        return Err("CORB/RIRB DMA engines do not start".into());
    }
    Ok(Rings { corb, rirb, corb_entries, rirb_entries, wp: 0, rp: 0 })
}

fn init_controller(dev: &'static pci::Device) -> Result<Controller, String> {
    let Bar::Memory { addr, size, .. } = dev.bars[0] else { return Err("BAR0 is not memory".into()) };
    if addr == 0 {
        return Err("BAR0 not assigned".into());
    }
    // Memory space + bus master. The status register (the upper 16 bits) is
    // write-1-to-clear: write zeros there, so nothing in it gets cleared.
    let command = dev.read32(PCI_COMMAND) & 0xFFFF;
    dev.write32(PCI_COMMAND, command | PCI_COMMAND_MEMORY | PCI_COMMAND_MASTER);
    let r = Regs(map_mmio(addr, size.max(MIN_BAR)));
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
    time::busy_wait_us(CODEC_WAKE_US);
    r.w32(INTCTL, 0);
    let gcap = r.r16(GCAP);
    let oss = (gcap >> GCAP_OSS_SHIFT) as u8 & 0xF;
    let iss = (gcap >> GCAP_ISS_SHIFT) as u8 & 0xF;
    let bss = (gcap >> GCAP_BSS_SHIFT) as u8 & 0x1F;
    let addr64 = gcap & GCAP_64OK != 0;
    let codec_mask = r.r16(STATESTS) & STATESTS_MASK;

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

/// Every HD Audio controller (PCI class 04, subclass 03; any vendor: Intel,
/// AMD, NVIDIA, ...), brought up with its codecs read and output paths planned.
pub fn find_controllers() -> Vec<Controller> {
    let mut v = Vec::new();
    for d in pci::devices().iter().filter(|d| d.class == 0x04 && d.subclass == 0x03) {
        match init_controller(d) {
            Ok(c) => v.push(c),
            Err(e) => kprintln!("hda: {d}: {e}"),
        }
    }
    v
}
