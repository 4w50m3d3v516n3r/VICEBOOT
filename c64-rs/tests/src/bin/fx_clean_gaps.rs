//! c64::fx::clean_gaps: a 0 into the VIC's last byte only where nobody uses it. A program that wrote it to `$3FFF`
//! without looking destroyed its own interrupt handler as soon as it got that big (`fx_sides` with `--small`).
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::vic::Bank;
use c64_test::log;

fn byte(at: u16) -> u8 {
    // SAFETY: reads RAM or a chip's register, changes nothing.
    unsafe { core::ptr::read_volatile(at as *const u8) }
}

fn set(at: u16, v: u8) {
    // SAFETY: only called for bytes nobody uses (checked by the caller with the SDK's own numbers).
    unsafe { core::ptr::write_volatile(at as *mut u8, v) }
}

fn only_where_nobody_is() {
    log!("program ends at ${:04X}, ", mem::program_end());
    // Bank 1: $7FFF lies behind this program and below its stack: free.
    assert!(mem::program_end() < 0x7FFF, "this test needs a program that ends below $7FFF");
    vic::set_bank(Bank::B1);
    set(0x7FFF, 0x55);
    assert!(fx::clean_gaps(), "a free byte");
    assert_eq!(byte(0x7FFF), 0);
    // Claimed: it belongs to the program now.
    let _claimed = mem::claim(0x8000 - mem::program_end());
    set(0x7FFF, 0x55);
    assert!(!fx::clean_gaps(), "claimed memory");
    assert_eq!(byte(0x7FFF), 0x55);
    // Bank 0: $3FFF, in this program or in what it has just claimed.
    vic::set_bank(Bank::B0);
    let (inside, before) = (mem::program_end() > 0x3FFF, byte(0x3FFF));
    assert!(!fx::clean_gaps(), "bank 0");
    assert_eq!(byte(0x3FFF), before, "the program's own byte");
    // Bank 3: $FFFF is the high byte of the interrupt vector when the KERNAL is switched out.
    vic::set_bank(Bank::B3);
    assert!(!fx::clean_gaps(), "$FFFF");
    vic::set_bank(Bank::B0);
    log!("$3FFF {} ... ", if inside { "in the program" } else { "free" });
}

c64_test::tests!(only_where_nobody_is);
