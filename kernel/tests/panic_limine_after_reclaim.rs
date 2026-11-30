//! Expected-panic test: after reclaim, touching a Limine response must panic
//! instead of reading memory that now belongs to someone else.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

kernel::test_entry!(test_main);

#[test_case]
fn limine_response_after_reclaim_panics() {
    assert!(kernel::boot::reclaimed());
    kernel::testing::expect_panic("Limine response used after bootloader memory was reclaimed");
    let n = kernel::boot::limine_memmap().len();
    panic!("read {n} memory map entries from reclaimed memory");
}
