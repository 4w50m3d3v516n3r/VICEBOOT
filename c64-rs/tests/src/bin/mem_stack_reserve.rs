//! c64-mem: what a program keeps for its stack. 1 KB ([`STACK_RESERVE`]) unless `c64::main!(start, stack_reserve = ..)`
//! says otherwise; that macro calls `set_stack_reserve` before the program begins, as this test does by hand. `claim`
//! and `free_low` follow it. (The macro itself runs in `acceptance/shop`; `cargo c64 build`'s check of it is tested in
//! cargo-c64's `report.rs`.)
#![no_std]
#![no_main]

use c64_mem::*;

fn one_kb_unless_told() {
    assert_eq!(stack_reserve(), STACK_RESERVE);
    let free = free_low();
    assert_eq!(free, stack_top() - STACK_RESERVE - program_end());

    set_stack_reserve(768);
    assert_eq!(stack_reserve(), 768);
    assert_eq!(free_low(), free + 256, "claim gets what the stack doesn't keep");
    // All of it, up to 768 bytes below the stack's top, and not one byte more.
    assert_eq!(try_claim(free_low() + 1), None);
    let all = claim(free_low());
    assert_eq!(all.region().end(), (stack_top() - 768) as u32);
    assert_eq!(free_low(), 0);
}

c64_test::tests!(one_kb_unless_told);
