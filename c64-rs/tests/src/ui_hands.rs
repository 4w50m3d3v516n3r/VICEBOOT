//! Somebody who types and clicks, for the tests of forms: `mod hands` with this file.
#![allow(dead_code, unused_imports)]

use c64::mem::ZeroPage;
use c64::prelude::*;
use c64::ui::{self, Desk, Lines, play_lines};
use c64_test::{Log, log};

// Keys, in PETSCII: small letters here are small letters there.
pub const UP: u8 = 0x91;
pub const DOWN: u8 = 0x11;
pub const LEFT: u8 = 0x9D;
pub const RIGHT: u8 = 0x1D;
pub const RETURN: u8 = 0x0D;
pub const STOP: u8 = 0x03;
pub const DEL: u8 = 0x14;
pub const HOME: u8 = 0x13;
pub const CLR: u8 = 0x93;
pub const F1: u8 = 0x85;

// ---- Somebody who types and clicks: one thing at each look ----

#[derive(Clone, Copy)]
pub enum Do {
    /// Text as ASCII: capital letters are typed with SHIFT.
    Type(&'static str),
    Press(&'static [u8]),
    /// The pointer goes there (by itself) and clicks.
    Click(u8, u8),
}
pub use Do::*;

static STEPS: ZeroPage<&[Do]> = ZeroPage::new(&[]);
static AT: ZeroPage<u8> = ZeroPage::new(0);
static MOUSE: ZeroPage<(u8, u8)> = ZeroPage::new((0, 0));
static POINTER: ZeroPage<(i16, i16)> = ZeroPage::new((160, 100));
static RESTED: ZeroPage<u8> = ZeroPage::new(0);

fn key(code: u8) {
    mem::without_irqs(|| {
        mem::ram_write(0x0277, code);
        // SAFETY: the KERNAL's number of keys in the buffer.
        unsafe { core::ptr::write_volatile(0xC6 as *mut u8, 1) };
    });
}

fn somebody() -> Lines {
    let mut button = false;
    // SAFETY: as above.
    let waiting = unsafe { core::ptr::read_volatile(0xC6 as *const u8) } != 0;
    if let (Some((now, rest)), false) = (STEPS.get().split_first(), waiting) {
        let at = AT.get() as usize;
        AT.set(at as u8 + 1);
        let typed = match now {
            Type(text) => text.as_bytes().get(at).map(|c| if c.is_ascii_lowercase() { c - 0x20 } else if c.is_ascii_uppercase() { c + 0x80 } else { *c }),
            Press(keys) => keys.get(at).copied(),
            Click(x, y) => {
                AT.set(0);
                let (px, py) = POINTER.get();
                let (dx, dy) = ((*x as i16 - px).clamp(-31, 31), (*y as i16 - py).clamp(-31, 31));
                POINTER.set((px + dx, py + dy));
                let (mx, my) = MOUSE.get();
                MOUSE.set((mx.wrapping_add((2 * dx) as u8), my.wrapping_sub((2 * dy) as u8)));
                RESTED.set(if dx == 0 && dy == 0 { RESTED.get() + 1 } else { 0 });
                button = RESTED.get() == 2;
                if RESTED.get() == 3 {
                    RESTED.set(0);
                    STEPS.set(rest);
                }
                None
            }
        };
        match (typed, now) {
            (Some(code), _) => key(code),
            (None, Click(..)) => {}
            _ => {
                AT.set(0);
                STEPS.set(rest);
            }
        }
    }
    let (mx, my) = MOUSE.get();
    Lines { stick: 0, button, mouse_x: mx & 0x7E, mouse_y: my & 0x7E }
}

pub fn new_desk() -> Desk {
    play_lines(None);
    let desk = Desk::open("Test");
    POINTER.set((160, 100));
    MOUSE.set((position(c64::sid::POTX.read()), position(c64::sid::POTY.read())));
    play_lines(Some(somebody));
    desk
}

/// The mouse's position without the bits that mean nothing.
fn position(pot: u8) -> u8 {
    pot & 0x7E
}

#[track_caller]
pub fn is(right: bool) {
    if !right {
        log!("after a form, line ");
        Log::number(core::panic::Location::caller().line() as u16);
        panic!("the form");
    }
}

#[track_caller]
pub fn run(desk: &mut Desk, fields: &mut [ui::Field], steps: &'static [Do]) -> bool {
    STEPS.set(steps);
    AT.set(0);
    let ok = desk.form("Form", fields);
    // All of it was needed. (After the last key or click, the step itself may still be there.)
    is(STEPS.get().len() <= 1);
    STEPS.set(&[]);
    ok
}

// ---- The same for the terminal ----

pub fn new_terminal() -> ui::Terminal {
    play_lines(None);
    let terminal = ui::Terminal::open("Test");
    POINTER.set((160, 100));
    MOUSE.set((position(c64::sid::POTX.read()), position(c64::sid::POTY.read())));
    play_lines(Some(somebody));
    terminal
}

/// These steps, for what comes next: a form, the menus, a box.
pub fn play(steps: &'static [Do]) {
    STEPS.set(steps);
    AT.set(0);
}

/// All steps were needed. (After the last key or click, the step itself may still be there.)
#[track_caller]
pub fn played() {
    is(STEPS.get().len() <= 1);
    STEPS.set(&[]);
}

#[track_caller]
pub fn run_term(terminal: &mut ui::Terminal, fields: &mut [ui::Field], steps: &'static [Do]) -> bool {
    play(steps);
    let ok = terminal.form("Form", fields);
    played();
    ok
}

/// Does the terminal's screen show this ASCII text at this place? Reversed or not.
pub fn shows(row: u8, column: u8, text: &str) -> bool {
    text.bytes().enumerate().all(|(i, c)| {
        let code = match c {
            b'@' => 0,
            b'a'..=b'z' => c - 0x60,
            b'_' => 100,
            _ => c,
        };
        screen(row, column + i as u8) & 0x7F == code
    })
}

/// The screen code at this place, and its colour.
pub fn screen(row: u8, column: u8) -> u8 {
    // SAFETY: the text screen.
    unsafe { core::ptr::read_volatile((0x0400 + row as u16 * 40 + column as u16) as *const u8) }
}

pub fn color_at(row: u8, column: u8) -> u8 {
    // SAFETY: the colour RAM; its upper four bits mean nothing.
    unsafe { core::ptr::read_volatile((0xD800 + row as u16 * 40 + column as u16) as *const u8) & 0x0F }
}

/// Where the pointer clicks for a column and row of the terminal: the middle of the character.
pub const fn at(column: u8, row: u8) -> Do {
    Click(column * 8 + 4, row * 8 + 4)
}
