//! c64::data on 1541s: how long things take. The log has the times for the documentation; the test is only about their order
//! of magnitude.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::data::Memory;
use c64::prelude::*;
use c64_test::{Log, log};

#[path = "../data_ok.rs"]
mod ok;
use ok::ok;

data::table! {
    struct Item in "items" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        note: Text<40>,
    }
}

const ITEMS: u16 = 60;

/// Names that aren't in the order of the numbers.
fn item(n: u16) -> Item {
    let mut name = *b"Part aa";
    name[5] = b'a' + (n * 7 % 26) as u8;
    name[6] = b'a' + (n / 26) as u8;
    // SAFETY: ASCII.
    Item { number: n, name: unsafe { core::str::from_utf8_unchecked(&name) }.into(), note: "Shelf 5, below".into() }
}

/// Timer B counts milliseconds, for up to 65 seconds.
fn start() {
    CIA2.set_timer_a(984);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
}

/// Logs the time since `start` for each of `n`, and starts again.
#[inline(never)]
fn time(what: &str, n: u16, most: u16) {
    let ms = (0xFFFF - CIA2.timer_b()) / n;
    log!("\n  ");
    what.bytes().for_each(Log::byte);
    log!(" ");
    Log::number(ms);
    log!(" ms");
    assert!(ms <= most, "this takes too long");
    start();
}

fn work(drives: &[u8], name: &str) {
    let mut memory = Memory::<12>::new();
    start();
    let mut db = ok(Database::open_on(drives, name, &mut memory));
    time("making", 1, 40_000);
    for tens in 0..6 {
        for n in 0..10 {
            // 23 and 60 have no common factor: each number once, in no order.
            ok(db.add(&item((tens * 10 + n) * 23 % ITEMS)));
        }
        time("adding, each", 10, 6_000);
    }
    ok(db.save());
    time("saving many", 1, 6_000);
    let id = ok(db.add(&item(ITEMS)));
    time("adding one", 1, 6_000);
    ok(db.save());
    time("saving one", 1, 4_000);
    let mut changed = item(ITEMS);
    changed.note = "Shelf 6".into();
    ok(db.update(id, &changed));
    time("changing", 1, 6_000);
    ok(db.close());
    // About 18 seconds with one drive, 20 with two.
    time("closing", 1, 30_000);
    let mut db = ok(Database::open_on(drives, name, &mut memory));
    time("opening", 1, 20_000);
    for n in [5, 30, 17, 39, 59, 0, 22, 48] {
        assert!(ok(db.find(Item::number, n)).is_some_and(|(_, i)| i == item(n)));
    }
    time("finding, each", 8, 4_000);
    for n in [5, 22, 48] {
        assert!(ok(db.find(Item::number, n)).is_some());
    }
    time("finding again, each", 3, 2_000);
    let mut list = db.all(Item::number);
    let mut n = 0;
    while let Some((_, i)) = ok(list.next(&mut db)) {
        assert!(i.number == n);
        n += 1;
    }
    assert!(n == ITEMS + 1);
    time("listing, each", n, 3_000);
    ok(db.close());
    log!("\n  ");
}

fn one_drive() {
    work(&[8], "one");
}

fn two_drives() {
    work(&[8, 9], "two");
}

c64_test::tests_small!(one_drive, two_drives);
