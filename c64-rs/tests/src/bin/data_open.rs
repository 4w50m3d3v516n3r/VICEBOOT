//! c64::data: opening on the wrong disks, the wrong files, and while something else is open.
#![no_std]
#![no_main]

use c64::data::{Error, Memory};
use c64::prelude::*;

#[path = "../data_ok.rs"]
mod ok;
use ok::ok;

fn errors() {
    let mut memory = Memory::<12>::new();
    disk::select(8);
    let mut open = |drives: &[u8], name: &str| Database::open_on(drives, name, &mut memory).map(drop);
    ok(open(&[8], "book"));
    // Now `book` is on drive 8 alone.
    let r = open(&[8, 9], "book");
    if r != Err(Error::Drives(1)) {
        ok(r);
    }
    assert!(open(&[9, 8], "book") == Err(Error::WrongDisk(9)));
    assert!(open(&[11], "book") == Err(Error::Disk(11, disk::Error::NoDrive)));
    assert!(open(&[8], "a name that is too long") == Err(Error::Disk(8, disk::Error::BadName)));
    let mut f = File::create("text").ok().expect("no file");
    assert!(f.write(b"hello").is_ok() && f.close().is_ok());
    assert!(open(&[8], "text") == Err(Error::NoDatabase));
    assert!(drive::Records::open("cards", 30).is_ok_and(|r| r.close().is_ok()));
    assert!(open(&[8], "cards") == Err(Error::NoDatabase));
    // Something else is open in the drive.
    let other = File::open("text").ok().expect("no file");
    assert!(open(&[8], "book") == Err(Error::Disk(8, disk::Error::TooManyFiles)));
    drop(other);
    assert!(open(&[8], "book").is_ok());
    assert!(disk::selected() == 8);
}

c64_test::tests_small!(errors);
