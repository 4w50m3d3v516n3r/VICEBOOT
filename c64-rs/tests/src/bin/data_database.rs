//! c64::data on 1541s: everything a program does with a database, on one drive and spread over three. The many
//! combinations are tested on the PC, with the same source (`c64-data/host`); here it is about the real drives.
#![no_std]
#![no_main]

use c64::data::{Error, Memory, Table};
use c64::prelude::*;

#[path = "../data_ok.rs"]
mod ok;
use ok::ok;

data::table! {
    struct Item in "items" {
        #[unique] number: u16,
        #[index] name: Text<12>,
        pieces: u16,
        price: Money,
    }
}

data::table! {
    struct Sale in "sales" {
        #[index] item: Id<Item>,
        day: Date,
        pieces: u8,
    }
}

const NAMES: [&str; 7] = ["Screw", "Nail", "Hammer", "Saw", "Drill", "Glue", "Paint"];
const ITEMS: u16 = 14;

fn item(n: u16) -> Item {
    Item { number: n * 10, name: NAMES[n as usize % 7].into(), pieces: n, price: Money::new(n as i32 * 101) }
}

fn count<T: Table>(db: &mut Database) -> u16 {
    ok(db.count::<T>())
}

#[inline(never)]
fn find(db: &mut Database, number: u16) -> (Id<Item>, Item) {
    ok(db.find(Item::number, number)).expect("an item is missing")
}

fn work(drives: &[u8], name: &str) {
    let mut memory = Memory::<12>::new();
    let mut db = ok(Database::open_on(drives, name, &mut memory));
    for n in 0..ITEMS {
        // 5 and 14 have no common factor: each number once, in no order.
        ok(db.add(&item(n * 5 % ITEMS)));
    }
    assert!(db.add(&item(3)).err() == Some(Error::Exists));
    ok(db.close());

    let mut db = ok(Database::open_on(drives, name, &mut memory));
    assert!(count::<Item>(&mut db) == ITEMS && count::<Sale>(&mut db) == 0);
    assert!(find(&mut db, 70).1 == item(7));
    assert!(ok(db.find(Item::name, "zzz")).is_none());
    // Capital and small letters are the same; two of each.
    let mut list = db.equal(Item::name, "HAMMER");
    for _ in 0..2 {
        assert!(ok(list.next(&mut db)).is_some_and(|(_, i)| i.name == "Hammer"));
    }
    assert!(ok(list.next(&mut db)).is_none());

    let mut list = db.all(Item::name);
    let (mut n, mut last) = (0, Text::default());
    while let Some((_, i)) = ok(list.next(&mut db)) {
        assert!(i.name.as_bytes() >= last.as_bytes());
        last = i.name;
        n += 1;
    }
    assert!(n == ITEMS && last == "Screw");
    // Back, and only the last of them.
    assert!(ok(list.previous(&mut db)).is_some_and(|(_, i)| i.name == "Screw"));

    // A sale: two tables, completely or not at all.
    let (id, mut sold) = find(&mut db, 90);
    sold.pieces -= 2;
    let sale = ok(db.together(|db| {
        db.update(id, &sold)?;
        db.add(&Sale { item: id, day: Date::default(), pieces: 2 })
    }));
    let stopped = db.together(|db| {
        db.remove(sale)?;
        db.remove(id)?;
        Err::<(), _>(Error::Damaged)
    });
    assert!(stopped == Err(Error::Damaged) && count::<Item>(&mut db) == ITEMS && count::<Sale>(&mut db) == 1);
    assert!(find(&mut db, 90).1.pieces == 7);
    let mut sales = db.equal(Sale::item, id);
    assert!(ok(sales.next(&mut db)).is_some_and(|(_, s)| s.pieces == 2 && s.item == id));
    assert!(ok(db.remove(id)) && !ok(db.remove(id)) && ok(db.get(id)).is_none());
    let mut rest = db.from(Item::number, 80);
    for n in [8, 10, 11, 12, 13] {
        assert!(ok(rest.next(&mut db)).is_some_and(|(_, i)| i == item(n)));
    }
    assert!(ok(rest.next(&mut db)).is_none());
    ok(db.reserve::<Item>(20));
    ok(db.close());
}

fn one_drive() {
    work(&[8], "one");
}

fn three_drives() {
    work(&[8, 9, 10], "three");
}

c64_test::tests_small!(one_drive, three_drives);
