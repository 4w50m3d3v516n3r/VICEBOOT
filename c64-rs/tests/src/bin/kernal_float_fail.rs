//! Positive control: test 2 must stop with Float's message for a division by zero. BASIC jumps
//! out of the middle of its routine then: the way back has to work.
#![no_std]
#![no_main]

use c64::prelude::*;

fn the_errors_come_back() {
    // As a result, not as a panic: text that is too big a number.
    for _ in 0..50 {
        assert!(Float::parse("1E99").is_none());
    }
    assert!(Float::ONE + 1 == Float::from(2));
}

fn division_by_zero() {
    let x = Float::ONE / core::hint::black_box(Float::ZERO);
    c64_test::log!("{x}");
}

c64_test::tests!(the_errors_come_back, division_by_zero);
