//! c64::ui: menus and boxes, worked with keys; and that everything looks as before afterwards.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{Desk, Entry, Menu};
use c64_test::{Log, log};

const UP: u8 = 0x91;
const DOWN: u8 = 0x11;
const LEFT: u8 = 0x9D;
const RIGHT: u8 = 0x1D;
const RETURN: u8 = 0x0D;
const STOP: u8 = 0x03;
const F1: u8 = 0x85;
const F3: u8 = 0x86;
const F5: u8 = 0x87;

const MENUS: &[Menu<u8>] = &[
    Menu::new("One", &[Entry::new("First", Key::F(1), 11), Entry::new("Second ...", Key::F(3), 12), Entry::new("Third", Key::Char('t'), 13)]),
    Menu::new("A longer title", &[Entry::new("X", Key::F(5), 21)]),
    Menu::new("Three", &[Entry::new("Wide enough to be moved to the left", Key::Delete, 31), Entry::new("End", Key::Home, 32)]),
];

/// As if these keys (PETSCII) had been typed: up to 10.
fn type_keys(codes: &[u8]) {
    mem::without_irqs(|| {
        for (at, c) in (0x0277..).zip(codes) {
            mem::ram_write(at, *c);
        }
        // SAFETY: the KERNAL's number of keys in the buffer.
        unsafe { core::ptr::write_volatile(0xC6 as *mut u8, codes.len() as u8) };
    });
}

/// A number for all dots of the picture from line `from` on: different with nearly every change.
fn picture(from: u8) -> u16 {
    let mut sum = 0x1541u16;
    let mut bytes = [0; 200];
    for at in (0xE000 + (from >> 3) as u16 * 320..0xE000 + 8000).step_by(200) {
        let n = (0xE000 + 8000 - at).min(200) as usize;
        mem::ram_copy_out(at, &mut bytes);
        for b in bytes.iter().take(n) {
            sum = (sum ^ *b as u16).wrapping_mul(0x6255).rotate_left(3);
        }
    }
    sum
}

fn desk() -> Desk {
    let mut desk = Desk::open("Test");
    desk.window("Window");
    for row in 0..13 {
        desk.text(row, row * 5, "Some text that can be covered by a box");
    }
    desk
}

/// These keys choose this entry, and take all the keys that were typed.
fn chosen(desk: &mut Desk, keys: &[u8], want: u8) {
    type_keys(keys);
    let got = desk.choose(MENUS);
    if got != want || keyboard::key().is_some() {
        log!("got ");
        Log::number(got as u16);
        log!(" instead of ");
        Log::number(want as u16);
        panic!("the menu");
    }
}

fn menus() {
    let mut desk = desk();
    chosen(&mut desk, &[F5], 21);
    let before = picture(0);
    // At once, with keys that mean nothing here before them.
    chosen(&mut desk, &[F1], 11);
    chosen(&mut desk, &[b'Q', RIGHT, STOP, F3], 12);
    chosen(&mut desk, &[b'T'], 13);
    // Through the menus; behind the last entry comes the first one.
    chosen(&mut desk, &[RETURN, RETURN], 11);
    chosen(&mut desk, &[DOWN, DOWN, RETURN], 12);
    chosen(&mut desk, &[RETURN, UP, RETURN], 13);
    chosen(&mut desk, &[RETURN, DOWN, DOWN, DOWN, RETURN], 11);
    chosen(&mut desk, &[RETURN, RIGHT, RETURN], 21);
    chosen(&mut desk, &[RETURN, LEFT, DOWN, RETURN], 32);
    chosen(&mut desk, &[RETURN, RIGHT, RIGHT, RIGHT, RETURN], 11);
    // An entry's key while its menu is open, and that of another menu, which does nothing there.
    chosen(&mut desk, &[RETURN, F5, F3], 12);
    // Closed, and then something else. The arrow key opens and closes, too.
    chosen(&mut desk, &[RETURN, STOP, F5], 21);
    chosen(&mut desk, &[0x5F, 0x5F, F5], 21);
    assert!(picture(0) == before);
}

/// An entry for each code of the KERNAL, 1 to 255.
const KEYS: [Entry<u8>; 255] = {
    let mut e = [const { Entry::new("", Key::Other(0), 0) }; 255];
    let mut n = 0;
    while n < 255 {
        e[n] = Entry::new("", Key::from_petscii(n as u8 + 1), n as u8 + 1);
        n += 1;
    }
    e
};
const ALL: &[Menu<u8>] = &[Menu::new("All", &KEYS)];

/// Each key finds its entry.
fn keys() {
    let mut desk = desk();
    for code in 1..=255 {
        // The second set of capital letters, which no key has.
        if matches!(code, 0x61..=0x7A) {
            continue;
        }
        type_keys(&[code]);
        let got = desk.choose(ALL);
        if Key::from_petscii(got) != Key::from_petscii(code) {
            Log::number(code as u16);
            log!(" chose ");
            Log::number(got as u16);
            panic!("the keys");
        }
    }
}

fn boxes() {
    let mut desk = desk();
    let before = picture(0);
    let mut confirm = |keys: &[u8]| {
        type_keys(keys);
        let answer = desk.confirm("Delete", "Really?", "Delete");
        assert!(keyboard::key().is_none());
        answer
    };
    assert!(!confirm(&[RETURN]));
    assert!(!confirm(&[STOP]));
    assert!(confirm(&[LEFT, RETURN]));
    assert!(confirm(&[b'Q', RIGHT, b' ']));
    assert!(!confirm(&[LEFT, RIGHT, RETURN]));
    assert!(!confirm(&[LEFT, STOP]));
    type_keys(&[LEFT, RETURN]);
    desk.message("", "");
    // Much more than 5 lines, and words longer than a line.
    type_keys(&[STOP]);
    desk.message(LONG, LONG);
    type_keys(&[RETURN]);
    desk.message("£££", "££££££££££££££££££££££££££££££££££££££££££££££££££££££££££££££££££££");
    assert!(picture(0) == before);
}

const LONG: &str = "Abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz and a text that goes on and on, because somebody \
had a lot to say about the disk in drive 8, its label, its colour and the weather on the day when it was bought, and never found an end, so \
that the box has to stop somewhere, which it does after the fifth line, whatever was still to come after that.";

/// Clock cycles until these keys have done their work; in units of 100.
fn cycles(keys: &[u8], f: impl FnOnce()) -> u16 {
    use c64::cia::{CIA2, ControlA, ControlB};
    type_keys(keys);
    CIA2.set_timer_a(0xFFFF);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    f();
    CIA2.control_a().write(ControlA::empty());
    let n = (((0xFFFF - CIA2.timer_b()) as u32) << 16 | (0xFFFF - CIA2.timer_a()) as u32) / 100;
    Log::number(n as u16);
    log!("00 cycles ");
    n as u16
}

/// The times: the bar with the titles alone, one step in an open menu, a menu that opens and closes, a question.
fn times() {
    let mut desk = desk();
    let titles = cycles(&[F5], || _ = desk.choose(MENUS));
    let menu = cycles(&[RETURN, STOP, F5], || _ = desk.choose(MENUS)) - titles;
    let step = cycles(&[RETURN, DOWN, STOP, F5], || _ = desk.choose(MENUS)) - titles - menu;
    let question = cycles(&[STOP], || _ = desk.confirm("Delete", "Really delete this article?", "Delete"));
    log!("= menu ");
    Log::number(menu);
    log!("00, step ");
    Log::number(step);
    log!("00\n");
    assert!(menu < 3000 && step < 1000 && question < 5000);
}

c64_test::tests_small!(menus, keys, boxes, times);
