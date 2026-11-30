//! Expected-panic test: data pages are mapped no-execute, so jumping into data
//! must page-fault on the instruction fetch.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

kernel::test_entry!(test_main);

/// `ret` in a writable data page.
static mut CODE_IN_DATA: [u8; 16] = [0xC3; 16];

#[test_case]
fn executing_data_faults() {
    kernel::testing::expect_panic("PageFaultErrorCode(PROTECTION_VIOLATION | INSTRUCTION_FETCH)");
    // SAFETY: deliberately invalid; the fault is the point of the test.
    let f: extern "C" fn() = unsafe { core::mem::transmute(&raw const CODE_IN_DATA) };
    f();
    panic!("executing a data page did not fault");
}
