//! Interrupt controller tests (Phase 2d): local APIC, timer, I/O APIC routing.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

use core::arch::x86_64::__cpuid;
use core::sync::atomic::{AtomicU64, Ordering};

use kernel::interrupts::{self, vectors};
use kernel::port::outb;
use kernel::{apic, cpu, kprintln, time};

kernel::test_entry!(test_main);

#[test_case]
fn interrupts_are_enabled_and_pics_masked() {
    assert!(x86_64::instructions::interrupts::are_enabled());
    assert_eq!(apic::pic_masks(), (0xFF, 0xFF));
}

#[test_case]
fn local_apic_id_matches_cpuid() {
    let initial = __cpuid(1).ebx >> 24;
    assert_eq!(apic::id(), initial);
}

#[test_case]
fn apic_timer_ticks_at_1khz() {
    let (t0, n0) = (apic::timer_ticks(), time::now_ns());
    time::busy_wait_us(200_000);
    let (n, ms) = (apic::timer_ticks() - t0, (time::now_ns() - n0) / 1_000_000);
    kprintln!("apic timer: {n} ticks in {ms} ms");
    // Rate against the time that actually passed (host preemption cancels out).
    let n = n * 200 / ms.max(1);
    if cpu::timers_are_coarse() {
        // Long-term rate is asserted in tests/time.rs (3 RTC seconds); here only progress.
        kprintln!("REPORT-ONLY on {}: APIC timer 200 ms window", cpu::hypervisor_name());
        assert!(n > 0, "APIC timer never fired in 200 ms");
        return;
    }
    assert!((180..=220).contains(&n), "{n} ticks in 200 ms, want ~200");
}

static SELF_IPIS: AtomicU64 = AtomicU64::new(0);

#[test_case]
fn self_ipi_is_delivered() {
    interrupts::register(vectors::TEST, |_| {
        SELF_IPIS.fetch_add(1, Ordering::SeqCst);
    });
    for _ in 0..10 {
        apic::self_ipi(vectors::TEST);
    }
    time::busy_wait_us(1000);
    assert_eq!(SELF_IPIS.load(Ordering::SeqCst), 10);
    interrupts::unregister(vectors::TEST);
}

static PIT_IRQS: AtomicU64 = AtomicU64::new(0);

#[test_case]
fn pit_irq0_arrives_through_the_ioapic() {
    const VEC: u8 = vectors::DEVICE_BASE;
    interrupts::register(VEC, |_| {
        PIT_IRQS.fetch_add(1, Ordering::SeqCst);
    });
    // PIT channel 0, mode 2 (rate generator), 1193 => ~1000.15 Hz.
    // SAFETY: standard PIT ports; nothing else uses the PIT.
    unsafe {
        outb(0x43, 0b0011_0100);
        outb(0x40, (1193 & 0xFF) as u8);
        outb(0x40, (1193 >> 8) as u8);
    }
    let gsi = apic::route_isa_irq(0, VEC).expect("route IRQ0");
    let entry = apic::redirection_entry(gsi).unwrap();
    assert_eq!(entry & 0xFF, VEC as u64, "vector in redirection entry");
    assert_eq!(entry & (1 << 16), 0, "entry still masked");
    let (n0, t0) = (PIT_IRQS.load(Ordering::SeqCst), time::now_ns());
    time::busy_wait_us(100_000);
    let (n, ms) = (PIT_IRQS.load(Ordering::SeqCst) - n0, (time::now_ns() - t0) / 1_000_000);
    // Rate per 100 ms of time that actually passed (host preemption cancels out).
    let n = n * 100 / ms.max(1);
    apic::mask_gsi(gsi);
    interrupts::unregister(VEC);
    kprintln!("pit: ISA IRQ0 -> GSI {gsi}, {n} interrupts in 100 ms");
    if cpu::timers_are_coarse() {
        kprintln!("REPORT-ONLY on {}: PIT 100 ms window", cpu::hypervisor_name());
        assert!(n > 0, "no PIT interrupt arrived through the I/O APIC in 100 ms");
        return;
    }
    assert!((85..=115).contains(&n), "{n} PIT interrupts in 100 ms, want ~100");
}

#[test_case]
fn no_unhandled_interrupts() {
    assert_eq!(interrupts::UNHANDLED.load(Ordering::SeqCst), 0);
}
