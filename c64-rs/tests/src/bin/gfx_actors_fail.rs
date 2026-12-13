//! Must fail in test 2: more shapes than there is room for.
#![no_std]
#![no_main]

use c64::prelude::*;

static SHAPES: [[u8; 63]; 33] = [[1; 63]; 33];

fn as_many_as_fit() {
    VideoLayout::START.apply(); // c64::main! does that for a program
    assert!(Shapes::load(&SHAPES[..32]).count() == 32);
}

fn one_more() {
    Shapes::load(&SHAPES[32..]);
}

c64_test::tests!(as_many_as_fit, one_more);
