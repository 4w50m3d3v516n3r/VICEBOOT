//! Must fail in test 2: `fx::SineScroller` with more letters than its work area under the KERNAL holds,
//! where the code of the first letter that doesn't fit would run on past `$FFFF`. The scroller must say
//! so in its own words, not stop at an overflow (found by the ClockCycleIDE session, its gap G-15). Test 1
//! makes sure that test 2 really reaches past `$FFFF`.
//! Message: fx::SineScroller: the work area is too small for the letters
#![no_std]
#![no_main]

use c64::prelude::*;

const SETS: [u16; 2] = [0xB000, 0xB800];
/// The RAM under the KERNAL, as `mem::claim_under_kernal()` gives it: `$E000` to `$FFF9`.
const AREA: mem::Region = mem::Region { start: 0xE000, len: 0x1FFA };
/// The tables at the start of the work area.
const TABLES: u16 = 1288;

mem::prepare!(mem::Config::Io);

/// Every character the same busy glyph, so that each letter's code has the same length.
#[repr(C, align(256))]
struct Font([u8; 2048]);
static FONT: Font = {
    let glyph = [0x3C, 0x66, 0x6E, 0x6E, 0x60, 0x62, 0x3C, 0x5A];
    let mut f = [0; 2048];
    let mut i = 0;
    while i < 2048 {
        f[i] = glyph[i % 8];
        i += 1;
    }
    Font(f)
};
static WAVE: [u8; 256] = fx::sine(20, 20);

fn font() -> u16 {
    (&raw const FONT) as u16
}

/// How many letters fit, and that the code of the next one would end past `$FFFF`.
fn the_next_letter_wraps() {
    let one = fx::SineScroller::new(SETS, 6, font(), &WAVE, &[1], AREA).free();
    let len = AREA.len - TABLES - one;
    let fit = (AREA.len - TABLES) / len;
    let end = AREA.start as u32 + (TABLES + fit * len) as u32;
    assert!(fit < 64, "{fit} letters of {len} bytes fit: test 2 wouldn't overflow");
    assert!(end + len as u32 > 0x1_0000, "the letter after {fit} ends at {:#x}, not past $FFFF", end + len as u32);
}

fn too_many_letters() {
    let letters: [u8; 64] = core::array::from_fn(|i| i as u8);
    fx::SineScroller::new(SETS, 6, font(), &WAVE, &letters, AREA);
}

c64_test::tests!(the_next_letter_wraps, too_many_letters);
