//! Input event core (Phase 3).
//!
//! Every input driver (PS/2 today, USB HID next) turns its hardware reports into
//! `Event`s. Keys are identified by **USB HID usage IDs** (usage page 0x07,
//! "Keyboard/Keypad"), whatever the hardware: a PS/2 "A" and a USB "A" are the
//! same event. Positional mapping to the C64 keyboard happens on top of that
//! (keymap, Phase 3d).
//!
//! Drivers push from interrupt context; consumers pop. The queue is bounded:
//! if nobody reads, the oldest events are dropped and counted.

use alloc::collections::VecDeque;
use core::sync::atomic::{AtomicU64, Ordering};

use spin::Mutex;

/// Where an event came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Ps2,
    /// USB device address.
    Usb(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// `usage`: HID usage ID on page 0x07 (e.g. 0x04 = A, 0xE1 = left shift).
    Key { usage: u8, down: bool, source: Source },
    /// Relative motion in screen orientation (+x right, +y down).
    MouseMove { dx: i32, dy: i32, source: Source },
    /// 0 = left, 1 = right, 2 = middle, 3.. = extra buttons.
    MouseButton { button: u8, down: bool, source: Source },
    /// Wheel detents, + = away from the user (scroll up).
    MouseWheel { delta: i32, source: Source },
    /// Absolute pointer (tablet): position within 0..=max on each axis.
    MouseAbs { x: u32, y: u32, max_x: u32, max_y: u32, source: Source },
    /// Joystick/gamepad state changed (`pad` = pad index, 0 = first found).
    Gamepad { pad: u8, state: PadState, source: Source },
}

/// A joystick/gamepad's full state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadState {
    /// X, Y, Z, Rx, Ry, Rz scaled to -32768..=32767 (+Y = down, like the screen).
    /// XInput pads: left stick X/Y, left trigger, right stick X/Y, right trigger.
    pub axes: [i16; 6],
    /// Hat / D-pad: 0 = up, then clockwise in 45° steps to 7 = up-left; 8 = centred.
    pub hat: u8,
    /// Button n is bit n (HID button usage n+1).
    pub buttons: u32,
}

impl Default for PadState {
    fn default() -> Self {
        PadState { axes: [0; 6], hat: 8, buttons: 0 }
    }
}

const CAPACITY: usize = 4096;

static QUEUE: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
/// Events lost because the queue was full.
pub static DROPPED: AtomicU64 = AtomicU64::new(0);
/// Keys currently held down (bit per HID usage).
static DOWN: Mutex<[u64; 4]> = Mutex::new([0; 4]);

/// Queue an event (any context, interrupts included).
pub fn push(e: Event) {
    crate::memory::critical(|| {
        if let Event::Key { usage, down, .. } = e {
            let mut d = DOWN.lock();
            let (w, b) = (usage as usize / 64, usage as u64 % 64);
            if down {
                d[w] |= 1 << b;
            } else {
                d[w] &= !(1 << b);
            }
        }
        let mut q = QUEUE.lock();
        if q.len() >= CAPACITY {
            q.pop_front();
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
        q.push_back(e);
    })
}

/// Take the oldest event.
pub fn pop() -> Option<Event> {
    crate::memory::critical(|| QUEUE.lock().pop_front())
}

/// Something is queued.
pub fn pending() -> bool {
    crate::memory::critical(|| !QUEUE.lock().is_empty())
}

/// Drop everything queued (tests start from a clean state).
pub fn clear() {
    crate::memory::critical(|| QUEUE.lock().clear())
}

/// Whether the key with HID usage `usage` is currently held.
pub fn is_down(usage: u8) -> bool {
    crate::memory::critical(|| DOWN.lock()[usage as usize / 64] & (1 << (usage as u64 % 64)) != 0)
}

/// Readable name for a HID keyboard usage (logs, tests, the debug console).
pub fn usage_name(u: u8) -> &'static str {
    const LETTERS: [&str; 26] = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"];
    const DIGITS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    const F: [&str; 12] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];
    match u {
        0x04..=0x1D => LETTERS[(u - 0x04) as usize],
        0x1E..=0x27 => DIGITS[(u - 0x1E) as usize],
        0x28 => "Enter",
        0x29 => "Escape",
        0x2A => "Backspace",
        0x2B => "Tab",
        0x2C => "Space",
        0x2D => "-",
        0x2E => "=",
        0x2F => "[",
        0x30 => "]",
        0x31 => "\\",
        0x33 => ";",
        0x34 => "'",
        0x35 => "`",
        0x36 => ",",
        0x37 => ".",
        0x38 => "/",
        0x39 => "CapsLock",
        0x3A..=0x45 => F[(u - 0x3A) as usize],
        0x46 => "PrintScreen",
        0x47 => "ScrollLock",
        0x48 => "Pause",
        0x49 => "Insert",
        0x4A => "Home",
        0x4B => "PageUp",
        0x4C => "Delete",
        0x4D => "End",
        0x4E => "PageDown",
        0x4F => "Right",
        0x50 => "Left",
        0x51 => "Down",
        0x52 => "Up",
        0x53 => "NumLock",
        0x54 => "KP/",
        0x55 => "KP*",
        0x56 => "KP-",
        0x57 => "KP+",
        0x58 => "KPEnter",
        0x59..=0x61 => ["KP1", "KP2", "KP3", "KP4", "KP5", "KP6", "KP7", "KP8", "KP9"][(u - 0x59) as usize],
        0x62 => "KP0",
        0x63 => "KP.",
        0x64 => "ISO<>",
        0x65 => "Menu",
        0xE0 => "LCtrl",
        0xE1 => "LShift",
        0xE2 => "LAlt",
        0xE3 => "LGUI",
        0xE4 => "RCtrl",
        0xE5 => "RShift",
        0xE6 => "RAlt",
        0xE7 => "RGUI",
        _ => "?",
    }
}
