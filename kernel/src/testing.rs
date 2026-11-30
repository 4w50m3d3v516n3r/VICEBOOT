//! In-kernel test framework (`#![custom_test_frameworks]`).
//!
//! `cargo test` builds a kernel image whose entry point runs every `#[test_case]`
//! and then reports through `exit::finish`. A panicking test fails the whole run:
//! the panic handler prints `VICEBOOT-RESULT: FAIL` and exits with code 35.

use crate::exit::{Outcome, finish};
use crate::{kprint, kprintln};

pub trait Testable {
    fn run(&self);
}

impl<T: Fn()> Testable for T {
    fn run(&self) {
        kprint!("test {} ... ", core::any::type_name::<T>());
        self();
        kprintln!("ok");
    }
}

pub fn run_tests(tests: &[&dyn Testable]) {
    kprintln!("running {} tests", tests.len());
    for t in tests {
        t.run();
    }
    kprintln!("test result: ok. {} passed", tests.len());
    finish(Outcome::Pass, format_args!(""));
}
