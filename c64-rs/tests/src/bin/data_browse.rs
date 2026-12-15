//! c64::ui with c64::data: a list of records in the window, moved with keys. The dark row must be the record that comes
//! back. (How the rows look has no picture test yet: an example with a list doesn't fit into memory so far, PROGRESS.md.)
#![no_std]
#![no_main]

use c64::data::{Id, Memory};
use c64::mem::ZeroPage;
use c64::prelude::*;
use c64::ui::{Desk, Entry, Lines, Menu, play_lines};

#[path = "../data_ok.rs"]
mod ok;
use ok::ok;

data::table! {
    struct Item in "items" {
        #[unique] number: u16,
        name: Text<12>,
    }
}

const ITEMS: u16 = 40;
const UP: u8 = 0x91;
const DOWN: u8 = 0x11;
const F1: u8 = 0x85;
const F7: u8 = 0x88;

const MENUS: &[Menu<u8>] = &[Menu::new("List", &[Entry::new("Take", Key::F(1), 1), Entry::new("End", Key::F(7), 7)])];

fn name(n: u16) -> Text<12> {
    let mut t = *b"Item 00";
    t[5] = b'0' + (n / 10) as u8;
    t[6] = b'0' + (n % 10) as u8;
    // SAFETY: ASCII.
    unsafe { core::str::from_utf8_unchecked(&t) }.into()
}

/// As if these keys (PETSCII) had been typed: up to 10.
fn type_keys(codes: &[u8]) {
    mem::without_irqs(|| {
        // SAFETY: the KERNAL's buffer for keys, always RAM, and the number of keys in it.
        unsafe {
            for (at, c) in (0x0277..).zip(codes) {
                core::ptr::write_volatile(at as *mut u8, *c);
            }
            core::ptr::write_volatile(0xC6 as *mut u8, codes.len() as u8);
        }
    });
}

/// Somebody who presses keys whenever the list waits for one: cursor down `DOWNS` times, then up `UPS` times, then F1, if
/// `LATER` is 1.
static DOWNS: ZeroPage<u8> = ZeroPage::new(0);
static UPS: ZeroPage<u8> = ZeroPage::new(0);
static LATER: ZeroPage<u8> = ZeroPage::new(0);
fn somebody() -> Lines {
    // SAFETY: the KERNAL's number of keys in the buffer.
    if unsafe { core::ptr::read_volatile(0xC6 as *const u8) } == 0 {
        let key = if DOWNS.get() != 0 {
            DOWNS.set(DOWNS.get() - 1);
            DOWN
        } else if UPS.get() != 0 {
            UPS.set(UPS.get() - 1);
            UP
        } else if LATER.get() != 0 {
            LATER.set(0);
            F1
        } else {
            // Nothing more to press. (`input::wait` asks once more after each key, for the mouse's button.)
            0
        };
        if key != 0 {
            type_keys(&[key]);
        }
    }
    Lines { stick: 0, button: false, mouse_x: 0, mouse_y: 0 }
}

/// The list by number. `typed`: in the buffer at once; `later`: cursor down and up, as `somebody` presses them, then F1.
/// Gives the number of the record that comes back (by its place in `ids`), or 255 for none.
#[inline(never)]
fn browse(desk: &mut Desk, shop: &mut Database, ids: &[Id<Item>], typed: &[u8], later: (u8, u8), action: u8) -> u16 {
    type_keys(typed);
    DOWNS.set(later.0);
    UPS.set(later.1);
    LATER.set(typed.is_empty() as u8);
    let list = shop.all(Item::number);
    let (got, id): (u8, Option<Id<Item>>) = ok(desk.browse("Items", shop, list, MENUS, |item, row| row.text(0, &item.name)));
    check(got == action && LATER.get() | DOWNS.get() | UPS.get() == 0);
    match id {
        Some(id) => ids.iter().position(|i| *i == id).unwrap_or(1000) as u16,
        None => 255,
    }
}

/// `assert!` without its text: each one would keep its whole expression as text, and this program needs nearly all of the
/// memory. The line says which one it was.
#[inline(never)]
#[track_caller]
fn check(right: bool) {
    if !right {
        panic!("wrong");
    }
}

fn list() {
    let mut desk = Desk::open("Test");
    play_lines(Some(somebody));
    // While the desk is open, the C64 doesn't show its text screen, and nothing writes there: so the database's blocks can lie
    // in its 1 KB. This program has no other room for them.
    let memory = 0x0400 as *mut Memory<4>;
    // SAFETY: the text screen's RAM, $0400 to $07FF, which nothing else uses until the program ends.
    let memory = unsafe {
        memory.write(Memory::new());
        &mut *memory
    };
    let mut shop = ok(Database::open("shop", memory));
    let ids: [Id<Item>; ITEMS as usize] = core::array::from_fn(|n| ok(shop.add(&Item { number: n as u16, name: name(n as u16) })));
    ok(shop.save());

    // Nobody types: the window fills, then F1. The first row is the dark one.
    check(browse(&mut desk, &mut shop, &ids, &[], (0, 0), 1) == 0);
    // Keys typed before the first record comes: they come first.
    check(browse(&mut desk, &mut shop, &ids, &[F1], (0, 0), 1) == 255);
    check(browse(&mut desk, &mut shop, &ids, &[UP, F7], (0, 0), 7) == 255);
    check(browse(&mut desk, &mut shop, &ids, &[DOWN, F1], (0, 0), 1) == 0);
    // Further down than the window: from the 15th on, the list moves.
    check(browse(&mut desk, &mut shop, &ids, &[], (19, 0), 1) == 19);
    // Down and up again, further up than the window.
    check(browse(&mut desk, &mut shop, &ids, &[], (19, 17), 1) == 2);
    // Further down than the end.
    check(browse(&mut desk, &mut shop, &ids, &[], (45, 0), 1) == ITEMS - 1);
    ok(shop.close());
}

// Measured: 595 bytes (and up to 32 more).
c64_test::tests_small!(stack = 700; list);
