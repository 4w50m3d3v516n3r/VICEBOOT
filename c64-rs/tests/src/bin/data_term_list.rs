//! c64::ui::Terminal with c64::data: a list of records in the panel, moved with keys and with the commands UP, DOWN, TOP
//! and BOTTOM. The reversed row must be the record that comes back.
#![no_std]
#![no_main]

use c64::data::{Id, Memory};
use c64::mem::ZeroPage;
use c64::prelude::*;
use c64::ui::{Entry, Lines, Menu, Terminal, play_lines};

#[path = "../data_ok.rs"]
mod ok;
use ok::ok;

#[path = "../ui_hands.rs"]
mod hands;
use hands::{screen, shows};

data::table! {
    struct Item in "items" {
        #[unique] number: u16,
        name: Text<12>,
    }
}

const ITEMS: u16 = 40;
const UP: u8 = 0x91;
const DOWN: u8 = 0x11;
const RETURN: u8 = 0x0D;
const F1: u8 = 0x85;
const F7: u8 = 0x88;

const MENUS: &[Menu<u8>] = &[Menu::new("List", &[Entry::new("Take", Key::F(1), 1), Entry::new("End", Key::F(7), 7)])];

/// The database's blocks: the terminal shows the text screen, so this program has no other room for them.
static mut MEMORY: Memory<4> = Memory::new();

fn name(n: u16) -> Text<12> {
    let mut t = *b"Item 00";
    t[5] = b'0' + (n / 10) as u8;
    t[6] = b'0' + (n % 10) as u8;
    // SAFETY: ASCII.
    unsafe { core::str::from_utf8_unchecked(&t) }.into()
}

/// Somebody who presses keys whenever the list waits for one: each key of `KEYS` as often as it says.
static KEYS: ZeroPage<&[(u8, u8)]> = ZeroPage::new(&[]);
static TIMES: ZeroPage<u8> = ZeroPage::new(0);
fn somebody() -> Lines {
    // SAFETY: the KERNAL's number of keys in the buffer.
    if unsafe { core::ptr::read_volatile(0xC6 as *const u8) } == 0 {
        if let Some(((key, times), rest)) = KEYS.get().split_first() {
            mem::without_irqs(|| {
                mem::ram_write(0x0277, *key);
                // SAFETY: as above.
                unsafe { core::ptr::write_volatile(0xC6 as *mut u8, 1) };
            });
            TIMES.set(TIMES.get() + 1);
            if TIMES.get() == *times {
                TIMES.set(0);
                KEYS.set(rest);
            }
        }
    }
    Lines { stick: 0, button: false, mouse_x: 0, mouse_y: 0 }
}

/// The list by number, with these keys. Gives the number of the record that comes back (by its place in `ids`), or 255
/// for none.
#[inline(never)]
fn browse(terminal: &mut Terminal, shop: &mut Database, ids: &[Id<Item>], keys: &'static [(u8, u8)], action: u8) -> u16 {
    KEYS.set(keys);
    TIMES.set(0);
    let list = shop.all(Item::number);
    let (got, id): (u8, Option<Id<Item>>) = ok(terminal.browse("Items", shop, list, MENUS, |item, row| row.text(0, &item.name)));
    check(got == action && KEYS.get().is_empty());
    match id {
        Some(id) => ids.iter().position(|i| *i == id).unwrap_or(1000) as u16,
        None => 255,
    }
}

#[inline(never)]
#[track_caller]
fn check(right: bool) {
    if !right {
        panic!("wrong");
    }
}

/// `bottom`, `top`, `up`, `down` and RETURN, as PETSCII: small letters are 0x41 to 0x5A.
const BOTTOM: [(u8, u8); 6] = [(0x42, 1), (0x4F, 1), (0x54, 2), (0x4F, 1), (0x4D, 1), (RETURN, 1)];
const TOP: [(u8, u8); 4] = [(0x54, 1), (0x4F, 1), (0x50, 1), (RETURN, 1)];

fn list() {
    let mut terminal = Terminal::open("Test");
    play_lines(Some(somebody));
    // SAFETY: only this function uses it.
    let memory = unsafe { &mut *(&raw mut MEMORY) };
    let mut shop = ok(Database::open("shop", memory));
    let ids: [Id<Item>; ITEMS as usize] = core::array::from_fn(|n| ok(shop.add(&Item { number: n as u16, name: name(n as u16) })));
    ok(shop.save());

    // Nobody moves: the panel fills, then F1. The first row is the reversed one.
    check(browse(&mut terminal, &mut shop, &ids, &[(F1, 1)], 1) == 0);
    check(shows(4, 1, "Item 00") && screen(4, 1) & 0x80 != 0 && shows(21, 1, "Item 17") && screen(21, 1) & 0x80 == 0);
    check(shows(24, 0, "F1=Take F7=End ") && shows(0, 1, "List"));
    check(browse(&mut terminal, &mut shop, &ids, &[(F7, 1)], 7) == 0);
    // Further down than the panel: from the 19th on, the list moves.
    check(browse(&mut terminal, &mut shop, &ids, &[(DOWN, 25), (F1, 1)], 1) == 25);
    check(shows(21, 1, "Item 25") && screen(21, 1) & 0x80 != 0 && shows(4, 1, "Item 08"));
    // Down and up again, further up than the panel.
    check(browse(&mut terminal, &mut shop, &ids, &[(DOWN, 25), (UP, 23), (F1, 1)], 1) == 2);
    // Further down than the end.
    check(browse(&mut terminal, &mut shop, &ids, &[(DOWN, 45), (F1, 1)], 1) == ITEMS - 1);
    // The commands: to the end and back, a page down and up.
    static TO_END: [(u8, u8); 7] = [BOTTOM[0], BOTTOM[1], BOTTOM[2], BOTTOM[3], BOTTOM[4], BOTTOM[5], (F1, 1)];
    check(browse(&mut terminal, &mut shop, &ids, &TO_END, 1) == ITEMS - 1);
    static BACK: [(u8, u8); 6] = [(DOWN, 30), TOP[0], TOP[1], TOP[2], TOP[3], (F1, 1)];
    check(browse(&mut terminal, &mut shop, &ids, &BACK, 1) == 0);
    static PAGE_DOWN: [(u8, u8); 6] = [(0x44, 1), (0x4F, 1), (0x57, 1), (0x4E, 1), (RETURN, 1), (F1, 1)];
    check(browse(&mut terminal, &mut shop, &ids, &PAGE_DOWN, 1) == 17);
    static PAGE_UP: [(u8, u8); 5] = [(DOWN, 30), (0x55, 1), (0x50, 1), (RETURN, 1), (F1, 1)];
    check(browse(&mut terminal, &mut shop, &ids, &PAGE_UP, 1) == 13);
    ok(shop.close());
}

c64_test::tests_small!(stack = 700; list);
