//! Must fail in test 2: a menu of 16 entries too wide for the 3 KB that keep what a menu covers. It must say so in its own words when it
//! opens (it stopped with "too many boxes on each other", or an overflow, once). Test 1: six of these entries open.
//! Message: ui::Menu: too wide for its entries
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{Desk, Entry, Menu};

const RETURN: u8 = 0x0D;
const STOP: u8 = 0x03;
const F5: u8 = 0x87;

/// `N` entries; the last one is chosen with F5.
const fn entries<const N: usize>() -> [Entry<u8>; N] {
    let mut e = [const { Entry::new("An entry with a long text, wider", Key::Other(0), 0) }; N];
    e[N - 1] = Entry::new("An entry with a long text, wider", Key::F(5), 1);
    e
}
const FITS: [Entry<u8>; 6] = entries();
const FITS_MENUS: &[Menu<u8>] = &[Menu::new("Fits", &FITS)];
const TOO_BIG: [Entry<u8>; 16] = entries();
const TOO_BIG_MENUS: &[Menu<u8>] = &[Menu::new("Too big", &TOO_BIG)];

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

fn fits() {
    let mut desk = Desk::open("Test");
    // Open the menu, close it, choose the last entry by its key.
    type_keys(&[RETURN, STOP, F5]);
    assert!(desk.choose(FITS_MENUS) == 1);
}

fn too_big() {
    let mut desk = Desk::open("Test");
    type_keys(&[RETURN, STOP, F5]);
    desk.choose(TOO_BIG_MENUS);
}

c64_test::tests!(fits, too_big);
