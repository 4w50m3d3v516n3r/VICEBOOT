//! c64: breakpoint() without a debugger: nothing happens, and it takes the 12 cycles that
//! its documentation promises. With one: the cases `c64rs-debug-*` of xtask.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::sys::cia::{CIA2, ControlA, ControlB};
use c64_test::log;

/// CPU cycles of `f`, and a few more.
#[inline(always)]
fn cycles(f: impl FnOnce()) -> u16 {
    CIA2.set_timer_a(0xFFFF);
    CIA2.control_b().write(ControlB::empty());
    CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
    f();
    CIA2.control_a().write(ControlA::empty());
    0xFFFF - CIA2.timer_a()
}

fn twelve_cycles() {
    // No bad lines and sprites: below the picture. No interrupts.
    // Five calls and one: after any call the compiler loads its registers again.
    let (five, one) = mem::without_irqs(|| {
        vic::wait_line(255);
        (cycles(|| { breakpoint(); breakpoint(); breakpoint(); breakpoint(); breakpoint() }), cycles(breakpoint))
    });
    log!("5 calls: {} cycles, 1: {}\n", five, one);
    assert_eq!(five - one, 4 * 12);
}

c64_test::tests!(twelve_cycles);
