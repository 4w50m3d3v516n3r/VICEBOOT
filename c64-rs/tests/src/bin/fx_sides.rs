//! c64::fx::open_sides (ADR 0068): what it leaves behind, on PAL and the two NTSC machines, with sprites in every
//! line of its band. The entry after it comes at its line, `$D016` has its old value, the vertical scrolling is
//! the one for the rows after the band; in a row's second line and when its interrupt comes late it does nothing.
//! Whether the borders open: the picture tests `fx_sides` and `fx_sides_end`.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::{Control2, Sprites};

mem::zero_page! {
    static CALLS: u8 = 0;
    static LATEST: u8 = 0;
}

/// The entry at line 240, after the band: when does it start?
extern "C" fn at_240() {
    let line = (vic::raster_line() - 240) as u8;
    CALLS.set(CALLS.get().wrapping_add(1));
    LATEST.set(LATEST.get().max(line));
}

/// An entry that holds the beam up to line 72: the one of the band (its interrupt at line 62) comes too late.
extern "C" fn slow() {
    while vic::raster_line() < 72 {}
}

static BAND: [Raster; 2] = [fx::open_sides(75, 160), Raster::new(240, at_240)];
static SECOND_LINE: [Raster; 2] = [fx::open_sides(76, 100), Raster::new(240, at_240)];
static LATE: [Raster; 3] = [Raster::new(55, slow), fx::open_sides(75, 160), Raster::new(240, at_240)];

/// Eight sprites, twice as high, one below the other at 20 lines from each other: 1 to 3 of them in each line
/// of the band, in the borders and on the screen.
fn sprites() {
    for (i, s) in Sprite::ALL.into_iter().enumerate() {
        vic::set_sprite_pos(s, [0, 344, 100, 330, 10, 200, 340, 24][i], 74 + 20 * i as u8);
        vic::show_sprite(s);
    }
    vic::SPRITE_EXPAND_Y.write(Sprites::all());
}

/// 30 pictures with `table`: the entry at line 240 in each, as many lines after it as it began at the latest,
/// and what open_sides missed.
fn run(table: &'static [Raster]) -> (u8, u8, u8) {
    // 38 columns and scrolling, which open_sides changes for its lines.
    vic::CONTROL2.write(Control2::from_bits_retain(5) | Control2::MULTICOLOR);
    irq::start_stable_timer();
    let late = fx::open_sides_late();
    irq::critical(|| {
        CALLS.set(0);
        LATEST.set(0);
    });
    irq::set_rasters(table);
    vic::wait_frames(30);
    irq::uninstall();
    assert!(vic::CONTROL2.read().bits() & 0x1F == 0x15, "$D016 as it was");
    vic::CONTROL2.write(Control2::COLS40);
    (CALLS.get(), LATEST.get(), fx::open_sides_late().wrapping_sub(late))
}

/// The vertical scrolling, and 3 again for the next test.
fn scroll_y() -> u8 {
    let y = vic::CONTROL1.read().bits() & 7;
    vic::CONTROL1.modify(|c| c64::vic::Control1::from_bits_retain(c.bits() & !7 | 3));
    y
}

fn band() {
    sprites();
    let (calls, latest, late) = run(&BAND);
    c64_test::log!("up to {latest} lines after 240 ");
    assert!((29..=31).contains(&calls), "the entry at line 240 in every picture");
    // Raster::new starts 4 to 5 lines late (c64-irq); here, with sprites in those lines, at line 246, cycle 37 to 51
    // (VICE trace; Rust 1.100, mos.2 and mos.4), and `at_240` reads $D012 12 cycles later: 6, or 7 at the end of
    // the line. A band that reached line 240 would make it later still.
    assert!(latest <= 7, "on time");
    assert_eq!(late, 0, "never late");
    // The band ends with line 234, 235 shows the background, the rows go on from 236.
    assert_eq!(scroll_y(), 236 % 8, "the rows after the band");
}

fn second_line() {
    sprites();
    let (calls, latest, late) = run(&SECOND_LINE);
    assert!((29..=31).contains(&calls), "the entry at line 240 in every picture");
    assert!(latest <= 7, "on time");
    assert_eq!(late, 0, "not late: it does nothing");
    assert_eq!(scroll_y(), 3, "the scrolling as it was");
}

fn late() {
    sprites();
    let (calls, latest, late) = run(&LATE);
    c64_test::log!("{late} pictures late, up to {latest} lines after 240 ");
    assert!((29..=31).contains(&calls), "the entry at line 240 in every picture");
    assert!(latest <= 7, "on time");
    assert!((29..=31).contains(&late), "late in every picture");
    assert_eq!(scroll_y(), 3, "the scrolling as it was");
}

c64_test::tests!(band, second_line, late);
