//! fx::Plasma, two of them, each with a work area of its own. Rows 0 to 11: the colour RAM, through a
//! palette of the 16 colours from dark to light and back (the screen holds code 160, a full block). Rows 13
//! to 24: screen codes, the values themselves, in the C64's own characters. Both: `xs` a sine of 0 to 127
//! with step 2, `ys` one with step 4 (plus a second with step 3 in the bottom half), the rows shifted along
//! `xs` by a sine of 0 to 32 with step 6; drawn once, with cycle 40 and 0.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);
mem::prepare!(mem::Config::Io);

static WAVE: [u8; 256] = fx::sine(64, 63);
static BEND: [u8; 256] = fx::sine(16, 16);
/// The 16 colours from dark to light.
const RAMP: [u8; 16] = [0, 6, 9, 11, 2, 4, 8, 12, 14, 5, 10, 15, 3, 7, 13, 1];
static PALETTE: [u8; 256] = {
    let mut p = [0u8; 256];
    let mut v = 0;
    while v < 256 {
        let up = if v < 128 { v } else { 255 - v };
        p[v] = RAMP[up / 8];
        v += 1;
    }
    p
};

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    mem::fill(0x0400, 12 * 40, 160);
    mem::fill(0x0400 + 12 * 40, 40, 32);
    mem::fill(0xD800 + 13 * 40, 12 * 40, Color::LightGreen as u8);
    let mut colours = fx::Plasma::new(0xD800, 40, 12, Some(&PALETTE), mem::Region { start: 0x8000, len: 0x1C00 });
    let mut codes = fx::Plasma::new(0x0400 + 13 * 40, 40, 12, None, mem::Region { start: 0xA000, len: 0x1200 });
    for p in [&mut colours, &mut codes] {
        fx::sample(&WAVE, 0, 2, &mut p.xs()[..72]);
        fx::sample(&WAVE, 64, 4, p.ys());
        fx::sample(&BEND, 0, 6, p.shifts());
    }
    fx::sample_add(&WAVE, 0, 3, codes.ys());
    colours.draw(40);
    codes.draw(0);
    loop {}
}
