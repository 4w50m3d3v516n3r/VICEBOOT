// A plasma: fire that flows over the whole screen, 50 pictures a second (60 on NTSC).
//
// Every cell of the screen gets a value from three waves, and the value is the cell's character: a
// character set of 256 shades, from black through red and orange to yellow and back, made at the start
// with the colours of multicolour mode and a dither pattern. fx::Plasma writes a routine without loops
// for the 1,000 cells, 11 cycles each: about 11,500 cycles of the 19,656 of a PAL picture.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::Control2;

c64::main!(start);
// The BASIC ROM off: the routine and the tables in $9000-$B2AD.
mem::prepare!(mem::Config::Io);

const SCREEN: u16 = 0x8400;
const CHARSET: u16 = 0x8800;
const AREA: mem::Region = mem::Region { start: 0x9000, len: 0x2400 };

/// A wave of 0 to 127 for lines and rows, and the bend: rows slide 0 to 16 cells along the line.
static WAVE: [u8; 256] = fx::sine(64, 63);
static BEND: [u8; 256] = fx::sine(8, 8);

/// A 4 × 4 dither: in how many of 16 steps a dot already shows the next colour.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// One row of dots of the shade `level` (0 to 48): 4 dots of 2 bits, colours 0 to 3 of multicolour
/// mode. Shade 16 × k is colour k alone; between, the dither mixes in the next one.
fn shade(level: u8, row: usize) -> u8 {
    let (colour, step) = (level / 16, level % 16);
    let mut byte = 0;
    for x in 0..4 {
        byte = byte << 2 | if BAYER[row][x] < step { colour + 1 } else { colour };
    }
    byte
}

/// The 256 characters: value v up to 127 and down again (the waves wrap at 256 without a seam), 49
/// shades.
fn make_charset() {
    let mut rows = [[0u8; 4]; 49];
    for (level, r) in rows.iter_mut().enumerate() {
        for (row, byte) in r.iter_mut().enumerate() {
            *byte = shade(level as u8, row);
        }
    }
    for v in 0..256u16 {
        let up = if v < 128 { v } else { 255 - v };
        let level = (up * 49 / 128) as usize;
        for row in 0..8 {
            mem::ram_write(CHARSET + 8 * v + row, rows[level][row as usize & 3]);
        }
    }
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    vic::BACKGROUND1.write(Color::Red);
    vic::BACKGROUND2.write(Color::Orange);
    // Colour 3 comes from the colour RAM: yellow, with bit 3 for multicolour.
    mem::fill(0xD800, 1000, 8 | Color::Yellow as u8);
    make_charset();
    let mut plasma = fx::Plasma::new(SCREEN, 40, 25, None, AREA);
    const LAYOUT: VideoLayout = VideoLayout::text(SCREEN, CHARSET);
    LAYOUT.apply();
    vic::CONTROL2.modify(|c| c | Control2::MULTICOLOR);
    let (mut a, mut b, mut c, mut d) = (0u8, 0u8, 0u8, 0u8);
    loop {
        // Below the screen: each row is written after the VIC has shown it, before it shows it again.
        vic::wait_line(251);
        plasma.draw(d);
        // The next picture's waves: along the line, down the rows, the bend.
        fx::sample(&WAVE, a, 5, &mut plasma.xs()[..56]);
        fx::sample(&WAVE, b, 7, plasma.ys());
        fx::sample(&BEND, c, 9, plasma.shifts());
        a = a.wrapping_add(2);
        b = b.wrapping_sub(3);
        c = c.wrapping_add(1);
        d = d.wrapping_add(1);
    }
}
