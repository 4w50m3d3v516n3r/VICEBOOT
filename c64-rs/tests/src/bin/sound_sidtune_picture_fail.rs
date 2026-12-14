//! Must fail in test 2: a picture where a tune is.
#![no_std]
#![no_main]

use c64::prelude::*;

fn a_picture_elsewhere() {
    static TUNE: SidTune = SidTune::new(include_bytes!("../../tunes/test.sid"));
    TUNE.play_song(1);
    Canvas::hires(Color::White, Color::Black).line(0, 0, 100, 100);
}

fn a_picture_there() {
    Canvas::hires(Color::White, Color::Black).double(gfx::SECOND_PLACE);
}

c64_test::tests!(a_picture_elsewhere, a_picture_there);
