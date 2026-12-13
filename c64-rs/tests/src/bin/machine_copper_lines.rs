//! c64::copper: does every change come between its two lines, also after hundreds of pictures, while
//! the KERNAL and a main program with instructions of all lengths work? 20 changes at the smallest
//! distance, in all 16 positions to the bad lines that 8 and 9 lines in turn can give, and a wave with
//! another scrolling in every line.
//!
//! The first and the last character of every row is a thin vertical line, and the scrolling puts it at
//! one of two places. Two sprites, one at each edge of the screen, have dots at the other place. If a
//! change comes too early, they meet at the right edge, if it comes too late at the left one.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::Sprites;
use c64_test::wait_frames;

const BOTH: Sprites = Sprites::S0.union(Sprites::S1);

const fn place(i: u16) -> u16 {
    28 + 8 * i + i / 2
}
const fn swing(i: usize) -> Raster {
    copper::scroll_x(place(i as u16), if i % 2 == 0 { 0 } else { 4 })
}
static SWINGS: Copper<20> = {
    let mut l = [swing(0); 20];
    let mut i = 0;
    while i < 20 {
        l[i] = swing(i);
        i += 1;
    }
    Copper::new(l)
};

/// An entry alone: the interrupt comes at any moment of the main program's instructions. (Entries that
/// follow closely are worked through in one go, with the same cycles each time.) Two lines before it is
/// a bad line, where the routine reads the timer just before the VIC takes the processor.
static ALONE: Copper<2> = Copper::new([copper::scroll_x(77, 4), copper::scroll_x(200, 0)]);

/// 0 and 4 without a pattern that fits the 8 lines of a row.
static WAVE: [u8; 66] = {
    let mut w = [0; 66];
    let mut i = 0;
    while i < 66 {
        w[i] = if i % 3 == 0 || i % 5 == 1 { 4 } else { 0 };
        i += 1;
    }
    w
};
static WAVES: Copper<1> = Copper::new([copper::wave(61, &WAVE)]);

fn prepare() {
    screen::clear();
    for row in 0..25 {
        for column in [0, 39] {
            mem::ram_write(0x0400 + row * 40 + column, 101); // a thin line at the left
            color_ram::write(row * 40 + column, Color::White);
        }
    }
    vic::SPRITE_ENABLE.write(BOTH);
}

/// Puts the sprites on the 21 lines from `top` on, with dots where `dots` says (0 or 4, 1: none).
fn watch(top: u16, dots: impl Fn(u16) -> u8) {
    let mut shape = [0; 63];
    for i in 0..21 {
        let d = dots(top + i);
        shape[3 * i as usize] = if d == 1 { 0 } else { 0x80 >> d };
    }
    VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &shape);
    VideoLayout::START.load_sprite(Sprite::S1, 0x0340, &shape);
    vic::set_sprite_pos(Sprite::S0, 24, (top - 1) as u8);
    vic::set_sprite_pos(Sprite::S1, 24 + 39 * 8, (top - 1) as u8);
    wait_frames(2);
}

/// The sprites that met something in `pictures` pictures.
fn met(pictures: u8) -> Sprites {
    let _ = vic::SPRITE_BACKGROUND_COLLISION.read();
    let mut n = 1u16;
    for _ in 0..pictures {
        while vic::raster_line() < 250 {
            n = n.wrapping_mul(5).wrapping_add(1);
        }
        while vic::raster_line() >= 250 {
            n = n.wrapping_mul(5).wrapping_add(1);
        }
    }
    core::hint::black_box(n);
    vic::SPRITE_BACKGROUND_COLLISION.read() & BOTH
}

fn a_change_alone() {
    prepare();
    ALONE.start();
    watch(76, |l| if l == 76 { 4 } else if l == 77 { 0 } else { 1 });
    assert_eq!(met(60), Sprites::empty());
    watch(76, |l| if l == 76 { 0 } else if l == 77 { 4 } else { 1 });
    assert_eq!(met(1), BOTH);
    ALONE.stop();
}

fn single_changes() {
    prepare();
    SWINGS.start();
    for i in 3..20 {
        let line = place(i);
        let (old, new) = if i % 2 == 0 { (4, 0) } else { (0, 4) };
        // Only the two lines next to the change count.
        watch(line - 1, |l| if l == line - 1 { new } else if l == line { old } else { 1 });
        assert_eq!(met(16), Sprites::empty(), "the change in line {} comes early or late", line);
        watch(line - 1, |l| if l == line - 1 { old } else if l == line { new } else { 1 });
        assert_eq!(met(1), BOTH); // control: where the lines are, they do meet
    }
    SWINGS.stop();
}

/// With one sprite at a time: the VIC takes the time for two from the line after a bad one, which has
/// none to spare.
fn wave() {
    prepare();
    vic::set_scroll_x(4); // what the wave must bring back
    WAVES.start();
    let expected = |l: u16| if (61..127).contains(&l) { WAVE[l as usize - 61] } else { 4 };
    for sprite in [Sprites::S0, Sprites::S1] {
        vic::SPRITE_ENABLE.write(sprite);
        for top in [59, 80, 101, 110, 122] {
            watch(top, |l| 4 - expected(l));
            assert_eq!(met(20), Sprites::empty(), "a line from {} on is early or late", top);
            watch(top, expected);
            assert_eq!(met(1), sprite);
        }
    }
    WAVES.stop();
    vic::SPRITE_ENABLE.write(Sprites::empty());
}

c64_test::tests!(a_change_alone, single_changes, wave);
