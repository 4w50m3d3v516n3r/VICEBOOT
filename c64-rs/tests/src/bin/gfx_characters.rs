//! c64::gfx::Characters.
#![no_std]
#![no_main]

use c64::gfx::TEXT_PLACE;
use c64::prelude::*;

fn rom(code: u16) -> [u8; 8] {
    // SAFETY: the character ROM, visible in this configuration.
    mem::with(mem::Config::Char, || unsafe { core::ptr::read_volatile((0xD800 + 8 * code) as *const [u8; 8]) })
}

fn ram(code: u16) -> [u8; 8] {
    let mut s = [0; 8];
    mem::ram_copy_out(0xD800 + 8 * code, &mut s);
    s
}

const NEW: [u8; 8] = [1, 2, 4, 8, 16, 32, 64, 128];

fn built_in_first() {
    screen::move_to(3, 7);
    print!("Text");
    let code = mem::ram_read(0x0400 + 7 * 40 + 3);
    let _characters = Characters::start();
    assert!(VideoLayout::current() == TEXT_PLACE && code == 0x54 && mem::ram_read(0xC000 + 7 * 40 + 3) == code);
    assert!((0..256).all(|code| ram(code) == rom(code)));
    // Printing goes on at the new place.
    print!("!");
    assert!(mem::ram_read(0xC000 + 7 * 40 + 7) == b'!');
}

fn changing() {
    let mut characters = Characters::start();
    for (c, code) in [('#', 0x23), ('@', 0), ('a', 1), ('A', 0x41), ('?', 0x3F), ('\u{a3}', 0x1C)] {
        assert!(characters.get(c) == rom(code));
        characters.set(c, &NEW);
        assert!(characters.get(c) == NEW && ram(code) == NEW && ram(code + 1) != NEW);
    }
    characters.set_codes(254, &[0x55; 16]);
    assert!(ram(254) == [0x55; 8] && ram(255) == [0x55; 8] && ram(253) == rom(253));
    // From the beginning again.
    let characters = Characters::start();
    assert!(characters.get('a') == rom(1) && ram(255) == rom(255));
}

fn from_a_file() {
    static FILE: [u8; 2 + 24] = {
        let mut f = [7; 26];
        (f[0], f[1]) = (0, 0x38);
        f
    };
    let characters = Characters::from_file(&FILE);
    assert!(ram(0) == [7; 8] && characters.get('b') == [7; 8] && characters.get('c') == rom(3));
    static WHOLE: [u8; 2048] = [9; 2048];
    Characters::from_file(&WHOLE);
    assert!(ram(0) == [9; 8] && ram(255) == [9; 8]);
}

c64_test::tests!(built_in_first, changing, from_a_file);
