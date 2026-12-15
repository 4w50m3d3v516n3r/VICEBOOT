// 32 balls on 8 sprites. The VIC has 8 sprites, and draws each one on 21 lines; below them it can draw it
// again, somewhere else, if somebody has changed its place in time. fx::Multiplexer does that 50 times a
// second: it sorts the balls from top to bottom and gives each one to the sprite that has just finished
// the ball 8 places above it. Where too many meet, it leaves the lowest out for a picture: you see them
// flicker there.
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

static TABLE: [Raster; 1] = [fx::multiplexer(256)];

/// A ball: where it is and where it goes, in dots per picture.
struct Ball {
    x: i16,
    y: i16,
    dx: i16,
    dy: i16,
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::Gray);
    screen::clear();
    println!("        32 balls on 8 sprites");
    let ball = Shapes::load(&BALL);
    let mut sprites = fx::Multiplexer::new();
    let colors = [Color::Yellow, Color::Orange, Color::LightRed, Color::White, Color::Cyan, Color::LightGreen, Color::LightBlue, Color::Purple];
    // A circle of balls, each with its own way out.
    let mut balls: [Ball; 32] = core::array::from_fn(|i| Ball {
        x: 148 + [0, 38, 70, 92, 100, 92, 70, 38][i % 8] * if i % 16 < 8 { 1 } else { -1 } / (1 + i as i16 / 16),
        y: 90 + [-100, -92, -70, -38, 0, 38, 70, 92][i % 8] / (1 + i as i16 / 16),
        dx: [1, 2, -1, -2][i % 4],
        dy: [2, -1, 1, -2][(i / 4) % 4],
    });
    for n in 0..32u8 {
        sprites.set_shape(n, ball, 0);
        sprites.set_color(n, colors[n as usize % 8]);
    }
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
    loop {
        for (n, b) in balls.iter_mut().enumerate() {
            sprites.move_to(n as u8, b.x, b.y);
            (b.x, b.y) = (b.x + b.dx, b.y + b.dy);
            if !(0..=296).contains(&b.x) {
                b.dx = -b.dx;
            }
            if !(8..=180).contains(&b.y) {
                b.dy = -b.dy;
            }
        }
        sprites.show();
        vic::wait_frames(1);
    }
}
