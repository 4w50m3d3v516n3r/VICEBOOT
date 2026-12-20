// The screen rolls up, line by line, and not a byte of it moves: the VIC is told to skip rows of text.
// fx::line_crunch squeezes each of the first r rows into one line (black, above the text), and the fine
// scrolling ($D011) moves the rest by up to 3 lines either way. Each squeezed row saves 7 lines, and the fine
// scrolling fills the steps between: the text moves up one line at a time. Below the last row the VIC would go on beyond the screen's 1000 characters; a
// gap of fx::fld hides that.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

/// The most lines to roll: 23 rows crunched (the last row then stands at the top).
const MOST: u16 = 7 * 23;

/// Two entries that the loop sets for each picture; to begin with, entries that do nothing.
static LIST: Copper<2> = Copper::new([copper::nothing(51), copper::nothing(240)]);

const COLORS: [Color; 7] = [Color::White, Color::Yellow, Color::LightGreen, Color::Cyan, Color::LightBlue, Color::Purple, Color::LightRed];

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    for row in 0..25u8 {
        screen::set_text_color(COLORS[row as usize % COLORS.len()]);
        screen::move_to(4, row);
        print!("row {row:2}: rolled up, not moved");
    }
    LIST.start();
    let mut up: u16 = 0;
    let mut step: i16 = 1;
    loop {
        // The text up by `up` lines: r rows crunched (7 lines each), the rest with the fine scrolling. The
        // first row begins at line 51 + d, d from -3 to 3 (lines 48 to 50 are in the border).
        let r = if up <= 3 { 0 } else { (up - 3 + 6) / 7 };
        let first = 51 + 7 * r - up;
        vic::wait_line(252);
        if r == 0 {
            LIST.set(0, copper::nothing(51));
        } else {
            LIST.set(0, fx::line_crunch(first, r as u8));
        }
        // The last row ends at line 250 - up: below it a gap to the end of the screen.
        if up <= 3 {
            LIST.set(1, copper::nothing(240));
        } else {
            LIST.set(1, fx::fld(251 - up, (up - 3) as u8));
        }
        irq::modify_control1(|c| vic::Control1::from_bits_retain((c.bits() & !7) | (first & 7) as u8));
        if up == MOST || (up == 0 && step < 0) {
            step = -step;
        }
        up = (up as i16 + step) as u16;
    }
}
