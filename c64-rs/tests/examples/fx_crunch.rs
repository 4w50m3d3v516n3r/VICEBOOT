//! fx::line_crunch over 20 rows: lines 51 to 70 black, then rows 20 to 24 (letters U to Y) from line 71 on,
//! every 8 lines. A loop that took one cycle more or less than a line would leave the crunch's window of
//! 12 cycles within 12 rows. Row 25 would show what lies beyond the screen's 1000 characters: an fx::fld gap
//! from line 111 to the end of the screen hides it.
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

static TABLE: [Raster; 3] = [fx::line_crunch(51, 20), fx::fld(111, 137), copper::scroll_y(258, 3)];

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
