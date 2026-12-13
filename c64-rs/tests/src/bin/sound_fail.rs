//! Must fail in test 2: louder than the SID can.
#![no_std]
#![no_main]

use c64::prelude::*;

fn as_loud_as_possible() {
    sound::set_volume(15);
}

fn louder() {
    sound::set_volume(16);
}

c64_test::tests!(as_loud_as_possible, louder);
