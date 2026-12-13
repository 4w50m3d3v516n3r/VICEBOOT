// Three bars of colour swing up and down, across the whole picture.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// One colour for each line of a bar.
use Color::*;
static RED: [Color; 13] = [Brown, Red, Orange, LightRed, Yellow, White, White, White, Yellow, LightRed, Orange, Red, Brown];
static GREEN: [Color; 13] = [DarkGray, Green, Green, LightGreen, LightGreen, White, White, White, LightGreen, LightGreen, Green, Green, DarkGray];
static BLUE: [Color; 13] = [Blue, Blue, LightBlue, LightBlue, Cyan, White, White, White, Cyan, LightBlue, LightBlue, Blue, Blue];

// The lines where they begin.
static BARS: Copper<3> = Copper::new([
    copper::bar(60, &RED),
    copper::bar(120, &GREEN),
    copper::bar(180, &BLUE),
]);

// How a bar swings: the way from 0 to 35 lines and back, slow at the ends.
static SWING: [u8; 64] = [
    0, 0, 0, 1, 1, 2, 3, 4, 5, 6, 8, 9, 11, 12, 14, 16, 18, 19, 21, 23, 24, 26, 27, 29, 30, 31, 32, 33, 34, 34, 35, 35,
    35, 35, 35, 34, 34, 33, 32, 31, 30, 29, 27, 26, 24, 23, 21, 19, 18, 16, 14, 12, 11, 9, 8, 6, 5, 4, 3, 2, 1, 1, 0, 0,
];

fn start() {
    vic::BORDER.write(Black);
    vic::BACKGROUND0.write(Black);
    screen::set_text_color(White);
    screen::clear();
    BARS.start();

    let mut time = 0;
    loop {
        // Below the bars, where a change does no harm.
        vic::wait_line(251);
        time += 1;
        let at = |later: usize| SWING[(time + later) % 64] as u16;
        BARS.set(0, copper::bar(60 + at(0), &RED));
        BARS.set(1, copper::bar(120 + at(10), &GREEN));
        BARS.set(2, copper::bar(180 + at(20), &BLUE));
    }
}
