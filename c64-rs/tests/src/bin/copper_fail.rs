//! Must fail in test 2: an entry that comes too close to the one after it.
#![no_std]
#![no_main]

use c64::prelude::*;

static LIST: Copper<2> = Copper::new([copper::border(60, Color::Red), copper::border(100, Color::Black)]);

fn as_close_as_possible() {
    LIST.start();
    LIST.set(0, copper::border(92, Color::Red));
    LIST.set(1, copper::border(340 - 60, Color::Black)); // 248 lines apart: 262 - 8 and less are fine
    LIST.set(1, copper::border(100, Color::Black));
}

fn too_close() {
    LIST.set(0, copper::border(93, Color::Red));
    c64_test::log!("accepted\n");
}

c64_test::tests!(as_close_as_possible, too_close);
