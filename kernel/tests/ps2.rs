//! PS/2 tests (Phase 3a). The harness injects keystrokes and mouse events
//! through QEMU's QMP when the test prints `VICEBOOT-INPUT-READY: <what>`
//! (xtask `interactions_for("ps2")`), and the test checks exactly what arrived.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::vec::Vec;

use kernel::input::{self, Event, Source};
use kernel::ps2::{self, MousePacket, Set1Decoder};
use kernel::{cpu, kprintln, time};

kernel::test_entry!(test_main);

#[test_case]
fn controller_keyboard_and_mouse_found() {
    let i = ps2::info();
    assert!(i.controller && i.keyboard && i.mouse, "{i:?}");
    assert!(i.wheel, "QEMU's PS/2 mouse supports IntelliMouse; wheel mode not enabled");
}

/// Collect events until `done` says so or 5 s pass.
fn collect(done: impl Fn(&[Event]) -> bool) -> Vec<Event> {
    let end = time::now_ns() + 5_000_000_000;
    let mut v = Vec::new();
    while time::now_ns() < end && !done(&v) {
        while let Some(e) = input::pop() {
            v.push(e);
        }
        cpu::idle();
    }
    v
}

#[test_case]
fn injected_keys_arrive_as_hid_usages() {
    // A, Shift+1, Up (E0), F1, right Ctrl (E0), keypad Enter (E0), ISO <> key.
    const DOWNS: [u8; 8] = [0x04, 0xE1, 0x1E, 0x52, 0x3A, 0xE4, 0x58, 0x64];
    input::clear();
    kprintln!("VICEBOOT-INPUT-READY: keys");
    let ev = collect(|v| v.iter().filter(|e| matches!(e, Event::Key { down: false, .. })).count() >= DOWNS.len());
    let downs: Vec<u8> = ev.iter().filter_map(|e| if let Event::Key { usage, down: true, .. } = e { Some(*usage) } else { None }).collect();
    let ups: Vec<u8> = ev.iter().filter_map(|e| if let Event::Key { usage, down: false, .. } = e { Some(*usage) } else { None }).collect();
    kprintln!("ps2 keys: down {downs:02x?} up {ups:02x?}");
    assert_eq!(downs, DOWNS, "key presses differ");
    let mut u = ups.clone();
    u.sort_unstable();
    let mut d = DOWNS.to_vec();
    d.sort_unstable();
    assert_eq!(u, d, "every pressed key must be released exactly once");
    assert!(ev.iter().all(|e| matches!(e, Event::Key { source: Source::Ps2, .. })));
    for usage in DOWNS {
        assert!(!input::is_down(usage), "{} still marked down", input::usage_name(usage));
    }
}

#[test_case]
fn injected_mouse_motion_buttons_and_wheel_arrive() {
    input::clear();
    let (aux0, t0) = (ps2::AUX_BYTES.load(core::sync::atomic::Ordering::Relaxed), time::now_ns());
    kprintln!("VICEBOOT-INPUT-READY: mouse");
    let escape = |e: &Event| matches!(e, Event::Key { usage: 0x29, .. });
    let mut ev = collect(|v| v.iter().any(|e| matches!(e, Event::MouseButton { down: false, .. }) || escape(e)));
    if ev.iter().any(escape) {
        // The host can't inject mouse events (VirtualBox) and says so with Escape.
        kprintln!("REPORT-ONLY: mouse injection not available on this host; mouse found = {}", ps2::info().mouse);
        return;
    }
    // The wheel only once the four packets above are read: QEMU's PS/2 queue
    // holds 16 bytes, and an event that finds it full stays pending until the
    // next one, which never comes (the wheel was lost 4 times in ~22 runs).
    kprintln!("VICEBOOT-INPUT-READY: wheel");
    ev.extend(collect(|v| v.iter().any(|e| matches!(e, Event::MouseWheel { .. }))));
    let (dx, dy) = ev.iter().fold((0, 0), |(x, y), e| match e {
        Event::MouseMove { dx, dy, .. } => (x + dx, y + dy),
        _ => (x, y),
    });
    let buttons: Vec<(u8, bool)> =
        ev.iter().filter_map(|e| if let Event::MouseButton { button, down, .. } = e { Some((*button, *down)) } else { None }).collect();
    let wheel: i32 = ev.iter().map(|e| if let Event::MouseWheel { delta, .. } = e { *delta } else { 0 }).sum();
    let aux = ps2::AUX_BYTES.load(core::sync::atomic::Ordering::Relaxed) - aux0;
    kprintln!("ps2 mouse: moved ({dx}, {dy}), buttons {buttons:?}, wheel {wheel}; {aux} AUX bytes in {} ms", (time::now_ns() - t0) / 1_000_000);
    if wheel != 1 {
        kprintln!("ps2 mouse: events {ev:?}");
    }
    assert_eq!((dx, dy), (20, 10), "motion (+y = down)");
    assert_eq!(buttons, [(0, true), (0, false)]);
    assert_eq!(wheel, 1, "wheel up = +1");
}

// Decoder unit tests on byte sequences (no hardware involved).

#[test_case]
fn set1_decoder_handles_extended_fake_shift_and_pause() {
    let mut d = Set1Decoder::new();
    let mut run = |bytes: &[u8]| bytes.iter().filter_map(|&b| d.feed(b)).collect::<Vec<_>>();
    // Print Screen: E0 2A E0 37 ... E0 B7 E0 AA (fake shifts are dropped).
    assert_eq!(run(&[0xE0, 0x2A, 0xE0, 0x37, 0xE0, 0xB7, 0xE0, 0xAA]), [(0x46, true), (0x46, false)]);
    // Pause: E1 1D 45 E1 9D C5 → one press.
    assert_eq!(run(&[0xE1, 0x1D, 0x45, 0xE1, 0x9D, 0xC5]), [(0x48, true)]);
    // ACK and error bytes are not keys; a plain key after them still decodes.
    assert_eq!(run(&[0xFA, 0x00, 0x1E, 0x9E]), [(0x04, true), (0x04, false)]);
    // 0xAA is the release of left Shift in set 1 (once wrongly filtered as "self-test OK").
    assert_eq!(run(&[0x2A, 0xAA]), [(0xE1, true), (0xE1, false)]);
}

#[test_case]
fn mouse_packets_resync_and_sign_extend() {
    input::clear();
    let mut m = MousePacket::new();
    // A stray byte without bit 3, then a packet: x = -3, y = +2 (PS/2 up), left button.
    for b in [0x00, 0x09 | 0x10, 0xFD, 0x02] {
        m.feed(b, false);
    }
    let ev: Vec<Event> = core::iter::from_fn(input::pop).collect();
    assert_eq!(
        ev,
        [Event::MouseMove { dx: -3, dy: -2, source: Source::Ps2 }, Event::MouseButton { button: 0, down: true, source: Source::Ps2 }]
    );
}
