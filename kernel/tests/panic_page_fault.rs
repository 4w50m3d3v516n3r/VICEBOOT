//! Expected-panic test: a page fault must reach our handler, name the faulting
//! address (CR2), and end on the panic screen.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

kernel::test_entry!(test_main);

/// Canonical lower-half address. Limine maps nothing in the lower half for base revision ≥ 1.
const UNMAPPED: u64 = 0x0000_dead_b000;

#[test_case]
fn page_fault_reports_cr2_and_shows_panic_screen() {
    kernel::testing::expect_panic("PAGE FAULT at 0xdeadb000");
    // SAFETY: deliberately invalid; the fault is the point of the test.
    let v = unsafe { (UNMAPPED as *const u64).read_volatile() };
    panic!("read from unmapped memory returned {v:#x} instead of faulting");
}
