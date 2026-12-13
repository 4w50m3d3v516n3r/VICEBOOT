// A picture above, text below: two modes on one screen.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// Both halves are in the 16 KB from $C000 on: the dots of the picture from $E000 to $EFFF, and
// the characters for the text right behind them. The processor sees the KERNAL there, but the
// graphics chip sees the memory below it.
const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
const TEXT: VideoLayout = VideoLayout::text(0xC000, 0xF000);

// The C64 calls these two functions in every frame.
extern "C" fn picture() {
    irq::set_mode(vic::Mode::Bitmap);
    PICTURE.apply();
}

extern "C" fn text() {
    irq::set_mode(vic::Mode::Text);
    TEXT.apply();
}

// The picture has rows 0 to 10, the text begins in row 12. Row 11 is empty: time for the
// change. It takes 5 lines until the C64 is in our function, so we ask for it earlier.
const ROWS: u16 = 11;
static TABLE: [Raster; 2] = [Raster::new(20, picture), Raster::new(vic::FIRST_LINE + ROWS * 8 - 5, text)];

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    vic::CONTROL1.modify(|c| c - vic::Control1::DISPLAY_ON); // dark while we draw

    mem::copy_char_rom(mem::CharSet::LowerUpper, TEXT.chars());
    TEXT.apply();
    screen::set_text_color(Color::White);
    screen::clear();
    screen::move_to(0, 13);
    println!("Above: 320 x 88 dots, each on its own.");
    println!("Below: text, as you know it.");

    // Lines from the middle of the top to all places at the bottom. We draw them into an array
    // of our own and copy it when it is ready.
    let dots = mem::claim(ROWS * 320).into_slice(0);
    for end in (0..320i16).step_by(8) {
        // x counts in 64ths of a dot.
        let mut x = 160 * 64;
        for y in 0..ROWS * 8 {
            plot(dots, x as u16 / 64, y);
            x += (end - 160) * 64 / 88;
        }
    }
    mem::ram_copy_in(0xE000, dots);
    mem::fill(0xE000 + ROWS * 320, 320, 0);

    // The colours of the picture are where the characters of a text are: one byte for each
    // field of 8 x 8 dots, 16 * colour + background.
    let rainbow = [Color::Red, Color::Orange, Color::Yellow, Color::LightGreen, Color::Cyan, Color::LightBlue];
    for row in 0..ROWS as u8 {
        let color = rainbow[row as usize / 2];
        mem::fill(PICTURE.screen() + screen::cell(0, row), 40, color as u8 * 16);
    }

    irq::set_rasters(&TABLE);
    irq::modify_control1(|c| c | vic::Control1::DISPLAY_ON);
    loop {}
}

// Eight dots are one byte, eight bytes below each other one field, 40 fields one row.
fn plot(dots: &mut [u8], x: u16, y: u16) {
    let place = y / 8 * 320 + (x & !7) + y % 8;
    dots[place as usize] |= 0x80 >> (x % 8);
}
