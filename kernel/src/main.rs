//! VICEBOOT kernel. Phase 0: boots via Limine, prints a boot report on serial,
//! and exits through `isa-debug-exit` (QEMU) or halts (everywhere else).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(crate::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

mod boot;
mod exit;
mod port;
mod serial;
#[cfg(test)]
mod testing;

use core::panic::PanicInfo;

use exit::{Outcome, finish};

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    serial::init();
    kprintln!("VICEBOOT kernel {} starting", env!("CARGO_PKG_VERSION"));

    if let Err(e) = boot::report() {
        finish(Outcome::Fail, format_args!("{e}"));
    }

    if cfg!(feature = "selftest-fail") {
        panic!("selftest-fail: deliberate failure to check the harness");
    }

    #[cfg(test)]
    test_main();

    finish(Outcome::Pass, format_args!(""))
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kprintln!();
    kprintln!("KERNEL PANIC: {}", info);
    finish(Outcome::Fail, format_args!("panic: {}", info.message()))
}

#[cfg(test)]
mod tests {
    use crate::boot;

    // Boot-contract tests: they check what Limine actually handed us on this run.

    #[test_case]
    fn limine_base_revision_6_supported() {
        assert!(boot::BASE_REVISION.is_supported());
    }

    #[test_case]
    fn bootloader_identifies_as_limine_12() {
        let r = boot::BOOTLOADER.response().expect("no bootloader-info response");
        assert_eq!(r.name(), "Limine");
        assert!(r.version().starts_with("12."), "version {}", r.version());
    }

    #[test_case]
    fn firmware_type_is_bios_or_uefi64() {
        let fw = boot::firmware_name();
        assert!(fw == "bios" || fw == "uefi", "firmware {fw}");
    }
}
