//! c64::fx::tech_tech (ADR 0070), on PAL and the two NTSC machines: the band in many places, with
//! `TechTech::set` before every picture. Never late, and `$D016` and `$D018` as they were after it: where its
//! first line is a bad one, where its last one is, where the line after it is, with 120 lines, at the bottom
//! and the top of the screen, with one line; how many sprites its lines can have; and late in every picture
//! when another entry holds it up (the positive control). Whether every line is at its place: the picture
//! tests `fx_techtech` and `fx_techtech_end`; the sets and tables: `fx_techtech`.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::{Control2, Sprites};

// Everything in the last bank, $C000 to $FFFF. The KERNAL out, the stack below $C000.
mem::prepare!(mem::Config::Io);

mem::zero_page! {
    static CALLS: u8 = 0;
    static D016: u8 = 0;
    static D018: u8 = 0;
    static WRONG: u8 = 0;
}

/// Eight characters of stripes: the logo is character 7.
static FONT: [u8; 64] = [0x55; 64];

fn font() -> &'static [u8] {
    &FONT
}

/// The entry at line 260, after every band: what `$D016` and `$D018` say there.
extern "C" fn after() {
    CALLS.set(CALLS.get().wrapping_add(1));
    if vic::CONTROL2.read().bits() != D016.get() || c64::sys::reg::Value::to_byte(vic::MEMORY.read()) != D018.get() {
        WRONG.set(WRONG.get().wrapping_add(1));
    }
}

/// An entry that holds the beam up to line 114, past the line in which the band (115, its interrupt at
/// 104) must begin to wait.
extern "C" fn slow() {
    while vic::raster_line() < 114 {}
}

static FIRST_BAD: [Raster; 2] = [fx::tech_tech(115, 48), Raster::new(260, after)]; // and line 163, after it, too
static LAST_BAD: [Raster; 2] = [fx::tech_tech(116, 40), Raster::new(260, after)]; // 155 is its last line
static LONG: [Raster; 2] = [fx::tech_tech(100, 120), Raster::new(260, after)];
static BOTTOM: [Raster; 2] = [fx::tech_tech(240, 11), Raster::new(260, after)]; // no bad lines from 248 on
static TOP: [Raster; 2] = [fx::tech_tech(30, 21), Raster::new(260, after)]; // ends in the first row's line
static ONE: [Raster; 2] = [fx::tech_tech(123, 1), Raster::new(260, after)];
static LATE: [Raster; 3] = [Raster::new(90, slow), fx::tech_tech(115, 48), Raster::new(260, after)];

/// The sprites whose bits are in `on`, twice as high, at the left edge in the border, all in lines 110 to 151:
/// cycles of these lines are theirs, before and after the cycles in which the band writes (2 for each, 3 more
/// before each group; sprites 0 to 2 at the end of a line, 3 to 7 at its beginning).
fn sprites(on: u8) {
    for (i, s) in Sprite::ALL.into_iter().enumerate() {
        vic::set_sprite_pos(s, 0, 110);
        if on >> i & 1 != 0 { vic::show_sprite(s) } else { vic::hide_sprite(s) }
    }
    vic::SPRITE_EXPAND_Y.write(Sprites::all());
}

const BAND_SETS: [u16; 8] = [0xC000, 0xC800, 0xD000, 0xD800, 0xE000, 0xE800, 0xF000, 0xF800];

/// 40 pictures with `table`, `set` before each with other places: how many pictures were late, how many
/// times the entry at line 252 came, and how many times `$D016` and `$D018` were wrong there.
fn run(table: &'static [Raster], lines: u8) -> (u8, u8, u8) {
    static WAVE: [u8; 256] = fx::sine(31, 31);
    // 38 columns, multicolour and a fine scrolling of 5; the screen at $C400 and the first set.
    vic::CONTROL2.write(Control2::MULTICOLOR | Control2::from_bits_retain(5));
    let mut tech = fx::TechTech::new(&BAND_SETS, 0xC400);
    tech.show(font(), &[7; 30], 30, 8, 0);
    const LAYOUT: VideoLayout = VideoLayout::text(0xC400, 0xC000);
    LAYOUT.apply();
    D016.set(vic::CONTROL2.read().bits());
    D018.set(c64::sys::reg::Value::to_byte(vic::MEMORY.read()));
    irq::start_stable_timer();
    let late = fx::tech_tech_late();
    irq::critical(|| {
        CALLS.set(0);
        WRONG.set(0);
    });
    irq::set_rasters(table);
    let mut places = [0u8; 120];
    for f in 0..40u8 {
        fx::sample(&WAVE, f.wrapping_mul(5), 3, &mut places[..lines as usize]);
        tech.set(&places[..lines as usize]);
    }
    vic::wait_frames(2);
    irq::uninstall();
    VideoLayout::START.apply();
    vic::CONTROL2.write(Control2::COLS40);
    (fx::tech_tech_late().wrapping_sub(late), CALLS.get(), WRONG.get())
}

fn check(name: &str, table: &'static [Raster], lines: u8) {
    let (late, calls, wrong) = run(table, lines);
    c64_test::log!("{name}: {late} late, {calls} pictures; ");
    assert!(late == 0, "never late");
    assert!(calls >= 40, "a picture for each set");
    assert!(wrong == 0, "$D016 and $D018 as they were after the band");
}

fn bands() {
    sprites(0);
    check("first line bad", &FIRST_BAD, 48);
    check("last line bad", &LAST_BAD, 40);
    check("120 lines", &LONG, 120);
    check("bottom", &BOTTOM, 11);
    check("top", &TOP, 21);
    check("one line", &ONE, 1);
}

/// One sprite in the lines of the band: never late, whichever one, if the line before the band is no bad
/// line with the sprite in it. LAST_BAD begins right after such a line (115): there `c64_beam_wait` counts
/// on the VIC taking 43 cycles, and with the sprite's it can come a line late. How many pictures it was, and
/// with more sprites: logged for the documentation.
fn with_sprites() {
    for n in 0..8 {
        c64_test::log!("sprite {n}: ");
        sprites(1 << n);
        check("first line bad", &FIRST_BAD, 48);
        check("120 lines", &LONG, 120);
        let (late, calls, wrong) = run(&LAST_BAD, 40);
        c64_test::log!("after a bad line: {late} late of {calls}; ");
        assert!(wrong == 0, "$D016 and $D018 as they were after the band");
    }
    for on in [0x03u8, 0x18, 0x60, 0x81, 0x07, 0x38, 0x0F, 0x1F, 0xFF] {
        sprites(on);
        let (late, calls, _) = run(&FIRST_BAD, 48);
        let (late2, _, _) = run(&LAST_BAD, 40);
        c64_test::log!("sprites {on}: {late} and {late2} late of {calls}; ");
    }
    sprites(0);
}

/// The positive control: held up by another entry, the band is late in every picture, and `set` still
/// goes on once a picture.
fn late() {
    let (late, calls, wrong) = run(&LATE, 48);
    c64_test::log!("{late} late of {calls} ");
    assert!(calls >= 38, "a picture for each set, about");
    assert!(late + 1 >= calls && late <= calls, "late in every picture");
    assert!(wrong == 0, "$D016 and $D018 as they were after the band");
}

c64_test::tests!(stack_top = 0xC000; bands, with_sprites, late);
