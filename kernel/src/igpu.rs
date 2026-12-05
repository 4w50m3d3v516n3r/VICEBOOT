//! Intel integrated graphics (display version 12+: Tiger Lake to Meteor
//! Lake): the display engine's state in the log, and Panel Self Refresh /
//! framebuffer compression switched off (ADR 0027).
//!
//! VICEBOOT draws into the framebuffer the firmware (GOP) set up and never
//! programs the display engine. Two GOP features break that on laptops:
//! - PSR: the eDP panel shows its own stored copy of the last frame, and the
//!   display engine stops fetching. CPU writes to the framebuffer do not end
//!   it (Linux's i915 ends it on every update).
//! - FBC: the engine shows a compressed copy that CPU writes do not
//!   invalidate.
//! In both cases the screen keeps showing the last image the firmware drew
//! (black, with `quiet: yes`). LAPTOP-VEGA (docs/issues/black-screen-laptop-vega.md)
//! ran VICE for minutes behind a black screen.
//!
//! Register offsets: Linux `i915_reg.h`, `intel_psr_regs.h`,
//! `intel_fbc_regs.h`, `intel_pps_regs.h`, `intel_backlight_regs.h`.
//! `igpu.keep` on the command line: only log, change nothing.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use spin::Once;

use crate::kprintln;
use crate::pci::{self, Bar};

/// Highest register read here: backlight controller 2 (0xC8358).
const MAP_LEN: u64 = 0xD_0000;

const TRANSCONF: u64 = 0x70008;
const FRMCOUNT: u64 = 0x70040;
const PLANE_CTL: u64 = 0x70180;
const PLANE_STRIDE: u64 = 0x70188;
const PLANE_SIZE: u64 = 0x70190;
const PLANE_SURF: u64 = 0x7019C;
const PLANE_SURFLIVE: u64 = 0x701AC;
/// Per pipe / transcoder: + n * 0x1000.
const PSR_CTL: u64 = 0x60800;
const PSR_STATUS: u64 = 0x60840;
const PSR2_CTL: u64 = 0x60900;
const PSR2_STATUS: u64 = 0x60940;
const FBC_CTL: u64 = 0x43208;
const FBC_STATUS: u64 = 0x43210;
const DC_STATE_EN: u64 = 0x45504;
const PWR_WELL_BIOS: u64 = 0x45400;
const PWR_WELL_DRIVER: u64 = 0x45404;
const PP_STATUS: u64 = 0xC7200;
const PP_CONTROL: u64 = 0xC7204;
/// Backlight PWM controller n: + n * 0x100.
const BLC_CTL: u64 = 0xC8250;
const BLC_FREQ: u64 = 0xC8254;
const BLC_DUTY: u64 = 0xC8258;
const DDI_BUF_CTL: u64 = 0x64000;
const ENABLE: u32 = 1 << 31;

struct Igpu {
    regs: u64,
    name: String,
}

static IGPU: Once<Igpu> = Once::new();
/// ms since the kernel start when VICE's first frame was seen (0: not yet).
static FIRST_FRAME_MS: AtomicU64 = AtomicU64::new(0);
/// Periodic dumps done after the first frame.
static DUMPS: AtomicU32 = AtomicU32::new(0);
/// The previous dump: (ms, frame counters of pipes A-D).
static LAST: spin::Mutex<(u64, [u32; 4])> = spin::Mutex::new((0, [0; 4]));
/// After VICE's first frame: when to log the state again.
const DUMP_AT_MS: [u64; 3] = [2_000, 10_000, 60_000];

impl Igpu {
    fn r(&self, off: u64) -> u32 {
        // SAFETY: inside the mapped register BAR (MAP_LEN), aligned.
        unsafe { ((self.regs + off) as *const u32).read_volatile() }
    }

    fn w(&self, off: u64, v: u32) {
        // SAFETY: as in `r`.
        unsafe { ((self.regs + off) as *mut u32).write_volatile(v) }
    }
}

/// Display version 12+ (same PSR / FBC / plane layout): Tiger Lake, Rocket
/// Lake, Alder Lake, Raptor Lake, Meteor Lake. Older ones are not touched.
fn known(device: u16) -> bool {
    matches!(device >> 8, 0x9A | 0x4C | 0x46 | 0xA7 | 0x7D)
}

fn now_ms() -> u64 {
    let hz = crate::time::tsc_hz();
    if hz < 1000 {
        return 0;
    }
    crate::time::rdtsc().saturating_sub(crate::start_tsc()) / (hz / 1000)
}

fn spin_ms(ms: u64) {
    let hz = crate::time::tsc_hz();
    let end = crate::time::rdtsc() + hz / 1000 * ms;
    while crate::time::rdtsc() < end {
        core::hint::spin_loop();
    }
}

/// After PCI enumeration, before VICE: log the display state, switch PSR and
/// FBC off (unless `igpu.keep`), log it again.
pub fn init() {
    let Some(d) = pci::devices().iter().find(|d| d.vendor == 0x8086 && d.class == 0x03 && d.bus == 0) else {
        kprintln!("igpu: none (no Intel graphics on bus 0)");
        return;
    };
    let name = format!("{:02x}:{:02x}.{} 8086:{:04x}", d.bus, d.dev, d.func, d.device);
    if !known(d.device) {
        kprintln!("igpu: {name}: display version unknown here (only Tiger Lake .. Meteor Lake), not inspected");
        return;
    }
    let Bar::Memory { addr: mmio, size, .. } = d.bars[0] else {
        kprintln!("igpu: {name}: no register BAR");
        return;
    };
    if size < MAP_LEN || mmio == 0 || d.read32(0x04) & 0x2 == 0 {
        kprintln!("igpu: {name}: register BAR {mmio:#x} size {size:#x} not usable (memory decode {})", d.read32(0x04) & 0x2 != 0);
        return;
    }
    let (ap, ap_size) = match d.bars[2] {
        Bar::Memory { addr, size, .. } => (addr, size),
        _ => (0, 0),
    };
    let g = IGPU.call_once(|| Igpu { regs: crate::memory::paging::map_mmio(mmio, MAP_LEN), name });
    let fb = crate::boot::info().framebuffers.first().map(|f| f.address.wrapping_sub(crate::memory::hhdm()));
    let fb_where = match fb {
        Some(p) if ap != 0 && (ap..ap + ap_size).contains(&p) => format!("{p:#x} = aperture + {:#x}", p - ap),
        Some(p) => format!("{p:#x}, outside the aperture (another GPU's framebuffer?)"),
        None => "none".into(),
    };
    kprintln!("igpu: {}: registers at {mmio:#x}, aperture {ap:#x} ({} MiB), framebuffer {fb_where}", g.name, ap_size >> 20);
    dump(g, "boot", true);
    if crate::boot::cmdline_has("igpu.keep") {
        kprintln!("igpu: igpu.keep on the command line: PSR and FBC left as they are");
        return;
    }
    let mut did = Vec::new();
    for t in 0..4u64 {
        let o = t * 0x1000;
        for (what, ctl, status, mask) in [("PSR1", PSR_CTL, PSR_STATUS, 0xE000_0000u32), ("PSR2", PSR2_CTL, PSR2_STATUS, 0xF000_0000)] {
            let c = g.r(ctl + o);
            if c & ENABLE == 0 {
                continue;
            }
            g.w(ctl + o, c & !ENABLE);
            // i915 waits for the idle state after clearing the enable bit.
            let mut waited = 0;
            while g.r(status + o) & mask != 0 && waited < 100 {
                spin_ms(1);
                waited += 1;
            }
            did.push(format!(
                "{what} on transcoder {} switched off (control {c:#010x} -> {:#010x}, status {:#010x} after {waited} ms)",
                pipe_name(t),
                g.r(ctl + o),
                g.r(status + o)
            ));
        }
    }
    let f = g.r(FBC_CTL);
    if f & ENABLE != 0 {
        g.w(FBC_CTL, f & !ENABLE);
        did.push(format!("FBC switched off (control {f:#010x} -> {:#010x})", g.r(FBC_CTL)));
    }
    if did.is_empty() {
        kprintln!("igpu: PSR and FBC were off: nothing changed");
    } else {
        for l in &did {
            kprintln!("igpu: {l}");
        }
        dump(g, "after", false);
    }
}

fn pipe_name(i: u64) -> char {
    (b'A' + i as u8) as char
}

fn psr1_state(s: u32) -> &'static str {
    ["idle", "SRDONACK", "SRDENT (self refresh: panel shows its stored frame)", "BUFOFF", "BUFON", "AUXACK", "SRDOFFACK", "?"][(s >> 29) as usize]
}

/// Logs pipes, planes, PSR, FBC, power and panel. `settle`: read the frame
/// counters twice 20 ms apart (not in an interrupt).
fn dump(g: &Igpu, tag: &str, settle: bool) {
    let now = now_ms();
    let fc0: [u32; 4] = core::array::from_fn(|p| g.r(FRMCOUNT + p as u64 * 0x1000));
    let (since, fc_prev) = if settle {
        spin_ms(20);
        (20, fc0)
    } else {
        let mut l = LAST.lock();
        let prev = *l;
        *l = (now, fc0);
        (now.saturating_sub(prev.0), prev.1)
    };
    let fc1: [u32; 4] = if settle { core::array::from_fn(|p| g.r(FRMCOUNT + p as u64 * 0x1000)) } else { fc0 };
    if settle {
        *LAST.lock() = (now + 20, fc1);
    }
    for p in 0..4u64 {
        let o = p * 0x1000;
        let conf = g.r(TRANSCONF + o);
        let ctl = g.r(PLANE_CTL + o);
        if conf & ENABLE == 0 && ctl & ENABLE == 0 {
            continue;
        }
        let size = g.r(PLANE_SIZE + o);
        let (a, b) = (fc_prev[p as usize], fc1[p as usize]);
        kprintln!(
            "igpu.pipe {tag}: {}: transcoder {} (conf {conf:#010x}), frame counter {a} -> {b} in {since} ms, plane 1 {} (ctl {ctl:#010x}) surface {:#x} live {:#x} stride {:#x} size {}x{}",
            pipe_name(p),
            if conf & (1 << 30) != 0 { "running" } else { "off" },
            if ctl & ENABLE != 0 { "on" } else { "off" },
            g.r(PLANE_SURF + o),
            g.r(PLANE_SURFLIVE + o),
            g.r(PLANE_STRIDE + o),
            (size & 0x1FFF) + 1,
            ((size >> 16) & 0x1FFF) + 1
        );
    }
    let mut psr = Vec::new();
    for t in 0..4u64 {
        let o = t * 0x1000;
        let (c1, s1, c2, s2) = (g.r(PSR_CTL + o), g.r(PSR_STATUS + o), g.r(PSR2_CTL + o), g.r(PSR2_STATUS + o));
        if c1 & ENABLE != 0 || c2 & ENABLE != 0 || s1 >> 29 != 0 || s2 >> 28 != 0 {
            psr.push(format!(
                "transcoder {}: PSR1 {} (ctl {c1:#010x}, status {s1:#010x}: {}), PSR2 {} (ctl {c2:#010x}, status {s2:#010x}: state {})",
                pipe_name(t),
                if c1 & ENABLE != 0 { "ON" } else { "off" },
                psr1_state(s1),
                if c2 & ENABLE != 0 { "ON" } else { "off" },
                s2 >> 28
            ));
        }
    }
    if psr.is_empty() {
        kprintln!("igpu.psr {tag}: off on all transcoders");
    }
    for l in psr {
        kprintln!("igpu.psr {tag}: {l}");
    }
    let (fc, fs) = (g.r(FBC_CTL), g.r(FBC_STATUS));
    let dc = g.r(DC_STATE_EN);
    kprintln!(
        "igpu.fbc {tag}: {} (ctl {fc:#010x}, status {fs:#010x}); power: DC states allowed {dc:#010x}{}, power wells BIOS {:#010x} driver {:#010x}",
        if fc & ENABLE != 0 { "ON" } else { "off" },
        if dc & 0x3 != 0 { " (DC5/DC6)" } else { "" },
        g.r(PWR_WELL_BIOS),
        g.r(PWR_WELL_DRIVER)
    );
    let (pps, ppc) = (g.r(PP_STATUS), g.r(PP_CONTROL));
    let mut blc = Vec::new();
    for c in 0..2u64 {
        let o = c * 0x100;
        let (ctl, freq, duty) = (g.r(BLC_CTL + o), g.r(BLC_FREQ + o), g.r(BLC_DUTY + o));
        let pct = if freq != 0 { (duty as u64 * 100 / freq as u64) as u32 } else { 0 };
        blc.push(format!("PWM {c}: {} (ctl {ctl:#010x}, duty {duty}/{freq} = {pct}%)", if ctl & ENABLE != 0 { "on" } else { "off" }));
    }
    let ddi: Vec<String> = (0..9u64)
        .filter_map(|i| {
            let v = g.r(DDI_BUF_CTL + i * 0x100);
            (v & ENABLE != 0).then(|| format!("{i} ({v:#010x})"))
        })
        .collect();
    kprintln!(
        "igpu.panel {tag}: panel power {} (status {pps:#010x}, control {ppc:#010x}: target {}, backlight enable {}), backlight {}; DDI buffers on: {}",
        if pps & ENABLE != 0 { "on" } else { "OFF" },
        if ppc & 1 != 0 { "on" } else { "off" },
        if ppc & 4 != 0 { "on" } else { "off" },
        blc.join(", "),
        if ddi.is_empty() { "none".into() } else { ddi.join(", ") }
    );
}

/// CPU 0's timer: the display state 2 s, 10 s and 60 s after VICE's first
/// frame, saved to the log file (the screen may be black).
pub fn poll() {
    let Some(g) = IGPU.get() else { return };
    let n = DUMPS.load(Ordering::Relaxed) as usize;
    if n >= DUMP_AT_MS.len() {
        return;
    }
    let first = FIRST_FRAME_MS.load(Ordering::Relaxed);
    if first == 0 {
        if crate::user::dev::FRAMES.load(Ordering::Relaxed) > 0 {
            FIRST_FRAME_MS.store(now_ms().max(1), Ordering::Relaxed);
        }
        return;
    }
    if now_ms() < first + DUMP_AT_MS[n] {
        return;
    }
    DUMPS.store(n as u32 + 1, Ordering::Relaxed);
    let tag = format!("vice+{}s", DUMP_AT_MS[n] / 1000);
    dump(g, &tag, false);
    crate::logsave::request();
}

/// One more state dump at boot (e.g. right after `iommu::init`).
pub fn dump_now(tag: &str) {
    if let Some(g) = IGPU.get() {
        dump(g, tag, true);
    }
}
