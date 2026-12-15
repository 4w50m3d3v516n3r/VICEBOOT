// A logo that bounces, and not a byte of it moves: the VIC is told to begin its rows of text later.
// Above the logo a gap of 0 to 40 lines (fx::fld), below it a second one of 40 lines minus the first:
// the logo falls and jumps, the text below it stays where it is.
//
// Both gaps together are 40 lines, five rows: so the rows below them always begin at line 131, 40 lines
// lower than without the gaps, and the vertical scrolling is the usual one there.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

/// The letters F, L and D, 5 x 5 blocks each.
const LOGO: [&str; 5] = ["##### #     ####", "#     #     #   #", "####  #     #   #", "#     #     #   #", "#     ##### #### "];
const LOGO_COLORS: [Color; 5] = [Color::Red, Color::Orange, Color::Yellow, Color::LightGreen, Color::Cyan];

/// The gap above the logo in each of 32 pictures: a fall and a jump, as a ball's (a parabola).
static HEIGHT: [u8; 32] = {
    let mut h = [0; 32];
    let mut t = 0;
    while t < 32 {
        let d = t as i32 - 16;
        h[t] = (40 * d * d / 256) as u8;
        t += 1;
    }
    h
};

/// The logo is rows 0 to 4, lines 51 to 90 without a gap: one gap above it, one below.
static LIST: Copper<2> = Copper::new([fx::fld(51, 40), fx::fld(91 + 40, 0)]);

fn start() {
    vic::BORDER.write(Color::Black);
    // The gaps show the background, and the last byte of the VIC's memory in black: in black nothing shows.
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    let screen = 0x0400 as *mut u8;
    for (row, line) in LOGO.iter().enumerate() {
        for (col, c) in line.bytes().enumerate() {
            let at = (row * 40 + 12 + col) as u16;
            // SAFETY: the text screen, 1000 bytes.
            unsafe { screen.add(at as usize).write_volatile(if c == b'#' { 0xA0 } else { 0x20 }) };
            color_ram::write(at, LOGO_COLORS[row]);
        }
    }
    screen::set_text_color(Color::LightGray);
    screen::move_to(0, 6);
    println!("  flexible line distance: the vic");
    println!("  begins no row of text in the lines");
    println!("  of a gap. the logo above has one");
    println!("  above it and one below it, 40 lines");
    println!("  together: so this text stays.");
    LIST.start();
    let mut t = 0;
    loop {
        vic::wait_line(251);
        let gap = HEIGHT[t % HEIGHT.len()];
        LIST.set(0, fx::fld(51, gap));
        LIST.set(1, fx::fld(91 + gap as u16, 40 - gap));
        t += 1;
    }
}
