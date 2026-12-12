// A sprite: a ball that bounces around the screen.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// 21 rows of 3 bytes: every 1 is a dot. You can see the ball in it.
#[rustfmt::skip]
static BALL: [u8; 63] = [
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b01111110, 0b00000000,
    0b00000001, 0b11111111, 0b10000000,
    0b00000111, 0b11111111, 0b11100000,
    0b00001111, 0b11111111, 0b11110000,
    0b00011111, 0b00111111, 0b11111000,
    0b00011110, 0b00011111, 0b11111000,
    0b00111100, 0b00011111, 0b11111100,
    0b00111100, 0b00111111, 0b11111100,
    0b00111110, 0b01111111, 0b11111100,
    0b00111111, 0b11111111, 0b11111100,
    0b00111111, 0b11111111, 0b11111100,
    0b00111111, 0b11111111, 0b11111100,
    0b00011111, 0b11111111, 0b11111000,
    0b00011111, 0b11111111, 0b11111000,
    0b00001111, 0b11111111, 0b11110000,
    0b00000111, 0b11111111, 0b11100000,
    0b00000001, 0b11111111, 0b10000000,
    0b00000000, 0b01111110, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
    0b00000000, 0b00000000, 0b00000000,
];

fn start() {
    vic::BORDER.write(Color::DarkGray);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();

    // 0x0340 is free memory where the VIC can see it.
    VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &BALL);
    vic::set_sprite_color(Sprite::S0, Color::Yellow);

    let (mut x, mut y) = (100u16, 80u8);
    let (mut right, mut down) = (true, true);
    vic::set_sprite_pos(Sprite::S0, x, y);
    vic::show_sprite(Sprite::S0);

    loop {
        vic::wait_frames(1);
        vic::set_sprite_pos(Sprite::S0, x, y);

        // The next position. At the edges of the screen, turn around.
        x = if right { x + 2 } else { x - 2 };
        y = if down { y + 1 } else { y - 1 };
        if x <= 24 || x >= 320 {
            right = !right;
        }
        if y <= 50 || y >= 229 {
            down = !down;
        }
    }
}
