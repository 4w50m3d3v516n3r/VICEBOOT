//! USB HID tests (Phase 3c). QEMU attaches usb-kbd (id ukbd), usb-mouse
//! (umouse) and usb-tablet (utab) to qemu-xhci; the harness injects input into
//! exactly those devices (QMP input-send-event with `device`) at the markers.
//! Gamepads: QEMU can't emulate one, so the gamepad decoder is tested with a
//! hand-written report descriptor and the XInput decoder with the documented
//! Xbox 360 report layout (both synthetic, clearly not hardware tests).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::vec::Vec;

use kernel::input::{self, Event, PadState, Source};
use kernel::usb::hid::{self, Kind};
use kernel::usb::hidparse::{self, Field};
use kernel::{cpu, kprintln, time};

kernel::test_entry!(test_main);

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

/// Lets input from the previous test's injections arrive, then drops it:
/// waits until no event came for 300 ms (at most 2 s). A full parallel run
/// (2026-12-07) had an absolute report at 0,0 land after the tablet test's
/// `input::clear()`, before the harness sent the tablet's position; on a busy
/// host a report from the step before can come that late.
fn settle() {
    let end = time::now_ns() + 2_000_000_000;
    let mut quiet_since = time::now_ns();
    while time::now_ns() < end && time::now_ns() - quiet_since < 300_000_000 {
        if input::pop().is_some() {
            quiet_since = time::now_ns();
        }
        cpu::idle();
    }
    input::clear();
}

fn usb_source(e: &Event) -> bool {
    matches!(
        e,
        Event::Key { source: Source::Usb(_), .. }
            | Event::MouseMove { source: Source::Usb(_), .. }
            | Event::MouseButton { source: Source::Usb(_), .. }
            | Event::MouseWheel { source: Source::Usb(_), .. }
            | Event::MouseAbs { source: Source::Usb(_), .. }
    )
}

#[test_case]
fn hid_interfaces_classified() {
    let a = hid::attached();
    kprintln!("hid: {a:?}");
    let kinds: Vec<Kind> = a.iter().map(|x| x.1).collect();
    for k in [Kind::Keyboard, Kind::Mouse, Kind::Tablet] {
        assert!(kinds.contains(&k), "no {k:?} attached: {kinds:?}");
    }
}

#[test_case]
fn usb_keyboard_reports_become_key_events() {
    settle();
    kprintln!("VICEBOOT-INPUT-READY: usb-keys");
    // Shift down, A down/up, Shift up, Up down/up, right Ctrl down/up.
    let ev = collect(|v| v.iter().filter(|e| matches!(e, Event::Key { usage: 0xE4, down: false, .. })).count() == 1);
    let keys: Vec<(u8, bool)> = ev.iter().filter_map(|e| if let Event::Key { usage, down, .. } = e { Some((*usage, *down)) } else { None }).collect();
    kprintln!("hid keys: {keys:02x?}");
    assert_eq!(keys, [(0xE1, true), (0x04, true), (0x04, false), (0xE1, false), (0x52, true), (0x52, false), (0xE4, true), (0xE4, false)]);
    assert!(ev.iter().all(usb_source), "every key must come from the USB keyboard");
}

#[test_case]
fn usb_mouse_reports_become_motion_buttons_and_wheel() {
    settle();
    kprintln!("VICEBOOT-INPUT-READY: usb-mouse");
    let ev = collect(|v| v.iter().any(|e| matches!(e, Event::MouseWheel { .. })));
    let (dx, dy) = ev.iter().fold((0, 0), |(x, y), e| if let Event::MouseMove { dx, dy, .. } = e { (x + dx, y + dy) } else { (x, y) });
    let buttons: Vec<(u8, bool)> =
        ev.iter().filter_map(|e| if let Event::MouseButton { button, down, .. } = e { Some((*button, *down)) } else { None }).collect();
    let wheel: i32 = ev.iter().map(|e| if let Event::MouseWheel { delta, .. } = e { *delta } else { 0 }).sum();
    kprintln!("hid mouse: moved ({dx}, {dy}), buttons {buttons:?}, wheel {wheel}");
    assert_eq!((dx, dy), (15, -7));
    assert_eq!(buttons, [(1, true), (1, false)], "right button");
    assert_eq!(wheel, -1, "wheel down");
    assert!(ev.iter().all(usb_source));
}

#[test_case]
fn usb_tablet_reports_absolute_positions() {
    settle();
    kprintln!("VICEBOOT-INPUT-READY: usb-tablet");
    let ev = collect(|v| v.iter().any(|e| matches!(e, Event::MouseAbs { .. })));
    let (x, y, mx, my) = ev
        .iter()
        .rev()
        .find_map(|e| if let Event::MouseAbs { x, y, max_x, max_y, .. } = e { Some((*x, *y, *max_x, *max_y)) } else { None })
        .expect("no absolute position");
    kprintln!("hid tablet: {x}/{mx}, {y}/{my}");
    // QMP sent x = 16384, y = 8192 of 0..32767.
    assert_eq!((mx, my), (32767, 32767));
    assert!(x.abs_diff(16384) <= 2 && y.abs_diff(8192) <= 2, "position {x},{y}");
}

// ---- decoders on synthetic data

#[rustfmt::skip]
const GAMEPAD: &[u8] = &[
    0x05, 0x01, 0x09, 0x05, 0xA1, 0x01,       // Usage Page (Generic Desktop), Usage (Game Pad), Collection (Application)
    0x15, 0x00, 0x26, 0xFF, 0x00,             //   Logical 0..255
    0x75, 0x08, 0x95, 0x02, 0x09, 0x30, 0x09, 0x31, 0x81, 0x02, // X, Y: 2 x 8 bit, Data/Var/Abs
    0x15, 0x00, 0x25, 0x07, 0x75, 0x04, 0x95, 0x01, 0x09, 0x39, 0x81, 0x42, // Hat 0..7, 4 bit, null state
    0x75, 0x04, 0x95, 0x01, 0x81, 0x03,       //   4 bit padding (constant)
    0x05, 0x09, 0x19, 0x01, 0x29, 0x08, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, // 8 buttons
    0xC0,
];

#[test_case]
fn gamepad_descriptor_parses_and_decodes() {
    let rd = hidparse::parse(GAMEPAD).expect("parse");
    assert!(!rd.uses_report_ids);
    let app = &rd.applications[0];
    assert_eq!((app.usage_page, app.usage), (hidparse::PAGE_GENERIC_DESKTOP, hidparse::GD_GAMEPAD));
    let fields: Vec<&Field> = app.fields.iter().filter(|f| !f.is_constant()).collect();
    // X full left (0), Y full down (255), hat right (2), buttons 1 and 8.
    let p = hid::report_pad(&[0x00, 0xFF, 0x02, 0x81], &fields);
    assert_eq!(p, PadState { axes: [-32768, 32767, 0, 0, 0, 0], hat: 2, buttons: 0b1000_0001 });
    // Hat out of range (null state) = centred.
    assert_eq!(hid::report_pad(&[0x80, 0x80, 0x0F, 0x00], &fields).hat, 8);
}

#[test_case]
fn xinput_report_decodes() {
    // Xbox 360: type 0, length 0x14, buttons: up + A, triggers 0 / 255, LX max, LY max (up), RX/RY 0.
    let mut r = [0u8; 20];
    r[1] = 0x14;
    r[2..4].copy_from_slice(&(0x0001u16 | 0x1000).to_le_bytes());
    r[5] = 255;
    r[6..8].copy_from_slice(&32767i16.to_le_bytes());
    r[8..10].copy_from_slice(&32767i16.to_le_bytes());
    let p = hid::decode_xinput(&r).expect("decode");
    assert_eq!(p.hat, 0, "d-pad up");
    assert_eq!(p.buttons, 1, "A is button 0");
    assert_eq!(p.axes[0], 32767);
    assert_eq!(p.axes[1], -32767, "stick up = negative Y (screen orientation)");
    assert_eq!((p.axes[2], p.axes[5]), (-32768, 32767), "triggers");
    assert!(hid::decode_xinput(&[1, 3, 0]).is_none(), "non-input messages are ignored");
}

#[test_case]
fn boot_keyboard_rollover_keeps_nothing() {
    let mut k = [0u64; 4];
    hid::boot_keyboard(&[0x02, 0, 0x04, 0x05, 0, 0, 0, 0], &mut k); // LShift + A + B
    assert!(k[0] & (1 << 4) != 0 && k[0] & (1 << 5) != 0 && k[3] & (1 << (0xE1 - 192)) != 0);
    let mut k = [0u64; 4];
    hid::boot_keyboard(&[0, 0, 1, 1, 1, 1, 1, 1], &mut k);
    assert_eq!(k, [0; 4]);
}
