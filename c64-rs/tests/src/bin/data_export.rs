//! c64::data: a table as a text file for other programs.
#![no_std]
#![no_main]

use c64::data::{Error, Memory};
use c64::prelude::*;
use c64_test::expect_file;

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

const TEXT: &str = "number,name,born,lent\n1,Ada,1815-12-10,0.00\n2,\"Babbage, Charles\",1791-12-26,-12.50\n3,Grace,,100.00\n";

fn to_both_drives() {
    let mut memory = Memory::<12>::new();
    disk::select(8);
    let mut book = ok(Database::open("book", &mut memory));
    ok(book.add(&Friend { number: 3, name: "Grace".into(), born: Date::default(), lent: Money::new(10_000) }));
    ok(book.add(&Friend { number: 1, name: "Ada".into(), born: Date::new(1815, 12, 10).expect("a day"), lent: Money::new(0) }));
    ok(book.add(&Friend { number: 2, name: "Babbage, Charles".into(), born: Date::new(1791, 12, 26).expect("a day"), lent: Money::new(-1250) }));
    // On the same disk, and on another one.
    for drive in [8, 9] {
        disk::select(drive);
        assert!(ok(book.export(Friend::name, "out")) == 3);
        expect_file(drive, "OUT", 0x81, TEXT.bytes().map(|c| match c {
            b'\n' => 13,
            b'a'..=b'z' => c - 32,
            b'A'..=b'Z' => c + 128,
            _ => c,
        }));
    }
    assert!(book.export(Friend::name, "out") == Err(Error::Disk(9, disk::Error::FileExists)));
    ok(book.close());
}

c64_test::tests_small!(to_both_drives);
