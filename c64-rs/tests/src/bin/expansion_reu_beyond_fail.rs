//! Must fail in test 2: a region refuses a place beyond its end.
#![no_std]
#![no_main]

use c64::prelude::*;

fn inside() {
    let mut e = expansion::find().expect("an REU");
    let r = e.claim("small", 256).ok().expect("a page");
    r.write(255, &[1]);
}

fn beyond() {
    let mut e = expansion::find().expect("an REU");
    let r = e.claim("small", 256).ok().expect("a page");
    r.write(255, &[1, 2]);
    c64_test::log!("written\n");
}

c64_test::tests!(inside, beyond);
