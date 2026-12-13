//! c64::gfx::Actor and Shapes: what the VIC's registers get, where the shapes lie, and `touches` against
//! the VIC's own collision register.
#![no_std]
#![no_main]

use c64::gfx::{PLACE, TEXT_PLACE};
use c64::prelude::*;
use c64::vic::Sprites;

static TWO: [[u8; 63]; 2] = [[0x11; 63], [0x22; 63]];

fn shape_at(n: u16) -> [u8; 63] {
    let mut s = [0; 63];
    mem::ram_copy_out(0xD000 + 64 * n, &mut s);
    s
}

/// Loading shapes moves the text, and nobody sees it.
fn the_text_moves() {
    let before = [0u16, 1, 500, 999].map(|at| mem::ram_read(0x0400 + at));
    assert!(VideoLayout::current() == VideoLayout::START);
    let shapes = Shapes::load(&TWO);
    assert!(shapes.count() == 2 && VideoLayout::current() == TEXT_PLACE);
    assert!([0u16, 1, 500, 999].map(|at| mem::ram_read(0xC000 + at)) == before);
    assert!(shape_at(0) == TWO[0] && shape_at(1) == TWO[1]);
    // The characters look as always: A has the code 1 in small letters and $41 as a capital.
    let mut a = [0; 8];
    mem::ram_copy_out(0xD800 + 8 * 0x41, &mut a);
    assert!(a == [0x18, 0x3C, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00]);
    // The next ones lie behind them.
    static FILE: [u8; 2 + 64] = {
        let mut f = [0x77; 66];
        (f[0], f[1], f[65]) = (0, 0x20, 0);
        f
    };
    let third = Shapes::from_file(&FILE);
    let actor = Actor::new(Sprite::S5, third, Color::Red);
    assert!(shape_at(2) == [0x77; 63] && mem::ram_read(0xC3F8 + 5) == 64 + 2 && actor.frame() == 0);
    Shapes::free_all();
}

fn places() {
    let mut a = Actor::new(Sprite::S2, Shapes::load(&TWO), Color::Cyan);
    let on = || vic::SPRITE_ENABLE.read().contains(Sprites::S2);
    assert!(!on() && !a.is_shown() && vic::SPRITE_COLOR.get(Sprite::S2).read() == Color::Cyan);
    a.move_to(0, 0);
    assert!(!on());
    a.show();
    assert!(on() && a.is_shown());
    // (x, y), and the VIC's numbers for it; None: it is off.
    for (x, y, there) in [
        (0, 0, Some((24, 50))), (231, 0, Some((255, 50))), (232, 0, Some((256, 50))), (296, 179, Some((320, 229))), (319, 199, Some((343, 249))),
        (-23, -20, Some((1, 30))), (-24, 0, None), (320, 0, None), (0, -21, None), (0, 200, None), (i16::MAX, i16::MIN, None), (100, 100, Some((124, 150))),
    ] {
        a.move_to(x, y);
        assert!(a.x() == x && a.y() == y);
        match there {
            Some((vx, vy)) => assert!(on() && vic::sprite_x(Sprite::S2) == vx && vic::SPRITE_Y.get(Sprite::S2).read() == vy, "{} {}", x, y),
            None => assert!(!on(), "{} {}", x, y),
        }
    }
    a.move_by(-3, 4);
    assert!(a.x() == 97 && a.y() == 104);
    a.hide();
    a.move_by(1, 1);
    assert!(!on() && !a.is_shown());
    a.show_at(5, 6);
    assert!(on() && vic::sprite_x(Sprite::S2) == 29);
    a.hide();
}

fn frames_and_switches() {
    Shapes::free_all();
    let shapes = Shapes::load(&TWO);
    let pointer = || mem::ram_read(0xC3F8 + 7) - 64;
    vic::SPRITE_EXPAND_X.write(Sprites::all());
    let mut a = Actor::new(Sprite::S7, shapes, Color::White);
    assert!(vic::SPRITE_EXPAND_X.read() == Sprites::all() - Sprites::S7);
    vic::SPRITE_EXPAND_X.write(Sprites::empty());
    assert!(pointer() == 0);
    a.next_frame();
    assert!(pointer() == 1 && a.frame() == 1);
    a.next_frame();
    assert!(pointer() == 0);
    a.set_frame(1);
    a.set_shapes(Shapes::load(&TWO));
    assert!(pointer() == 2 && a.frame() == 0);
    a.set_multicolor(true);
    a.set_behind(true);
    a.set_color(Color::LightRed);
    assert!(vic::SPRITE_MULTICOLOR.read() == Sprites::S7 && vic::SPRITE_PRIORITY.read() == Sprites::S7 && vic::SPRITE_COLOR.get(Sprite::S7).read() == Color::LightRed);
    a.set_multicolor(false);
    a.set_behind(false);
    assert!(vic::SPRITE_MULTICOLOR.read().is_empty() && vic::SPRITE_PRIORITY.read().is_empty());
}

/// On a canvas: the same screen memory, and room for 64.
fn with_a_picture() {
    Shapes::free_all();
    static MANY: [[u8; 63]; 64] = [[0x99; 63]; 64];
    let _canvas = Canvas::hires(Color::White, Color::Black);
    let shapes = Shapes::load(&MANY);
    let mut a = Actor::new(Sprite::S0, shapes, Color::White);
    a.set_frame(63);
    assert!(VideoLayout::current() == PLACE && mem::ram_read(0xC3F8) == 127 && shape_at(63) == MANY[63]);
    Shapes::free_all();
    c64::gfx::show_text();
}

/// All kinds of positions: the VIC sees dots of two sprites at one place, or it doesn't, and `touches` must say the same.
fn touching() {
    static FORMS: [[u8; 63]; 4] = [
        // One dot at the left upper corner; one at the right lower one; a thin slope; a ring.
        { let mut s = [0; 63]; s[0] = 0x80; s },
        { let mut s = [0; 63]; s[62] = 0x01; s },
        {
            let mut s = [0; 63];
            let mut i = 0;
            while i < 21 {
                s[3 * i + i / 8] = 0x80 >> (i % 8);
                i += 1;
            }
            s
        },
        shape::sprite([
            "........................", "........######..........", "......##......##........", ".....#..........#.......", "....#............#......",
            "...#..............#.....", "...#..............#.....", "..#................#....", "..#................#....", "..#................#....",
            "..#................#....", "..#................#....", "..#................#....", "...#..............#.....", "...#..............#.....",
            "....#............#......", ".....#..........#.......", "......##......##........", "........######..........", "........................",
            "........................",
        ]),
    ];
    let shapes = Shapes::load(&FORMS);
    let (mut a, mut b) = (Actor::new(Sprite::S1, shapes, Color::White), Actor::new(Sprite::S6, shapes, Color::Red));
    let (mut hits, mut tries) = (0, 0);
    let mut random = 0xACE1u16;
    for i in 0..400 {
        random = if random & 1 != 0 { (random >> 1) ^ 0xB400 } else { random >> 1 };
        let (dx, dy) = ((random & 31) as i16 - 16, (random >> 5 & 31) as i16 - 16);
        // The corners exactly, and some far too far away.
        let (dx, dy) = match i {
            0 => (23, 20),
            1 => (-23, -20),
            2 => (24, 20),
            3 => (23, 21),
            4 => (0, 0),
            5 => (0, 21),
            6 => (200, 0),
            7 => (8, 8),
            _ => (dx, dy),
        };
        let (fa, fb) = if i < 4 { (1 - (i & 1) as u8 * (i < 2) as u8, (i & 1) as u8 * (i < 2) as u8) } else { ((random >> 10 & 3) as u8, (random >> 12 & 3) as u8) };
        a.set_multicolor(i % 5 == 1 && i > 7);
        b.set_multicolor(i % 3 == 1 && i > 7);
        a.set_frame(fa);
        b.set_frame(fb);
        vic::wait_line(251);
        a.show_at(60, 60);
        b.show_at(60 + dx, 60 + dy);
        let _ = vic::SPRITE_SPRITE_COLLISION.read();
        vic::wait_line(251);
        let seen = vic::SPRITE_SPRITE_COLLISION.read().contains(Sprites::S1 | Sprites::S6);
        let (said, back) = (a.touches(&b), b.touches(&a));
        assert!(said == seen && back == seen, "{}: shapes {} {} at {} {}: VIC {}, touches {} {}", i, fa, fb, dx, dy, seen, said, back);
        hits += seen as u16;
        tries += 1;
    }
    c64_test::log!("{} of {} touch ... ", hits, tries);
    assert!(hits > 40 && hits < 360);
    b.show_at(60, 60);
    b.set_frame(a.frame());
    assert!(a.touches(&b));
    b.hide();
    assert!(!a.touches(&b) && !b.touches(&a));
    a.hide();
}

c64_test::tests!(the_text_moves, places, frames_and_switches, with_a_picture, touching);
