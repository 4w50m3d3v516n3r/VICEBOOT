//! Expected-panic test: kernel code is mapped read-only, so writing to it must
//! page-fault with a protection violation.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

kernel::test_entry!(test_main);

#[inline(never)]
fn some_kernel_code() -> u32 {
    core::hint::black_box(0x64)
}

#[test_case]
fn writing_kernel_code_faults() {
    kernel::testing::expect_panic("PageFaultErrorCode(PROTECTION_VIOLATION | CAUSED_BY_WRITE)");
    assert_eq!(some_kernel_code(), 0x64);
    let target = some_kernel_code as *const () as *mut u8;
    // SAFETY: deliberately invalid; the fault is the point of the test.
    unsafe { target.write_volatile(0xCC) };
    panic!("write to kernel text at {target:p} did not fault");
}
