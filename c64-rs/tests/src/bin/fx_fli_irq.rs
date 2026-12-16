//! c64::fx::Fli::show (ADR 0064) on PAL and the two NTSC machines: while it copies the picture (16 KB under
//! the I/O area and the KERNAL), the interrupts go on, and with them a program's music. A program of its own:
//! beside fx_fli's tests its stack wouldn't fit below $C000.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::sys::cia::{CIA2, ControlA, ControlB};

static EVERY_PICTURE: [Raster; 1] = [Raster::new(260, count)];

mem::zero_page! {
    static CALLS: u8 = 0;
}

extern "C" fn count() {
    CALLS.set(CALLS.get().wrapping_add(1));
}

/// A "picture" of 17,474 bytes (FLI): whatever lies from $0801 on. What it shows doesn't matter here.
fn file() -> &'static [u8] {
    // SAFETY: RAM from $0801 to $4B42, only read.
    unsafe { core::slice::from_raw_parts(0x0801 as *const u8, 17474) }
}

/// No picture's interrupt is lost while `show` copies. Measured with CIA 2's timer A counting thousands of
/// cycles into its timer B.
fn interrupts_go_on() {
    irq::set_rasters(&EVERY_PICTURE);
    vic::wait_frames(2);
    irq::critical(|| CALLS.set(0));
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::COUNT_TIMER_A | ControlB::LOAD | ControlB::START);
    CIA2.set_timer_a(999);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    fx::Fli::new(file()).show();
    let thousands = 0xFFFF - CIA2.timer_b() as u32;
    CIA2.control_a().write(ControlA::empty());
    CIA2.control_b().write(ControlB::empty());
    let calls = CALLS.get() as u32;
    irq::uninstall();
    gfx::show_text();
    // A picture: 312 lines of 63 cycles; on NTSC 263 of 65 (262 of 64 on the first ones: 2 % less).
    let frame = if kernal::is_pal() { 312 * 63 } else { 263 * 65 };
    let frames = thousands * 1000 / frame;
    c64_test::log!("show: {thousands}000 cycles, {frames} pictures, {calls} interrupts ");
    assert!(frames >= 5, "it took time");
    assert!(calls + 1 >= frames, "an interrupt in each picture");
}

c64_test::tests!(stack_top = 0xC000; interrupts_go_on);
