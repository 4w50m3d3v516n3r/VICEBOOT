//! fx::TechTech: a logo of 6 rows of 30 characters (rows 8 to 13, from column 1), in 4 character sets, and a
//! band of 40 lines (116 to 155) in which line `i` stands `fx::sine(15, 15)[6 * i % 256]` dots further right
//! (0 to 30). The band begins in a row's second line, after a bad one, and ends with a bad line (155): the old
//! values come back right after the VIC's cycles there, for line 156. The font is a copy of the C64's characters
//! with lower case (screen::codes gives capitals as 65 to 90). 40 columns, no fine scrolling outside the band.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const LINE: u16 = 116;
const LINES: u8 = 40;

static LIST: Copper<1> = Copper::new([fx::tech_tech(LINE, LINES)]);
static WAVE: [u8; 256] = fx::sine(15, 15);
static LOGO: [u8; 180] = {
    const ROWS: [&str; 6] = [
        "TECH-TECH: EVERY LINE OF THIS ",
        "LOGO STANDS AT ITS OWN PLACE, ",
        "THE FINE SCROLLING FOR 0 TO 7 ",
        "DOTS AND ONE OF FOUR SETS OF  ",
        "CHARACTERS FOR EACH 8 DOTS.   ",
        "0123456789 ABCDEFGHIJKLMNOPQRS",
    ];
    let mut logo = [0u8; 180];
    let mut r = 0;
    while r < 6 {
        let codes: [u8; 30] = screen::codes(ROWS[r], 0);
        let mut c = 0;
        while c < 30 {
            logo[30 * r + c] = codes[c];
            c += 1;
        }
        r += 1;
    }
    logo
};

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);
    mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
    mem::fill(0x8800, 1000, 0);
    mem::fill(0xD800, 1000, 1);
    // SAFETY: the copy of the characters at $8000, 2 KB, above the program and never written again.
    let font = unsafe { core::slice::from_raw_parts(0x8000 as *const u8, 2048) };
    let mut tech = fx::TechTech::new(&[0xA000, 0xA800, 0xB000, 0xB800], 0x8800);
    tech.show(font, &LOGO, 30, 8, 1);
    // Outside the band: the first set, place 0.
    const LAYOUT: VideoLayout = VideoLayout::text(0x8800, 0xA000);
    LAYOUT.apply();
    let mut places = [0u8; LINES as usize];
    fx::sample(&WAVE, 0, 6, &mut places);
    LIST.start();
    loop {
        tech.set(&places);
    }
}
