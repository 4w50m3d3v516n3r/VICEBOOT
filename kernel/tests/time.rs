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
    kprintln!("tsc: {hz} Hz, trusted={} ({})", time::tsc_trusted(), time::tsc_verdict());
    if !time::tsc_trusted() {
        // An invariant TSC that fails the checks is expected only on VirtualBox (ADR 0009).
        assert!(!time::tsc_invariant() || cpu::timers_are_coarse(), "invariant TSC rejected: {}", time::tsc_verdict());
        return;
    }
    assert!((100_000_000..10_000_000_000).contains(&hz), "TSC {hz} Hz");
    // Limine measures the TSC frequency too (if it can); both must agree within 2 %.
    if let Some(l) = boot::info().tsc_freq {
        kprintln!("tsc: ours {hz} Hz, Limine {l} Hz");
        assert!(hz.abs_diff(l) * 50 < l, "ours {hz} Hz vs Limine {l} Hz");
    }
}

/// Review C4: the boot watchdog works from 1 kHz of TSC up, and the
/// calibrated TSC is far above that.
#[test_case]
fn watchdog_needs_a_tsc_of_at_least_1_khz() {
    assert!(!kernel::watchdog::active(0));
    assert!(!kernel::watchdog::active(999));
    assert!(kernel::watchdog::active(1000));
    assert!(kernel::watchdog::active(time::tsc_hz()), "TSC {} Hz: the watchdog would be inactive", time::tsc_hz());
}

/// A wait must never be shorter than asked (by the independent reference
/// counter). An upper bound can't be asserted: the host may deschedule a VM.
#[test_case]
fn wait_10ms_is_never_shorter_by_reference_counter() {
    let r0 = time::ref_ticks();
    time::busy_wait_us(10_000);
    let us = (time::ref_ticks() - r0) * 1_000_000 / time::ref_hz();
    kprintln!("10 ms wait = {us} us by the reference counter");
    if cpu::timers_are_coarse() {
        kprintln!("REPORT-ONLY on {}: 10 ms wait", cpu::hypervisor_name());
        return;
    }
    // 1 % slack for TSC calibration when now_ns runs on the TSC.
    assert!(us >= 9_900, "10 ms wait took only {us} us by the reference counter");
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
    // A virtual CPU descheduled by the host shows up as a jump between two loop
    // iterations (normally microseconds apart). Such windows say nothing about the
    // kernel: restart the stall measurement after them, and count them.
    let preempt_limit = hz / 2000; // 0.5 ms
    let (mut preemptions, mut longest_preemption) = (0u64, 0u64);
    let mut prev = time::rdtsc();
    while time::rdtsc() < end {
        let now = time::rdtsc();
        if now - prev > preempt_limit {
            preemptions += 1;
            longest_preemption = longest_preemption.max(now - prev);
            (ref_since, tick_since) = (now, now);
        }
        prev = now;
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
        "smoothness ({}): busy-wait: longest {} stall {ref_ms} ms, longest APIC tick gap {tick_ms} ms \
         (excluding {preemptions} host preemptions, longest {} ms); idle (hlt): longest APIC tick gap {idle_ms} ms",
        cpu::hypervisor_name(),
        time::ref_name(),
        longest_preemption * 1000 / hz
    );
    if cpu::timers_are_coarse() {
        kprintln!("REPORT-ONLY on {}: timer smoothness", cpu::hypervisor_name());
        return;
    }
    // Idle gaps can't be separated from a late host wake-up; under a hypervisor allow more.
    let idle_limit = if cpu::hypervisor().is_some() { 20 } else { 5 };
    // Pure software emulation (QEMU TCG, e.g. the AMD CPU model on an Intel host)
    // delivers interrupts only between translated blocks: 8 ms late was observed.
    // Not a real-time platform; the 3-RTC-second test still checks its accuracy.
    let busy_limit = if cpu::hypervisor_name() == "qemu-tcg" { 20 } else { 5 };
    for (what, ms, limit) in [
        ("reference counter (busy)", ref_ms, busy_limit),
        ("APIC tick gap (busy)", tick_ms, busy_limit),
        ("APIC tick gap (idle)", idle_ms, idle_limit),
    ] {
        assert!(ms <= limit, "{what}: {ms} ms without progress (limit {limit} ms)");
    }
}

/// Sleep 6 RTC seconds without reading our clock: longer than a 24-bit PM timer
/// wraps (4.7 s). The once-per-second refresh from the timer tick must keep the
/// software extension correct.
#[test_case]
fn clock_survives_counter_wrap_while_idle() {
    rtc::wait_for_tick();
    let t0 = time::now_ns();
    let mut ticks = 0;
    while ticks < 6 {
        let s = rtc::seconds();
        while rtc::seconds() == s {
            cpu::idle();
        }
        ticks += 1;
    }
    let ms = (time::now_ns() - t0) / 1_000_000;
    kprintln!("wrap: 6 RTC seconds idle = {ms} ms on our clock ({})", time::ref_name());
    assert!((5900..=6100).contains(&ms), "6 RTC seconds idle took {ms} ms");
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
        if time::tsc_trusted() { "tsc" } else { "reference" }
    );
    for (what, ms) in [("now_ns", now_ms), (time::ref_name(), ref_ms)] {
        assert!((2950..=3050).contains(&ms), "3 RTC seconds took {ms} ms by {what}");
    }
    // The APIC tick count is an interrupt counter, not a clock (nothing derives time
    // from it). VirtualBox on Hyper-V drops/coalesces timer interrupts under host load
    // (seen: 57 of 3000 lost); the rate itself is still checked, with a wider margin.
    let apic_ok = if cpu::timers_are_coarse() { 2850..=3150 } else { 2950..=3050 };
    assert!(apic_ok.contains(&apic_ms), "3 RTC seconds took {apic_ms} ms by apic timer");
}
