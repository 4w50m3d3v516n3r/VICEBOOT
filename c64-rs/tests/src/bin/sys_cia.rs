//! c64-sys: CIA 1/2 registers and helpers (cia.rs). Timers, TOD and the
//! serial port are tested on CIA 2 (the KERNAL doesn't use it while a
//! program runs; its interrupts are masked, so no NMI); the interrupt mask
//! on CIA 1 (the KERNAL's jiffy clock stops and goes on).
#![no_std]
#![no_main]

use c64_sys::cia::*;
use c64_test::{log, wait_frames};

fn jiffy() -> u8 {
    // SAFETY: the KERNAL's jiffy clock, low byte.
    unsafe { core::ptr::read_volatile(0xA2 as *const u8) }
}

fn stop_cia2() {
    CIA2.control_a().write(ControlA::empty());
    CIA2.control_b().write(ControlB::empty());
    let _ = CIA2.interrupts();
}

fn bases_and_ports() {
    assert_eq!((CIA1.base(), CIA2.base()), (0xDC00, 0xDD00));
    assert_eq!(CIA1.ddra().read(), 0xFF); // keyboard columns: outputs
    assert_eq!(CIA1.ddrb().read(), 0x00); // keyboard rows: inputs
    CIA1.pra().write(0x00); // all columns
    assert_eq!(CIA1.prb().read(), 0xFF); // no key pressed
    // CIA 2 port B (userport) as outputs reads back what was written.
    let ddrb = CIA2.ddrb().read();
    CIA2.ddrb().write(0xFF);
    for v in [0x00u8, 0x5A, 0xA5] {
        CIA2.prb().write(v);
        assert_eq!(CIA2.prb().read(), v);
    }
    CIA2.ddrb().write(ddrb);
    // Port A bits 0-1 (VIC bank) are outputs.
    assert_eq!(CIA2.ddra().read() & 3, 3);
}

fn timer_a_one_shot() {
    stop_cia2();
    CIA2.set_timer_a(5000);
    CIA2.control_a().write(ControlA::LOAD);
    assert_eq!(CIA2.timer_a(), 5000);
    CIA2.control_a().write(ControlA::START | ControlA::ONE_SHOT);
    let t1 = CIA2.timer_a();
    let t2 = CIA2.timer_a();
    assert!(t2 < t1 && t1 < 5000, "not counting down: {} {}", t1, t2);
    let mut polls = 0u16;
    while !CIA2.interrupts().contains(CiaInterrupts::TIMER_A) {
        polls += 1;
    }
    // One shot: stopped, latch reloaded, flag acknowledged by the read.
    assert!(!CIA2.control_a().read().contains(ControlA::START));
    assert_eq!(CIA2.timer_a(), 5000);
    assert_eq!(CIA2.interrupts(), CiaInterrupts::empty());
    log!("5000 cycles = {} ICR polls\n", polls);
    assert!(polls > 50, "underflow came too early ({} polls)", polls);
}

fn timer_b_counts_timer_a() {
    stop_cia2();
    CIA2.set_timer_a(99); // underflow every 100 cycles
    CIA2.set_timer_b(10);
    CIA2.control_a().write(ControlA::LOAD);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    // Timer A stopped: timer B has nothing to count.
    wait_frames(1);
    assert_eq!(CIA2.timer_b(), 10);
    assert_eq!(CIA2.control_b().read() & ControlB::COUNT_TIMER_A, ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::START);
    while !CIA2.interrupts().contains(CiaInterrupts::TIMER_B) {}
    // 11 underflows of A (10 ... 0, underflow) took about 1100 cycles; A runs on.
    assert!(CIA2.control_a().read().contains(ControlA::START));
    assert!(CIA2.timer_a() <= 99);
    stop_cia2();
}

fn timer_reads_are_consistent() {
    stop_cia2();
    CIA2.set_timer_a(0xFFFF);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    // The same loop each time: the gaps between two reads differ only by
    // what the VIC steals (bad lines: up to 43 cycles) and the timer's
    // re-read when the high byte changed (measured: 135, at most 200). A
    // wrong high/low pair would be 256 off (or go up). The KERNAL IRQ off: it would make
    // gaps of its own.
    CIA1.disable_interrupts(CiaInterrupts::all());
    let mut gaps = [0u16; 128];
    let mut prev = CIA2.timer_a();
    for g in gaps.iter_mut() {
        let t = CIA2.timer_a();
        *g = prev.wrapping_sub(t);
        prev = t;
    }
    CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
    stop_cia2();
    // The first gap includes entering the loop.
    let min = *gaps[1..].iter().min().unwrap();
    let max = *gaps[1..].iter().max().unwrap();
    log!("gaps between two timer reads: {}..{} cycles\n", min, max);
    assert!(min > 0 && max - min <= 100, "timer reads jumped: gaps {}..{} ({:?})", min, max, &gaps[..16]);

    // Control: the same loop with a naive read (low byte, then high byte)
    // gets pairs 256 off, and this check sees them.
    let naive = || {
        // SAFETY: CIA 2 timer A registers.
        let lo = unsafe { core::ptr::read_volatile(0xDD04 as *const u8) };
        let hi = unsafe { core::ptr::read_volatile(0xDD05 as *const u8) };
        ((hi as u16) << 8) | lo as u16
    };
    CIA2.set_timer_a(0xFFFF);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    CIA1.disable_interrupts(CiaInterrupts::all());
    let mut prev = naive();
    for g in gaps.iter_mut() {
        let t = naive();
        *g = prev.wrapping_sub(t);
        prev = t;
    }
    CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
    stop_cia2();
    // Same rule as above, against this loop's own typical gap (the median).
    let mut sorted = gaps;
    sorted[1..].sort_unstable();
    let typical = sorted[64];
    let bad = gaps[1..].iter().filter(|&&g| g == 0 || g.abs_diff(typical) > 100).count();
    log!("naive reads: typical gap {} cycles, {} of 127 gaps 256 off\n", typical, bad);
    assert!(bad > 0, "the check can't tell a naive timer read from a good one");
}

fn interrupt_mask() {
    // CIA 1 timer A drives the KERNAL's jiffy clock.
    CIA1.disable_interrupts(CiaInterrupts::all());
    let j = jiffy();
    wait_frames(4);
    assert_eq!(jiffy(), j, "jiffy clock ran with CIA 1 interrupts off");
    CIA1.enable_interrupts(CiaInterrupts::TIMER_A);
    wait_frames(4);
    let d = jiffy().wrapping_sub(j);
    assert!((3..=6).contains(&d), "jiffy clock moved {} in 4 frames", d);
}

fn tod_clock() {
    stop_cia2();
    CIA2.control_a().write(ControlA::TOD_50HZ); // PAL mains
    let t = Tod { hours: 1, pm: false, minutes: 2, seconds: 3, tenths: 4 };
    CIA2.set_tod(t);
    assert_eq!(CIA2.tod(), t);
    wait_frames(30); // 0.6 s
    let now = CIA2.tod();
    let ticks = (now.seconds as u16 * 10 + now.tenths as u16) - 34;
    assert_eq!((now.hours, now.pm, now.minutes), (1, false, 2));
    assert!((5..=7).contains(&ticks), "0.6 s took {} tenths ({:?})", ticks, now);
    let pm = Tod { hours: 11, pm: true, minutes: 59, seconds: 58, tenths: 0 };
    CIA2.set_tod(pm);
    assert_eq!(CIA2.tod(), pm);
    assert!(!CIA2.control_b().read().contains(ControlB::ALARM));
}

fn tod_alarm() {
    stop_cia2();
    CIA2.control_a().write(ControlA::TOD_50HZ);
    CIA2.set_alarm(Tod { hours: 3, pm: false, minutes: 0, seconds: 1, tenths: 0 });
    // The alarm write didn't change the clock.
    CIA2.set_tod(Tod { hours: 3, pm: false, minutes: 0, seconds: 0, tenths: 5 });
    let _ = CIA2.interrupts();
    let mut frames = 0;
    while !CIA2.interrupts().contains(CiaInterrupts::TOD_ALARM) {
        wait_frames(1);
        frames += 1;
        assert!(frames < 100, "no alarm after 2 s");
    }
    // 0.5 s = 25 frames.
    assert!((22..=28).contains(&frames), "alarm after {} frames", frames);
    assert_eq!(CIA2.tod().seconds, 1);
}

fn serial_port_sends() {
    stop_cia2();
    CIA2.set_timer_a(7); // shift clock: timer A underflows
    CIA2.control_a().write(ControlA::LOAD | ControlA::START | ControlA::SERIAL_OUT);
    let _ = CIA2.interrupts();
    CIA2.sdr().write(0x5A);
    let mut polls = 0u16;
    while !CIA2.interrupts().contains(CiaInterrupts::SERIAL) {
        polls += 1;
        assert!(polls < 5000, "the byte never left the shift register");
    }
    assert_eq!(CIA2.sdr().read(), 0x5A);
    stop_cia2();
}

c64_test::tests!(bases_and_ports, timer_a_one_shot, timer_b_counts_timer_a, timer_reads_are_consistent, interrupt_mask, tod_clock, tod_alarm, serial_port_sends);
