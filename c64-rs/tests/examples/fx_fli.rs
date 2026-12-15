//! fx::Fli with a picture in which every line has other colours: each 4 dots show the background (its own
//! for each line), the two colours of the line's screen and the colour RAM's. In each row of 8 lines the
//! screen colours go through 8 values, and every second line has its dots the other way round; a line
//! that the VIC drew with the wrong screen or the wrong row of dots breaks the stripes. At the left 24 dots of lines 52 to 247 the FLI bug; lines 248 to 250 repeat the colours
//! of line 247.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start, stack_top = 0xC000);

/// FLI Graph 2.2: $3B00 backgrounds (200), $3C00 colour RAM (1000), $4000 8 screens, $6000 the dots.
static FILE: [u8; 17474] = {
    let mut f = [0u8; 17474];
    f[0] = 0x00;
    f[1] = 0x3B;
    // Backgrounds: blue and light blue, changing every second line, black in the last 8.
    let mut line = 0;
    while line < 200 {
        f[2 + line] = if line >= 192 { 0 } else if line / 2 % 2 == 0 { 6 } else { 14 };
        line += 1;
    }
    // Colour RAM: white in the left half, yellow in the right.
    let mut i = 0;
    while i < 1000 {
        f[0x102 + i] = if i % 40 < 20 { 1 } else { 7 };
        i += 1;
    }
    // Screen n (the n-th line of each row): upper colour 2 + n, lower colour 8 + n... (two colours per line).
    let mut n = 0;
    while n < 8 {
        let mut i = 0;
        while i < 1000 {
            f[0x502 + n * 0x400 + i] = (((2 + n) as u8) << 4) | (((8 + n) & 15) as u8);
            i += 1;
        }
        n += 1;
    }
    // The dots: 00 01 10 11, the four colours side by side; in every second line of a row the other way
    // round. A row counter that starts again too early shows as lines in the wrong order.
    let mut i = 0;
    while i < 8000 {
        f[0x2502 + i] = if i % 2 == 0 { 0b0001_1011 } else { 0b1110_0100 };
        i += 1;
    }
    f
};

static PICTURE: fx::Fli = fx::Fli::new(&FILE);
static TABLE: [Raster; 1] = [fx::fli()];

fn start() {
    vic::BORDER.write(Color::DarkGray);
    PICTURE.show();
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {}
}
