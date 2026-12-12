//! c64-kernal: the keyboard, and c64's `screen::read_line`. Keys come into the KERNAL's
//! buffer by hand, and once through the KERNAL's scan of the keyboard.
#![no_std]
#![no_main]

use c64::keyboard::{Modifiers, Repeat};
use c64::prelude::*;
use c64::sys::cia::CIA1;
use c64_mem::without_irqs;

fn peek(a: u16) -> u8 {
    // SAFETY: a memory read.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn poke(a: u16, v: u8) {
    // SAFETY: the KERNAL's variables.
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

/// As if these keys (PETSCII) had been typed.
fn type_keys(codes: &[u8]) {
    without_irqs(|| {
        for (i, c) in codes.iter().enumerate() {
            poke(0x0277 + i as u16, *c);
        }
        poke(0xC6, codes.len() as u8);
    });
}

#[track_caller]
#[inline(never)]
fn next_is(want: Option<Key>) {
    let got = keyboard::key();
    assert!(got == want, "{got:?} instead of {want:?}");
}

fn keys_in_their_order() {
    keyboard::clear();
    next_is(None);
    type_keys(&[0x41, 0xC1, b'7', 0x0D, 0x14, 0x94, 0x91, 0x11, 0x9D, 0x1D]);
    next_is(Some(Key::Char('a')));
    next_is(Some(Key::Char('A')));
    next_is(Some(Key::Char('7')));
    next_is(Some(Key::Return));
    next_is(Some(Key::Delete));
    next_is(Some(Key::Insert));
    next_is(Some(Key::Up));
    next_is(Some(Key::Down));
    next_is(Some(Key::Left));
    next_is(Some(Key::Right));
    next_is(None);
    type_keys(&[0x41, 0x42]);
    keyboard::clear();
    next_is(None);
    type_keys(&[0x42]);
    assert!(keyboard::wait_key() == Key::Char('b'));
}

fn every_special_key() {
    for (code, key) in [
        (0x8D, Key::Return), (0x13, Key::Home), (0x93, Key::Clear), (0x03, Key::Stop), (0x83, Key::Run), (0x85, Key::F(1)), (0x86, Key::F(3)), (0x87, Key::F(5)),
        (0x88, Key::F(7)), (0x89, Key::F(2)), (0x8A, Key::F(4)), (0x8B, Key::F(6)), (0x8C, Key::F(8)), (0x5C, Key::Char('£')), (0x5E, Key::Char('↑')),
        (0x5F, Key::Char('←')), (0xA0, Key::Char(' ')), (0x90, Key::Other(0x90)), (0xA9, Key::Other(0xA9)), (b'@', Key::Char('@')),
    ] {
        let k = Key::from_petscii(code);
        assert!(k == key, "{code:#X}: {k:?}");
    }
}

/// Row `row` of the keyboard low while `f` runs, so that the KERNAL doesn't see "no key".
/// All eight keys of the row are pressed then, but in the end the KERNAL finds its empty
/// key 64: the row is also low when it selects no column.
fn pull_row(row: u8, f: impl FnOnce()) {
    without_irqs(|| {
        CIA1.prb().write(!(1 << row));
        CIA1.ddrb().write(1 << row);
        f();
        CIA1.ddrb().write(0);
        CIA1.prb().write(0xFF);
        // Nothing pressed any more.
        raw::scnkey();
    })
}

/// The key with this number (column * 8 + row) is pressed while `f` runs. The KERNAL's scan
/// runs as always; then, through its vector $028F, the number it found is replaced.
fn press(number: u8, f: impl FnOnce()) {
    // LDA #number; STA $CB; JMP $EB48 (what $028F points to normally)
    for (i, b) in [0xA9, number, 0x85, 0xCB, 0x4C, 0x48, 0xEB].into_iter().enumerate() {
        poke(0x0340 + i as u16, b);
    }
    without_irqs(|| {
        poke(0x028F, 0x40);
        poke(0x0290, 0x03);
        pull_row(0, f);
        poke(0x028F, 0x48);
        poke(0x0290, 0xEB);
        raw::scnkey();
    });
}

const ONE: u8 = 7 * 8;
const Q: u8 = 7 * 8 + 6;
const DOWN: u8 = 7;

fn through_the_scan() {
    keyboard::clear();
    press(ONE, raw::scnkey);
    next_is(Some(Key::Char('1')));
    press(Q, raw::scnkey);
    next_is(Some(Key::Char('q')));
    press(DOWN, raw::scnkey);
    next_is(Some(Key::Down));
    next_is(None);
    // Row 4 has the right SHIFT, row 2 CTRL, row 5 the C= key.
    let nothing = Modifiers { shift: false, commodore: false, control: false };
    assert!(keyboard::modifiers() == nothing);
    for (row, want) in [(4, Modifiers { shift: true, ..nothing }), (2, Modifiers { control: true, ..nothing }), (5, Modifiers { commodore: true, ..nothing })] {
        pull_row(row, || {
            raw::scnkey();
            let m = keyboard::modifiers();
            assert!(m == want, "{m:?}");
        });
    }
    assert!(keyboard::modifiers() == nothing);
    keyboard::clear();
}

/// How many keys come when one is held for 60 looks at the keyboard: a second. (They are
/// taken out at once: the KERNAL repeats a key only when its buffer is empty.)
fn held(number: u8) -> u8 {
    keyboard::clear();
    let mut n = 0;
    press(number, || {
        for _ in 0..60 {
            raw::scnkey();
            n += peek(0xC6);
            keyboard::clear();
        }
    });
    n
}

fn repeating() {
    assert!(held(ONE) == 1, "only the cursor keys repeat");
    // The first, then after 16 looks every 4th.
    let n = held(DOWN);
    assert!((10..=13).contains(&n), "{n} keys");
    keyboard::set_repeat(Repeat::All);
    assert!((10..=13).contains(&held(ONE)));
    keyboard::set_repeat(Repeat::None);
    assert!(held(ONE) == 1 && held(DOWN) == 1);
    keyboard::set_repeat(Repeat::CursorKeys);
}

fn getin_is_the_same_buffer() {
    type_keys(&[0x58]);
    assert!(raw::getin() == 0x58);
    assert!(raw::getin() == 0);
    // key() is the keyboard, also while GETIN would read from a file.
    raw::setlfs(1, 3, 0);
    raw::setnam(b"");
    raw::open().unwrap();
    raw::chkin(1).unwrap();
    type_keys(&[0x59]);
    next_is(Some(Key::Char('y')));
    raw::clrchn();
    raw::clall();
}

/// The character at a place of the screen, as ASCII (small letters and signs).
fn at(column: u16, row: u16) -> u8 {
    match peek(0x0400 + row * 40 + column) {
        c @ 1..=26 => c + 0x60,
        c => c,
    }
}

fn a_line_is_read() {
    screen::clear();
    print!("name ");
    // A key that does nothing, and one too many deleted.
    type_keys(&[0x41, 0x14, 0x14, 0x42, 0x85, 0xC3, b'4', 0x0D]);
    let mut b = [0; 10];
    let t = screen::read_line(&mut b);
    assert!(t == "bC4", "{t}");
    assert!(at(5, 0) == b'b' && at(6, 0) == b'C' && at(7, 0) == b'4' && at(8, 0) == b' ');
    assert!(at(4, 0) == b' ' && at(3, 0) == b'e');
    assert!(screen::cursor() == (0, 1));
    // No more than fits.
    type_keys(&[0x41, 0x42, 0x43, 0x44, 0x0D]);
    let mut b = [0; 3];
    assert!(screen::read_line(&mut b) == "abc");
    assert!(at(2, 1) == b'c' && at(3, 1) == b' ');
    // Nothing typed.
    type_keys(&[0x0D]);
    assert!(screen::read_line(&mut b).is_empty());
    type_keys(&[0x0D]);
    assert!(screen::read_line(&mut []).is_empty());
}

fn over_the_end_of_a_row() {
    screen::clear();
    screen::move_to(38, 24);
    // Two fit, then the screen scrolls; back over the edge and forward again.
    type_keys(&[0x41, 0x42, 0x43, 0x14, 0x14, 0x58, 0x59, 0x0D]);
    let mut b = [0; 10];
    assert!(screen::read_line(&mut b) == "axy");
    let got = [at(38, 23), at(39, 23), at(0, 24), at(1, 24)];
    assert!(got == *b"axy ", "{got:?}");
    assert!(screen::cursor() == (0, 25));
}

c64_test::tests!(keys_in_their_order, every_special_key, through_the_scan, repeating, getin_is_the_same_buffer, a_line_is_read, over_the_end_of_a_row);
