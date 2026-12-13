//! The VIC's modes, and which lines belong to the screen. The VIC itself is the witness: it
//! reports a collision where a sprite meets a dot of the foreground.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::{Control1, Control2, Mode, Sprites};
use c64_test::wait_frames;

const MODES: [Mode; 5] = [Mode::Text, Mode::MulticolorText, Mode::Bitmap, Mode::MulticolorBitmap, Mode::ExtendedColorText];

/// setVideoMode: from every mode to every other; the other bits stay.
fn registers() {
    let one = (vic::CONTROL1.read() & !Control1::RASTER8).bits();
    let two = vic::CONTROL2.read().bits();
    for with_interrupts in [false, true] {
        for from in MODES {
            for to in MODES {
                for m in [from, to] {
                    if with_interrupts { irq::set_mode(m) } else { vic::set_mode(m) }
                }
                assert_eq!((vic::CONTROL1.read() & !Control1::RASTER8).bits(), one | to.control1().bits());
                assert_eq!(vic::CONTROL2.read().bits(), two | to.control2().bits());
            }
        }
        vic::set_mode(Mode::Text);
    }
    assert!(one & 0x60 == 0 && two & Control2::MULTICOLOR.bits() == 0);
}

/// One layout for both: the characters lie in the middle of the bitmap, away from the sprite.
const LAYOUT: VideoLayout = VideoLayout::text(0xC000, 0xE800);
const PLACE: u16 = screen::cell(10, 10);
const SPRITE: u16 = 0xC400;

fn hit() -> bool {
    wait_frames(2);
    let _ = vic::SPRITE_BACKGROUND_COLLISION.read();
    wait_frames(2);
    vic::SPRITE_BACKGROUND_COLLISION.read().contains(Sprites::S0)
}

fn prepare(shape: &[u8; 63]) {
    mem::fill(0xE000, 8000, 0);
    mem::fill(LAYOUT.screen(), 1000, 0);
    LAYOUT.load_sprite(Sprite::S0, SPRITE, shape);
    vic::SPRITE_ENABLE.write(Sprites::S0);
    LAYOUT.apply();
}

fn finish() {
    vic::SPRITE_ENABLE.write(Sprites::empty());
    vic::set_mode(Mode::Text);
    VideoLayout::START.apply();
}

fn what_the_vic_draws() {
    prepare(&[0xFF; 63]);
    vic::set_sprite_pos(Sprite::S0, 24 + 80, 50 + 80);
    color_ram::write(PLACE, Color::LightGray); // 15: multicolour, if the mode allows it
    // Character 1 has dots of the pair 01, which is background for collisions; 65 is empty.
    mem::fill(LAYOUT.chars() + 8, 8, 0x55);
    let show = |character: u8, dots: u8| {
        mem::ram_write(LAYOUT.screen() + PLACE, character);
        mem::fill(0xE000 + 8 * PLACE, 8, dots);
        MODES.map(|m| {
            vic::set_mode(m);
            hit()
        })
    };
    // Text, MulticolorText, Bitmap, MulticolorBitmap, ExtendedColorText
    assert_eq!(show(0, 0), [false; 5]);
    assert_eq!(show(1, 0), [true, false, false, false, true]);
    // With four backgrounds there are only 64 characters: 65 is 1 again.
    assert_eq!(show(65, 0), [false, false, false, false, true]);
    assert_eq!(show(0, 0x55), [false, false, true, false, false]);
    assert_eq!(show(0, 0xAA), [false, false, true, true, false]);
    finish();
}

/// FIRST_LINE and LAST_LINE: a sprite with a single row of dots, on a screen full of them. It
/// appears one line below its Y position.
fn lines_of_the_screen() {
    let mut line = [0; 63];
    line[..3].fill(0xFF);
    prepare(&line);
    mem::fill(LAYOUT.chars(), 8, 0xFF);
    for (at, want) in [(vic::FIRST_LINE - 1, false), (vic::FIRST_LINE, true), (vic::LAST_LINE, true), (vic::LAST_LINE + 1, false)] {
        vic::set_sprite_pos(Sprite::S0, 100, at as u8 - 1);
        assert_eq!(hit(), want, "line {}", at);
    }
    finish();
}

c64_test::tests!(registers, what_the_vic_draws, lines_of_the_screen);
