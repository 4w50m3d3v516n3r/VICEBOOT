// A picture on the whole screen. Yours comes from a paint program:
//
//     static SUNSET: Picture = Picture::new(include_bytes!("sunset.koa"));
//
// This one has no file: the compiler paints it, dot by dot, while it translates the program.
#![no_std]
#![no_main]
#![allow(long_running_const_eval)] // the compiler has to calculate 32000 dots

use c64::prelude::*;

c64::main!(start);

static SUNSET: Picture = Picture::new(&paint());

fn start() {
    vic::BORDER.write(Color::Black);
    SUNSET.show();

    keyboard::wait_key();
    gfx::show_text();
    screen::clear();
    println!("Good night!");
}

// A Koala picture: 160 x 200 dots, and in each field of 4 x 8 dots three colours and black.
const HORIZON: i32 = 120;

const fn paint() -> [u8; 10003] {
    let mut file = [0; 10003];
    file[1] = 0x60; // such files begin with $00 $60
    let mut row = 0;
    while row < 25 {
        // The colours of this row of fields, from dark to bright, and one for the sun.
        let (first, second, sun) = match row {
            0..3 => (Color::Black, Color::Blue, Color::White),
            3..6 => (Color::Blue, Color::Purple, Color::White),
            6..9 => (Color::Purple, Color::LightRed, Color::Yellow),
            9..15 => (Color::LightRed, Color::Orange, Color::Yellow),
            15..18 => (Color::LightRed, Color::Purple, Color::Yellow),
            18..21 => (Color::Purple, Color::Blue, Color::Yellow),
            _ => (Color::Blue, Color::Black, Color::Orange),
        };
        let mut column = 0;
        while column < 40 {
            let field = row * 40 + column;
            let mut line = 0;
            while line < 8 {
                // Four dots are one byte, two bits for each.
                let mut byte = 0;
                let mut x = 0;
                while x < 4 {
                    byte = byte << 2 | dot((column * 4 + x) as i32, (row * 8 + line) as i32);
                    x += 1;
                }
                file[2 + field * 8 + line] = byte;
                line += 1;
            }
            file[8002 + field] = (first as u8) << 4 | second as u8; // for the dots 1 and 2
            file[9002 + field] = sun as u8; // for the dots 3
            column += 1;
        }
        row += 1;
    }
    file // the last byte is the background: 0, black
}

// Which of the four colours has the dot? 0 is black, 3 the sun.
const fn dot(x: i32, y: i32) -> u8 {
    // Hills in front of everything, two waves of different length, and islands at the horizon.
    let hills = 150 + wave(x + 20, 80) + wave(x, 34) / 3;
    let islands = HORIZON + 12 - wave(x + 60, 110);
    if y > hills || (y > HORIZON - 14 && y <= HORIZON && y > islands) {
        return 0;
    }
    // The sun, and its light on the water. A dot is twice as wide as high.
    let (dx, dy) = ((x - 100) * 2, y - HORIZON);
    if y <= HORIZON {
        if dx * dx + dy * dy < 34 * 34 {
            return 3;
        }
    } else if y % 3 == 1 && dx * dx < (30 + dy) * (30 + dy) && (x * 7 + y * 5) % 11 < 7 {
        return 3;
    }
    if y < 40 && (x * 31 + y * 17) % 211 == 0 {
        return 3; // a star
    }
    // Two colours mixed: more and more dots of the second one on the way down.
    let (top, height) = if y < 72 {
        (y / 24 * 24, 24)
    } else if y < 120 {
        (72, 48)
    } else {
        (y / 24 * 24, 24)
    };
    const PATTERN: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    if (y - top) * 16 / height > PATTERN[y as usize % 4][x as usize % 4] { 2 } else { 1 }
}

// Up and down again, 0 to 30, every `length` dots.
const fn wave(x: i32, length: i32) -> i32 {
    let place = x % length * 60 / length;
    if place < 30 { place } else { 60 - place }
}
