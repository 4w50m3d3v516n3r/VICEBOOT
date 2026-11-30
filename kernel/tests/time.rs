//! Clock tests (Phase 2c). The decisive one compares our clock with the CMOS
//! RTC, an independent time source (QEMU's RTC follows the host clock).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

use kernel::{boot, kprintln, rtc, time};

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
fn busy_wait_matches_reference_counter() {
    let r0 = time::ref_ticks();
    time::busy_wait_us(10_000);
    let ms = (time::ref_ticks() - r0) * 1000 / time::ref_hz();
    assert!((10..=15).contains(&ms), "10 ms wait took {ms} ms by the reference counter");
}

#[test_case]
fn three_rtc_seconds_are_three_seconds_on_our_clock() {
    rtc::wait_for_tick();
    let t0 = time::now_ns();
    for _ in 0..3 {
        rtc::wait_for_tick();
    }
    let elapsed_ms = (time::now_ns() - t0) / 1_000_000;
    kprintln!("rtc: 3 RTC seconds = {elapsed_ms} ms on our clock ({})", time::ref_name());
    assert!((2950..=3050).contains(&elapsed_ms), "3 RTC seconds took {elapsed_ms} ms");
}
