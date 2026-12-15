//! fx::Fli with an AFLI picture (hires) in which every line has other colours: the left 4 dots of each
//! 8 the upper colour of the line's screen, the right 4 the lower one, and in every second line of a row
//! the other way round. In each row of 8 lines the colours go through 8 values; a line that the VIC drew
//! with the wrong screen or the wrong row of dots breaks the stripes. At the left 24 dots of lines 52 to
//! 247 the FLI bug; lines 248 to 250 repeat the colours of line 247.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start, stack_top = 0xC000);

/// AFLI-editor 2.0: $4000 8 screens, $6000 the dots.
static FILE: [u8; 16386] = {
    let mut f = [0u8; 16386];
    f[0] = 0x00;
    f[1] = 0x40;
    // Screen n (the n-th line of each row): colours 2 + n and 8 + n.
    let mut n = 0;
    while n < 8 {
        let mut i = 0;
        while i < 1000 {
            f[2 + n * 0x400 + i] = (((2 + n) as u8) << 4) | (((8 + n) & 15) as u8);
            i += 1;
        }
        n += 1;
    }
    let mut i = 0;
    while i < 8000 {
        f[0x2002 + i] = if i % 2 == 0 { 0xF0 } else { 0x0F };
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
