//! Picture pipeline tests (Phase 5). The test frame (`video::test_frame`) has a
//! different colour in every border ring and one-pixel detail in the text
//! window, so a wrong scale, offset or crop changes pixels.
//!
//! - Every layout (border modes, aspect, scanlines) is presented and the
//!   framebuffer read back and compared with the expected screen rendered in RAM
//!   by the same shared crate (every 3rd pixel in both directions, plus whole
//!   rows at the picture's edges).
//! - Frame times: 100 presents must average well under one PAL frame.
//! - Pacing: 50 frames at 50.125 Hz, measured against the clock.
//! - At the end the default picture stays on screen (HOLD), and xtask compares
//!   the QEMU screenshot with the expected screen **pixel for pixel**
//!   (`video: final ...` line).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::vec::Vec;

use kernel::fb::FB;
use kernel::gfx::{self, Borders, Frame, Options, Standard};
use kernel::{kprintln, time};

kernel::test_entry!(test_main);

struct TestFrame {
    w: u32,
    h: u32,
    px: Vec<u32>,
}

fn test_frame() -> TestFrame {
    let (w, h, px) = video::test_frame(Standard::Pal);
    TestFrame { w, h, px }
}

fn frame<'a>(t: &'a TestFrame, b: Borders) -> Frame<'a> {
    Frame { pixels: &t.px, width: t.w, height: t.h, standard: Standard::Pal, show: video::border_crop(Standard::Pal, b) }
}

/// Compares the framebuffer with the expected screen; returns pixels checked.
fn check_screen(t: &TestFrame, opts: Options) -> usize {
    let fb = FB.get().expect("framebuffer");
    let l = gfx::layout().unwrap();
    let want = video::render_screen(&l, &t.px, t.w as usize, fb.width, fb.height, opts.scanlines);
    let mut n = 0;
    let mut check = |x: u32, y: u32| {
        let got = fb.get_xrgb(x, y);
        let w = want[(y * fb.width + x) as usize];
        assert_eq!(got, w, "pixel {x},{y}: got {got:06x} want {w:06x} (layout {:?} scale {})", l.out, l.sy);
        n += 1;
    };
    for y in (0..fb.height).step_by(3) {
        for x in (0..fb.width).step_by(3) {
            check(x, y);
        }
    }
    // Whole rows and columns at the picture's edges (off-by-one shows here).
    for y in [l.out.y.saturating_sub(1), l.out.y, l.out.y + 1, l.out.y + l.out.h - 1, (l.out.y + l.out.h).min(fb.height - 1)] {
        for x in 0..fb.width {
            check(x, y);
        }
    }
    for x in [l.out.x.saturating_sub(1), l.out.x, l.out.x + l.out.w - 1, (l.out.x + l.out.w).min(fb.width - 1)] {
        for y in 0..fb.height {
            check(x, y);
        }
    }
    n
}

#[test_case]
fn every_layout_reads_back_exactly() {
    let t = test_frame();
    for b in [Borders::Normal, Borders::Full, Borders::Debug, Borders::None] {
        for (aspect, scanlines) in [(false, false), (true, false), (false, true), (true, true)] {
            let o = Options { aspect, scanlines };
            gfx::present(&frame(&t, b), o).unwrap();
            let n = check_screen(&t, o);
            let l = gfx::layout().unwrap();
            kprintln!("video: {b:?} aspect={aspect} scanlines={scanlines}: {}x{} at {},{} (x{}), {n} pixels ok", l.out.w, l.out.h, l.out.x, l.out.y, l.sy);
        }
    }
}

#[test_case]
fn frame_times_fit_a_pal_frame() {
    let t = test_frame();
    let f = frame(&t, Borders::Normal);
    gfx::present(&f, Options::default()).unwrap();
    gfx::reset_stats();
    for _ in 0..100 {
        gfx::present(&f, Options::default()).unwrap();
    }
    let s = gfx::stats();
    let avg = (s.scale_ns_total + s.blit_ns_total) / s.frames;
    kprintln!(
        "video: 100 frames: scale avg {} us max {} us, copy avg {} us max {} us (PAL frame {} us)",
        s.scale_ns_total / s.frames / 1000,
        s.scale_ns_max / 1000,
        s.blit_ns_total / s.frames / 1000,
        s.blit_ns_max / 1000,
        gfx::PAL_FRAME_NS / 1000
    );
    // VICE needs most of the frame for emulation: the picture may take a quarter.
    assert!(avg < gfx::PAL_FRAME_NS / 4, "present takes {avg} ns on average");
}

#[test_case]
fn pacing_holds_50_hz() {
    let t = test_frame();
    let f = frame(&t, Borders::Normal);
    gfx::reset_stats();
    gfx::wait_next_frame(gfx::PAL_FRAME_NS);
    let start = time::now_ns();
    for _ in 0..50 {
        gfx::present(&f, Options::default()).unwrap();
        gfx::wait_next_frame(gfx::PAL_FRAME_NS);
    }
    let took = time::now_ns() - start;
    let s = gfx::stats();
    kprintln!("video: 50 paced frames in {} us (want {} us), latest wake-up {} us late, {} missed", took / 1000, 50 * gfx::PAL_FRAME_NS / 1000, s.late_ns_max / 1000, s.missed);
    let slack = if kernel::cpu::timers_are_coarse() { 30_000_000 } else { 2_000_000 };
    assert!(took.abs_diff(50 * gfx::PAL_FRAME_NS) < slack, "50 frames took {took} ns");
    assert_eq!(s.missed, 0);
}

#[test_case]
fn modes_and_native_resolution() {
    let i = kernel::boot::info();
    let fb = FB.get().unwrap();
    if !i.fb_modes.is_empty() {
        assert!(i.fb_modes.iter().any(|m| (m.0, m.1) == (fb.width, fb.height)), "current mode not in the list {:?}", i.fb_modes);
    }
    if let Some((w, h)) = gfx::edid_native(&i.edid) {
        kprintln!("video: EDID native {w}x{h}");
    }
    // EDID parsing on a known block (QEMU's std-vga EDID, 1280x800 preferred).
    let mut e = [0u8; 128];
    e[0..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
    e[54..72].copy_from_slice(&[0x2E, 0x22, 0x00, 0x00, 0x50, 0x20, 0x00, 0x30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    e[127] = 0u8.wrapping_sub(e[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b)));
    assert_eq!(gfx::edid_native(&e), Some((0x500, 0x320)));
    e[100] ^= 1;
    assert_eq!(gfx::edid_native(&e), None, "bad checksum must be refused");
}

#[test_case]
fn final_picture_for_the_screenshot() {
    let t = test_frame();
    gfx::present(&frame(&t, Borders::Normal), Options::default()).unwrap();
    let fb = FB.get().unwrap();
    let l = gfx::layout().unwrap();
    check_screen(&t, Options::default());
    kprintln!("video: final screen {}x{} borders normal aspect off scanlines off out {},{} {}x{} scale {}", fb.width, fb.height, l.out.x, l.out.y, l.out.w, l.out.h, l.sy);
    kernel::testing::hold_screen_after_tests();
}
