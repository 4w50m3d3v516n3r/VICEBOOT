//! VICEBOOT kernel. Phase 1: boots via Limine, reports what Limine handed over
//! (memory map, framebuffer, RSDP, modules), draws the test pattern, and holds.

#![no_std]
#![no_main]
// A misspelled constant in a `match` silently becomes a catch-all binding; make
// that a hard error (it happened once with MEMMAP_MAPPED_RESERVED).
#![deny(unreachable_patterns, non_snake_case)]
#![feature(custom_test_frameworks)]
#![test_runner(crate::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

mod boot;
mod exit;
mod fb;
mod port;
mod rsdp;
mod serial;
#[cfg(test)]
mod testing;

use core::panic::PanicInfo;

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    serial::init();
    kprintln!("VICEBOOT kernel {} starting", env!("CARGO_PKG_VERSION"));

    if let Err(e) = boot::report() {
        exit::fail(format_args!("{e}"));
    }

    draw_test_pattern_on_all_framebuffers();

    if cfg!(feature = "selftest-fail") {
        panic!("selftest-fail: deliberate failure to check the harness");
    }

    #[cfg(test)]
    test_main();

    exit::pass_and_hold()
}

fn draw_test_pattern_on_all_framebuffers() {
    let Some(r) = boot::FRAMEBUFFER.response() else { return };
    for (i, f) in r.framebuffers().iter().enumerate() {
        match fb::Fb::new(f) {
            Ok(fb) if fb.width >= testpattern::MIN_W && fb.height >= testpattern::MIN_H => {
                fb.draw_test_pattern();
                kprintln!("boot.fb{i}.pattern: drawn, {} readback mismatches", fb.verify_test_pattern());
            }
            Ok(fb) => kprintln!("boot.fb{i}.pattern: skipped, {}x{} too small", fb.width, fb.height),
            Err(e) => kprintln!("boot.fb{i}.pattern: unusable ({e})"),
        }
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    kprintln!();
    kprintln!("KERNEL PANIC: {}", info);
    exit::fail(format_args!("panic: {}", info.message()))
}

#[cfg(test)]
mod tests {
    use crate::{boot, fb};
    use limine::memmap::{MEMMAP_BOOTLOADER_RECLAIMABLE, MEMMAP_USABLE};

    // Boot-contract tests: they check what Limine actually handed over on this run.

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

    #[test_case]
    fn memmap_is_sorted_and_usable_regions_are_aligned_and_disjoint() {
        let e = boot::MEMMAP.response().expect("no memory map").entries();
        assert!(e.len() >= 3, "only {} entries", e.len());
        for w in e.windows(2) {
            assert!(w[0].base <= w[1].base, "not sorted at {:#x}", w[1].base);
        }
        let strict = |t| t == MEMMAP_USABLE || t == MEMMAP_BOOTLOADER_RECLAIMABLE;
        for (i, a) in e.iter().enumerate() {
            if !strict(a.type_) {
                continue;
            }
            assert!(a.base % 4096 == 0 && a.length % 4096 == 0 && a.length > 0, "unaligned at {:#x}", a.base);
            for (j, b) in e.iter().enumerate() {
                if i != j {
                    let disjoint = a.base + a.length <= b.base || b.base + b.length <= a.base;
                    assert!(disjoint, "{:#x} overlaps {:#x}", a.base, b.base);
                }
            }
        }
    }

    #[test_case]
    fn memmap_has_plausible_usable_ram() {
        // The test VMs get 256 MiB; anything below 64 MiB means a broken map.
        assert!(boot::usable_bytes() >= 64 << 20, "usable {} KiB", boot::usable_bytes() / 1024);
    }

    #[test_case]
    fn hhdm_offset_is_in_the_higher_half() {
        let off = boot::HHDM.response().expect("no HHDM").offset;
        assert!(off >= 0xffff_8000_0000_0000, "hhdm {off:#x}");
    }

    #[test_case]
    fn rsdp_is_valid() {
        let r = boot::RSDP.response().expect("no RSDP (QEMU/VirtualBox always have ACPI)");
        // SAFETY: base revision >= 4: RSDP is HHDM-mapped.
        let p = unsafe { crate::rsdp::parse(r.address as *const u8) }.expect("invalid RSDP");
        assert!(p.rsdt != 0 || p.xsdt.unwrap_or(0) != 0, "RSDP points to no table");
    }

    #[test_case]
    fn selftest_module_loaded_intact() {
        let m = boot::selftest_module().expect("selftest module missing");
        assert_eq!(m.cmdline(), testpattern::SELFTEST_MODULE_STRING);
        assert_eq!(boot::selftest_module_mismatches(m), Some(0), "length {}", m.data().len());
    }

    #[test_case]
    fn framebuffer_pattern_reads_back() {
        let r = boot::FRAMEBUFFER.response().expect("no framebuffer");
        let f = r.framebuffers().first().expect("framebuffer list empty");
        let fb = fb::Fb::new(f).expect("framebuffer unusable");
        fb.draw_test_pattern();
        assert_eq!(fb.verify_test_pattern(), 0);
    }
}
