//! Intel HD Audio controller (Phase 6, ADR 0015): PCI class 04/03.
//!
//! - Controller reset, then codecs found through STATESTS.
//! - Verbs through CORB/RIRB (DMA command/response rings), polled.
//! - Each codec's audio function group is read into `hda::Codec`; the output
//!   paths come from `hda::plan_outputs`, the verbs from `hda::setup_verbs`.
//! - Playback: the first output stream DMA engine, a cyclic buffer described
//!   by a buffer descriptor list. Position from LPIB (the link position in the
//!   cyclic buffer); `audio` keeps the ring filled.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use spin::Mutex;

use crate::dma::DmaBuf;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};
use crate::{kprintln, time};

const GCAP: u64 = 0x00;
const VMIN: u64 = 0x02;
const GCTL: u64 = 0x08;
const STATESTS: u64 = 0x0E;
const INTCTL: u64 = 0x20;
const CORBLBASE: u64 = 0x40;
const CORBWP: u64 = 0x48;
const CORBRP: u64 = 0x4A;
const CORBCTL: u64 = 0x4C;
const CORBSIZE: u64 = 0x4E;
const RIRBLBASE: u64 = 0x50;
const RIRBWP: u64 = 0x58;
const RINTCNT: u64 = 0x5A;
const RIRBCTL: u64 = 0x5C;
const RIRBSTS: u64 = 0x5D;
const RIRBSIZE: u64 = 0x5E;

// Stream descriptor registers (relative to the descriptor).
const SD_CTL: u64 = 0x00;
const SD_LPIB: u64 = 0x04;
const SD_CBL: u64 = 0x08;
const SD_LVI: u64 = 0x0C;
const SD_FIFOS: u64 = 0x10;
const SD_FMT: u64 = 0x12;
const SD_BDPL: u64 = 0x18;
const SD_BDPU: u64 = 0x1C;

/// Bytes of the cyclic playback buffer, and how many BDL entries share it.
pub const RING_BYTES: usize = 32768;
const BDL_ENTRIES: usize = 8;
/// The stream tag our output uses (1..15; one stream).
const STREAM_TAG: u8 = 1;

#[derive(Clone, Copy)]
struct Regs(u64);

impl Regs {
    fn r8(&self, o: u64) -> u8 {
        // SAFETY: inside the mapped controller BAR.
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
}

fn wait(ms: u64, cond: impl Fn() -> bool) -> bool {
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

pub struct Controller {
    pub pci: &'static pci::Device,
    regs: Regs,
    pub version: (u8, u8),
    pub out_streams: u8,
    pub in_streams: u8,
    rings: Mutex<Rings>,
    pub codecs: Vec<hda::Codec>,
    pub plans: Vec<hda::Plan>,
    pub verb_timeouts: Mutex<u32>,
}

/// The running output stream.
pub struct Stream {
    regs: Regs,
    sd: u64,
    pub ring: DmaBuf,
    _bdl: DmaBuf,
    pub fifo_bytes: usize,
    pub rate: u32,
}

impl Stream {
    /// Byte position of the DMA engine in the ring (LPIB).
    pub fn position(&self) -> usize {
        self.regs.r32(self.sd + SD_LPIB) as usize % RING_BYTES
    }
    pub fn running(&self) -> bool {
        self.regs.r32(self.sd + SD_CTL) & 2 != 0
    }
}

impl Controller {
    /// Sends one verb, returns the response.
    pub fn cmd(&self, verb: u32) -> Result<u32, String> {
        let mut r = self.rings.lock();
        r.wp = (r.wp + 1) % r.corb_entries;
        r.corb.write_u32(r.wp as usize * 4, verb);
        self.regs.w16(CORBWP, r.wp);
        let end = time::now_ns() + 100_000_000;
        loop {
            let hw = self.regs.r16(RIRBWP) % r.rirb_entries;
            // Response interrupt flag + overrun (RW1C). A controller may stop
            // delivering responses after RINTCNT of them until this is cleared
            // (QEMU does).
            self.regs.w8(RIRBSTS, 0x05);
            while r.rp != hw {
                r.rp = (r.rp + 1) % r.rirb_entries;
                let resp = r.rirb.read_u32(r.rp as usize * 8);
                let ex = r.rirb.read_u32(r.rp as usize * 8 + 4);
                if ex & 0x10 == 0 {
                    return Ok(resp); // not an unsolicited response
                }
            }
            if time::now_ns() > end {
                *self.verb_timeouts.lock() += 1;
                return Err(format!("verb {verb:#010x}: no response"));
            }
            core::hint::spin_loop();
        }
    }

    fn param(&self, cad: u8, nid: u16, p: u8) -> Result<u32, String> {
        self.cmd(hda::verb(cad, nid, hda::GET_PARAMETER, p))
    }

    /// Reads a codec's audio function group into the shared model.
    fn read_codec(&self, cad: u8) -> Result<Option<hda::Codec>, String> {
        let vendor = self.param(cad, 0, hda::PARAM_VENDOR_ID)?;
        let nodes = self.param(cad, 0, hda::PARAM_NODE_COUNT)?;
        let (start, count) = ((nodes >> 16) as u16 & 0xFF, nodes as u16 & 0xFF);
        let Some(afg) = (start..start + count).find(|&n| self.param(cad, n, hda::PARAM_FG_TYPE).is_ok_and(|t| t & 0xFF == 1)) else {
            return Ok(None); // a modem-only codec
        };
        // Reset the function group to a known state, then power it up.
        self.cmd(hda::verb(cad, afg, hda::SET_AFG_RESET, 0))?;
        time::busy_wait_us(1000);
        self.cmd(hda::verb(cad, afg, hda::SET_POWER_STATE, 0))?;
        let (afg_in, afg_out) = (self.param(cad, afg, hda::PARAM_AMP_IN)?, self.param(cad, afg, hda::PARAM_AMP_OUT)?);
        let wn = self.param(cad, afg, hda::PARAM_NODE_COUNT)?;
        let (ws, wc) = ((wn >> 16) as u16 & 0xFF, wn as u16 & 0xFF);
        let mut widgets = Vec::new();
        for nid in ws..ws + wc {
            let caps = self.param(cad, nid, hda::PARAM_WIDGET_CAPS)?;
            let kind = hda::Kind::from_caps(caps);
            let (mut pin_caps, mut config) = (0, 0);
            if kind == hda::Kind::Pin {
                pin_caps = self.param(cad, nid, hda::PARAM_PIN_CAPS)?;
                config = self.cmd(hda::verb(cad, nid, hda::GET_CONFIG_DEFAULT, 0))?;
            }
            let mut conns = Vec::new();
            if caps & hda::WCAP_CONN_LIST != 0 {
                let len = self.param(cad, nid, hda::PARAM_CONN_LEN)?;
                let long = len & 0x80 != 0;
                let n = (len & 0x7F) as usize;
                let per = hda::conn_entries_per_response(long);
                let mut i = 0;
                while i < n {
                    let r = self.cmd(hda::verb(cad, nid, hda::GET_CONN_LIST, i as u8))?;
                    hda::push_conn_entries(r, long, (n - i).min(per), &mut conns);
                    i += per;
                }
            }
            let over = caps & hda::WCAP_AMP_OVERRIDE != 0;
            let amp_in = if over && caps & hda::WCAP_IN_AMP != 0 { self.param(cad, nid, hda::PARAM_AMP_IN)? } else { afg_in };
            let amp_out = if over && caps & hda::WCAP_OUT_AMP != 0 { self.param(cad, nid, hda::PARAM_AMP_OUT)? } else { afg_out };
            widgets.push(hda::Widget { nid, caps, pin_caps, config, conns, amp_in, amp_out });
        }
        Ok(Some(hda::Codec { addr: cad, vendor, afg, widgets }))
    }

    /// Sets up and starts the first output stream (`rate`, 16-bit stereo) and
    /// switches every planned output on. The ring starts silent.
    pub fn start_output(&self, rate: u32) -> Result<Stream, String> {
        let fmt = hda::format(rate, 2).ok_or("unsupported rate")?;
        if self.out_streams == 0 {
            return Err("controller has no output stream".into());
        }
        let below_4g = self.regs.r16(GCAP) & 1 == 0;
        let sd = 0x80 + 0x20 * self.in_streams as u64;
        let r = self.regs;
        // Stream reset.
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) & !2);
        wait(10, || r.r8(sd + SD_CTL) & 2 == 0);
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) | 1);
        if !wait(10, || r.r8(sd + SD_CTL) & 1 != 0) {
            return Err("stream does not enter reset".into());
        }
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) & !1);
        if !wait(10, || r.r8(sd + SD_CTL) & 1 == 0) {
            return Err("stream does not leave reset".into());
        }
        let ring = DmaBuf::new(RING_BYTES, 4096, below_4g).ok_or("no memory")?;
        let bdl = DmaBuf::new(BDL_ENTRIES * 16, 128, below_4g).ok_or("no memory")?;
        let chunk = RING_BYTES / BDL_ENTRIES;
        for i in 0..BDL_ENTRIES {
            bdl.write_u64(i * 16, ring.phys() + (i * chunk) as u64);
            bdl.write_u32(i * 16 + 8, chunk as u32);
            bdl.write_u32(i * 16 + 12, 0); // no interrupt on completion (polled)
        }
        r.w32(sd + SD_BDPL, bdl.phys() as u32);
        r.w32(sd + SD_BDPU, (bdl.phys() >> 32) as u32);
        r.w32(sd + SD_CBL, RING_BYTES as u32);
        r.w16(sd + SD_LVI, (BDL_ENTRIES - 1) as u16);
        r.w16(sd + SD_FMT, fmt);
        // Stream number in CTL bits 23:20 (the third byte).
        r.w8(sd + SD_CTL + 2, (r.r8(sd + SD_CTL + 2) & 0x0F) | STREAM_TAG << 4);
        let fifo_bytes = r.r16(sd + SD_FIFOS) as usize + 1;
        // Codec side.
        for (c, p) in self.codecs.iter().zip(&self.plans) {
            for v in hda::setup_verbs(c, p, STREAM_TAG, fmt) {
                self.cmd(v)?;
            }
        }
        // Run.
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) | 2);
        if !wait(10, || r.r8(sd + SD_CTL) & 2 != 0) {
            return Err("stream does not start".into());
        }
        Ok(Stream { regs: r, sd, ring, _bdl: bdl, fifo_bytes, rate })
    }
}

fn init_controller(dev: &'static pci::Device) -> Result<Controller, String> {
    let Bar::Memory { addr, size, .. } = dev.bars[0] else { return Err("BAR0 is not memory".into()) };
    if addr == 0 {
        return Err("BAR0 not assigned".into());
    }
    dev.write32(0x04, dev.read32(0x04) | 0x6);
    let r = Regs(map_mmio(addr, size.max(0x4000)));
    // Reset: CRST low, then high; codecs announce themselves in STATESTS.
    r.w32(GCTL, r.r32(GCTL) & !1);
    if !wait(100, || r.r32(GCTL) & 1 == 0) {
        return Err("controller does not enter reset".into());
    }
    time::busy_wait_us(1000);
    r.w32(GCTL, r.r32(GCTL) | 1);
    if !wait(100, || r.r32(GCTL) & 1 != 0) {
        return Err("controller does not leave reset".into());
    }
    // Codecs need up to 521 us after reset to request an address; give them more.
    time::busy_wait_us(10_000);
    r.w32(INTCTL, 0);
    let gcap = r.r16(GCAP);
    let (oss, iss) = ((gcap >> 12) as u8 & 0xF, (gcap >> 8) as u8 & 0xF);
    let below_4g = gcap & 1 == 0;

    // CORB/RIRB: stop, size (largest supported), base, reset pointers, run.
    r.w8(CORBCTL, 0);
    r.w8(RIRBCTL, 0);
    wait(10, || r.r8(CORBCTL) & 2 == 0 && r.r8(RIRBCTL) & 2 == 0);
    let pick = |caps: u8| -> (u8, u16) {
        if caps & 0x40 != 0 {
            (2, 256)
        } else if caps & 0x20 != 0 {
            (1, 16)
        } else {
            (0, 2)
        }
    };
    let (cs, corb_entries) = pick(r.r8(CORBSIZE) >> 4 << 4);
    let (rs, rirb_entries) = pick(r.r8(RIRBSIZE) >> 4 << 4);
    r.w8(CORBSIZE, (r.r8(CORBSIZE) & !3) | cs);
    r.w8(RIRBSIZE, (r.r8(RIRBSIZE) & !3) | rs);
    let corb = DmaBuf::new(4096, 128, below_4g).ok_or("no memory")?;
    let rirb = DmaBuf::new(4096, 128, below_4g).ok_or("no memory")?;
    r.w32(CORBLBASE, corb.phys() as u32);
    r.w32(CORBLBASE + 4, (corb.phys() >> 32) as u32);
    r.w32(RIRBLBASE, rirb.phys() as u32);
    r.w32(RIRBLBASE + 4, (rirb.phys() >> 32) as u32);
    // CORB read pointer reset (bit 15); some controllers never read back 1.
    r.w16(CORBRP, 0x8000);
    wait(10, || r.r16(CORBRP) & 0x8000 != 0);
    r.w16(CORBRP, 0);
    wait(10, || r.r16(CORBRP) & 0x8000 == 0);
    r.w16(CORBWP, 0);
    r.w16(RIRBWP, 0x8000);
    r.w16(RINTCNT, 0xFF);
    r.w8(CORBCTL, 2);
    r.w8(RIRBCTL, 2);
    if !wait(10, || r.r8(CORBCTL) & 2 != 0 && r.r8(RIRBCTL) & 2 != 0) {
        return Err("CORB/RIRB do not start".into());
    }
    let mut c = Controller {
        pci: dev,
        regs: r,
        version: (r.r8(VMIN + 1), r.r8(VMIN)),
        out_streams: oss,
        in_streams: iss,
        rings: Mutex::new(Rings { corb, rirb, corb_entries, rirb_entries, wp: 0, rp: 0 }),
        codecs: Vec::new(),
        plans: Vec::new(),
        verb_timeouts: Mutex::new(0),
    };
    let present = r.r16(STATESTS) & 0x7FFF;
    for cad in 0..15u8 {
        if present & (1 << cad) == 0 {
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
