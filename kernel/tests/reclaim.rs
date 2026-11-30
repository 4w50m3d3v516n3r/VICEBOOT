//! Bootloader memory reclaim tests (ADR 0009). The decisive one takes every
//! free frame (including all reclaimed bootloader memory), overwrites it, and
//! checks that the kernel and its boot information are unaffected.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::vec::Vec;

use kernel::memory::{PAGE, hhdm, phys};
use kernel::{boot, fb, kprintln, percpu, smp};
use limine::memmap::MEMMAP_BOOTLOADER_RECLAIMABLE;

kernel::test_entry!(test_main);

#[test_case]
fn all_bootloader_reclaimable_memory_was_returned() {
    assert!(boot::reclaimed());
    let expected: u64 = boot::info()
        .memmap
        .iter()
        .filter(|e| e.kind == MEMMAP_BOOTLOADER_RECLAIMABLE)
        .map(|e| {
            let start = e.base.max(1 << 20).div_ceil(PAGE);
            let end = (e.base + e.length) / PAGE;
            end.saturating_sub(start)
        })
        .sum();
    assert!(expected > 0, "no bootloader-reclaimable memory in the map?");
    assert_eq!(phys::reclaimed_frames() as u64, expected);
    kprintln!("reclaim: {} KiB returned", expected * 4);
}

/// FNV-1a over everything in BootInfo the kernel relies on.
fn boot_info_hash() -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |b: &[u8]| {
        for &x in b {
            h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3);
        }
    };
    let i = boot::info();
    eat(i.cmdline.as_bytes());
    for e in &i.memmap {
        eat(&e.base.to_le_bytes());
        eat(&e.length.to_le_bytes());
        eat(&e.kind.to_le_bytes());
    }
    for f in &i.framebuffers {
        eat(&f.address.to_le_bytes());
        eat(&f.width.to_le_bytes());
        eat(&f.pitch.to_le_bytes());
    }
    for m in &i.modules {
        eat(m.path.as_bytes());
        eat(m.string.as_bytes());
        eat(m.data);
    }
    for s in &i.kernel_segments {
        eat(&s.vaddr.to_le_bytes());
        eat(&s.memsz.to_le_bytes());
    }
    if let Some((n, v)) = &i.loader {
        eat(n.as_bytes());
        eat(v.as_bytes());
    }
    h
}

#[test_case]
fn overwriting_every_free_frame_harms_nothing() {
    let before = boot_info_hash();
    let (_, free_before) = phys::stats();
    // Take every free frame (this includes all reclaimed bootloader memory) and scribble on it.
    let mut frames = Vec::with_capacity(free_before);
    while let Some(f) = phys::alloc() {
        frames.push(f);
    }
    assert_eq!(frames.len(), free_before);
    for &f in &frames {
        // SAFETY: frame owned by this test, HHDM-mapped.
        unsafe { core::ptr::write_bytes((f + hhdm()) as *mut u8, 0xA5, PAGE as usize) };
    }
    kprintln!("reclaim: overwrote {} free frames ({} MiB)", frames.len(), frames.len() * 4 / 1024);

    // The kernel still works: boot info intact, every CPU answers, the selftest
    // module and the framebuffer are unaffected.
    assert_eq!(boot_info_hash(), before, "BootInfo changed: something still lived in freed memory");
    for i in 0..percpu::count() {
        assert_eq!(smp::run_on(i, move || percpu::current().index), i);
    }
    let m = boot::selftest_module().expect("selftest module");
    assert_eq!(boot::selftest_module_mismatches(m), Some(0));
    let fbuf = fb::FB.get().expect("framebuffer");
    fbuf.draw_test_pattern();
    assert_eq!(fbuf.verify_test_pattern(), 0);

    for f in frames {
        phys::free(f);
    }
    assert_eq!(phys::stats().1, free_before);
}
