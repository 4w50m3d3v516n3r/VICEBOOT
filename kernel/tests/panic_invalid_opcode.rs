//! Expected-panic test: `ud2` must raise #UD, reach our handler and end on the panic screen.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

kernel::test_entry!(test_main);

#[test_case]
fn invalid_opcode_shows_panic_screen() {
    kernel::testing::expect_panic("CPU EXCEPTION: INVALID OPCODE");
    // SAFETY: deliberately raises #UD.
    unsafe { core::arch::asm!("ud2") };
    panic!("ud2 did not fault");
}
