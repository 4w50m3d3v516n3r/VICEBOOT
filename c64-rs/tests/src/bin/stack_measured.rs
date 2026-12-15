//! How deep the stack gets, measured, against what `cargo c64 build` finds in the program before it runs
//! (cargo-c64/src/stack.rs). Three functions, each with a large array of its own, call each other; the deepest of them is
//! called through a function pointer, as the tests themselves are. `tests_small!(stack = ..)` measures the stack and logs
//! "stack used"; xtask compares that with the analysis of this program: never more, and not much less.
#![no_std]
#![no_main]

use core::ptr::{read_volatile, write_volatile};

/// Fills a frame's array, so that the compiler has to keep it, and gives a sum of it back.
#[inline(always)]
fn fill(a: &mut [u8], seed: u8) -> u16 {
    let mut sum = 0u16;
    for (i, b) in a.iter_mut().enumerate() {
        // SAFETY: a byte of the array.
        unsafe { write_volatile(b, seed.wrapping_add(i as u8)) };
    }
    for b in a.iter() {
        // SAFETY: as above.
        sum = sum.wrapping_add(unsafe { read_volatile(b) } as u16);
    }
    sum
}

#[inline(never)]
fn first(then: fn(u8) -> u16) -> u16 {
    let mut a = [0u8; 300];
    let s = fill(&mut a, 1);
    s.wrapping_add(second(then)).wrapping_add(a[usize::from(s as u8) % 300] as u16)
}

#[inline(never)]
fn second(then: fn(u8) -> u16) -> u16 {
    let mut a = [0u8; 400];
    let s = fill(&mut a, 2);
    s.wrapping_add(then(s as u8)).wrapping_add(a[usize::from(s as u8) % 400] as u16)
}

#[inline(never)]
fn third(seed: u8) -> u16 {
    let mut a = [0u8; 500];
    fill(&mut a, seed)
}

/// The pointer comes from memory the compiler can't see into, so the call can't become a direct one.
static mut THEN: fn(u8) -> u16 = third;

fn deep() {
    // SAFETY: single-threaded.
    let then = unsafe { read_volatile(core::ptr::addr_of!(THEN)) };
    // 300 * (1 + 2 + .. 300) and so on, as u16: only that it ran.
    let sum = first(then);
    assert!(sum != 0, "the arrays were never filled");
}

c64_test::tests_small!(stack = 1400; deep);
