//! c64::data on a RAM disk (`Database::open_on_ram_disk`), for every kind of expansion: the `data_ramdisk_*` programs
//! call these with what x64sc got. How long things take (the log has the times for the documentation), a program that
//! stops in the middle of its work, a torn page, a file that isn't a database, and a file left unfinished.

use c64::cia::{CIA2, ControlA, ControlB};
use c64::data::{Error, Memory};
use c64::expansion::{self, RamDisk};
use c64::prelude::*;
use c64_test::{Log, log};

#[path = "data_ok.rs"]
mod ok;
pub use ok::ok;

data::table! {
    pub struct Item in "items" {
        #[unique] number: u16,
        #[index] name: Text<20>,
        note: Text<40>,
    }
}

const ITEMS: u16 = 60;

#[track_caller]
#[inline(never)]
pub fn check(good: bool) {
    if !good {
        panic!("wrong");
    }
}

/// A new, empty RAM disk of 256 KB.
pub fn fresh() -> RamDisk {
    let mut e = expansion::find().expect("an expansion");
    e.release("ramdisk");
    let r = e.claim("ramdisk", 256 * 1024).ok().expect("room for a RAM disk");
    r.fill(0, 256, 0);
    RamDisk::on(r)
}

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

/// What `data_speed` does on 1541s, on the RAM disk; the limits are a tenth of those.
pub fn speed() {
    let ram = fresh();
    let mut memory = Memory::<12>::new();
    start();
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    time("making", 1, 4_000);
    for tens in 0..6 {
        for n in 0..10 {
            ok(db.add(&item((tens * 10 + n) * 23 % ITEMS)));
        }
        time("adding, each", 10, 600);
    }
    ok(db.save());
    time("saving many", 1, 600);
    let id = ok(db.add(&item(ITEMS)));
    time("adding one", 1, 600);
    ok(db.save());
    time("saving one", 1, 400);
    let mut changed = item(ITEMS);
    changed.note = "Shelf 6".into();
    ok(db.update(id, &changed));
    time("changing", 1, 600);
    ok(db.close());
    time("closing", 1, 3_000);
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    time("opening", 1, 2_000);
    for n in [5, 30, 17, 39, 59, 0, 22, 48] {
        check(ok(db.find(Item::number, n)).is_some_and(|(_, i)| i == item(n)));
    }
    time("finding, each", 8, 400);
    let mut list = db.all(Item::number);
    let mut n = 0;
    while let Some((_, i)) = ok(list.next(&mut db)) {
        check(i.number == n);
        n += 1;
    }
    check(n == ITEMS + 1);
    time("listing, each", n, 300);
    ok(db.close());
    log!("\n  ");
    // One finished file of the type SEQ, whole blocks.
    let e = ram.directory().next().expect("the file");
    check(e.name() == "shop" && e.is_finished() && e.len() % 256 == 0 && ram.directory().nth(1).is_none());
}

/// The program stops: what was saved is there, and perhaps more, but never half of a change.
pub fn stops() {
    let ram = fresh();
    let mut memory = Memory::<12>::new();
    for round in 0..3u16 {
        let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
        check(ok(db.count::<Item>()) == round * 20);
        for n in 0..20 {
            ok(db.add(&item(round * 20 + n)));
        }
        ok(db.save());
        // More, not saved: they may be there or not.
        ok(db.add(&item(500)));
        core::mem::forget(db);
        data::power_cut();
        let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
        let count = ok(db.count::<Item>());
        check(count == round * 20 + 20 || count == round * 20 + 21);
        if count > round * 20 + 20 {
            let (id, _) = ok(db.find(Item::number, 500)).expect("the one more");
            check(ok(db.remove(id)));
        }
        ok(db.close());
    }
}

/// Changes a byte of the database's file.
fn poke(ram: &RamDisk, at: u32, value: u8) {
    let mut f = ram.open_file("shop").ok().expect("the file");
    f.seek(at);
    check(f.write(&[value]) == Ok(()));
}

fn peek(ram: &RamDisk, at: u32) -> u8 {
    let mut f = ram.open_file("shop").ok().expect("the file");
    f.seek(at);
    let mut b = [0];
    check(f.read(&mut b) == Ok(1));
    b[0]
}

/// A page whose marks differ is torn: as a sector that can't be read. The older catalogue torn: the newer one counts,
/// and the next one is written over it. A torn page of records gives `ReadError` for the RAM disk, "drive 0".
pub fn torn() {
    let ram = fresh();
    let mut memory = Memory::<12>::new();
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    for n in 0..10 {
        ok(db.add(&item(n)));
    }
    ok(db.close());
    // The catalogues are pages 0 and 1, their epochs in bytes 9 and 10, the high byte first.
    let epoch = |page: u32| (peek(&ram, page * 256 + 9) as u16) << 8 | peek(&ram, page * 256 + 10) as u16;
    for k in 0..2 {
        let older = if epoch(0) < epoch(1) { 0 } else { 1 };
        let mark = peek(&ram, older * 256 + 254);
        poke(&ram, older * 256 + 254, mark ^ 1);
        let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
        check(ok(db.count::<Item>()) == 10 + k);
        ok(db.add(&item(20 + k)));
        ok(db.close());
        check(peek(&ram, older * 256 + 254) == peek(&ram, older * 256 + 255));
    }
    // The records' first page: after the journal, page 26.
    let at = 26 * 256 + 255;
    let mark = peek(&ram, at);
    poke(&ram, at, mark ^ 1);
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    let mut tried = 0;
    let mut failed = false;
    for n in 0..10 {
        tried += 1;
        if let Err(e) = db.find(Item::number, n) {
            check(e == Error::Disk(0, disk::Error::ReadError));
            failed = true;
            break;
        }
    }
    check(failed && tried >= 1);
    drop(db);
    poke(&ram, at, mark);
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    check(ok(db.count::<Item>()) == 12);
    ok(db.close());
}

/// Another file with the name: `NoDatabase`, and it stays as it is. A database file left unfinished: it is mended.
pub fn other_files() {
    let ram = fresh();
    let mut memory = Memory::<12>::new();
    let mut notes = ram.create("notes").ok().expect("a new file");
    check(notes.write(b"Buy milk") == Ok(()));
    notes.close();
    check(Database::open_on_ram_disk(&ram, "notes", &mut memory).err() == Some(Error::NoDatabase));
    check(ram.open_file("notes").is_ok_and(|f| f.len() == 8));
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    for n in 0..10 {
        ok(db.add(&item(n)));
    }
    ok(db.close());
    // As if its program had stopped while the file grew.
    let mut f = ram.open_file("shop").ok().expect("the file");
    let len = f.len();
    f.seek(len);
    check(f.write(&[0xFF; 100]) == Ok(()));
    core::mem::forget(f);
    check(ram.open_file("shop").err() == Some(disk::Error::Unfinished));
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    check(ok(db.count::<Item>()) == 10);
    ok(db.add(&item(10)));
    ok(db.close());
    check(ram.open_file("shop").is_ok_and(|f| f.len() % 256 == 0));
    let mut db = ok(Database::open_on_ram_disk(&ram, "shop", &mut memory));
    check(ok(db.count::<Item>()) == 11);
    ok(db.close());
}
