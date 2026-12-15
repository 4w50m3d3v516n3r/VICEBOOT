//! c64::fx::open_borders (ADR 0062): what it leaves behind, on PAL and the two NTSC machines. The entries
//! after it come at their lines, `$D011` has 25 rows again, `$D016` its old value, and the side borders
//! end before the next picture's text. Whether the borders open: the picture test `fx_borders`.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::{Control1, Control2};

mem::zero_page! {
    static CALLS: u8 = 0;
    static EARLIEST: u8 = 255;
    static LATEST: u8 = 0;
}

/// The entry at line 60: when does it start?
extern "C" fn at_60() {
    let line = (vic::raster_line() - 60) as u8;
    CALLS.set(CALLS.get().wrapping_add(1));
    EARLIEST.set(EARLIEST.get().min(line));
    LATEST.set(LATEST.get().max(line));
}

static TOP_AND_BOTTOM: [Raster; 2] = [Raster::new(60, at_60), fx::open_borders(0)];
static SIDES: [Raster; 2] = [Raster::new(60, at_60), fx::open_borders(40)];
static MOST: [Raster; 2] = [Raster::new(60, at_60), fx::open_borders(fx::MOST_SIDE_LINES)];

/// 20 pictures with `table`; then the lines of the entry at line 60, as many lines after it as it began.
fn run(table: &'static [Raster]) -> (u8, u8, u8) {
    // 38 columns and scrolling, which open_borders changes for its lines.
    vic::CONTROL2.write(Control2::from_bits_retain(5) | Control2::MULTICOLOR);
    irq::start_stable_timer();
    irq::critical(|| {
        CALLS.set(0);
        EARLIEST.set(255);
        LATEST.set(0);
    });
    irq::set_rasters(table);
    // Not c64_test::wait_frames: it waits for line 256, which never comes on NTSC while the routine works.
    vic::wait_frames(20);
    irq::uninstall();
    assert!(vic::CONTROL1.read().contains(Control1::ROWS25), "25 rows again");
    assert!(vic::CONTROL2.read().bits() & 0x1F == 0x15, "$D016 as it was");
    vic::CONTROL2.write(Control2::COLS40);
    (CALLS.get(), EARLIEST.get(), LATEST.get())
}

fn top_and_bottom() {
    let (calls, earliest, latest) = run(&TOP_AND_BOTTOM);
    c64_test::log!("lines {earliest} to {latest} after 60 ");
    assert!((19..=21).contains(&calls), "the entry at line 60 in every picture");
    // Raster::new starts 4 to 5 lines late (c64-irq).
    assert!(latest <= 6, "on time");
}

fn side_borders() {
    let (calls, earliest, latest) = run(&SIDES);
    c64_test::log!("lines {earliest} to {latest} after 60 ");
    assert!((19..=21).contains(&calls), "the entry at line 60 in every picture");
    assert!(latest <= 6, "on time");
}

fn the_most_side_borders() {
    // PAL: line 251 to line 47 of the next picture; NTSC: 59 lines, also to line 47.
    let (calls, earliest, latest) = run(&MOST);
    c64_test::log!("lines {earliest} to {latest} after 60 ");
    assert!((19..=21).contains(&calls), "the entry at line 60 in every picture");
    assert!(latest <= 6, "on time: the side borders ended before");
}

c64_test::tests!(top_and_bottom, side_borders, the_most_side_borders);
