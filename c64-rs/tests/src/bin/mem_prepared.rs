//! c64-mem's preparation step: `prepare!(Config::Io)` switches BASIC and
//! KERNAL out before main. Checks the configuration, the RAM it frees, the
//! interrupt vectors and handlers it installs, and `finish`.
#![no_std]
#![no_main]

use c64_mem::*;
use c64_sys::cia::{CIA1, CIA2, CiaInterrupts, ControlA};
use c64_sys::vic::{self, Interrupts};
use c64_test::{log, wait_frames};

c64_mem::prepare!(Config::Io);

unsafe extern "C" {
    static __init_array_start: u8;
    static __init_array_end: u8;
    static __fini_array_start: u8;
    static __fini_array_end: u8;
}

fn peek(a: u16) -> u8 {
    // SAFETY: plain reads at addresses the tests choose.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn word(a: u16) -> u16 {
    peek(a) as u16 | (peek(a + 1) as u16) << 8
}

fn prepared_before_main() {
    assert_eq!(current(), Config::Io);
    // One entry each in the C runtime's init and fini arrays: ours.
    // SAFETY: only the symbols' addresses are used.
    let (is, ie, fs, fe) = unsafe {
        (
            core::ptr::addr_of!(__init_array_start) as u16,
            core::ptr::addr_of!(__init_array_end) as u16,
            core::ptr::addr_of!(__fini_array_start) as u16,
            core::ptr::addr_of!(__fini_array_end) as u16,
        )
    };
    assert_eq!((ie - is, fe - fs), (2, 2));
}

fn ram_at_e000() {
    // Plain RAM now: read and write directly.
    for (a, v) in [(0xE000u16, 0x00u8), (0xE800, 0x5A), (0xF000, 0xA5), (0xF800, 0xFF)] {
        // SAFETY: RAM under the KERNAL, unused by the program.
        unsafe { core::ptr::write_volatile(a as *mut u8, v) };
        assert_eq!(peek(a), v);
    }
    // The last free byte before the vectors.
    let last = (RAM_UNDER_KERNAL.end() - 1) as u16;
    assert_eq!(last, 0xFFF9);
    unsafe { core::ptr::write_volatile(last as *mut u8, 0x33) };
    assert_eq!(peek(last), 0x33);
    assert_eq!(free_ram(current()), 0xD000 - program_end() + 8186);
    report(current(), &mut c64_test::Log).unwrap();
}

fn vectors_point_to_handlers() {
    // IRQ and NMI vectors in RAM, at handlers in the program that start with PHA.
    for v in [0xFFFAu16, 0xFFFE] {
        let h = word(v);
        assert!(h > 0x0801 && h < program_end(), "vector ${:04x} -> ${:04x}", v, h);
        assert_eq!(peek(h), 0x48, "handler at ${:04x} doesn't start with PHA", h);
    }
}

fn kernal_irq_is_off() {
    let j = peek(0xA2);
    wait_frames(4);
    assert_eq!(peek(0xA2), j, "the jiffy clock runs: CIA 1 interrupts still on");
}

fn raster_irq_is_acknowledged() {
    // A raster interrupt each frame: the handler acknowledges it, so the
    // latch never stays set and the program goes on.
    vic::acknowledge(Interrupts::all());
    vic::set_raster_compare(100);
    vic::IRQ_ENABLE.write(Interrupts::RASTER);
    let mut seen_set = 0;
    for _ in 0..4 {
        vic::wait_line(200);
        if vic::IRQ_STATUS.read().contains(Interrupts::RASTER) {
            seen_set += 1;
        }
    }
    vic::IRQ_ENABLE.write(Interrupts::empty());
    assert_eq!(seen_set, 0, "raster latch stayed set: the IRQ handler didn't run");
    // Control: without the interrupt the latch does stay set.
    vic::acknowledge(Interrupts::all());
    vic::wait_line(200);
    assert!(vic::IRQ_STATUS.read().contains(Interrupts::RASTER));
    vic::acknowledge(Interrupts::all());
}

fn nmi_is_acknowledged() {
    // CIA 2 timer A as an NMI: the handler reads CIA 2's ICR, so the flag
    // is gone when we look.
    CIA2.control_a().write(ControlA::empty());
    let _ = CIA2.interrupts();
    CIA2.set_timer_a(1000);
    CIA2.enable_interrupts(CiaInterrupts::TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
    wait_frames(1);
    let after = CIA2.interrupts();
    CIA2.disable_interrupts(CiaInterrupts::all());
    assert!(!CIA2.control_a().read().contains(ControlA::START), "timer didn't run out");
    assert_eq!(after, CiaInterrupts::empty(), "NMI handler didn't acknowledge CIA 2");
    // Control: masked, the flag stays.
    CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT);
    wait_frames(1);
    assert!(CIA2.interrupts().contains(CiaInterrupts::TIMER_A));
}

fn finish_restores_the_start() {
    finish();
    assert_eq!(current(), Config::IoKernal);
    assert_eq!(peek(0xE000), 0x85); // KERNAL ROM back
    let j = peek(0xA2);
    wait_frames(4);
    assert!(peek(0xA2) != j, "KERNAL IRQ not back on after finish()");
    // A second finish does nothing (the C runtime calls it again after main).
    finish();
    assert_eq!(current(), Config::IoKernal);
    let _ = CIA1.interrupts();
    log!("finish: back to {:?}\n", current());
}

c64_test::tests!(prepared_before_main, ram_at_e000, vectors_point_to_handlers, kernal_irq_is_off, raster_irq_is_acknowledged, nmi_is_acknowledged, finish_restores_the_start);
