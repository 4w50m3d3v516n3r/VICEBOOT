// DYSP, "Different Y Sprite Positions": eight balls that wave through the side borders. fx::open_sides
// opens the borders in a band of 160 lines: there the sprites show over the whole width of the picture,
// from the left edge to the right one, at any height, and the VIC begins no row of text. Each ball
// follows two waves to the side and one up and down, a little behind the one before it: a snake.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::Sprites;

c64::main!(start);

/// A ball in four colours (multicolor: dots twice as wide, 12 across): a white light at the upper left,
/// the sprite's own colour, a grey shadow at the lower right.
static BALL: [[u8; 63]; 1] = [{
    let mut s = [0u8; 63];
    let mut y = 0;
    while y < 21 {
        let mut x = 0;
        while x < 12 {
            // In half dots from the middle: 24 dots wide, 21 lines high.
            let (dx, dy) = (4 * x as i32 + 2 - 24, 2 * y as i32 + 1 - 21);
            if dx * dx + dy * dy <= 21 * 21 {
                let light = (dx + 8) * (dx + 8) + (dy + 8) * (dy + 8);
                let bits: u8 = if light < 7 * 7 {
                    0b01 // $D025: white
                } else if dx + dy > 13 {
                    0b11 // $D026: grey
                } else {
                    0b10 // the sprite's colour
                };
                s[3 * y + x / 4] |= bits << (6 - 2 * (x % 4));
            }
            x += 1;
        }
        y += 1;
    }
    s
}];

/// The band: lines 75 (where row 3 would begin) to 234. The rows go on below it, from line 236; for the
/// next picture the vertical scrolling is 3 again.
static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);

/// The waves: two to the side, their sum 8 to 340 (the screen is X 24 to 343), and one up and down, Y 75
/// to 213: a ball is drawn in the 21 lines below its Y, in the band.
static SIDE1: [u8; 256] = fx::sine(110, 106);
static SIDE2: [u8; 256] = fx::sine(64, 60);
static UP_DOWN: [u8; 256] = fx::sine(144, 69);

const COLORS: [Color; 8] =
    [Color::Red, Color::Orange, Color::Yellow, Color::LightGreen, Color::Cyan, Color::LightBlue, Color::Purple, Color::LightRed];

fn start() {
    vic::BORDER.write(Color::Blue);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    screen::set_text_color(Color::LightBlue);
    // Rows 0 to 2 above the band, rows 3 and 4 below it: the screen's other rows never come.
    println!();
    println!("   dysp: different y sprite positions");
    println!();
    println!(" eight sprites through the side borders"); // 39 characters: no line runs over
    print!("    a band of 160 lines without text");
    // The last byte of the VIC's memory, which it shows in the band: a 0 if it is free. Otherwise its dots are black
    // on black.
    fx::clean_gaps();
    let shapes = Shapes::load(&BALL);
    for (s, color) in Sprite::ALL.into_iter().zip(COLORS) {
        let mut ball = Actor::new(s, shapes, color);
        ball.set_multicolor(true);
        vic::show_sprite(s);
    }
    vic::SPRITE_MULTICOLOR0.write(Color::White);
    vic::SPRITE_MULTICOLOR1.write(Color::DarkGray);
    vic::SPRITE_PRIORITY.write(Sprites::empty());
    LIST.start();
    let mut t = 0u8;
    loop {
        // Below the band: the new places for the next picture.
        vic::wait_line(240);
        for (k, s) in Sprite::ALL.into_iter().enumerate() {
            let k = k as u8;
            let x = SIDE1[t.wrapping_mul(2).wrapping_add(k * 20) as usize] as u16
                + SIDE2[t.wrapping_mul(3).wrapping_add(k * 28) as usize] as u16;
            let y = UP_DOWN[t.wrapping_mul(3).wrapping_add(k * 24) as usize];
            vic::set_sprite_pos(s, x, y);
        }
        t = t.wrapping_add(1);
    }
}
