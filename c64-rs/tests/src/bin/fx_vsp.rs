//! c64::fx::vsp and fx::agsp (ADR 0066) on PAL and the two NTSC machines: the mode they give back, the
//! vertical scrolling that fx::agsp leaves for the rows below, an entry after them on time, VSP that does
//! nothing (0 characters, or no line above the first row), AGSP that changes in every picture, and the
//! time they cost. That the pictures are right, to the character, show the picture tests
//! `tests/examples/fx_vsp.rs` and `fx_agsp.rs`.
#![no_std]
#![no_main]

use c64::prelude::*;

static VSP: [Raster; 2] = [fx::vsp(13), Raster::new(240, at_line)];
static VSP_NOTHING: [Raster; 2] = [fx::vsp(0), Raster::new(240, at_line)];
static AGSP: [Raster; 2] = [fx::agsp(517, 1), Raster::new(240, at_line)];
static AGSP_ROWS: [Raster; 2] = [fx::agsp(1023, 7), Raster::new(240, at_line)];
static AGSP_ZERO: [Raster; 2] = [fx::agsp(0, 0), Raster::new(240, at_line)];
static WITHOUT: [Raster; 1] = [Raster::new(240, at_line)];
static CHANGING: Copper<2> = Copper::new([fx::agsp(0, 0), Raster::new(240, at_line)]);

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

/// VSP gives the mode back as it was, in every picture.
fn vsp() {
    let late = fx::vsp_late();
    assert_eq!(run(&VSP), 0x1B, "text, 25 rows, YSCROLL 3");
    assert_eq!(fx::vsp_late(), late, "every picture with VSP");
}

/// 0 characters: nothing to do.
fn vsp_nothing() {
    assert_eq!(run(&VSP_NOTHING), 0x1B);
}

/// With the vertical scrolling at 0 the first row is at line 48: no line above it for VSP, the entry does
/// nothing.
fn vsp_no_line() {
    let late = fx::vsp_late();
    irq::modify_control1(|c| vic::Control1::from_bits_retain(c.bits() & !7));
    let control = run(&VSP);
    irq::modify_control1(|c| vic::Control1::from_bits_retain(c.bits() & !7 | 3));
    assert_eq!(control, 0x18);
    assert_eq!(fx::vsp_late(), late);
}

/// AGSP leaves the mode and the vertical scrolling for the rows from line 75 + fine on: 76 & 7 = 4, then
/// with all 25 rows crunched 82 & 7 = 2, and with none 75 & 7 = 3. 24 rows stay 24 rows.
fn agsp() {
    let late = fx::agsp_late();
    assert_eq!(run(&AGSP), 0x1C, "text, 25 rows, YSCROLL 4");
    assert_eq!(run(&AGSP_ROWS), 0x1A);
    assert_eq!(run(&AGSP_ZERO), 0x1B);
    irq::modify_control1(|c| c - vic::Control1::ROWS25);
    let control = run(&AGSP_ZERO);
    irq::modify_control1(|c| c | vic::Control1::ROWS25);
    assert_eq!(control, 0x13, "24 rows");
    assert_eq!(fx::agsp_late(), late, "every picture with AGSP");
}

/// A start and a fine scrolling that change in every picture: each picture's rows begin where its own
/// entry said.
fn changing() {
    let late = fx::agsp_late();
    irq::start_stable_timer();
    CHANGING.start();
    for n in 0..64u16 {
        vic::wait_line(250);
        CHANGING.set(0, fx::agsp(n * 83 % 1024, (n % 8) as u8));
        let calls = CALLS.get();
        while CALLS.get() == calls {}
        assert_eq!(CONTROL.get() & 7, (75 + n as u8 % 8) & 7, "the fine scrolling of this picture");
    }
    CHANGING.stop();
    irq::uninstall();
    assert_eq!(fx::agsp_late(), late, "every picture with AGSP");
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

/// What is left for the main program with fx::agsp(517, 1), compared to an ordinary text screen.
fn time_left() {
    let cycles = irq::start_stable_timer();
    irq::set_rasters(&WITHOUT);
    vic::wait_frames(5);
    let without = count();
    irq::set_rasters(&AGSP);
    vic::wait_frames(5);
    let with = count();
    irq::uninstall();
    let left = with * 1000 / without;
    c64_test::log!("left of the time: {left} per mille of an ordinary text screen's ");
    // Counted: lines 34 to 75 are the entry's (42 lines), 22 rows instead of 25 steal 880 cycles: 16,130 of
    // 18,656 cycles, 865 per mille (NTSC, 65 cycles and 263 lines: 838); measured 855, 825 and 824, the
    // rest is the interrupt's.
    let range = if cycles == 63 { 820..890 } else { 790..860 };
    assert!(range.contains(&left), "seven eighths of the time on PAL, a little less on NTSC");
}

c64_test::tests!(vsp, vsp_nothing, vsp_no_line, agsp, changing, time_left);
