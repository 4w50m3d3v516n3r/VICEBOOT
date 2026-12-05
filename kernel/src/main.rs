//! VICEBOOT kernel entry. Phase 2 (in progress): CPU basics, boot report,
//! test pattern (or the on-screen log with `debug` on the command line).

#![no_std]
#![no_main]

extern crate alloc;

use kernel::{boot, exit, fb, kprintln};

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    // Black screens get a stall screen instead (docs/issues/black-screen-laptop-vega.md).
    kernel::watchdog::arm();
    kernel::init();
    kernel::memory::stack::run_on_new_stack(kmain)
}

extern "C" fn kmain() -> ! {
    let t_init = kernel::time::now_ns();
    kernel::watchdog::enter("late_init");
    kernel::late_init();
    kprintln!("VICEBOOT kernel {} starting", env!("CARGO_PKG_VERSION"));
    kprintln!("boot.time: init done at {} ms, late_init done at {} ms", t_init / 1_000_000, kernel::time::now_ns() / 1_000_000);

    kernel::watchdog::enter("boot report");
    if let Err(e) = boot::report() {
        exit::fail(format_args!("{e}"));
    }
    kprintln!("boot.report: done at {} ms", kernel::time::now_ns() / 1_000_000);

    if boot::cmdline_has("video-test") || boot::cmdline_has("test-pattern") {
        // No VICE frame on purpose.
        kernel::watchdog::disarm();
    }
    if boot::cmdline_has("video-test") {
        video_test();
    }

    if boot::cmdline_has("test-pattern") {
        // The Phase 1 test pattern instead of VICE (checks a screen without VICE).
        draw_test_pattern_on_all_framebuffers();
        exit::pass_and_hold();
    }

    if cfg!(feature = "selftest-fail") {
        panic!("selftest-fail: deliberate failure to check the harness");
    }

    if kernel::console::enabled() {
        kprintln!("debug mode: on-screen log active, test pattern skipped");
        chime();
        exit::announce_pass_hold();
        if boot::cmdline_has("input-echo") {
            kernel::watchdog::disarm();
            input_echo()
        }
        // Debug image on a real PC: time to photograph the summary, then the C64.
        kernel::watchdog::extend_ms(DEBUG_PAUSE_S as u64 * 1000);
        for s in (1..=DEBUG_PAUSE_S).rev() {
            kprintln!("starting VICE in {s} s (cmdline `input-echo` shows input events instead)");
            let until = kernel::time::now_ns() + 1_000_000_000;
            while kernel::time::now_ns() < until {
                kernel::cpu::idle();
            }
        }
        kernel::console::disable();
        kernel::vicerun::run_forever()
    }
    // Normal boot (Phase 9): straight into VICE, nothing else on screen. The
    // test harness hears PASS once the READY screen is up.
    kernel::user::dev::ANNOUNCE_READY.store(true, core::sync::atomic::Ordering::Relaxed);
    kernel::vicerun::run_forever()
}

/// Debug mode: seconds the log stays on screen before VICE starts.
const DEBUG_PAUSE_S: u32 = 10;

fn alloc_name(prefix: &str, name: &str) -> heapless_name::Name {
    heapless_name::Name::new(prefix, name)
}

/// Fixed-size "SHIFT+F1"-style label without heap allocation.
mod heapless_name {
    pub struct Name {
        buf: [u8; 32],
        len: usize,
    }
    impl Name {
        pub fn new(a: &str, b: &str) -> Name {
            let mut n = Name { buf: [0; 32], len: 0 };
            for s in [a, b] {
                for &c in s.as_bytes() {
                    if n.len < 32 {
                        n.buf[n.len] = c;
                        n.len += 1;
                    }
                }
            }
            n
        }
    }
    impl core::fmt::Display for Name {
        fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
            f.pad(core::str::from_utf8(&self.buf[..self.len]).unwrap_or("?"))
        }
    }
}

/// Debug mode: a short three-note chime (A4, C#5, E5, 200 ms each), so sound
/// output can be checked by ear on a real PC. The paths it plays on are in
/// the boot report (`audio.path:` lines).
fn chime() {
    if !kernel::audio::active() {
        kprintln!("audio: no output, no chime");
        return;
    }
    for freq in [440, 554, 659] {
        let mut s = hda::tone::Sine::new(freq, 48000, 8192);
        let mut buf = [0i16; 512];
        let mut left = 48 * 200usize;
        while left > 0 {
            let n = left.min(256);
            s.fill_stereo(&mut buf[..n * 2]);
            let mut off = 0;
            while off < n {
                let k = kernel::audio::write(&buf[off * 2..n * 2]);
                if k == 0 {
                    kernel::cpu::idle();
                }
                off += k;
            }
            left -= n;
        }
    }
    kprintln!("audio: chime played (440, 554, 659 Hz, 200 ms each)");
}

/// Debug mode on real hardware: show every input event, so keyboard, mouse and
/// touchpad can be checked without a serial port.
fn input_echo() -> ! {
    use kernel::input::{self, Event};
    kprintln!("input echo: press keys, move the mouse / touchpad (power off to end)");
    loop {
        while let Some(e) = input::pop() {
            match e {
                Event::Key { usage, down, source } => {
                    // Positional C64 key (docs/keymap.md).
                    let c64 = match c64keymap::positional(usage) {
                        Some(c64keymap::Mapping { target: c64keymap::Target::Matrix(k), shift }) => {
                            let s = if shift == c64keymap::Shift::On { "SHIFT+" } else { "" };
                            alloc_name(s, c64keymap::MATRIX[k.row as usize][k.col as usize])
                        }
                        Some(c64keymap::Mapping { target: c64keymap::Target::Restore, .. }) => alloc_name("", "RESTORE"),
                        Some(c64keymap::Mapping { target: c64keymap::Target::ShiftLock, .. }) => alloc_name("", "SHIFT LOCK"),
                        None => alloc_name("", "-"),
                    };
                    kprintln!(
                        "key {:<12} {:<4} -> C64 {:<16} ({:?}, usage {:#04x})",
                        input::usage_name(usage),
                        if down { "down" } else { "up" },
                        c64,
                        source,
                        usage
                    )
                }
                Event::MouseMove { dx, dy, source } => kprintln!("mouse move {dx:+} {dy:+} ({source:?})"),
                Event::MouseButton { button, down, source } => {
                    kprintln!("mouse button {button} {} ({source:?})", if down { "down" } else { "up" })
                }
                Event::MouseWheel { delta, source } => kprintln!("mouse wheel {delta:+} ({source:?})"),
                Event::MouseAbs { x, y, max_x, max_y, source } => kprintln!("pointer {x}/{max_x} {y}/{max_y} ({source:?})"),
                Event::Gamepad { pad, state, source } => {
                    kprintln!("pad {pad}: axes {:?} hat {} buttons {:#010b} ({source:?})", state.axes, state.hat, state.buttons)
                }
            }
        }
        kernel::cpu::idle();
    }
}

/// `cmdline: video-test` (`out/viceboot-video.img`): the Phase 5 C64 test
/// picture through the real picture pipeline at 50.125 Hz, for checking
/// scaling, borders and tearing on real screens. Keys: 1-4 border mode
/// (normal, full, debug, none), A aspect, S scanlines, N PAL/NTSC, M a moving
/// bar (shows tearing and pacing). A status line sits in the black margin.
///
/// Test hook: `hold-after=N` prints PASS + HOLD after N handled key presses,
/// so the harness can take its screenshot then (`video-test-*` cases).
fn video_test() -> ! {
    use kernel::gfx::{self, Borders, Frame, Options, Standard};
    use kernel::input::{self, Event};
    let Some(fbuf) = fb::FB.get() else { exit::fail(format_args!("video-test: no framebuffer")) };
    let hold_after: Option<u32> = boot::info().cmdline.split_whitespace().find_map(|w| w.strip_prefix("hold-after=")).and_then(|n| n.parse().ok());
    let (mut borders, mut opts, mut std, mut motion) = (Borders::Normal, Options::default(), Standard::Pal, false);
    let mut frames = [video::test_frame(Standard::Pal), video::test_frame(Standard::Ntsc)];
    let mut keys = 0u32;
    let mut dirty_text = true;
    let mut bar = 0u32;
    let mut last_status = kernel::time::now_ns();
    kprintln!("VICEBOOT-INPUT-READY: video-test");
    loop {
        // Input.
        while let Some(e) = input::pop() {
            let Event::Key { usage, down: true, .. } = e else { continue };
            let handled = match usage {
                0x1E => { borders = Borders::Normal; true }
                0x1F => { borders = Borders::Full; true }
                0x20 => { borders = Borders::Debug; true }
                0x21 => { borders = Borders::None; true }
                0x04 => { opts.aspect = !opts.aspect; true }
                0x16 => { opts.scanlines = !opts.scanlines; true }
                0x11 => { std = if std == Standard::Pal { Standard::Ntsc } else { Standard::Pal }; true }
                0x10 => { motion = !motion; true }
                _ => false,
            };
            if handled {
                keys += 1;
                dirty_text = true;
            }
        }
        // The frame: the test picture, with a moving 4-pixel bar if wanted.
        let idx = if std == Standard::Pal { 0 } else { 1 };
        let (w, h) = (frames[idx].0, frames[idx].1);
        let text = video::border_crop(std, Borders::None);
        if motion {
            let base = video::test_frame(std).2;
            frames[idx].2.copy_from_slice(&base);
            bar = (bar + 2) % (320 - 4);
            for y in text.y..text.y + 200 {
                for x in 0..4 {
                    frames[idx].2[(y * w + text.x + bar + x) as usize] = 0xFFFFFF;
                }
            }
        } else if bar != 0 {
            frames[idx].2 = video::test_frame(std).2;
            bar = 0;
        }
        let f = Frame { pixels: &frames[idx].2, width: w, height: h, standard: std, show: video::border_crop(std, borders) };
        let before = gfx::layout();
        let t = match gfx::present(&f, opts) {
            Ok(t) => t,
            Err(e) => exit::fail(format_args!("video-test: {e}")),
        };
        let l = gfx::layout().unwrap();
        let now = kernel::time::now_ns();
        if before.as_ref() != Some(&l) || dirty_text || now - last_status > 1_000_000_000 {
            // Status in the top margin (if there is one; the screen was just cleared
            // on a layout change).
            // Double-size text only where the ~100-character lines fit.
            let scale = if fbuf.width >= 1640 { 2 } else { 1 };
            let rows = 2 * (8 + kernel::console::LINE_GAP) * scale + 8;
            let name = |b: Borders| match b {
                Borders::Normal => "normal",
                Borders::Full => "full",
                Borders::Debug => "debug",
                Borders::None => "none",
            };
            let onoff = |b: bool| if b { "on" } else { "off" };
            let line1 = alloc::format!(
                "C64 test picture  {}x{}  borders {}  aspect {}  scanlines {}  {}  scale {}  frame {} us   ",
                fbuf.width,
                fbuf.height,
                name(borders),
                onoff(opts.aspect),
                onoff(opts.scanlines),
                if std == Standard::Pal { "PAL" } else { "NTSC" },
                l.sy,
                (t.scale_ns + t.blit_ns) / 1000
            );
            let line2 = "keys: 1-4 borders (normal/full/debug/none)  A aspect  S scanlines  N PAL/NTSC  M moving bar";
            if l.out.y >= rows {
                for (i, line) in [line1.as_str(), line2].iter().enumerate() {
                    for (k, ch) in line.chars().enumerate() {
                        let x = 8 + k as u32 * 8 * scale;
                        if x + 8 * scale <= fbuf.width {
                            fbuf.draw_char(x, 8 + i as u32 * (8 + kernel::console::LINE_GAP) * scale, ch, testpattern::Rgb(0xC0, 0xC0, 0xC0), testpattern::Rgb(0, 0, 0), scale);
                        }
                    }
                }
            }
            if dirty_text {
                kprintln!(
                    "video: final screen {}x{} borders {} aspect {} scanlines {} standard {} out {},{} {}x{} scale {} text-rows {}",
                    fbuf.width,
                    fbuf.height,
                    name(borders),
                    onoff(opts.aspect),
                    onoff(opts.scanlines),
                    if std == Standard::Pal { "pal" } else { "ntsc" },
                    l.out.x,
                    l.out.y,
                    l.out.w,
                    l.out.h,
                    l.sy,
                    if l.out.y >= rows { rows } else { 0 }
                );
                if hold_after == Some(keys) {
                    exit::announce_pass_hold();
                }
            }
            dirty_text = false;
            last_status = now;
        }
        gfx::wait_next_frame(if std == Standard::Pal { gfx::PAL_FRAME_NS } else { gfx::NTSC_FRAME_NS });
    }
}

fn draw_test_pattern_on_all_framebuffers() {
    for (i, f) in boot::info().framebuffers.iter().enumerate() {
        match fb::Fb::new(f) {
            Ok(fb) if fb.width >= testpattern::MIN_W && fb.height >= testpattern::MIN_H => {
                fb.draw_test_pattern();
                kprintln!("boot.fb{i}.pattern: drawn, {} readback mismatches", fb.verify_test_pattern());
            }
            Ok(fb) => kprintln!("boot.fb{i}.pattern: skipped, {}x{} too small", fb.width, fb.height),
            Err(e) => kprintln!("boot.fb{i}.pattern: unusable ({e})"),
        }
    }
}
