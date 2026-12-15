// A world of 64 x 64 characters, four times the screen, glides by in every direction, smoothly, and
// the screen is never copied. fx::agsp lets the screen begin at any of its 1024 characters: a step of
// one character to the side moves the start by 1, a step of one row by 40. Only the characters that
// come in at the edges are written: 22 for a step to the side, 40 for a step up or down, and their
// colours. The fine scrolling ($D016 sideways, fx::agsp's `fine` up and down) moves the rest by
// pixels; 38 columns and 24 rows hide the edges that are being written.
//
// The VSP inside fx::agsp can corrupt memory on some C64s (docs/effects/vsp.md): the world's bytes at
// $xx07, $xx0F, ... would be the first to suffer. A demo takes that risk; a game that must keep its
// data protects them.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const SIZE: usize = 64;
/// Rows on the screen: the first at line 75 to 82, the border begins at 247; row 21 begins at 243 to
/// 250 and is seen with `fine` 0 to 3.
const ROWS: u16 = 22;
const COLS: u16 = 40;

static LIST: Copper<1> = Copper::new([fx::agsp(0, 0)]);

/// The world: a character and its colour per place, rooms of 16 x 8 with walls and balls.
static mut WORLD: [u8; SIZE * SIZE] = [0; SIZE * SIZE];
static mut PAINT: [u8; SIZE * SIZE] = [0; SIZE * SIZE];

const ROOMS: [Color; 8] = [
    Color::Red, Color::Cyan, Color::Purple, Color::Green, Color::Blue, Color::Yellow, Color::Orange, Color::LightBlue,
];

fn build() {
    for y in 0..SIZE {
        for x in 0..SIZE {
            let room = (x / 16 + y / 8 * 3) % 8;
            let (code, color) = if x % 16 == 0 || y % 8 == 0 {
                (0xA0, ROOMS[room]) // a wall: a reversed space, all colour
            } else if x % 4 == 2 && y % 4 == 2 {
                (0x51, Color::White) // a ball
            } else if (x + y) % 4 == 0 {
                (0x2E, ROOMS[room]) // a dot on the floor
            } else {
                (0x20, Color::Black)
            };
            // SAFETY: only this program uses the world, and no interrupt.
            unsafe {
                WORLD[y * SIZE + x] = code;
                PAINT[y * SIZE + x] = color as u8;
            }
        }
    }
}

/// Puts the world's place (x, y) into the screen's character `at` (0 to 1023, the colour RAM alike).
fn put(at: u16, x: u16, y: u16) {
    let i = (y as usize % SIZE) * SIZE + x as usize % SIZE;
    let at = at as usize & 1023;
    // SAFETY: the screen's and the colour RAM's 1024 bytes; the world as above.
    unsafe {
        ((0x0400 + at) as *mut u8).write_volatile(WORLD[i]);
        ((0xD800 + at) as *mut u8).write_volatile(PAINT[i]);
    }
}

/// A sine of sorts, from two parabolas: -240 to 240 for an angle of 0 to 1023.
fn wave(a: u16) -> i16 {
    let x = (a & 511) as u32;
    let p = ((x * (512 - x) * 15) >> 12) as i16;
    if a & 512 == 0 { p } else { -p }
}

/// Where the camera is in picture t: in pixels, the world being 512 x 512. It moves 4 pixels a picture
/// at most: one character is the most the loop can follow.
fn camera(t: u16) -> (u16, u16) {
    let x = 256 + wave(t);
    let y = 256 + wave(t.wrapping_mul(2).wrapping_add(256));
    (x as u16 & 511, y as u16 & 511)
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    VideoLayout::text(0x0400, 0x1000).apply(); // the characters with graphics: the ball is among them
    vic::CONTROL2.modify(|c| c - vic::Control2::COLS40);
    irq::modify_control1(|c| c - vic::Control1::ROWS25);
    build();
    let mut t = 0u16;
    let (cx, cy) = camera(t);
    let (mut x, mut y) = (cx / 8, cy / 8);
    let mut at = 0u16;
    for r in 0..ROWS {
        for c in 0..COLS {
            put(at + 40 * r + c, x + c, y + r);
        }
    }
    LIST.set(0, fx::agsp(at, 7 - (cy & 7) as u8));
    vic::set_scroll_x(7 - (cx & 7) as u8);
    LIST.start();
    loop {
        vic::wait_line(247);
        t = t.wrapping_add(1);
        let (cx, cy) = camera(t);
        // At most one character in each direction from one picture to the next.
        match (cx / 8).wrapping_sub(x) & 63 {
            1 => {
                at = (at + 1) & 1023;
                x = (x + 1) & 63;
                for r in 0..ROWS {
                    put(at + 40 * r + COLS - 1, x + COLS - 1, y + r);
                }
            }
            63 => {
                at = at.wrapping_sub(1) & 1023;
                x = x.wrapping_sub(1) & 63;
                for r in 0..ROWS {
                    put(at + 40 * r, x, y + r);
                }
            }
            0 => {}
            _ => unreachable!("the camera moves one character at most"),
        }
        match (cy / 8).wrapping_sub(y) & 63 {
            1 => {
                at = (at + 40) & 1023;
                y = (y + 1) & 63;
                for c in 0..COLS {
                    put(at + 40 * (ROWS - 1) + c, x + c, y + ROWS - 1);
                }
            }
            63 => {
                at = at.wrapping_sub(40) & 1023;
                y = y.wrapping_sub(1) & 63;
                for c in 0..COLS {
                    put(at + c, x + c, y);
                }
            }
            0 => {}
            _ => unreachable!("the camera moves one character at most"),
        }
        LIST.set(0, fx::agsp(at, 7 - (cy & 7) as u8));
        vic::set_scroll_x(7 - (cx & 7) as u8);
    }
}
