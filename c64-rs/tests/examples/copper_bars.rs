//! A colour for every line, through the border, the screen and the border again; a background bar that
//! ends in a bad line, and one that ends below one, at the smallest distance.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

use Color::*;

static LONG: [Color; 140] = {
    let some = [White, Red, Cyan, Purple, Yellow, Blue, Black];
    let mut l = [Black; 140];
    let mut i = 0;
    while i < 140 {
        l[i] = some[i % 7];
        i += 1;
    }
    l
};

static LIST: Copper<5> = Copper::new([
    copper::bar(24, &LONG),                  // to line 163
    copper::background_bar(175, &FOUR), // 179 is a bad line
    copper::background_bar(190, &SIX), // 195, the last one, is bad
    copper::background_bar(211, &ONE), // a bad line alone
    copper::bar(223, &MANY),                 // to the end of the screen and on
]);
const fn some<const N: usize>() -> [Color; N] {
    let mut l = [Red; N];
    let mut i = 0;
    while i < N {
        l[i] = if i % 2 == 0 { Yellow } else { Blue };
        i += 1;
    }
    l
}
static ONE: [Color; 1] = some();
static FOUR: [Color; 4] = some();
static SIX: [Color; 6] = some();
static MANY: [Color; 35] = some();

fn start() {
    vic::BORDER.write(Green);
    vic::BACKGROUND0.write(DarkGray);
    screen::clear();
    LIST.start();
    let mut n = 0u16;
    loop {
        n = n.wrapping_mul(5).wrapping_add(1);
        core::hint::black_box(n);
    }
}
