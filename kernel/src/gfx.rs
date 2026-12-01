//! The picture pipeline (Phase 5, ADR 0014): C64 frame → scaled into a back
//! buffer in RAM → copied to the framebuffer (GOP/VBE, write-combined).
//!
//! - Layout and scaling: `shared/video` (integer scaling, optional pixel
//!   aspect, VICE border modes, optional scanlines).
//! - Double buffering in RAM: the scaler writes the back buffer; only the
//!   picture's rectangle is copied out per frame. A layout change clears the
//!   screen once.
//! - No vsync: GOP has no vertical-blank signal, so a copy can tear. Frames are
//!   paced by the clock (`wait_next_frame`), and the time of each step is measured.

use alloc::vec;
use alloc::vec::Vec;

use spin::Mutex;
pub use video::{Borders, Layout, Rect, Standard};

use crate::fb::FB;
use crate::{kprintln, time};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Options {
    /// Correct the C64's pixel aspect (otherwise square pixels, pure integer scaling).
    pub aspect: bool,
    /// Darken the last row of each C64 line (when scaled ≥ 2×).
    pub scanlines: bool,
}

/// One C64 frame: `0x00RRGGBB` pixels, `width` per row.
pub struct Frame<'a> {
    pub pixels: &'a [u32],
    pub width: u32,
    pub height: u32,
    pub standard: Standard,
    /// The part of the frame to show (e.g. a border mode's crop).
    pub show: Rect,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub frames: u64,
    pub scale_ns_total: u64,
    pub scale_ns_max: u64,
    pub blit_ns_total: u64,
    pub blit_ns_max: u64,
    /// Paced frames that started late, and the worst lateness.
    pub paced: u64,
    pub late_ns_max: u64,
    pub missed: u64,
}

struct State {
    back: Vec<u32>,
    key: Option<(Rect, u32, u32, Options, Standard)>,
    layout: Option<Layout>,
    stats: Stats,
    next_deadline: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub scale_ns: u64,
    pub blit_ns: u64,
}

/// Shows `f` on the screen. Returns how long scaling and copying took.
pub fn present(f: &Frame, opts: Options) -> Result<Timing, &'static str> {
    let fb = FB.get().ok_or("no framebuffer")?;
    if f.show.w == 0 || f.show.h == 0 || f.show.x + f.show.w > f.width || f.show.y + f.show.h > f.height {
        return Err("crop rectangle outside the frame");
    }
    if f.pixels.len() < (f.width * f.height) as usize {
        return Err("frame buffer too small");
    }
    let mut guard = STATE.lock();
    let st = guard.get_or_insert_with(|| State {
        back: vec![0u32; (fb.width * fb.height) as usize],
        key: None,
        layout: None,
        stats: Stats::default(),
        next_deadline: 0,
    });
    let key = (f.show, f.width, f.height, opts, f.standard);
    let mut full = false;
    if st.key != Some(key) {
        let aspect = opts.aspect.then(|| video::pixel_aspect(f.standard));
        st.layout = Some(Layout::new(f.show, fb.width, fb.height, aspect));
        st.back.fill(0);
        st.key = Some(key);
        full = true;
    }
    let l = st.layout.as_ref().unwrap();
    let t0 = time::now_ns();
    video::scale(l, f.pixels, f.width as usize, &mut st.back, fb.width as usize, opts.scanlines);
    let t1 = time::now_ns();
    if full {
        fb.blit_xrgb(&st.back, fb.width as usize, 0, 0, fb.width, fb.height);
    } else {
        fb.blit_xrgb(&st.back, fb.width as usize, l.out.x, l.out.y, l.out.w, l.out.h);
    }
    let t2 = time::now_ns();
    let t = Timing { scale_ns: t1 - t0, blit_ns: t2 - t1 };
    let s = &mut st.stats;
    s.frames += 1;
    s.scale_ns_total += t.scale_ns;
    s.scale_ns_max = s.scale_ns_max.max(t.scale_ns);
    s.blit_ns_total += t.blit_ns;
    s.blit_ns_max = s.blit_ns_max.max(t.blit_ns);
    Ok(t)
}

/// The current layout (after the first `present`).
pub fn layout() -> Option<Layout> {
    STATE.lock().as_ref().and_then(|s| s.layout.clone())
}

pub fn stats() -> Stats {
    STATE.lock().as_ref().map(|s| s.stats).unwrap_or_default()
}

/// Something else drew on the screen (error screen): the next `present`
/// repaints everything, borders included.
pub fn invalidate() {
    if let Some(s) = STATE.lock().as_mut() {
        s.key = None;
    }
}

pub fn reset_stats() {
    if let Some(s) = STATE.lock().as_mut() {
        s.stats = Stats::default();
        s.next_deadline = 0;
    }
}

/// Frame pacing: waits until the next frame is due (`period_ns` after the
/// previous one) and returns how late this call returned. More than a whole
/// period behind (the caller was slow) restarts the schedule and counts a
/// missed frame instead of rushing to catch up.
pub fn wait_next_frame(period_ns: u64) -> u64 {
    let deadline = {
        let mut g = STATE.lock();
        let Some(st) = g.as_mut() else { return 0 };
        let now = time::now_ns();
        if st.next_deadline == 0 || now > st.next_deadline + period_ns {
            if st.next_deadline != 0 {
                st.stats.missed += 1;
            }
            st.next_deadline = now;
        }
        st.next_deadline
    };
    // Sleep in 1 ms timer ticks while far away, spin for the last stretch.
    while time::now_ns() + 1_500_000 < deadline {
        crate::cpu::idle();
    }
    while time::now_ns() < deadline {
        core::hint::spin_loop();
    }
    let late = time::now_ns() - deadline;
    if let Some(st) = STATE.lock().as_mut() {
        st.next_deadline = deadline + period_ns;
        st.stats.paced += 1;
        st.stats.late_ns_max = st.stats.late_ns_max.max(late);
    }
    late
}

/// PAL C64 frame period: 312 lines × 63 cycles at 985248 Hz = 19.950 ms (50.125 Hz).
pub const PAL_FRAME_NS: u64 = 312 * 63 * 1_000_000_000 / 985_248;
/// NTSC: 263 lines × 65 cycles at 1022727 Hz = 16.716 ms (59.826 Hz).
pub const NTSC_FRAME_NS: u64 = 263 * 65 * 1_000_000_000 / 1_022_727;

/// The preferred (native) mode from an EDID block: first detailed timing.
pub fn edid_native(e: &[u8]) -> Option<(u32, u32)> {
    if e.len() < 128 || e[0..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] || e[..128].iter().fold(0u8, |a, &b| a.wrapping_add(b)) != 0 {
        return None;
    }
    let d = &e[54..72];
    if d[0] == 0 && d[1] == 0 {
        return None; // not a timing descriptor
    }
    let w = d[2] as u32 | ((d[4] as u32 >> 4) << 8);
    let h = d[5] as u32 | ((d[7] as u32 >> 4) << 8);
    (w > 0 && h > 0).then_some((w, h))
}

pub fn report() {
    let i = crate::boot::info();
    let Some(fb) = FB.get() else {
        kprintln!("video: no framebuffer");
        return;
    };
    kprintln!(
        "video.mode: {}x{} {} bpp, {}",
        fb.width,
        fb.height,
        fb.bpp,
        if fb.is_xrgb8888() { "XRGB8888 (row copies)" } else { "other format (per-pixel conversion)" }
    );
    match i.fb_modes.iter().max_by_key(|m| (m.0 as u64 * m.1 as u64, m.2)) {
        Some(m) => kprintln!("video.modes: {} available, largest {}x{} {} bpp", i.fb_modes.len(), m.0, m.1, m.2),
        None => kprintln!("video.modes: no list from the bootloader"),
    }
    match edid_native(&i.edid) {
        Some((w, h)) => kprintln!(
            "video.native: {w}x{h} (EDID){}",
            if (w, h) == (fb.width, fb.height) { ", in use" } else { ", NOT in use: set `resolution:` in limine.conf" }
        ),
        None => kprintln!("video.native: unknown (no EDID)"),
    }
    let s = stats();
    if s.frames > 0 {
        kprintln!(
            "video.frames: {} presented, scale avg {} us max {} us, copy avg {} us max {} us",
            s.frames,
            s.scale_ns_total / s.frames / 1000,
            s.scale_ns_max / 1000,
            s.blit_ns_total / s.frames / 1000,
            s.blit_ns_max / 1000
        );
    }
}
