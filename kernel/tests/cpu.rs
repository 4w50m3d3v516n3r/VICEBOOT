//! GDT/TSS/IDT tests (Phase 2a).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

use core::sync::atomic::Ordering;

use kernel::{gdt, interrupts};
use x86_64::instructions::segmentation::{CS, SS, Segment};
use x86_64::instructions::tables::{sgdt, sidt};

kernel::test_entry!(test_main);

#[test_case]
fn our_gdt_is_loaded() {
    let s = gdt::selectors();
    assert_eq!(CS::get_reg(), s.kernel_code);
    assert_eq!(SS::get_reg(), s.kernel_data);
    // null + 4 segments + TSS (2 slots) = 7 entries → limit 7*8-1.
    assert_eq!(sgdt().limit, 7 * 8 - 1);
}

#[test_case]
fn task_register_holds_our_tss() {
    let tr: u16;
    // SAFETY: `str` only reads the task register.
    unsafe { core::arch::asm!("str {0:x}", out(reg) tr, options(nomem, nostack, preserves_flags)) };
    assert_eq!(tr, gdt::selectors().tss.0);
}

#[test_case]
fn user_segments_are_ring_3_and_sysret_ordered() {
    let s = gdt::selectors();
    assert_eq!(s.user_code.0 & 3, 3);
    assert_eq!(s.user_data.0 & 3, 3);
    // SYSRET loads SS from STAR+8 and CS from STAR+16: data must sit right before code.
    assert_eq!((s.user_code.0 & !3) - (s.user_data.0 & !3), 8);
}

/// Raw IDT gate: (present, IST index, handler address).
fn gate(vector: usize) -> (bool, u8, u64) {
    let idtr = sidt();
    let p = (idtr.base.as_u64() + vector as u64 * 16) as *const u8;
    // SAFETY: the IDT has 256 16-byte gates; vector < 256.
    let b = unsafe { core::slice::from_raw_parts(p, 16) };
    let addr = u16::from_le_bytes([b[0], b[1]]) as u64
        | (u16::from_le_bytes([b[6], b[7]]) as u64) << 16
        | (u32::from_le_bytes([b[8], b[9], b[10], b[11]]) as u64) << 32;
    (b[5] & 0x80 != 0, b[4] & 7, addr)
}

#[test_case]
fn every_exception_vector_has_a_handler() {
    assert_eq!(sidt().limit, 256 * 16 - 1);
    // 9 (coprocessor segment overrun), 15, 22-27 and 31 are reserved and never raised.
    for v in [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 16, 17, 18, 19, 20, 21, 28, 29, 30] {
        let (present, _, addr) = gate(v);
        assert!(present && addr != 0, "vector {v} has no handler");
    }
}

#[test_case]
fn fatal_exceptions_use_their_own_ist_stacks() {
    // Hardware IST index = slot + 1.
    assert_eq!(gate(8).1 as u16, gdt::IST_DOUBLE_FAULT + 1);
    assert_eq!(gate(2).1 as u16, gdt::IST_NMI + 1);
    assert_eq!(gate(18).1 as u16, gdt::IST_MACHINE_CHECK + 1);
    let tops = [gdt::ist_top(gdt::IST_DOUBLE_FAULT), gdt::ist_top(gdt::IST_NMI), gdt::ist_top(gdt::IST_MACHINE_CHECK)];
    for t in tops {
        assert!(t != 0 && t % 16 == 0, "IST top {t:#x}");
    }
    assert!(tops[0] != tops[1] && tops[1] != tops[2]);
}

#[test_case]
fn breakpoint_is_handled_and_returns() {
    let before = interrupts::BREAKPOINTS.load(Ordering::SeqCst);
    x86_64::instructions::interrupts::int3();
    x86_64::instructions::interrupts::int3();
    assert_eq!(interrupts::BREAKPOINTS.load(Ordering::SeqCst), before + 2);
}
