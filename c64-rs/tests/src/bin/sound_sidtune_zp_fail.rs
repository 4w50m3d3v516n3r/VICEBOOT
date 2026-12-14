//! Must fail in test 2: a tune that uses the program's zero page. The program survives it.
#![no_std]
#![no_main]

use c64::prelude::*;

static TUNE: SidTune = SidTune::new(include_bytes!("../../tunes/test.sid"));

fn a_good_one() {
    TUNE.play_song(1);
}

fn a_bad_one() {
    TUNE.play_song(3);
}

c64_test::tests!(a_good_one, a_bad_one);
