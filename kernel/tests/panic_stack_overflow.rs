//! Expected-panic test: unbounded recursion runs into the guard page below the
//! kernel stack. The page fault can't be delivered on the dead stack, so the CPU
//! raises a double fault, which runs on its IST stack and shows the panic screen.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

kernel::test_entry!(test_main);

#[inline(never)]
#[allow(unconditional_recursion)] // the point of the test
fn recurse(depth: u64) -> u64 {
    // A frame-sized buffer that the optimiser can't remove, and no tail call.
    let buf = [depth; 64];
    let v = core::hint::black_box(&buf)[(depth % 64) as usize];
    recurse(depth + 1) + v
}

#[test_case]
fn stack_overflow_ends_in_double_fault() {
    kernel::testing::expect_panic("CPU EXCEPTION: DOUBLE FAULT");
    let r = recurse(0);
    panic!("recursion returned {r}");
}
