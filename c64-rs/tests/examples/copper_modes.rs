//! Modes, memory and scrolling change in the first line of a row (a bad line), without an empty row
//! between them; and a wave through five rows.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::Mode;

c64::main!(start);

const ROW: u16 = 8;
const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
const CAPITALS: VideoLayout = VideoLayout::text(0x0400, 0x1000);
static WAVE: [u8; 40] = {
    let one = [3, 4, 5, 6, 7, 7, 7, 6, 5, 4, 3, 2, 1, 0, 0, 0, 1, 2];
    let mut l = [0; 40];
    let mut i = 0;
    while i < 40 {
        l[i] = one[i % 18];
        i += 1;
    }
    l
};

static LIST: Copper<8> = Copper::new([
    copper::mode(30, Mode::Bitmap, PICTURE),
    copper::mode(51 + 4 * ROW, Mode::Text, VideoLayout::START),
    copper::memory(51 + 6 * ROW, CAPITALS),
    copper::mode(51 + 8 * ROW, Mode::ExtendedColorText, VideoLayout::START),
    copper::mode(51 + 10 * ROW, Mode::MulticolorText, VideoLayout::START),
    copper::mode(51 + 12 * ROW, Mode::Text, VideoLayout::START),
    copper::wave(51 + 14 * ROW, &WAVE),
    copper::scroll_x(51 + 21 * ROW, 4),
]);
/// The same, and the scrolling goes back.
static MORE: Copper<9> = Copper::new([
    copper::mode(30, Mode::Bitmap, PICTURE),
    copper::mode(51 + 4 * ROW, Mode::Text, VideoLayout::START),
    copper::memory(51 + 6 * ROW, CAPITALS),
    copper::mode(51 + 8 * ROW, Mode::ExtendedColorText, VideoLayout::START),
    copper::mode(51 + 10 * ROW, Mode::MulticolorText, VideoLayout::START),
    copper::mode(51 + 12 * ROW, Mode::Text, VideoLayout::START),
    copper::wave(51 + 14 * ROW, &WAVE),
    copper::scroll_x(51 + 21 * ROW, 4),
    copper::scroll_x(51 + 23 * ROW, 0),
]);

fn start() {
    vic::BORDER.write(Color::DarkGray);
    vic::BACKGROUND0.write(Color::Black);
    vic::BACKGROUND1.write(Color::Red);
    vic::BACKGROUND2.write(Color::Blue);
    vic::BACKGROUND3.write(Color::Purple);
    for row in 0..24 {
        // From 8 on the multicolour mode draws a character its way.
        screen::set_text_color(if row == 11 { Color::LightGreen } else { Color::Yellow });
        screen::move_to(0, row);
        print!("Row {row:2} ABCDEFGHIJKLM nopqrstuvwxyz 01234");
    }
    mem::fill(PICTURE.screen(), 1000, 0x10); // white dots on black
    for line in 0..40 {
        mem::fill(PICTURE.chars() + line * 8, 8, 0b1111_0000); // columns
        mem::fill(PICTURE.chars() + 960 + line * 8, 8, line as u8); // the last of the four rows
    }
    LIST.start();
    vic::wait_frames(5);
    MORE.start();
    let mut n = 0u16;
    loop {
        n = n.wrapping_mul(5).wrapping_add(1);
        core::hint::black_box(n);
    }
}
