//! Must fail in test 2: a file that isn't a picture.
#![no_std]
#![no_main]

use c64::prelude::*;

fn a_picture() {
    static EMPTY: Picture = Picture::new(&[0; 10003]);
    assert!(EMPTY.format() == c64::gfx::Format::Koala);
}

fn not_a_picture() {
    let file = core::hint::black_box(&[0u8; 100]);
    Picture::new(file).show();
}

c64_test::tests!(a_picture, not_a_picture);
