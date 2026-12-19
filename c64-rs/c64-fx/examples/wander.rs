// A world of 64 x 64 characters, four times the screen, glides by in every direction, smoothly, and
// the screen is never copied. fx::agsp lets the screen begin at any of its 1024 characters: a step of
// one character to the side moves the start by 1, a step of one row by 40. Only the characters that
// come in at the edges are written: 22 for a step to the side, 40 for a step up or down, and their
// colours. The fine scrolling ($D016 sideways, fx::agsp's `fine` up and down) moves the rest by
// pixels; 38 columns and 24 rows hide the edges that are being written.
//
// The VSP inside fx::agsp can corrupt memory on some C64s (docs/sdk/en/effects/vsp.md): the world's bytes at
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

/// Copies `n` places of the world's row `y`, from column `x` on, into the screen from its character
/// `at` on (0 to 1023, wrapping round), the colours alike. A piece at a time, as long as neither the
/// world's row nor the screen wraps: then the loop is a plain copy, about 30 cycles a place.
fn put_row(at: u16, x: u16, y: u16, n: u16) {
    let (mut at, mut x, mut left) = (at & 1023, x & 63, n);
    let row = (y as usize % SIZE) * SIZE;
    while left > 0 {
        let k = left.min(SIZE as u16 - x).min(1024 - at);
        // SAFETY: the screen's and the colour RAM's 1024 bytes and one row of the world (k fits both);
        // only this program uses the world, and no interrupt.
        unsafe {
            let chars = (&raw const WORLD as *const u8).add(row + x as usize);
            let paint = (&raw const PAINT as *const u8).add(row + x as usize);
            let screen = (0x0400 + at) as *mut u8;
            let colors = (0xD800 + at) as *mut u8;
            for i in 0..k as usize {
                screen.add(i).write_volatile(*chars.add(i));
                colors.add(i).write_volatile(*paint.add(i));
            }
        }
        at = (at + k) & 1023;
        x = (x + k) & 63;
        left -= k;
    }
}

/// Copies the world's column `x`, from row `y` on, into the screen's column that begins at its
/// character `at`: one place in each of the screen's 22 rows. Both move on by adding, 40 on the
/// screen and 64 in the world, without a multiplication.
fn put_column(at: u16, x: u16, y: u16) {
    let mut at = at & 1023;
    let mut i = (y & 63) << 6 | x & 63;
    let world = &raw const WORLD as *const u8;
    let paint = &raw const PAINT as *const u8;
    for _ in 0..ROWS {
        // SAFETY: as in put_row; i stays below 4096.
        unsafe {
            let screen = (0x0400 + at) as *mut u8;
            screen.write_volatile(*world.add(i as usize));
            screen.add(0xD400).write_volatile(*paint.add(i as usize));
        }
        at = (at + 40) & 1023;
        i = (i + 64) & 4095;
    }
}

/// Half a sine of sorts, a parabola: 0 to 240 and back for 0 to 511, worked out by the compiler. A
/// table, because the multiplication in 32 bits took 1,000 cycles each time.
static HILL: [u8; 512] = {
    let mut t = [0u8; 512];
    let mut x = 0;
    while x < 512 {
        t[x] = ((x as u32 * (512 - x as u32) * 15) >> 12) as u8;
        x += 1;
    }
    t
};

/// A sine of sorts, from two parabolas: -240 to 240 for an angle of 0 to 1023.
fn wave(a: u16) -> i16 {
    let p = HILL[a as usize & 511] as i16;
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
        put_row(at + 40 * r, x, y + r, COLS);
    }
    LIST.set(0, fx::agsp(at, 7 - (cy & 7) as u8));
    vic::set_scroll_x(7 - (cx & 7) as u8);
    LIST.start();
    loop {
        t = t.wrapping_add(1);
        let (cx, cy) = camera(t);
        // At most one character in each direction from one picture to the next.
        let (right, left) = match (cx / 8).wrapping_sub(x) & 63 {
            0 => (false, false),
            1 => (true, false),
            63 => (false, true),
            _ => unreachable!("the camera moves one character at most"),
        };
        let (down, up) = match (cy / 8).wrapping_sub(y) & 63 {
            0 => (false, false),
            1 => (true, false),
            63 => (false, true),
            _ => unreachable!("the camera moves one character at most"),
        };
        if right {
            (at, x) = ((at + 1) & 1023, (x + 1) & 63);
        } else if left {
            (at, x) = (at.wrapping_sub(1) & 1023, x.wrapping_sub(1) & 63);
        }
        if down {
            (at, y) = ((at + 40) & 1023, (y + 1) & 63);
        } else if up {
            (at, y) = (at.wrapping_sub(40) & 1023, y.wrapping_sub(1) & 63);
        }
        // What the next picture shows new at its left, top or bottom lies where the picture on the
        // screen shows nothing: its column 39, which 38 columns hide, and the 144 characters below its
        // 22 rows. So it is written now. A new right column (in the next picture's column 39) would lie
        // in this picture's column 0, of which 38 columns still show 1 to 8 pixels: it comes later.
        let cols = if right { COLS - 1 } else { COLS };
        if left {
            put_column(at, x, y);
        }
        if down {
            put_row(at + 40 * (ROWS - 1), x, y + ROWS - 1, cols);
        } else if up {
            put_row(at, x, y, cols);
        }
        // The picture is over: the start, the fine scrolling down and the one sideways change together,
        // before the next picture begins. Changed in a picture, they would show it torn (the first
        // version: its loop ran into the next picture whenever a row and a column came in).
        let entry = fx::agsp(at, 7 - (cy & 7) as u8);
        vic::wait_line(250);
        LIST.set(0, entry);
        vic::set_scroll_x(7 - (cx & 7) as u8);
        if right {
            put_column(at + COLS - 1, x + COLS - 1, y);
        }
    }
}
