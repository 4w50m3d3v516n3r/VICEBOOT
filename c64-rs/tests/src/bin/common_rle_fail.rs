//! Must fail in test 2: `rle::unpack` stops if the target is too small.
#![no_std]
#![no_main]

use c64::prelude::*;

static TEN: &[u8] = rle::pack!(b"##########");

fn it_fits() {
    assert_eq!(rle::unpack(TEN, &mut [0; 10]), 10);
}

fn it_does_not() {
    rle::unpack(TEN, &mut [0; 9]);
    c64_test::log!("written\n");
}

c64_test::tests!(it_fits, it_does_not);
