//! Must fail in test 2: a pen that a hires picture doesn't have.
#![no_std]
#![no_main]

use c64::prelude::*;

fn off_the_picture() {
    // No mistake, there is just nothing to see.
    Canvas::hires(Color::White, Color::Black).line(-100, -100, 400, 300);
}

fn wrong_pen() {
    Canvas::hires(Color::White, Color::Black).set_pen(Pen::Draw2);
}

c64_test::tests!(off_the_picture, wrong_pen);
