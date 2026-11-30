//! PS/2 keyboard and mouse via the i8042 controller (Phase 3a).
//!
//! Still the internal keyboard/touchpad path of many laptops, and the default
//! in VirtualBox and QEMU. Presence comes from the ACPI FADT ("8042" boot
//! architecture flag) plus a probe, because some firmware gets the flag wrong.
//!
//! The controller's scancode translation stays on, so the keyboard delivers
//! scancode set 1 whatever it natively speaks; `Set1Decoder` turns that into
//! HID usages. The mouse runs in standard 3-byte mode, or IntelliMouse 4-byte
//! mode (wheel) if it accepts the magic sample-rate sequence.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use spin::{Mutex, Once};

use crate::input::{self, Event, Source};
use crate::interrupts::{self, vectors};
use crate::port::{inb, outb};
use crate::{apic, kprintln, time};

const DATA: u16 = 0x60;
const STATUS: u16 = 0x64;
const COMMAND: u16 = 0x64;

const ST_OUTPUT_FULL: u8 = 1 << 0;
const ST_INPUT_FULL: u8 = 1 << 1;
const ST_AUX: u8 = 1 << 5;

const CFG_KBD_IRQ: u8 = 1 << 0;
const CFG_AUX_IRQ: u8 = 1 << 1;
const CFG_KBD_CLOCK_OFF: u8 = 1 << 4;
const CFG_AUX_CLOCK_OFF: u8 = 1 << 5;
const CFG_TRANSLATE: u8 = 1 << 6;

const ACK: u8 = 0xFA;

#[derive(Clone, Copy, Debug, Default)]
pub struct Info {
    pub controller: bool,
    pub keyboard: bool,
    pub mouse: bool,
    /// IntelliMouse (wheel, 4-byte packets).
    pub wheel: bool,
    /// What the ACPI FADT claims (None: no FADT / no info). Only reported: some
    /// firmware clears the flag although the controller exists, so we probe.
    pub fadt_8042: Option<bool>,
}

static INFO: Once<Info> = Once::new();
static WHEEL: AtomicBool = AtomicBool::new(false);
/// Bytes received from each port (diagnostics).
pub static KBD_BYTES: AtomicU64 = AtomicU64::new(0);
pub static AUX_BYTES: AtomicU64 = AtomicU64::new(0);

pub fn info() -> Info {
    INFO.get().copied().unwrap_or_default()
}

fn status() -> u8 {
    // SAFETY: i8042 status port.
    unsafe { inb(STATUS) }
}

/// Wait (bounded) for a condition on the status register.
fn wait(cond: impl Fn(u8) -> bool, ms: u64) -> bool {
    let end = time::now_ns() + ms * 1_000_000;
    while time::now_ns() < end {
        if cond(status()) {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

fn write_cmd(c: u8) -> bool {
    if !wait(|s| s & ST_INPUT_FULL == 0, 50) {
        return false;
    }
    // SAFETY: i8042 command port.
    unsafe { outb(COMMAND, c) };
    true
}

fn write_data(d: u8) -> bool {
    if !wait(|s| s & ST_INPUT_FULL == 0, 50) {
        return false;
    }
    // SAFETY: i8042 data port.
    unsafe { outb(DATA, d) };
    true
}

fn read_data(ms: u64) -> Option<u8> {
    if !wait(|s| s & ST_OUTPUT_FULL != 0, ms) {
        return None;
    }
    // SAFETY: i8042 data port.
    Some(unsafe { inb(DATA) })
}

fn flush() {
    for _ in 0..64 {
        if status() & ST_OUTPUT_FULL == 0 {
            break;
        }
        // SAFETY: draining the output buffer.
        unsafe { inb(DATA) };
    }
}

/// Send a byte to a device (keyboard, or mouse with `aux`) and expect ACK.
fn device_cmd(aux: bool, b: u8) -> bool {
    for _ in 0..3 {
        if aux && !write_cmd(0xD4) {
            return false;
        }
        if !write_data(b) {
            return false;
        }
        match read_data(100) {
            Some(ACK) => return true,
            Some(0xFE) => continue, // resend
            _ => return false,
        }
    }
    false
}

fn read_config() -> Option<u8> {
    write_cmd(0x20).then(|| read_data(50)).flatten()
}

fn write_config(c: u8) -> bool {
    write_cmd(0x60) && write_data(c)
}

/// Reset a device (0xFF): ACK, then self-test result 0xAA (mouse also sends its ID).
fn reset_device(aux: bool) -> bool {
    if !device_cmd(aux, 0xFF) {
        return false;
    }
    let ok = read_data(750) == Some(0xAA);
    if aux {
        let _ = read_data(50); // device ID 0x00
    }
    ok
}

fn mouse_try_wheel() -> bool {
    // IntelliMouse: sample rates 200, 100, 80, then the ID changes from 0 to 3.
    for rate in [200u8, 100, 80] {
        if !(device_cmd(true, 0xF3) && device_cmd(true, rate)) {
            return false;
        }
    }
    device_cmd(true, 0xF2) && read_data(50) == Some(3)
}

pub fn init() -> Info {
    let mut info = Info { fadt_8042: crate::acpi::info().and_then(|a| a.has_8042), ..Info::default() };
    // Probe: a missing controller reads 0xFF on the status port.
    if status() == 0xFF {
        INFO.call_once(|| info);
        return info;
    }
    // Disable both ports, drain, read the configuration.
    let _ = write_cmd(0xAD);
    let _ = write_cmd(0xA7);
    flush();
    let Some(mut cfg) = read_config() else {
        INFO.call_once(|| info);
        return info;
    };
    info.controller = true;
    cfg &= !(CFG_KBD_IRQ | CFG_AUX_IRQ);
    cfg |= CFG_TRANSLATE;
    let _ = write_config(cfg);

    // Controller self test (some controllers reset their config: write it again).
    if write_cmd(0xAA) && read_data(200) == Some(0x55) {
        let _ = write_config(cfg);
    }
    // Second port present if enabling it clears its clock-disable bit.
    let _ = write_cmd(0xA8);
    let dual = read_config().is_some_and(|c| c & CFG_AUX_CLOCK_OFF == 0);
    let _ = write_cmd(0xA7);

    // Port tests: 0x00 = OK.
    let kbd_port = write_cmd(0xAB) && read_data(200) == Some(0x00);
    let aux_port = dual && write_cmd(0xA9) && read_data(200) == Some(0x00);

    if kbd_port {
        let _ = write_cmd(0xAE);
        info.keyboard = reset_device(false) && device_cmd(false, 0xF4);
    }
    if aux_port {
        let _ = write_cmd(0xA8);
        if reset_device(true) && device_cmd(true, 0xF6) {
            info.wheel = mouse_try_wheel();
            info.mouse = device_cmd(true, 0xF4);
        }
    }
    flush();

    // Interrupts: route ISA IRQ 1 / 12 through the I/O APIC, then enable them in the controller.
    WHEEL.store(info.wheel, Ordering::Relaxed);
    if info.keyboard {
        interrupts::register(vectors::PS2_KBD, irq);
        let _ = apic::route_isa_irq(1, vectors::PS2_KBD);
        cfg |= CFG_KBD_IRQ;
        cfg &= !CFG_KBD_CLOCK_OFF;
    }
    if info.mouse {
        interrupts::register(vectors::PS2_AUX, irq);
        let _ = apic::route_isa_irq(12, vectors::PS2_AUX);
        cfg |= CFG_AUX_IRQ;
        cfg &= !CFG_AUX_CLOCK_OFF;
    }
    let _ = write_config(cfg);
    INFO.call_once(|| info);
    info
}

static KBD: Mutex<Set1Decoder> = Mutex::new(Set1Decoder::new());
static MOUSE: Mutex<MousePacket> = Mutex::new(MousePacket::new());

/// IRQ 1 and IRQ 12: drain the controller, route each byte by its AUX bit.
fn irq(_v: u8) {
    loop {
        let s = status();
        if s & ST_OUTPUT_FULL == 0 {
            break;
        }
        // SAFETY: data is available.
        let b = unsafe { inb(DATA) };
        if s & ST_AUX != 0 {
            AUX_BYTES.fetch_add(1, Ordering::Relaxed);
            MOUSE.lock().feed(b, WHEEL.load(Ordering::Relaxed));
        } else {
            KBD_BYTES.fetch_add(1, Ordering::Relaxed);
            if let Some((usage, down)) = KBD.lock().feed(b) {
                input::push(Event::Key { usage, down, source: Source::Ps2 });
            }
        }
    }
}

pub fn report() {
    let i = info();
    kprintln!(
        "ps2: controller={} keyboard={} mouse={} wheel={} (FADT 8042 flag: {:?})",
        i.controller,
        i.keyboard,
        i.mouse,
        i.wheel,
        i.fadt_8042
    );
}

// ---------------------------------------------------------------- scancode set 1

/// Scancode set 1 (as produced by the controller's translation) → HID usage.
pub struct Set1Decoder {
    e0: bool,
    /// Bytes left to skip of an E1 (Pause) sequence.
    e1_skip: u8,
}

/// Non-extended set-1 make codes 0x00..0x58 → HID usage (0 = unused).
const SET1: [u8; 0x59] = [
    0x00, 0x29, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x2A, 0x2B, // 00-0F
    0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x28, 0xE0, 0x04, 0x16, // 10-1F
    0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x35, 0xE1, 0x31, 0x1D, 0x1B, 0x06, 0x19, // 20-2F
    0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0x55, 0xE2, 0x2C, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, // 30-3F
    0x3F, 0x40, 0x41, 0x42, 0x43, 0x53, 0x47, 0x5F, 0x60, 0x61, 0x56, 0x5C, 0x5D, 0x5E, 0x57, 0x59, // 40-4F
    0x5A, 0x5B, 0x62, 0x63, 0x00, 0x00, 0x64, 0x44, 0x45, // 50-58
];

fn set1_extended(code: u8) -> u8 {
    match code {
        0x1C => 0x58, // keypad Enter
        0x1D => 0xE4, // right Ctrl
        0x35 => 0x54, // keypad /
        0x37 => 0x46, // Print Screen
        0x38 => 0xE6, // right Alt (AltGr)
        0x47 => 0x4A, // Home
        0x48 => 0x52, // Up
        0x49 => 0x4B, // Page Up
        0x4B => 0x50, // Left
        0x4D => 0x4F, // Right
        0x4F => 0x4D, // End
        0x50 => 0x51, // Down
        0x51 => 0x4E, // Page Down
        0x52 => 0x49, // Insert
        0x53 => 0x4C, // Delete
        0x5B => 0xE3, // left GUI
        0x5C => 0xE7, // right GUI
        0x5D => 0x65, // Menu
        _ => 0,
    }
}

impl Set1Decoder {
    pub const fn new() -> Self {
        Set1Decoder { e0: false, e1_skip: 0 }
    }

    /// Feed one byte; returns (HID usage, pressed) when a key event is complete.
    pub fn feed(&mut self, b: u8) -> Option<(u8, bool)> {
        if self.e1_skip > 0 {
            self.e1_skip -= 1;
            // Pause: E1 1D 45 E1 9D C5 (press only; it has no release).
            return (self.e1_skip == 0).then_some((0x48, true));
        }
        match b {
            0xE0 => {
                self.e0 = true;
                None
            }
            0xE1 => {
                self.e1_skip = 5;
                None
            }
            // Keyboard error / overrun / ACK / resend: not key data. (0xAA is *not* in
            // this list: in set 1 it is the release of left Shift. The self-test
            // reply 0xAA only follows a reset, which `init` consumes itself.)
            0x00 | 0xFF | 0xFA | 0xFE => {
                self.e0 = false;
                None
            }
            _ => {
                let (code, down) = (b & 0x7F, b & 0x80 == 0);
                let ext = core::mem::replace(&mut self.e0, false);
                // Fake shifts around extended keys (E0 2A / E0 AA / E0 36 / E0 B6): ignore.
                if ext && (code == 0x2A || code == 0x36) {
                    return None;
                }
                let usage = if ext { set1_extended(code) } else { SET1.get(code as usize).copied().unwrap_or(0) };
                (usage != 0).then_some((usage, down))
            }
        }
    }
}

impl Default for Set1Decoder {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- mouse packets

/// Assembles 3-byte (or 4-byte IntelliMouse) packets into input events.
pub struct MousePacket {
    buf: [u8; 4],
    n: usize,
    buttons: u8,
}

impl MousePacket {
    pub const fn new() -> Self {
        MousePacket { buf: [0; 4], n: 0, buttons: 0 }
    }

    pub fn feed(&mut self, b: u8, wheel: bool) {
        // Byte 0 always has bit 3 set: resynchronise on a stray byte.
        if self.n == 0 && b & 0x08 == 0 {
            return;
        }
        self.buf[self.n] = b;
        self.n += 1;
        let len = if wheel { 4 } else { 3 };
        if self.n < len {
            return;
        }
        self.n = 0;
        let f = self.buf[0];
        if f & 0xC0 != 0 {
            return; // X/Y overflow: discard the packet
        }
        let dx = self.buf[1] as i32 - if f & 0x10 != 0 { 256 } else { 0 };
        let dy = self.buf[2] as i32 - if f & 0x20 != 0 { 256 } else { 0 };
        if dx != 0 || dy != 0 {
            // PS/2 Y grows upwards; events use screen orientation.
            input::push(Event::MouseMove { dx, dy: -dy, source: Source::Ps2 });
        }
        let buttons = f & 0x07;
        for i in 0..3u8 {
            let (now, before) = (buttons & (1 << i) != 0, self.buttons & (1 << i) != 0);
            if now != before {
                input::push(Event::MouseButton { button: i, down: now, source: Source::Ps2 });
            }
        }
        self.buttons = buttons;
        if wheel {
            // Low 4 bits: signed wheel movement (+ = towards the user in PS/2 terms).
            let z = ((self.buf[3] << 4) as i8 >> 4) as i32;
            if z != 0 {
                input::push(Event::MouseWheel { delta: -z, source: Source::Ps2 });
            }
        }
    }
}

impl Default for MousePacket {
    fn default() -> Self {
        Self::new()
    }
}
