//! Boot-contract tests: what Limine actually handed over on this run (Phase 0/1).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

use kernel::{boot, fb};
use limine::memmap::{MEMMAP_BOOTLOADER_RECLAIMABLE, MEMMAP_USABLE};

fn info() -> &'static boot::BootInfo {
    boot::info()
}

kernel::test_entry!(test_main);

#[test_case]
fn limine_base_revision_6_supported() {
    assert!(info().base_revision_supported);
    assert_eq!(info().base_revision_actual, Some(6));
}

#[test_case]
fn bootloader_identifies_as_limine_12() {
    let (name, version) = info().loader.as_ref().expect("no bootloader-info response");
    assert_eq!(name, "Limine");
    assert!(version.starts_with("12."), "version {version}");
}

#[test_case]
fn firmware_type_is_bios_or_uefi64() {
    let fw = boot::firmware_name();
    assert!(fw == "bios" || fw == "uefi", "firmware {fw}");
}

#[test_case]
fn memmap_is_sorted_and_usable_regions_are_aligned_and_disjoint() {
    let e = &info().memmap;
    assert!(e.len() >= 3, "only {} entries", e.len());
    for w in e.windows(2) {
        assert!(w[0].base <= w[1].base, "not sorted at {:#x}", w[1].base);
    }
    let strict = |t| t == MEMMAP_USABLE || t == MEMMAP_BOOTLOADER_RECLAIMABLE;
    for (i, a) in e.iter().enumerate() {
        if !strict(a.kind) {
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
    let off = info().hhdm;
    assert!(off >= 0xffff_8000_0000_0000, "hhdm {off:#x}");
}

#[test_case]
fn rsdp_is_valid() {
    let r = info().rsdp.expect("no RSDP (QEMU/VirtualBox always have ACPI)");
    // SAFETY: base revision >= 4: RSDP is HHDM-mapped.
    let p = unsafe { kernel::rsdp::parse(r as *const u8) }.expect("invalid RSDP");
    assert!(p.rsdt != 0 || p.xsdt.unwrap_or(0) != 0, "RSDP points to no table");
}

#[test_case]
fn selftest_module_loaded_intact() {
    let m = boot::selftest_module().expect("selftest module missing");
    assert_eq!(m.string, testpattern::SELFTEST_MODULE_STRING);
    assert_eq!(boot::selftest_module_mismatches(m), Some(0), "length {}", m.data.len());
}

#[test_case]
fn framebuffer_pattern_reads_back() {
    let fb = fb::FB.get().expect("no usable framebuffer");
    fb.draw_test_pattern();
    assert_eq!(fb.verify_test_pattern(), 0);
}

#[test_case]
fn cmdline_parsing() {
    // The test images boot without a command line.
    assert!(!boot::cmdline_has("debug"));
}
