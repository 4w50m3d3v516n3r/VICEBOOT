//! c64::fx::fld and fx::line_crunch (ADR 0065) on PAL and the two NTSC machines: the vertical scrolling
//! they leave for the rows below (the rows go on every 8 lines from the gap's end), the mode that the crunch
//! gives back, an entry after them on time, a crunch that isn't at a row's first line, a gap that changes
//! in every picture, and the time they cost. That the pictures are right show the picture tests
//! `tests/examples/fx_fld.rs` and `fx_crunch.rs`.
#![no_std]
#![no_main]

use c64::prelude::*;

static GAP: [Raster; 3] = [fx::fld(59, 21), Raster::new(240, at_line), copper::scroll_y(258, 3)];
static NO_GAP: [Raster; 3] = [fx::fld(59, 0), Raster::new(240, at_line), copper::scroll_y(258, 3)];
static CRUNCH: [Raster; 3] = [fx::line_crunch(51, 4), Raster::new(240, at_line), copper::scroll_y(258, 3)];
static NOT_A_ROW: [Raster; 3] = [fx::line_crunch(52, 2), Raster::new(240, at_line), copper::scroll_y(258, 3)];
static WITHOUT: [Raster; 1] = [Raster::new(240, at_line)];
static LONG_GAP: [Raster; 2] = [fx::fld(51, 150), Raster::new(240, at_line)];
static CHANGING: Copper<3> = Copper::new([fx::fld(59, 0), Raster::new(240, at_line), copper::scroll_y(258, 3)]);

mem::zero_page! {
    static CALLS: u8 = 0;
    static LATEST: u8 = 0;
    static CONTROL: u8 = 0;
}

/// The entry after the effect: when it starts, and what it finds in $d011.
extern "C" fn at_line() {
    let line = vic::raster_line();
    CALLS.set(CALLS.get().wrapping_add(1));
    LATEST.set(LATEST.get().max(line.wrapping_sub(240) as u8));
    CONTROL.set(vic::CONTROL1.read().bits() & 0x7F);
}

/// 50 pictures with `table`: the entry at line 240 in each of them, on time, and what it found in $d011.
fn run(table: &'static [Raster]) -> u8 {
    irq::start_stable_timer();
    irq::set_rasters(table);
    vic::wait_frames(5);
    irq::critical(|| {
        CALLS.set(0);
        LATEST.set(0);
    });
    vic::wait_frames(50);
    irq::uninstall();
    c64_test::log!("calls {}, latest +{}, $d011 {:02x} ", CALLS.get(), LATEST.get(), CONTROL.get());
    assert!(CALLS.get() >= 49, "the entry after the effect in every picture");
    assert!(LATEST.get() <= 6, "the entry after the effect on time (a Rust entry starts up to 6 lines later)");
    CONTROL.get()
}

/// A gap of 21 lines from line 59 on: the rows go on at line 80, so the scrolling is 80 & 7 = 0.
fn fld_gap() {
    assert_eq!(run(&GAP), 0x18, "text, 25 rows, YSCROLL 0");
    assert_eq!(vic::CONTROL1.read().bits() & 7, 3, "scroll_y has put it back");
}

/// A gap of 0 lines changes nothing.
fn fld_nothing() {
    assert_eq!(run(&NO_GAP), 0x1B);
}

/// Rows 0 to 3 crunched: row 4 at line 55, the scrolling 55 & 7 = 7, and text mode again (the crunched
/// lines were in an invalid mode).
fn crunch() {
    let late = fx::line_crunch_late();
    assert_eq!(run(&CRUNCH), 0x1F, "text, 25 rows, YSCROLL 7");
    assert_eq!(fx::line_crunch_late(), late, "every picture with the crunch");
}

/// Line 52 is no row's first line: the entry does nothing (and counts nothing).
fn crunch_not_a_row() {
    let late = fx::line_crunch_late();
    assert_eq!(run(&NOT_A_ROW), 0x1B);
    assert_eq!(fx::line_crunch_late(), late);
}

/// A gap that changes in every picture, 0 to 39 lines (a bouncing logo): each picture's rows go on where
/// its gap ends.
fn changing() {
    irq::start_stable_timer();
    CHANGING.start();
    for n in 0..40u8 {
        vic::wait_line(250);
        CHANGING.set(0, fx::fld(59, n));
        let calls = CALLS.get();
        while CALLS.get() == calls {}
        assert_eq!(CONTROL.get() & 7, (59 + n) & 7, "the gap of this picture");
    }
    CHANGING.stop();
    irq::uninstall();
}

fn count() -> u32 {
    irq::critical(|| CALLS.set(0));
    while CALLS.get() == 0 {}
    let mut n = 0u32;
    while CALLS.get() <= 50 {
        n += 1;
    }
    n
}

/// What is left for the main program with a gap of 150 lines from line 51 on, compared to an ordinary
/// text screen: the entry waits from line 43 to 200, and the VIC shows only 6 rows (from line 201 on).
fn time_left() {
    let cycles = irq::start_stable_timer();
    irq::set_rasters(&WITHOUT);
    vic::wait_frames(5);
    let without = count();
    irq::set_rasters(&LONG_GAP);
    vic::wait_frames(5);
    let with = count();
    irq::uninstall();
    let left = with * 1000 / without;
    c64_test::log!("left of the time: {left} per mille of an ordinary text screen's ");
    // Counted: the lines 43 to 200 are the entry's, 154 of 312 are left with 6 bad lines: 9,462 of 18,656
    // cycles, 507 per mille (NTSC, 65 cycles and 263 lines: 409); measured 483, 377 and 374, the rest is
    // the interrupt's.
    let range = if cycles == 63 { 450..520 } else { 340..410 };
    assert!(range.contains(&left), "half of the time on PAL, three eighths on NTSC");
}

c64_test::tests!(fld_gap, fld_nothing, crunch, crunch_not_a_row, changing, time_left);
