//! In-kernel test framework (`#![custom_test_frameworks]`).
//!
//! Every file in `kernel/tests/` is its own test binary (one per subsystem). It
//! uses `kernel::test_entry!` and `#![test_runner(kernel::testing::run_tests)]`.
//! `xtask test qemu` boots each one under BIOS and UEFI.
//!
//! A panicking test fails the run, unless the test announced that exact panic
//! with `expect_panic`. Then the panic handler checks that the panic screen was
//! really drawn and reports PASS. That is how exception paths are tested. Only one
//! expected panic per binary is possible (the run ends there).

use core::fmt::{self, Write};

use spin::Mutex;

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
    if HOLD_AFTER_TESTS.load(core::sync::atomic::Ordering::SeqCst) {
        crate::exit::pass_and_hold();
    }
    crate::exit::pass_and_exit();
}

static HOLD_AFTER_TESTS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// After all tests passed, keep the screen as it is (PASS + HOLD) instead of
/// leaving QEMU, so the harness can take a screenshot and check it.
pub fn hold_screen_after_tests() {
    HOLD_AFTER_TESTS.store(true, core::sync::atomic::Ordering::SeqCst);
}

static EXPECTED_PANIC: Mutex<Option<&'static str>> = Mutex::new(None);

/// The next panic is expected and must contain `substring` in its message.
pub fn expect_panic(substring: &'static str) {
    *EXPECTED_PANIC.lock() = Some(substring);
}

/// Called by the panic handler.
pub(crate) fn panic_was_expected(message: &str) -> Option<bool> {
    let g = EXPECTED_PANIC.try_lock()?;
    g.map(|s| message.contains(s))
}

/// Fixed-size formatting buffer (no heap needed); truncates silently.
pub struct FmtBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> FmtBuf<N> {
    pub const fn new() -> Self {
        FmtBuf { buf: [0; N], len: 0 }
    }
    pub fn as_str(&self) -> &str {
        // Only whole UTF-8 sequences are ever copied in (see write_str).
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl<const N: usize> Default for FmtBuf<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Write for FmtBuf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut end = s.len().min(N - self.len);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        self.buf[self.len..self.len + end].copy_from_slice(&s.as_bytes()[..end]);
        self.len += end;
        Ok(())
    }
}
