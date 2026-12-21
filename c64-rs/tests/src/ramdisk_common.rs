//! The tests of `expansion::RamDisk`, for every kind of expansion: the `ramdisk_*` programs call them with what x64sc
//! got (`c64rs::expansion_args` gives it by the program's name); `kernal_disk_ramdisk_reu` copies to and from drives.

use c64::cia::{CIA2, ControlA, ControlB};
use c64::disk::Error;
use c64::expansion::ramdisk::FileType;
use c64::expansion::{self, RamDisk, Region};
use c64::prelude::*;
use c64_test::{Log, log};

#[track_caller]
#[inline(never)]
pub fn check(ok: bool) {
    if !ok {
        panic!("wrong");
    }
}

/// A new claim of `len` bytes for a RAM disk, with nothing in it yet.
pub fn fresh_region(len: u32) -> Region {
    let mut e = expansion::find().expect("an expansion");
    e.release("ramdisk");
    e.release("rd");
    let r = e.claim("rd", len).ok().expect("room for a RAM disk");
    r.fill(0, 256, 0);
    r
}

pub fn fresh(len: u32) -> RamDisk {
    RamDisk::on(fresh_region(len))
}

pub fn pattern(i: u32, salt: u8) -> u8 {
    (i as u8).wrapping_mul(7) ^ (i >> 8) as u8 ^ salt
}

/// Writes `len` bytes of `pattern(.., salt)` from the file's position on, in pieces of `piece`.
pub fn write_pattern(f: &mut expansion::ramdisk::File, from: u32, len: u32, salt: u8, piece: usize) {
    let mut b = [0u8; 128];
    let mut i = from;
    while i < from + len {
        let n = (piece as u32).min(from + len - i) as usize;
        for (k, x) in b[..n].iter_mut().enumerate() {
            *x = pattern(i + k as u32, salt);
        }
        check(f.write(&b[..n]) == Ok(()));
        i += n as u32;
    }
}

/// Reads to the end in pieces of `piece`; whether the bytes from the position on are `pattern(.., salt)`, `len` of them.
pub fn reads_pattern(f: &mut expansion::ramdisk::File, from: u32, len: u32, salt: u8, piece: usize) -> bool {
    let mut b = [0u8; 128];
    let mut i = from;
    loop {
        let Ok(n) = f.read(&mut b[..piece]) else { return false };
        if n == 0 {
            return i == from + len;
        }
        if b[..n].iter().enumerate().any(|(k, x)| *x != pattern(i + k as u32, salt)) {
            return false;
        }
        i += n as u32;
    }
}

/// A new disk; the same again with `on`; emptied by `format`.
pub fn empty() {
    // 64 KB: 256 blocks, a header, 2 for the table, 1 for the directory.
    let region = fresh_region(64 * 1024);
    let d = RamDisk::on(region);
    check(d.free_blocks() == 252);
    check(d.directory().count() == 0);
    check(d.open_file("x").err() == Some(Error::NotFound));
    let mut f = d.create("keep").ok().expect("a new file");
    check(f.is_empty());
    check(f.write(&[1, 2, 3]) == Ok(()));
    check(!f.is_empty() && f.len() == 3);
    f.close();
    check(d.free_blocks() == 251);
    // The same region again: the disk is there.
    let again = RamDisk::on(region);
    check(again == d && again.directory().count() == 1);
    again.format();
    check(d.directory().count() == 0 && d.free_blocks() == 252);
    // `open`: a claim of all that is free, the same again the next time.
    let mut e = expansion::find().expect("an expansion");
    e.release("rd");
    let opened = RamDisk::open(&mut e).ok().expect("the RAM disk");
    check(e.claimed("ramdisk").is_some());
    check(RamDisk::open(&mut e).ok() == Some(opened));
    check(e.release("ramdisk"));
}

/// Pieces written and read, across blocks; seek, overwrite, append.
pub fn files() {
    let d = fresh(64 * 1024);
    let mut f = d.create("data").ok().expect("a new file");
    write_pattern(&mut f, 0, 1000, 1, 77);
    check(f.len() == 1000 && f.position() == 1000);
    f.close();
    check(d.free_blocks() == 252 - 4);
    let mut f = d.open_file("data").ok().expect("the file");
    check(f.len() == 1000 && f.position() == 0);
    check(reads_pattern(&mut f, 0, 1000, 1, 100));
    // Read again from the middle, back and forth.
    f.seek(300);
    check(reads_pattern(&mut f, 300, 700, 1, 128));
    f.seek(5);
    check(reads_pattern(&mut f, 5, 995, 1, 3));
    f.seek(5000);
    check(f.position() == 1000);
    let mut b = [0u8; 4];
    check(f.read(&mut b) == Ok(0));
    // Over the border of a block, in the middle.
    f.seek(250);
    write_pattern(&mut f, 250, 20, 2, 20);
    f.close();
    let mut f = d.open_file("data").ok().expect("the file");
    let mut all = [0u8; 128];
    let mut i = 0u32;
    loop {
        let n = f.read(&mut all).ok().expect("bytes");
        if n == 0 {
            break;
        }
        for (k, x) in all[..n].iter().enumerate() {
            let at = i + k as u32;
            check(*x == pattern(at, if (250..270).contains(&at) { 2 } else { 1 }));
        }
        i += n as u32;
    }
    check(i == 1000);
    drop(f);
    // On at the end: 1,600 bytes in 7 blocks.
    let mut f = d.append("data").ok().expect("the file");
    check(f.position() == 1000);
    write_pattern(&mut f, 1000, 600, 1, 128);
    f.close();
    check(d.free_blocks() == 252 - 7);
    let e = d.directory().next().expect("an entry");
    check(e.name() == "data" && e.len() == 1600 && e.file_type() == FileType::Seq && e.is_finished() && !e.is_empty());
}

/// `save`, `load`, `load_to`, `replace`.
pub fn programs() {
    let d = fresh(64 * 1024);
    let screen = unsafe { core::slice::from_raw_parts_mut(0x0400 as *mut u8, 1000) };
    for (i, c) in screen.iter_mut().enumerate() {
        *c = pattern(i as u32, 3);
    }
    check(d.save("screen", 0x0400, 1000) == Ok(()));
    check(d.save("screen", 0x0400, 10) == Err(Error::FileExists));
    screen.fill(0x20);
    check(d.load("screen") == Ok((0x0400, 1000)));
    check(screen.iter().enumerate().all(|(i, c)| *c == pattern(i as u32, 3)));
    let e = d.directory().next().expect("an entry");
    check(e.file_type() == FileType::Prg && e.len() == 1002);
    // Elsewhere.
    let buffer = mem::claim(1000);
    let at = buffer.region().start;
    check(d.load_to("screen", at) == Ok(1000));
    let copy = buffer.into_slice(0);
    // `into_slice` filled it: load again.
    check(d.load_to("scr*", at) == Ok(1000));
    check(copy.iter().enumerate().all(|(i, c)| *c == pattern(i as u32, 3)));
    // Replaced by a shorter one.
    check(d.replace("screen", 0x0400, 40) == Ok(()));
    check(d.directory().count() == 1 && d.directory().next().map(|e| e.len()) == Some(42));
    check(d.free_blocks() == 251);
    // Too big for where it should go; too short to be a program.
    check(d.save("top", 0xFF00, 256) == Ok(()));
    check(d.load_to("top", 0xFF80) == Err(Error::TooBig));
    let mut f = d.create("one").ok().expect("a new file");
    check(f.write(&[1]) == Ok(()));
    f.close();
    check(d.load("one") == Err(Error::WrongType) && d.load_to("one", at) == Err(Error::WrongType));
    check(d.load("none") == Err(Error::NotFound));
    // Doesn't fit: nothing is written, no entry stays. 4 KB: 16 blocks, 13 for data.
    let small = fresh(4 * 1024);
    check(small.free_blocks() == 13);
    check(small.save("big", 0xC000, 13 * 256 - 1) == Err(Error::DiskFull));
    check(small.directory().count() == 0 && small.free_blocks() == 13);
    check(small.save("fits", 0xC000, 13 * 256 - 2) == Ok(()) && small.free_blocks() == 0);
}

/// Names: small and capital letters, `*`, renaming, deleting, the errors.
pub fn names() {
    let d = fresh(64 * 1024);
    let f = d.create("Level 1").ok().expect("a new file");
    f.close();
    check(d.create("LEVEL 1").err() == Some(Error::FileExists));
    check(d.open_file("level 1").is_ok() && d.open_file("lev*").is_ok() && d.open_file("*").is_ok());
    check(d.open_file("level").err() == Some(Error::NotFound));
    check(d.directory().next().is_some_and(|e| e.name() == "level 1"));
    for bad in ["", "a*", "a:b", "seventeen letters", "a,b"] {
        check(d.create(bad).err() == Some(Error::BadName));
    }
    check(d.rename("level 1", "old") == Ok(()));
    check(d.directory().next().is_some_and(|e| e.name() == "old"));
    check(d.rename("level 1", "new") == Err(Error::NotFound));
    let f = d.create("other").ok().expect("a new file");
    f.close();
    check(d.rename("other", "old") == Err(Error::FileExists));
    check(d.delete("old") == Ok(()) && d.delete("old") == Err(Error::NotFound));
    check(d.delete("oth*") == Err(Error::BadName));
    check(d.directory().count() == 1);
}

/// More files than a directory block has: it grows, and the slots are used again.
pub fn many() {
    let d = fresh(64 * 1024);
    let mut name = *b"f00";
    for n in 0..20u8 {
        name[1] = b'0' + n / 10;
        name[2] = b'0' + n % 10;
        let mut f = d.create(core::str::from_utf8(&name).unwrap_or("?")).ok().expect("a new file");
        check(f.write(&[n]) == Ok(()));
    }
    // 20 blocks of data, 2 more for the directory.
    check(d.directory().count() == 20 && d.free_blocks() == 252 - 22);
    let mut n = 0u8;
    for e in d.directory() {
        check(e.len() == 1 && e.name().as_bytes() == [b'f', b'0' + n / 10, b'0' + n % 10]);
        n += 1;
    }
    check(d.delete("f03") == Ok(()) && d.delete("f19") == Ok(()));
    check(d.directory().count() == 18 && d.free_blocks() == 252 - 20);
    // A new file takes the first free slot.
    let f = d.create("new").ok().expect("a new file");
    f.close();
    check(d.directory().nth(3).is_some_and(|e| e.name() == "new"));
}

/// A full disk: the error, the file as far as it got, and everything back after deleting.
pub fn full() {
    // 8 KB: 32 blocks, 29 for data.
    let d = fresh(8 * 1024);
    check(d.free_blocks() == 29);
    let mut f = d.create("all").ok().expect("a new file");
    write_pattern(&mut f, 0, 29 * 256, 4, 128);
    check(d.free_blocks() == 0);
    check(f.write(&[1]) == Err(Error::DiskFull));
    check(f.len() == 29 * 256);
    f.close();
    // A new entry fits into the directory's block, its data doesn't.
    let mut g = d.create("more").ok().expect("an entry");
    check(g.write(&[1]) == Err(Error::DiskFull) && g.is_empty());
    g.close();
    let mut f = d.open_file("all").ok().expect("the file");
    check(reads_pattern(&mut f, 0, 29 * 256, 4, 128));
    check(d.delete("all") == Ok(()) && d.delete("more") == Ok(()));
    check(d.free_blocks() == 29);
}

/// A file whose program stopped while it wrote.
pub fn unfinished() {
    let d = fresh(64 * 1024);
    let mut f = d.create("half").ok().expect("a new file");
    write_pattern(&mut f, 0, 600, 5, 100);
    core::mem::forget(f);
    check(d.open_file("half").err() == Some(Error::Unfinished));
    check(d.append("half").err() == Some(Error::Unfinished));
    check(d.directory().next().is_some_and(|e| !e.is_finished()));
    check(d.free_blocks() == 252 - 3);
    // Finished, it is empty: nothing of it was finished before. Its blocks stay with it, and writing uses them again.
    check(d.finish("half") == Ok(()) && d.finish("nothing") == Err(Error::NotFound));
    let mut f = d.open_file("half").ok().expect("finished");
    check(f.is_empty() && d.free_blocks() == 252 - 3);
    write_pattern(&mut f, 0, 600, 6, 100);
    f.close();
    check(d.free_blocks() == 252 - 3 && d.open_file("half").is_ok_and(|f| f.len() == 600));
    check(d.finish("half") == Ok(()) && d.open_file("half").is_ok_and(|f| f.len() == 600));
    let mut f = d.open_file("half").ok().expect("finished");
    f.seek(600);
    check(f.write(&[7]) == Ok(()) && d.directory().next().is_some_and(|e| !e.is_finished()));
    f.flush();
    check(d.directory().next().is_some_and(|e| e.is_finished() && e.len() == 601));
    check(f.write(&[8]) == Ok(()) && d.directory().next().is_some_and(|e| !e.is_finished()));
    core::mem::forget(f);
    check(d.finish("half") == Ok(()) && d.open_file("half").is_ok_and(|f| f.len() == 601));
    check(d.delete("half") == Ok(()) && d.free_blocks() == 252);
    // Writing past the end of a finished file makes it unfinished until it is closed; writing inside it doesn't, and
    // the program may stop then: the file is whole.
    let f = d.create("whole").ok().expect("a new file");
    f.close();
    let mut f = d.open_file("whole").ok().expect("the file");
    check(d.directory().next().is_some_and(|e| e.is_finished()));
    check(f.write(&[1, 2]) == Ok(()));
    check(d.directory().next().is_some_and(|e| !e.is_finished()));
    f.close();
    check(d.directory().next().is_some_and(|e| e.is_finished() && e.len() == 2));
    let mut f = d.open_file("whole").ok().expect("the file");
    check(f.write(&[3]) == Ok(()));
    core::mem::forget(f);
    check(d.directory().next().is_some_and(|e| e.is_finished() && e.len() == 2));
    let mut f = d.open_file("whole").ok().expect("still whole");
    let mut b = [0u8; 2];
    check(f.read(&mut b) == Ok(2) && b == [3, 2]);
}

/// Cycles of `f`: CIA 2's timer B counts timer A's underflows. The picture is off, so the VIC takes no cycles.
pub fn cycles(f: impl FnOnce()) -> u32 {
    let picture = vic::CONTROL1.read();
    vic::CONTROL1.write(vic::Control1::empty());
    c64_test::wait_frames(2);
    let mut n = 0;
    mem::without_irqs(|| {
        CIA2.set_timer_a(0xFFFF);
        CIA2.set_timer_b(0xFFFF);
        CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
        CIA2.control_a().write(ControlA::LOAD | ControlA::START);
        f();
        CIA2.control_a().write(ControlA::empty());
        CIA2.control_b().write(ControlB::empty());
        n = (0xFFFF - CIA2.timer_b() as u32) << 16 | (0xFFFF - CIA2.timer_a() as u32);
    });
    vic::CONTROL1.write(picture);
    n
}

fn log_hundreds(what: &str, n: u32) {
    what.bytes().for_each(Log::byte);
    Log::number((n / 100).min(65535) as u16);
    log!("00; ");
}

/// What it costs, logged in hundreds of cycles; `save`, `load`: the most for 8,000 bytes; `entry`: the most for
/// looking at one entry of the directory.
pub fn speed(save: u32, load: u32, entry: u32) {
    let d = fresh(256 * 1024);
    let s = cycles(|| check(d.save("picture", 0xE000, 8000) == Ok(())));
    let l = cycles(|| check(d.load("picture") == Ok((0xE000, 8000))));
    let mut b = [0u8; 64];
    let mut f = d.open_file("picture").ok().expect("the file");
    let r = cycles(|| check(f.read(&mut b) == Ok(64)));
    let on = cycles(|| {
        f.seek(7000);
        check(f.read(&mut b) == Ok(64));
    });
    drop(f);
    // 20 more files: looking up the last one reads 21 entries more than the first.
    for n in 0..20u8 {
        let name = [b'f', b'a' + n];
        let f = d.create(core::str::from_utf8(&name).unwrap_or("?")).ok().expect("a new file");
        f.close();
    }
    let first = cycles(|| check(d.open_file("picture").is_ok()));
    let last = cycles(|| check(d.open_file("ft").is_ok()));
    let per_entry = (last - first) / 20;
    log_hundreds("save 8000: ", s);
    log_hundreds("load 8000: ", l);
    log_hundreds("read 64: ", r);
    log_hundreds("27 blocks on, read 64: ", on);
    log!("one entry: ");
    Log::number(per_entry as u16);
    log!(" ");
    let format = cycles(|| d.format());
    log_hundreds("format 256 KB: ", format);
    if !c64_test::SMALL {
        check(s <= save && l <= load && per_entry <= entry);
    }
}
