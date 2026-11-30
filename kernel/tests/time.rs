//! Clock tests (Phase 2c). The decisive one compares our clock with the CMOS
//! RTC, an independent time source (QEMU's RTC follows the host clock).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

use kernel::{boot, cpu, kprintln, rtc, time};

kernel::test_entry!(test_main);

#[test_case]
fn clock_is_monotonic() {
    let mut last = time::now_ns();
    for _ in 0..100_000 {
        let n = time::now_ns();
        assert!(n >= last, "clock went back: {last} -> {n}");
        last = n;
    }
}

#[test_case]
fn tsc_frequency_is_plausible_and_matches_limine() {
    let hz = time::tsc_hz();
    assert!((100_000_000..10_000_000_000).contains(&hz), "TSC {hz} Hz");
    // Limine measures the TSC frequency too (if it can); both must agree within 2 %.
    if let Some(r) = boot::TSC_FREQ.response() {
        let l = r.frequency;
        kprintln!("tsc: ours {hz} Hz, Limine {l} Hz");
        assert!(hz.abs_diff(l) * 50 < l, "ours {hz} Hz vs Limine {l} Hz");
    }
}

#[test_case]
fn wait_10ms_matches_reference_counter() {
    let r0 = time::ref_ticks();
    time::busy_wait_us(10_000);
    let ms = (time::ref_ticks() - r0) * 1000 / time::ref_hz();
    if cpu::timers_are_coarse() {
        kprintln!("REPORT-ONLY on {}: 10 ms wait = {ms} ms by the reference counter", cpu::hypervisor_name());
        return;
    }
    assert!((10..=15).contains(&ms), "10 ms wait took {ms} ms by the reference counter");
}

/// How smoothly do the emulated timers advance? Over 2 s (by TSC), record the longest
/// stretch in which the reference counter didn't move and in which no APIC tick arrived.
#[test_case]
fn timer_smoothness() {
    let hz = time::tsc_hz();
    let end = time::rdtsc() + 2 * hz;
    let (mut last_ref, mut last_tick) = (time::ref_ticks(), kernel::apic::timer_ticks());
    let (mut ref_since, mut tick_since) = (time::rdtsc(), time::rdtsc());
    let (mut ref_stall, mut tick_stall) = (0u64, 0u64);
    while time::rdtsc() < end {
        let now = time::rdtsc();
        let (r, a) = (time::ref_ticks(), kernel::apic::timer_ticks());
        if r != last_ref {
            ref_stall = ref_stall.max(now - ref_since);
            (last_ref, ref_since) = (r, now);
        }
        if a != last_tick {
            tick_stall = tick_stall.max(now - tick_since);
            (last_tick, tick_since) = (a, now);
        }
    }
    let (ref_ms, tick_ms) = (ref_stall * 1000 / hz, tick_stall * 1000 / hz);

    // Same for APIC ticks while the CPU idles in HLT between interrupts (how the
    // emulator will wait for its next frame).
    let end = time::rdtsc() + 2 * hz;
    let mut last = kernel::apic::timer_ticks();
    let mut since = time::rdtsc();
    let mut idle_stall = 0u64;
    while time::rdtsc() < end {
        cpu::idle();
        let a = kernel::apic::timer_ticks();
        if a != last {
            let now = time::rdtsc();
            idle_stall = idle_stall.max(now - since);
            (last, since) = (a, now);
        }
    }
    let idle_ms = idle_stall * 1000 / hz;
    kprintln!(
        "smoothness ({}): busy-wait: longest {} stall {ref_ms} ms, longest APIC tick gap {tick_ms} ms; idle (hlt): longest APIC tick gap {idle_ms} ms",
        cpu::hypervisor_name(),
        time::ref_name()
    );
    if cpu::timers_are_coarse() {
        kprintln!("REPORT-ONLY on {}: timer smoothness", cpu::hypervisor_name());
        return;
    }
    for (what, ms) in [("reference counter (busy)", ref_ms), ("APIC tick gap (busy)", tick_ms), ("APIC tick gap (idle)", idle_ms)] {
        assert!(ms <= 5, "{what}: {ms} ms without progress");
    }
}

/// The RTC is the arbiter: over 3 RTC seconds, measure every time source we have
/// and print them all before asserting, so a disagreement shows which one is off.
#[test_case]
fn clocks_agree_with_rtc_over_3_seconds() {
    rtc::wait_for_tick();
    let (n0, t0, r0, a0) = (time::now_ns(), time::rdtsc(), time::ref_ticks(), kernel::apic::timer_ticks());
    for _ in 0..3 {
        rtc::wait_for_tick();
    }
    let (n1, t1, r1, a1) = (time::now_ns(), time::rdtsc(), time::ref_ticks(), kernel::apic::timer_ticks());
    let now_ms = (n1 - n0) / 1_000_000;
    let tsc_ms = (t1 - t0) * 1000 / time::tsc_hz();
    let ref_ms = (r1 - r0) * 1000 / time::ref_hz();
    let apic_ms = (a1 - a0) * 1000 / kernel::apic::TIMER_HZ;
    kprintln!(
        "rtc: 3 RTC seconds = now_ns {now_ms} ms, tsc {tsc_ms} ms, {} {ref_ms} ms, apic timer {apic_ms} ms (now_ns from {})",
        time::ref_name(),
        if time::tsc_invariant() { "tsc" } else { "reference" }
    );
    for (what, ms) in [("now_ns", now_ms), (time::ref_name(), ref_ms), ("apic timer", apic_ms)] {
        assert!((2950..=3050).contains(&ms), "3 RTC seconds took {ms} ms by {what}");
    }
}
