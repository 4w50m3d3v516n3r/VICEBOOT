//! Memory management tests (Phase 2b): frames, page tables, MMIO, heap, stacks.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use kernel::memory::paging::{self, FLAGS_UC};
use kernel::memory::{PAGE, heap, hhdm, phys, stack};
use kernel::{boot, fb};
use limine::memmap::MEMMAP_USABLE;
use x86_64::registers::control::Cr3;
use x86_64::registers::model_specific::Msr;
use x86_64::structures::paging::PageTableFlags as F;

kernel::test_entry!(test_main);

#[test_case]
fn our_page_tables_are_active() {
    assert_eq!(Cr3::read().0.start_address().as_u64(), paging::pml4_phys());
}

#[test_case]
fn frames_are_aligned_distinct_usable_and_reusable() {
    let (_, free_before) = phys::stats();
    let mut frames = Vec::new();
    for i in 0..200u64 {
        let f = phys::alloc().expect("out of frames");
        assert!(f % PAGE == 0 && f >= 1 << 20, "bad frame {f:#x}");
        // Write through the HHDM and read back: the frame is real, writable RAM.
        let p = (f + hhdm()) as *mut u64;
        // SAFETY: freshly allocated frame, HHDM-mapped.
        unsafe {
            p.write_volatile(0xC64_0000 + i);
            assert_eq!(p.read_volatile(), 0xC64_0000 + i);
        }
        frames.push(f);
    }
    let mut sorted = frames.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), frames.len(), "a frame was handed out twice");
    assert_eq!(phys::stats().1, free_before - 200);
    for f in frames {
        phys::free(f);
    }
    assert_eq!(phys::stats().1, free_before);
}

#[test_case]
fn contiguous_dma_allocation_respects_alignment_and_limit() {
    let base = phys::alloc_contiguous(64, 64 * 1024, 1 << 32).expect("no 256 KiB block below 4 GiB");
    assert_eq!(base % (64 * 1024), 0);
    assert!(base + 64 * PAGE <= 1 << 32);
    // None of those frames may be handed out again while in use.
    let probe: Vec<u64> = (0..64).map(|_| phys::alloc().unwrap()).collect();
    assert!(probe.iter().all(|&f| f < base || f >= base + 64 * PAGE));
    probe.into_iter().for_each(phys::free);
    phys::free_contiguous(base, 64);
}

#[test_case]
fn kernel_segments_are_mapped_with_their_permissions() {
    let mut n = 0;
    for seg in paging::kernel_segments() {
        let mut v = seg.vaddr & !(PAGE - 1);
        while v < seg.vaddr + seg.memsz {
            let (_, flags) = paging::translate(v).unwrap_or_else(|| panic!("kernel page {v:#x} not mapped"));
            assert_eq!(flags.contains(F::WRITABLE), seg.writable, "W at {v:#x}");
            assert_eq!(!flags.contains(F::NO_EXECUTE), seg.executable, "X at {v:#x}");
            v += PAGE;
        }
        n += 1;
    }
    assert!(n >= 3, "expected text/rodata/data segments, got {n}");
}

#[test_case]
fn hhdm_still_covers_all_usable_memory() {
    for e in boot::MEMMAP.response().unwrap().entries().iter().filter(|e| e.type_ == MEMMAP_USABLE) {
        for p in [e.base, e.base + e.length - PAGE] {
            let (phys, flags) = paging::translate(hhdm() + p).unwrap_or_else(|| panic!("HHDM misses {p:#x}"));
            assert_eq!(phys, p);
            assert!(flags.contains(F::NO_EXECUTE) && !flags.contains(F::NO_CACHE));
        }
    }
}

#[test_case]
fn framebuffer_is_write_combining() {
    // Limine's PAT layout: entry 5 = WC (type 0x01).
    // SAFETY: IA32_PAT exists on every x86-64 CPU that Limine boots with PAT.
    let pat = unsafe { Msr::new(0x277).read() };
    assert_eq!((pat >> 40) & 0xff, 0x01, "PAT5 is not WC: {pat:#x}");
    let r = boot::FRAMEBUFFER.response().unwrap();
    let virt = r.framebuffers()[0].address() as u64;
    let (_, flags) = paging::translate(virt).expect("framebuffer not mapped");
    // PAT index 5 = PAT bit (7) + PWT, no PCD.
    assert!(flags.bits() & (1 << 7) != 0 && flags.contains(F::WRITE_THROUGH) && !flags.contains(F::NO_CACHE));
    assert!(fb::FB.get().is_some());
}

#[test_case]
fn mmio_mapping_is_uncached_and_reaches_the_physical_address() {
    let rsdp_virt = boot::RSDP.response().unwrap().address as u64;
    let rsdp_phys = rsdp_virt - hhdm();
    let v = paging::map_mmio(rsdp_phys, 36);
    assert!(v >= paging::MMIO_BASE && v < paging::MMIO_BASE + paging::MMIO_SIZE);
    let (p, flags) = paging::translate(v).unwrap();
    assert_eq!(p, rsdp_phys);
    assert!(flags.contains(FLAGS_UC));
    let mut sig = [0u8; 8];
    for (i, b) in sig.iter_mut().enumerate() {
        // SAFETY: just mapped, 36 bytes long.
        *b = unsafe { ((v + i as u64) as *const u8).read_volatile() };
    }
    assert_eq!(&sig, b"RSD PTR ");
}

#[test_case]
fn heap_allocates_frees_and_grows() {
    let (size0, used0) = heap::stats();
    let b = Box::new(0x1541u32);
    assert_eq!(*b, 0x1541);
    let mut m = BTreeMap::new();
    for i in 0..2000u32 {
        m.insert(i, i * 3);
    }
    assert_eq!(m.get(&1999), Some(&5997));
    // Bigger than the initial 4 MiB heap: must grow.
    let big: Vec<u8> = alloc::vec![0xA5; 16 << 20];
    assert!(big.iter().step_by(4096).all(|&x| x == 0xA5));
    let (size1, used1) = heap::stats();
    assert!(size1 > size0 && used1 >= used0 + (16 << 20), "size {size0}->{size1}, used {used0}->{used1}");
    drop(big);
    drop(m);
    drop(b);
    assert_eq!(heap::stats().1, used0, "heap leaked");
}

#[test_case]
fn running_on_a_guarded_kernel_stack() {
    let rsp: u64;
    // SAFETY: reads the stack pointer only.
    unsafe { core::arch::asm!("mov {}, rsp", out(reg) rsp) };
    assert!(rsp >= paging::STACK_BASE && rsp < paging::STACK_BASE + paging::STACK_AREA, "rsp {rsp:#x}");
    // First stack: guard page at STACK_BASE, stack above it.
    let top = paging::STACK_BASE + (stack::DEFAULT_PAGES + 1) * PAGE;
    let (bottom, guard) = stack::bounds(top, stack::DEFAULT_PAGES);
    assert!(rsp > bottom && rsp <= top);
    assert!(paging::translate(bottom).is_some());
    assert!(paging::translate(guard).is_none(), "guard page is mapped");
}
