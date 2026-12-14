//! Must fail in test 2: a tune for an address where the program is.
#![no_std]
#![no_main]

use c64::prelude::*;

fn at_a000() {
    static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
    static TUNE: SidTune = SidTune::from_prg(&FILE);
    TUNE.play();
}

fn at_1000() {
    static FILE: [u8; 6] = [0x00, 0x10, 0x60, 0, 0, 0x60];
    static TUNE: SidTune = SidTune::from_prg(&FILE);
    TUNE.play();
}

c64_test::tests!(at_a000, at_1000);
