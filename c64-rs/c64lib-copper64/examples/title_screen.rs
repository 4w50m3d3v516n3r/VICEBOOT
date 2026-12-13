// A title screen: a picture of single dots above, text below. Three entries in a copper list do it.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::Mode;

c64::main!(start);

// The picture: its colours and its dots. The text stays where it always is, at $0400.
const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);

// The picture has 15 rows, the text gets the other ten.
const ROWS: u16 = 15;
static LIST: Copper<3> = Copper::new([
    copper::mode(30, Mode::Bitmap, PICTURE),
    copper::mode(vic::FIRST_LINE + 8 * ROWS, Mode::Text, VideoLayout::START),
    copper::border_and_background(vic::FIRST_LINE + 8 * ROWS + 8, Color::Black, Color::Blue),
]);

// A town at night. How many rows high are the houses?
static HOUSES: [u8; 40] = [
    2, 2, 5, 5, 5, 3, 3, 8, 8, 8, 8, 4, 4, 4, 6, 6, 1, 1, 10, 10, 10, 10, 5, 5, 3, 3, 3, 7, 7, 7, 2, 2, 9, 9, 9, 4, 4, 6, 6, 6,
];
static WALL: [u8; 8] = shape::character([
    "########",
    "#..##..#",
    "#..##..#",
    "########",
    "########",
    "#..##..#",
    "#..##..#",
    "########",
]);
static STAR: [u8; 8] = shape::character([
    "........",
    "...#....",
    "..###...",
    "...#....",
    "........",
    "........",
    "........",
    "........",
]);

// A picture has 40 x 25 places like the text, with 8 bytes of dots each.
fn put(column: u16, row: u16, dots: &[u8; 8], dot_color: Color, background: Color) {
    let place = row * 40 + column;
    mem::ram_copy_in(PICTURE.chars() + 8 * place, dots);
    mem::ram_write(PICTURE.screen() + place, (dot_color as u8) << 4 | background as u8);
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    mem::fill(PICTURE.chars(), 8000, 0);
    mem::fill(PICTURE.screen(), 1000, 0);
    for column in 0..40 {
        let height = HOUSES[column as usize] as u16;
        for row in 0..ROWS {
            if row >= ROWS - height {
                // Some windows are lit.
                let lit = (column * 7 + row * 5) % 11 < 3;
                put(column, row, &WALL, Color::DarkGray, if lit { Color::Yellow } else { Color::Black });
            } else if (column * 5 + row * 11) % 17 == 0 {
                put(column, row, &STAR, Color::White, Color::Black);
            }
        }
    }

    screen::set_text_color(Color::White);
    screen::clear();
    screen::move_to(12, 17);
    print!("N I G H T T O W N");
    screen::set_text_color(Color::LightBlue);
    screen::move_to(6, 20);
    print!("Press fire on the joystick");
    LIST.start();

    while !joystick::port2().fire() {}
    LIST.stop();
    irq::set_mode(Mode::Text);
    VideoLayout::START.apply();
}
