//! Single colours at the smallest distance, in every position to the bad lines: each stripe must be
//! straight at all four edges. The KERNAL works meanwhile, and the main program, too.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

use Color::*;

const fn stripe(n: u16) -> Raster {
    // 8 and 9 lines in turn: after 16 stripes every distance to a bad line was there.
    let (a, b) = match n % 4 {
        0 => (Red, Cyan),
        1 => (Blue, Yellow),
        2 => (Green, Purple),
        _ => (White, Black),
    };
    copper::border_and_background(18 + 8 * n + n / 2, a, b)
}

static LIST: Copper<28> = {
    let mut l = [stripe(0); 28];
    let mut i = 0;
    while i < 28 {
        // The last three: only one register each.
        let at = 18 + 8 * i + i / 2;
        l[i as usize] = match i {
            25 => copper::border(at, Orange),
            26 => copper::background(at, Orange),
            27 => copper::border(at, Black),
            _ => stripe(i),
        };
        i += 1;
    }
    Copper::new(l)
};

fn start() {
    screen::clear();
    LIST.start();
    let mut n = 0u16;
    loop {
        n = n.wrapping_mul(5).wrapping_add(1);
        core::hint::black_box(n);
    }
}
