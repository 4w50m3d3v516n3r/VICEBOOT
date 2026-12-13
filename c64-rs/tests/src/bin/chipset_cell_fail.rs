//! Must fail in test 2: `screen::cell` stops for a place outside of the screen.
#![no_std]
#![no_main]

use c64::prelude::*;

fn the_last_one() {
    assert_eq!(screen::cell(core::hint::black_box(39), 24), 999);
}

fn the_one_behind() {
    c64_test::log!("{}\n", screen::cell(core::hint::black_box(40), 24));
}

c64_test::tests!(the_last_one, the_one_behind);
