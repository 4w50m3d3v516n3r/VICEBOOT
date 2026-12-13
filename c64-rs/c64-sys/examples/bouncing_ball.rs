// A sprite: a ball that bounces around the screen.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// A sprite has 21 rows of 24 dots.
static BALL: [u8; 63] = shape::sprite([
    "........................",
    ".........######.........",
    ".......##########.......",
    ".....##############.....",
    "....################....",
    "...#####..###########...",
    "...####....##########...",
    "..####.....###########..",
    "..####....############..",
    "..#####..#############..",
    "..####################..",
    "..####################..",
    "..####################..",
    "...##################...",
    "...##################...",
    "....################....",
    ".....##############.....",
    ".......##########.......",
    ".........######.........",
    "........................",
    "........................",
]);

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
