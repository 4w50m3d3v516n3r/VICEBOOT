//! USB HID class driver (Phase 3c): keyboards, mice, tablets, joysticks and
//! gamepads, plus Xbox 360-style XInput pads (vendor class, not HID).
//!
//! Report protocol with the report descriptor (`hidparse`) for everything; the
//! fixed boot-protocol layout is the fallback for boot keyboards/mice whose
//! descriptor can't be parsed. Every decoded report becomes `input::Event`s.

use alloc::vec::Vec;

use spin::Mutex;

use super::hidparse::{self, Field, ReportDescriptor};
use super::xhci::{CC_SHORT_PACKET, CC_SUCCESS, Controller};
use crate::input::{self, Event, Source};
use crate::sync::IrqMutex;
use crate::kprintln;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyboard,
    Mouse,
    /// Absolute pointer (tablet, touch screen in mouse mode).
    Tablet,
    /// Joystick or gamepad; the number is the pad index (0 = first pad found).
    Gamepad(u8),
    /// Xbox 360-compatible XInput pad.
    XInput(u8),
}

enum Layout {
    Report(ReportDescriptor),
    BootKeyboard,
    BootMouse,
    XInput,
}

struct Hid {
    ctrl: usize,
    slot: u8,
    dci: u8,
    kind: Kind,
    layout: Layout,
    keys: [u64; 4],
    buttons: u32,
    pad: input::PadState,
}

// Taken by `on_report` in the timer interrupt: `IrqMutex` (see sync.rs).
static HIDS: IrqMutex<Vec<Hid>> = IrqMutex::new(Vec::new());
static NEXT_PAD: Mutex<u8> = Mutex::new(0);

fn ctrl_index(c: &Controller) -> usize {
    super::controllers().iter().position(|x| core::ptr::eq(*x, c)).unwrap_or(usize::MAX)
}

/// One line per attached HID interface, for the boot report and tests.
pub fn attached() -> Vec<(u8, Kind)> {
    HIDS.lock().iter().map(|h| (h.slot, h.kind)).collect()
}

fn classify(rd: &ReportDescriptor) -> Option<Kind> {
    use hidparse::*;
    let app = rd.applications.iter().find(|a| a.usage_page == PAGE_GENERIC_DESKTOP && matches!(a.usage, GD_KEYBOARD | GD_MOUSE | GD_POINTER | GD_JOYSTICK | GD_GAMEPAD | GD_MULTI_AXIS))?;
    Some(match app.usage {
        GD_KEYBOARD => Kind::Keyboard,
        GD_MOUSE | GD_POINTER => {
            // Absolute X → tablet.
            let abs = app.fields.iter().any(|f| f.usage_page == PAGE_GENERIC_DESKTOP && !f.is_relative() && (0..f.count as usize).any(|i| f.usage(i) == GD_X));
            if abs { Kind::Tablet } else { Kind::Mouse }
        }
        _ => {
            let mut n = NEXT_PAD.lock();
            *n += 1;
            Kind::Gamepad(*n - 1)
        }
    })
}

/// Claim every HID (and XInput) interface on every enumerated USB device.
pub fn attach_all() {
    for (ci, c) in super::controllers().iter().enumerate() {
        let devices = c.devices.lock().clone();
        for d in devices {
            for itf in &d.config.interfaces {
                let Some(ep) = itf.endpoints.iter().find(|e| e.kind == 3 && e.is_in()) else { continue };
                let xinput = itf.class == 0xFF && itf.subclass == 0x5D && itf.protocol == 0x01;
                if itf.class != super::desc::CLASS_HID && !xinput {
                    continue;
                }
                let (kind, layout) = if xinput {
                    let mut n = NEXT_PAD.lock();
                    *n += 1;
                    (Kind::XInput(*n - 1), Layout::XInput)
                } else {
                    match describe(c, d.slot, itf) {
                        Some(v) => v,
                        None => continue,
                    }
                };
                if kind == Kind::Keyboard {
                    // SET_IDLE(0): report only on change (keyboards may STALL it: harmless).
                    let _ = c.control(d.slot, 0x21, 0x0A, 0, itf.number as u16, None, true);
                }
                let dci = ep.number() * 2 + 1;
                HIDS.lock().push(Hid { ctrl: ci, slot: d.slot, dci, kind, layout, keys: [0; 4], buttons: 0, pad: input::PadState::default() });
                if let Err(e) = c.start_interrupt_in(d.slot, ep, on_report) {
                    kprintln!("usb.hid: slot {} interface {}: {e:?}", d.slot, itf.number);
                }
            }
        }
    }
}

/// Report descriptor → kind + layout; boot protocol fallback for boot keyboards/mice.
fn describe(c: &'static Controller, slot: u8, itf: &super::desc::InterfaceDesc) -> Option<(Kind, Layout)> {
    let len = itf.hid_report_len.unwrap_or(0) as usize;
    if len > 0 {
        let mut buf = alloc::vec![0u8; len];
        if c.control(slot, 0x81, 6, 0x2200, itf.number as u16, Some(&mut buf), false).is_ok() {
            match hidparse::parse(&buf) {
                Ok(rd) => {
                    if let Some(kind) = classify(&rd) {
                        return Some((kind, Layout::Report(rd)));
                    }
                }
                Err(e) => kprintln!("usb.hid: slot {slot} interface {}: report descriptor: {e}", itf.number),
            }
        }
    }
    // Boot protocol (subclass 1): SET_PROTOCOL(0).
    if itf.subclass == 1 && matches!(itf.protocol, 1 | 2) {
        c.control(slot, 0x21, 0x0B, 0, itf.number as u16, None, true).ok()?;
        return Some(if itf.protocol == 1 { (Kind::Keyboard, Layout::BootKeyboard) } else { (Kind::Mouse, Layout::BootMouse) });
    }
    None
}

fn on_report(c: &'static Controller, slot: u8, dci: u8, code: u8, data: &[u8]) {
    if code != CC_SUCCESS && code != CC_SHORT_PACKET {
        return;
    }
    let ci = ctrl_index(c);
    let mut hids = HIDS.lock();
    let Some(h) = hids.iter_mut().find(|h| h.ctrl == ci && h.slot == slot && h.dci == dci) else { return };
    let src = Source::Usb(slot);
    match &h.layout {
        Layout::BootKeyboard => {
            let mut keys = [0u64; 4];
            boot_keyboard(data, &mut keys);
            diff_keys(&mut h.keys, keys, src);
        }
        Layout::BootMouse => {
            if data.len() >= 3 {
                let b = data[0] as u32 & 7;
                emit_buttons(&mut h.buttons, b, src);
                let (dx, dy) = (data[1] as i8 as i32, data[2] as i8 as i32);
                if dx != 0 || dy != 0 {
                    input::push(Event::MouseMove { dx, dy, source: src });
                }
            }
        }
        Layout::XInput => {
            if let Some(p) = decode_xinput(data) {
                if p != h.pad {
                    h.pad = p;
                    if let Kind::XInput(id) = h.kind {
                        input::push(Event::Gamepad { pad: id, state: p, source: src });
                    }
                }
            }
        }
        Layout::Report(rd) => {
            let (id, body) = if rd.uses_report_ids && !data.is_empty() { (data[0], &data[1..]) } else { (0, data) };
            let kind = h.kind;
            let fields: Vec<&Field> = rd.applications.iter().flat_map(|a| a.fields.iter()).filter(|f| f.report_id == id && !f.is_constant()).collect();
            match kind {
                Kind::Keyboard => {
                    if let Some(keys) = report_keys(body, &fields) {
                        diff_keys(&mut h.keys, keys, src);
                    }
                }
                Kind::Mouse | Kind::Tablet => {
                    let m = report_pointer(body, &fields);
                    emit_buttons(&mut h.buttons, m.buttons, src);
                    if kind == Kind::Tablet {
                        if let Some((x, y, mx, my)) = m.abs {
                            input::push(Event::MouseAbs { x, y, max_x: mx, max_y: my, source: src });
                        }
                    } else if m.dx != 0 || m.dy != 0 {
                        input::push(Event::MouseMove { dx: m.dx, dy: m.dy, source: src });
                    }
                    if m.wheel != 0 {
                        input::push(Event::MouseWheel { delta: m.wheel, source: src });
                    }
                }
                Kind::Gamepad(id) => {
                    let p = report_pad(body, &fields);
                    if p != h.pad {
                        h.pad = p;
                        input::push(Event::Gamepad { pad: id, state: p, source: src });
                    }
                }
                Kind::XInput(_) => {}
            }
        }
    }
}

// ---------------------------------------------------------------- decoding (pure)

fn set(keys: &mut [u64; 4], u: u8) {
    keys[u as usize / 64] |= 1 << (u % 64);
}

/// Boot keyboard report: modifiers, reserved, 6 key usages.
pub fn boot_keyboard(r: &[u8], keys: &mut [u64; 4]) {
    if r.len() < 3 {
        return;
    }
    for b in 0..8 {
        if r[0] & (1 << b) != 0 {
            set(keys, 0xE0 + b);
        }
    }
    for &k in &r[2..r.len().min(8)] {
        if k == 1 {
            // ErrorRollOver: too many keys; keep nothing from this report.
            *keys = [0; 4];
            return;
        }
        if k >= 4 {
            set(keys, k);
        }
    }
}

/// Keyboard report (report protocol): variable fields (modifiers, NKRO bitmaps) and arrays.
/// None for a rollover-error report (keep the previous state).
pub fn report_keys(r: &[u8], fields: &[&Field]) -> Option<[u64; 4]> {
    let mut keys = [0u64; 4];
    for f in fields.iter().filter(|f| f.usage_page == hidparse::PAGE_KEYBOARD) {
        for i in 0..f.count {
            let Some(v) = hidparse::extract(r, f, i) else { continue };
            if f.is_variable() {
                let u = f.usage(i as usize);
                if v != 0 && u < 256 {
                    set(&mut keys, u as u8);
                }
            } else {
                if v == 1 {
                    return None; // ErrorRollOver
                }
                let u = f.usage_min as i32 + (v - f.logical_min);
                if v >= f.logical_min && v <= f.logical_max && (4..256).contains(&u) {
                    set(&mut keys, u as u8);
                }
            }
        }
    }
    Some(keys)
}

fn diff_keys(prev: &mut [u64; 4], now: [u64; 4], source: Source) {
    // Releases first, then presses (a modifier released and a key pressed in one report).
    for pass in [false, true] {
        for w in 0..4 {
            let changed = if pass { now[w] & !prev[w] } else { prev[w] & !now[w] };
            for b in 0..64 {
                if changed & (1 << b) != 0 {
                    input::push(Event::Key { usage: (w * 64 + b) as u8, down: pass, source });
                }
            }
        }
    }
    *prev = now;
}

fn emit_buttons(prev: &mut u32, now: u32, source: Source) {
    for b in 0..32u8 {
        let (n, p) = (now & (1 << b) != 0, *prev & (1 << b) != 0);
        if n != p {
            input::push(Event::MouseButton { button: b, down: n, source });
        }
    }
    *prev = now;
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub buttons: u32,
    pub dx: i32,
    pub dy: i32,
    pub wheel: i32,
    /// Absolute (x, y, max_x, max_y) for tablets.
    pub abs: Option<(u32, u32, u32, u32)>,
}

pub fn report_pointer(r: &[u8], fields: &[&Field]) -> Pointer {
    use hidparse::*;
    let mut p = Pointer::default();
    let (mut ax, mut ay) = (None, None);
    for f in fields {
        for i in 0..f.count {
            let Some(v) = extract(r, f, i) else { continue };
            match (f.usage_page, f.usage(i as usize)) {
                (PAGE_BUTTON, u) if (1..=32).contains(&u) && v != 0 => p.buttons |= 1 << (u - 1),
                (PAGE_GENERIC_DESKTOP, GD_X) if f.is_relative() => p.dx += v,
                (PAGE_GENERIC_DESKTOP, GD_Y) if f.is_relative() => p.dy += v,
                (PAGE_GENERIC_DESKTOP, GD_X) => ax = Some(((v - f.logical_min).max(0) as u32, (f.logical_max - f.logical_min) as u32)),
                (PAGE_GENERIC_DESKTOP, GD_Y) => ay = Some(((v - f.logical_min).max(0) as u32, (f.logical_max - f.logical_min) as u32)),
                (PAGE_GENERIC_DESKTOP, GD_WHEEL) => p.wheel += v,
                _ => {}
            }
        }
    }
    if let (Some((x, mx)), Some((y, my))) = (ax, ay) {
        p.abs = Some((x, y, mx, my));
    }
    p
}

/// Map a logical value to -32768..=32767.
fn norm(v: i32, min: i32, max: i32) -> i16 {
    if max <= min {
        return 0;
    }
    let t = (v.clamp(min, max) - min) as i64 * 65535 / (max - min) as i64;
    (t - 32768) as i16
}

pub fn report_pad(r: &[u8], fields: &[&Field]) -> input::PadState {
    use hidparse::*;
    let mut p = input::PadState { hat: 8, ..Default::default() };
    for f in fields {
        for i in 0..f.count {
            let Some(v) = extract(r, f, i) else { continue };
            match (f.usage_page, f.usage(i as usize)) {
                (PAGE_BUTTON, u) if (1..=32).contains(&u) && v != 0 => p.buttons |= 1 << (u - 1),
                (PAGE_GENERIC_DESKTOP, u @ GD_X..=GD_RZ) => p.axes[(u - GD_X) as usize] = norm(v, f.logical_min, f.logical_max),
                (PAGE_GENERIC_DESKTOP, GD_HAT) => {
                    let span = f.logical_max - f.logical_min;
                    p.hat = if v < f.logical_min || v > f.logical_max {
                        8 // null state = centred
                    } else if span == 3 {
                        ((v - f.logical_min) * 2) as u8 // 4-way hat
                    } else {
                        (v - f.logical_min).min(7) as u8
                    };
                }
                _ => {}
            }
        }
    }
    p
}

/// Xbox 360 wired controller input report (20 bytes, message type 0x00).
pub fn decode_xinput(r: &[u8]) -> Option<input::PadState> {
    if r.len() < 14 || r[0] != 0x00 || r[1] < 0x14 {
        return None;
    }
    let b = u16::from_le_bytes([r[2], r[3]]);
    let s = |i: usize| i16::from_le_bytes([r[i], r[i + 1]]);
    let hat = match (b & 1 != 0, b & 2 != 0, b & 4 != 0, b & 8 != 0) {
        (true, false, false, false) => 0,
        (true, false, false, true) => 1,
        (false, false, false, true) => 2,
        (false, true, false, true) => 3,
        (false, true, false, false) => 4,
        (false, true, true, false) => 5,
        (false, false, true, false) => 6,
        (true, false, true, false) => 7,
        _ => 8,
    };
    // Buttons: A B X Y LB RB Back Start LS RS Guide → bits 0..10.
    let map = [0x1000, 0x2000, 0x4000, 0x8000, 0x0100, 0x0200, 0x0020, 0x0010, 0x0040, 0x0080, 0x0400];
    let buttons = map.iter().enumerate().fold(0u32, |acc, (i, &m)| if b & m != 0 { acc | 1 << i } else { acc });
    // Sticks: XInput Y is up-positive; events use screen orientation (down-positive).
    let inv = |v: i16| v.saturating_neg().max(-32768);
    let trig = |v: u8| (v as i32 * 65535 / 255 - 32768) as i16;
    Some(input::PadState { axes: [s(6), inv(s(8)), trig(r[4]), s(10), inv(s(12)), trig(r[5])], hat, buttons })
}

pub fn report() {
    for (slot, kind) in attached() {
        kprintln!("usb.hid: slot {slot} {kind:?}");
    }
}
