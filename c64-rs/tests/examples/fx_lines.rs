//! fx::Lines in a canvas of 20 × 12 characters (160 × 96 dots, character set $8800, screen $8400), in the middle of
//! the screen (columns 10 to 29, rows 7 to 18), the rest blank (code 255): a frame around the canvas's
//! edge and a diamond inside it, drawn by `edges`; a star of 26 lines from the middle (80, 48) to every
//! 20th dot of the frame, drawn by `line`, from the outside in for half of them, so both directions of
//! flat and steep lines show; single dots in the four corners inside the frame. Light green on black.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);
mem::prepare!(mem::Config::Io);

const SET: u16 = 0x8800;
const SCREEN: u16 = 0x8400;

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    color_ram::fill(Color::LightGreen);
    let mut lines = fx::Lines::new(SET, 20, 12);
    mem::fill(SCREEN, 1000, 255);
    lines.show(SCREEN, 7, 10);
    // The frame and a diamond.
    let points = [[0, 0], [159, 0], [159, 95], [0, 95], [80, 8], [150, 48], [80, 87], [10, 48]];
    lines.edges(&points, &[[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4]]);
    // The star: to the top and bottom edges every 20 dots, to the sides every 20 lines.
    let mut n = 0u8;
    for x in (0..=160u16).step_by(20) {
        let x = x.min(159) as u8;
        for y in [0u8, 95] {
            if n & 1 == 0 { lines.line(80, 48, x, y) } else { lines.line(x, y, 80, 48) }
            n += 1;
        }
    }
    for y in [20u8, 40, 60, 80] {
        lines.line(80, 48, 0, y);
        lines.line(159, y, 80, 48);
    }
    for [x, y] in [[2u8, 2], [157, 2], [2, 93], [157, 93]] {
        lines.line(x, y, x, y);
    }
    VideoLayout::text(SCREEN, SET).apply();
    loop {}
}
