//! c64::data: text files from other programs. The runner has put two of them on both disks: `in` and `bad`.
#![no_std]
#![no_main]

use c64::data::{Error, Memory};
use c64::prelude::*;

#[path = "../data_ok.rs"]
mod ok;
use ok::ok;

data::table! {
    struct Friend in "friends" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        born: Date,
        lent: Money,
    }
}

fn from_both_drives() {
    let mut memory = Memory::<12>::new();
    disk::select(8);
    let mut book = ok(Database::open("book", &mut memory));
    // From the same disk, and from another one.
    for drive in [8, 9] {
        disk::select(drive);
        assert!(ok(book.import::<Friend>("in")) == 3);
        // The second time, they are there already.
        assert!(book.import::<Friend>("in") == Err(Error::Exists));
        let (_, b) = ok(book.find(Friend::number, 2)).expect("number 2 is missing");
        assert!(b.name == "Babbage, Charles" && b.lent == Money::new(-1250) && Date::new(1791, 12, 26) == Some(b.born));
        assert!(b.born.year() == 1791 && b.born.month() == 12 && b.born.day() == 26);
        for n in 1..=3 {
            let (id, _) = ok(book.find(Friend::number, n)).expect("one is missing");
            ok(book.remove(id));
        }
    }
    // Its second line isn't complete.
    assert!(book.import::<Friend>("bad") == Err(Error::BadLine(2)));
    assert!(ok(book.count::<Friend>()) == 1);
    ok(book.close());
}

c64_test::tests_small!(from_both_drives);
