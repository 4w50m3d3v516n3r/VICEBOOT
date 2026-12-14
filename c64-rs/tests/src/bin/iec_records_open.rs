//! c64::drive::Records and what else is open in the drive. A 1541 without a free buffer can end up in a state where it
//! hangs at the next directory: so each test here ends with one.
#![no_std]
#![no_main]

use c64::drive::{Directory, Records, Sectors};
use c64::prelude::*;
use disk::Error;

const FULL: Option<Error> = Some(Error::TooManyFiles);

#[inline(never)]
fn cards(name: &str) -> Result<Records, Error> {
    Records::open(name, 37)
}

#[inline(never)]
fn file(name: &str) -> Result<File, Error> {
    File::open(name)
}

/// The directory has this many files, and card 20 is still right.
#[inline(never)]
fn all_is_well(r: &mut Records, files: u8) {
    let mut d = Directory::open().unwrap();
    let mut n = 0;
    while d.next().unwrap().is_some() {
        n += 1;
    }
    drop(d);
    let mut b = [0; 3];
    assert!(n == files && r.read(20, &mut b) == Ok(true) && b == [1, 2, 3], "{} files", n);
}

fn the_index_comes_first() {
    for name in ["r", "r2"] {
        cards(name).unwrap().write(20, &[1, 2, 3]).unwrap();
    }
    let a = file("test").unwrap();
    assert!(cards("r").err() == FULL);
    drop(a);
    let s = Sectors::open().unwrap();
    assert!(cards("r").err() == FULL);
    drop(s);
    let mut r = cards("r").unwrap();
    assert!(cards("r2").err() == FULL);
    drop(Sectors::open().unwrap());
    all_is_well(&mut r, 3);
}

fn then_others() {
    let mut r = cards("r").unwrap();
    // One after the other: each fits. But the cards can't become more.
    let mut a = file("test").unwrap();
    assert!(r.write(500, &[1]) == Err(Error::TooManyFiles));
    r.write(20, &[1, 2, 3]).unwrap();
    assert!(a.read(&mut [0; 3]) == Ok(3));
    assert!(r.read(1, &mut [0; 3]) == Ok(false) && a.read(&mut [0; 3]) == Ok(3));
    // All that doesn't fit, again and again.
    for round in 0..4 {
        let (b, s) = (file("r2").err(), Sectors::open());
        let t = Sectors::open();
        assert!(b == FULL && s.is_ok() && t.err() == FULL, "round {}", round);
        drop(s);
        assert!(a.read(&mut [0; 3]) == Ok(3), "round {}", round);
        assert!(File::create("w").err() == FULL);
    }
    drop(a);
    all_is_well(&mut r, 3);
}

fn one_per_drive() {
    let mut r = cards("r").unwrap();
    disk::select(9);
    let mut q = cards("r").unwrap();
    q.write(1, &[7]).unwrap();
    let mut b = [0; 3];
    assert!(r.read(20, &mut b) == Ok(true) && b == [1, 2, 3]);
    assert!(q.read(1, &mut b) == Ok(true) && b == [7, 0, 0]);
    disk::select(8);
    all_is_well(&mut r, 3);
}

/// The bug in the 1541's DOS (docs/c64-notes.md). Block 1 begins in the middle of card 3 and ends in card 6, block 2 has
/// card 7 from its beginning on. After writing card 3, the drive takes block 0 for block 2.
fn the_drives_own_bug() {
    let mut r = Records::open("bug", 100).unwrap();
    let mut b = [0; 100];
    for n in (1..=9).rev() {
        b.fill(n);
        r.write(n as u16, &b).unwrap();
    }
    // Reading: it gave card 1.
    r.write(3, &[3; 100]).unwrap();
    assert!(r.read(7, &mut b) == Ok(true) && b == [7; 100], "read {}", b[0]);
    // The same with a visit to block 1 in between.
    r.write(3, &[3; 100]).unwrap();
    assert!(r.read(4, &mut b) == Ok(true) && b == [4; 100]);
    assert!(r.read(7, &mut b) == Ok(true) && b == [7; 100], "later {}", b[0]);
    // Writing: it went into block 0.
    r.write(3, &[3; 100]).unwrap();
    r.write(7, &[7; 100]).unwrap();
    for n in 1..=9 {
        assert!(r.read(n as u16, &mut b) == Ok(true) && b == [n; 100], "card {} has {}", n, b[0]);
    }

    // Card 6 goes from block 1 to block 2. The drive looked for its end in block 0, where card 1 is now short.
    r.write(1, &[1]).unwrap();
    r.write(3, &[3; 100]).unwrap();
    assert!(r.read(6, &mut b) == Ok(true) && b == [6; 100], "too short: {}", b[50]);

    // Block 1 is changed, but card 6 is at first read only in part: the drive stays there. Then it goes on to block 2.
    r.write(4, &[4; 100]).unwrap();
    assert!(r.read(6, &mut b[..3]) == Ok(true));
    assert!(r.read(6, &mut b) == Ok(true) && b == [6; 100]);
    assert!(r.read(9, &mut b) == Ok(true) && b == [9; 100], "after a part {}", b[0]);
    r.close().unwrap();

    // Cards that end exactly with their block.
    let mut r = Records::open("bug2", 127).unwrap();
    for n in (1..=6).rev() {
        r.write(n, &[n as u8; 127]).unwrap();
    }
    r.write(2, &[2; 127]).unwrap();
    assert!(r.read(5, &mut b) == Ok(true) && b == [5; 100], "at the end {}", b[0]);
}

c64_test::tests!(the_index_comes_first, then_others, one_per_drive, the_drives_own_bug);
