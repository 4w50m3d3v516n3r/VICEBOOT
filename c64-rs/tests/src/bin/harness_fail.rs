//! Positive control for the runner: the second test fails, so VICE must
//! exit with 2 and the log must name the failure. (The runner expects
//! programs whose name ends in `_fail` to fail exactly like this.)
#![no_std]
#![no_main]

fn passes() {}

fn fails() {
    let x = core::hint::black_box(3u8);
    assert_eq!(x, 4, "deliberate failure");
}

fn never_runs() {
    panic!("a test after a failure ran");
}

c64_test::tests!(passes, fails, never_runs);
