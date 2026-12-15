// Sprites where the C64 can't show any: balls fly through the border below the text and above it, from
// the left edge of the picture to the right one. The border's switch is turned off 50 times a second
// (fx::open_borders); between the text and the edges it stays, and so does the light blue there.
//
// Eight sprites, sixteen balls: a sprite's Y has 8 bits, and a PAL C64 has 312 lines. So after line
// 255 the VIC counts Y from 0 again, and a sprite with Y 10 is drawn twice: from line 11 on, above
// the text, and from line 267 on, below it.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// A ball of 16 dots, in the middle of the sprite's 24 x 21.
static BALL: [[u8; 63]; 1] = [{
    let rows: [u16; 16] = [
        0x07E0, 0x1FF8, 0x3FFC, 0x7FFE, 0x7FFE, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0x7FFE, 0x7FFE, 0x3FFC, 0x1FF8, 0x07E0,
    ];
    let mut s = [0; 63];
    let mut i = 0;
    while i < 16 {
        s[3 * (i + 2)] = (rows[i] >> 12) as u8;
        s[3 * (i + 2) + 1] = (rows[i] >> 4) as u8;
        s[3 * (i + 2) + 2] = (rows[i] << 4) as u8;
        i += 1;
    }
    s
}];

// Below the text for 60 lines, and around to the next picture's line 47: the border above it.
static TABLE: [Raster; 1] = [fx::open_borders(fx::MOST_SIDE_LINES)];

/// Where the sprite X begins again: one more than the last X of a PAL C64.
const WIDTH: u16 = 504;

fn start() {
    vic::BORDER.write(Color::LightBlue);
    // The open border shows the background, with a pattern in black from the last byte of the VIC's
    // memory: in black it doesn't show.
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::LightBlue);
    screen::clear();
    for _ in 0..11 {
        println!();
    }
    println!("         no borders below and above");
    let ball = Shapes::load(&BALL);
    // Each at its own height and speed.
    let colors = [Color::Yellow, Color::Orange, Color::LightRed, Color::White, Color::Cyan, Color::LightGreen, Color::Green, Color::LightGray];
    let heights: [u8; 8] = [0, 4, 8, 12, 16, 20, 24, 28];
    let speeds = [1, 2, 3, 4, 4, 3, 2, 1];
    let mut x: [u16; 8] = core::array::from_fn(|i| (i as u16 * 120) % WIDTH);
    for (i, s) in Sprite::ALL.into_iter().enumerate() {
        let _ = Actor::new(s, ball, colors[i]);
        vic::show_sprite(s);
    }
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {
        vic::wait_frames(1);
        for (i, s) in Sprite::ALL.into_iter().enumerate() {
            x[i] = (x[i] + speeds[i]) % WIDTH;
            vic::set_sprite_pos(s, x[i], heights[i]);
        }
    }
}
