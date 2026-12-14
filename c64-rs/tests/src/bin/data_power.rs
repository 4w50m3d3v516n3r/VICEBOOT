//! c64::data when the power goes: the drives are reset in the middle of the work, so what they had only in their memory is
//! lost. And a block that was being written: half of it new, half of it nonsense.
#![no_std]
#![no_main]

use c64::data::Memory;
use c64::prelude::*;
use c64_test::{Log, log, wait_frames};

#[path = "../data_ok.rs"]
mod ok;
use ok::ok;

data::table! {
    struct Friend in "friends" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        text: Text<40>,
    }
}

fn friend(n: u16) -> Friend {
    Friend { number: n, name: ["Ada", "Grace", "Alan", "Charles"][n as usize % 4].into(), text: "has a C64".into() }
}

/// Both drives, as after switching them off and on.
fn power_cut(db: Database) {
    core::mem::forget(db);
    data::power_cut();
    for drive in [8, 9] {
        // "Start again": the drive forgets everything it has in its memory. (Not with `disk::command`: that would ask
        // whether it worked, and the drive doesn't answer now.)
        raw::listen(drive);
        raw::second(0x6F);
        raw::ciout(b'U');
        raw::ciout(b'J');
        raw::unlsn();
        // One after the other: while a drive starts, it disturbs the cable for the others.
        wait_frames(150);
    }
    raw::clall();
    for drive in [8, 9] {
        disk::select(drive);
        // "73, CBM DOS V2.6 1541".
        let _ = disk::status();
    }
    disk::select(8);
}

/// Numbers 0 to `to`, and nothing else.
fn check(db: &mut Database, to: u16) {
    assert!(ok(db.count::<Friend>()) == to);
    let mut list = db.all(Friend::number);
    let mut n = 0;
    while let Some((_, f)) = ok(list.next(db)) {
        assert!(f == friend(n));
        n += 1;
    }
    assert!(n == to);
    let mut list = db.all(Friend::name);
    let mut n = 0;
    while ok(list.next(db)).is_some() {
        n += 1;
    }
    assert!(n == to);
}

fn work(drives: &[u8], name: &str) {
    let mut memory = Memory::<12>::new();
    // Made, and nothing else.
    let db = ok(Database::open_on(drives, name, &mut memory));
    power_cut(db);
    let mut n = 0;
    for round in 0..5 {
        let mut db = ok(Database::open_on(drives, name, &mut memory));
        check(&mut db, n);
        // The second time the journal gets full on the way.
        for _ in 0..[3, 25, 1, 8, 0][round] {
            ok(db.add(&friend(n)));
            n += 1;
        }
        ok(db.save());
        if round == 3 {
            // A change that was never saved.
            let (id, _) = ok(db.find(Friend::number, 2)).expect("number 2 is missing");
            ok(db.remove(id));
        }
        power_cut(db);
        Log::number(n);
        log!(" ");
    }
    let mut db = ok(Database::open_on(drives, name, &mut memory));
    check(&mut db, n);
    ok(db.close());
}

fn one_drive() {
    work(&[8], "one");
}

fn two_drives() {
    work(&[8, 9], "two");
}

c64_test::tests_small!(one_drive, two_drives);
