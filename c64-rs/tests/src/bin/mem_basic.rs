//! c64-mem with BASIC ROM switched in. BASIC covers $A000-$BFFF, so this
//! program must stay small (it ends below $A000): no `{:?}` formatting,
//! which pulls in a lot of code.
#![no_std]
#![no_main]

use c64_mem::*;

fn peek(a: u16) -> u8 {
    // SAFETY: plain reads at addresses the tests choose.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn small_enough() {
    assert!(program_end() <= 0xA000, "the program reaches $A000: BASIC would cover it");
    c64_test::log!("program ends at ${:04x}\n", program_end());
}

fn with_basic() {
    ram_write(0xA000, 0x77); // RAM at $A000 now
    let (lo, hi, c) = with(Config::BasicIoKernal, || (peek(0xA000), peek(0xA001), current()));
    // BASIC ROM 901226-01 starts with its cold start vector $E394.
    assert!(lo == 0x94 && hi == 0xE3, "no BASIC ROM at $A000");
    assert!(c == Config::BasicIoKernal);
    assert!(peek(0xA000) == 0x77, "RAM at $A000 not back");
    assert!(current() == Config::IoKernal);
}

fn switch_directly() {
    // BASIC in and out; the KERNAL stays, so its IRQ handler can run.
    // SAFETY: the program ends below $A000 (small_enough).
    unsafe { switch(Config::BasicIoKernal) };
    let b = peek(0xA000);
    unsafe { switch(Config::IoKernal) };
    assert!(b == 0x94);
    assert!(current() == Config::IoKernal);
    // The cassette bits stay.
    assert!(c64_sys::cpu::port().contains(c64_sys::cpu::CpuPort::CASSETTE_SENSE));
}

fn free_ram_with_basic() {
    let end = program_end();
    assert!(free_ram(Config::BasicIoKernal) == 0xD000 - end - 8192);
}

c64_test::tests!(small_enough, with_basic, switch_directly, free_ram_with_basic);
