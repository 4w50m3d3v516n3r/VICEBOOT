//! What c64::sound::SidTune asks before it takes its memory: is a picture there?
#![no_std]
#![no_main]

use c64::prelude::*;

/// A tune at $A000 doesn't get into a picture there, whether one sees it or not.
fn pictures_come_first() {
    let mut canvas = Canvas::hires(Color::White, Color::Black);
    assert!(!mem::keep(0xC300, 127) && !mem::keep(0xC3FF, 1));
    canvas.double(gfx::SECOND_PLACE);
    for _ in 0..2 {
        canvas.flip();
        assert!(!mem::keep(0xA000, 127) && !mem::keep(0xBF00, 127) && !mem::keep(0x8F80, 127) && !mem::keep(0xC300, 127));
        assert!(!mem::is_kept(0xA000, 1) && !mem::is_kept(0xC300, 1));
        // Between them there is room, but only looking changes nothing.
        assert!(!mem::is_claimed(0x8000, 100));
    }
    gfx::show_text();
    // Now nobody needs it.
    assert!(mem::keep(0xA000, 127) && mem::is_kept(0xA000, 127));
    screen::clear();
}

c64_test::tests!(pictures_come_first);
