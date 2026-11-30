//! Expected-panic test: a panic on an application processor must stop the other
//! CPUs (NMI), take over the log and show the panic screen.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

kernel::test_entry!(test_main);

#[test_case]
fn panic_on_an_application_processor() {
    assert!(kernel::percpu::count() >= 2, "needs at least 2 CPUs (QEMU runs with -smp 4)");
    kernel::testing::expect_panic("deliberate panic on CPU 1");
    kernel::smp::run_on(1, || panic!("deliberate panic on CPU 1"));
    panic!("run_on returned after the AP panicked");
}
