//! fx::line_crunch and fx::fld in one picture. Each row of text has its own colour: solid blocks in the
//! left half, its letter (A for row 0) in the right one. Rows 0 to 5 are crunched to a black line each
//! (lines 51 to 56), row 6 follows at line 57: rows 6 to 9 come 42 lines higher than usual. Row 10 would
//! begin at line 89: a gap of 13 lines in the background colour there, row 10 at line 102, then every 8
//! lines a row up to row 24 at line 214. A second gap from line 222 on hides what lies beyond the
//! screen's 1000 characters. scroll_y puts the scrolling back for the next picture.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

/// The colours of the rows, none of them the background's (dark grey), the border's (blue) or black.
const COLORS: [Color; 12] = [
    Color::White,
    Color::Red,
    Color::Cyan,
    Color::Purple,
    Color::Green,
    Color::Yellow,
    Color::Orange,
    Color::Brown,
    Color::LightRed,
    Color::LightGreen,
    Color::LightBlue,
    Color::LightGray,
];

static TABLE: [Raster; 4] = [fx::line_crunch(51, 6), fx::fld(89, 13), fx::fld(222, 26), copper::scroll_y(258, 3)];

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::DarkGray);
    // The VIC's bank 2: its last byte $BFFF is what it shows where it begins no row, far above the program.
    // SAFETY: $8400 to $87E7 and $BFFF lie above the program and below its stack.
    unsafe { core::ptr::write_volatile(0xBFFF as *mut u8, 0) };
    let screen = 0x8400 as *mut u8;
    for row in 0..25u16 {
        for col in 0..40u16 {
            // SAFETY: the text screen, 1000 bytes.
            unsafe { screen.add((row * 40 + col) as usize).write_volatile(if col < 20 { 0xA0 } else { 1 + row as u8 }) };
            color_ram::write(row * 40 + col, COLORS[row as usize % COLORS.len()]);
        }
    }
    VideoLayout::text(0x8400, 0x9000).apply();
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {}
}
