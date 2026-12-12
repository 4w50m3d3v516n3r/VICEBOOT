//! c64-kernal: what can go wrong with files, with real causes: drive 9 has a disk with 5 free
//! blocks, the one in drive 10 is write-protected, there is no drive 11 (xtask).
#![no_std]
#![no_main]

use c64::disk::Error;
use c64::file::File;
use c64::prelude::*;
use c64_test::{expect_file, expect_no_file};

static DATA: [u8; 2000] = [0xAA; 2000];

#[track_caller]
#[inline(never)]
fn fails<T: core::fmt::Debug + PartialEq>(r: Result<T, Error>, want: Error) {
    match r {
        Err(e) if e == want => {}
        r => panic!("{r:?} instead of {want:?}"),
    }
}

fn no_such_file() {
    fails(file::load("nobody", &mut [0; 4]), Error::NotFound);
    fails(File::open("nobody").map(|_| ()), Error::NotFound);
    fails(File::append("nobody").map(|_| ()), Error::NotFound);
    fails(disk::delete("nobody"), Error::NotFound);
    fails(disk::rename("nobody", "somebody"), Error::NotFound);
    // Afterwards everything goes on.
    assert!(disk::status().is_ok());
    assert!(file::load("test", &mut [0; 300]) == Ok(300));
}

fn there_already() {
    fails(file::save("test", &[1]), Error::FileExists);
    fails(File::create("test").map(|_| ()), Error::FileExists);
    file::save("other", &[1]).unwrap();
    fails(disk::rename("other", "test"), Error::FileExists);
    fails(File::append("test").map(|_| ()), Error::WrongType);
    // Nothing happened to it.
    let data = [0x34, 0x12].into_iter().chain((0..300u16).map(|i| i.wrapping_mul(7) as u8));
    expect_file(8, "TEST", 0x82, data);
}

fn names_that_are_not_allowed() {
    for name in ["", "12345678901234567", "a*", "a?", "a,s", "0:a", "a=b", "$", "@x", "#", "\"", "a\r", "\u{e9}", "{"] {
        fails(file::save(name, &[1]), Error::BadName);
        fails(disk::delete(name), Error::BadName);
        fails(disk::rename("test", name), Error::BadName);
    }
    fails(file::load("$", &mut [0; 4]), Error::BadName);
}

fn too_many_files() {
    let a = File::open("test").unwrap();
    let b = File::open("test").unwrap();
    let c = File::open("test");
    let d = File::open("test");
    c64_test::log!("third: {}, fourth: {} ... ", c.is_ok(), d.is_ok());
    assert!(c.is_ok());
    fails(d.map(|_| ()), Error::TooManyFiles);
    drop((a, b, c));
    assert!(File::open("test").is_ok());
    // Nothing stays open in the KERNAL.
    // SAFETY: its number of open files.
    assert!(unsafe { core::ptr::read_volatile(0x98 as *const u8) } == 0);
}

fn the_drives_own_words() {
    disk::command("i").unwrap();
    fails(disk::command("xyz"), Error::Drive(31));
    let mut b = [0; 40];
    disk::select(8);
    assert!(disk::message(&mut b) == Ok("00, OK,00,00"));
    // A buffer that is too short.
    assert!(disk::message(&mut b[..5]) == Ok("00, O"));
    assert!(disk::message(&mut []) == Ok(""));
}

fn no_drive() {
    assert!(disk::is_there(8) && disk::is_there(9) && !disk::is_there(11));
    assert!(disk::selected() == 8);
    disk::select(11);
    fails(file::save("a", &[1]), Error::NoDrive);
    fails(file::replace("a", &[1]), Error::NoDrive);
    fails(file::load("a", &mut [0; 4]), Error::NoDrive);
    fails(File::create("a").map(|_| ()), Error::NoDrive);
    fails(disk::delete("a"), Error::NoDrive);
    fails(disk::status(), Error::NoDrive);
    // SAFETY: as above.
    assert!(unsafe { core::ptr::read_volatile(0x98 as *const u8) } == 0);
    disk::select(8);
}

fn a_full_disk() {
    disk::select(9);
    assert!(disk::free_blocks() == Ok(5));
    // Nothing is written.
    fails(file::save("big", &DATA), Error::DiskFull);
    expect_no_file(9, "BIG");
    assert!(disk::free_blocks() == Ok(5));
    // 5 blocks of 254 bytes, 2 for the address; the drive wants a 6th for 1268.
    fails(file::save("big", &DATA[..1268]), Error::DiskFull);
    file::save("fits", &DATA[..1267]).unwrap();
    assert!(disk::free_blocks() == Ok(0));
    // Too big also without the old one: that stays.
    fails(file::replace("fits", &DATA), Error::DiskFull);
    file::replace("fits", &DATA[..1200]).unwrap();
    fails(file::save("more", &[]), Error::DiskFull);
    disk::delete("fits").unwrap();
    expect_no_file(9, "FITS");
    assert!(disk::free_blocks() == Ok(5));
    disk::select(8);
}

fn an_unfinished_file() {
    disk::select(9);
    let mut f = File::create("half").unwrap();
    let mut r = Ok(());
    let mut parts = 0;
    for part in DATA.chunks(100) {
        r = f.write(part);
        parts += r.is_ok() as u8;
    }
    // Once failed, it stays so.
    fails(r, Error::DiskFull);
    fails(f.close(), Error::DiskFull);
    assert!(parts == 12, "{parts}");
    // The drive would delete it, and follow a block that was never written.
    fails(disk::delete("half"), Error::Unfinished);
    fails(file::replace("half", &[1]), Error::Unfinished);
    disk::command("v").unwrap();
    expect_no_file(9, "HALF");
    assert!(disk::free_blocks() == Ok(5 + FULL_BEFORE));
    let data = [0x34, 0x12].into_iter().chain((0..300u16).map(|i| i.wrapping_mul(7) as u8));
    expect_file(9, "TEST", 0x82, data);
    disk::select(8);
}

/// Blocks of drive 9's disk that are marked as used without belonging to a file: "validate"
/// frees them.
const FULL_BEFORE: u16 = 664 - 2 - 5;

fn write_protected() {
    disk::select(10);
    fails(file::save("a", &[1]), Error::WriteProtected);
    fails(disk::delete("test"), Error::WriteProtected);
    fails(file::replace("test", &[1]), Error::WriteProtected);
    fails(disk::rename("test", "a"), Error::WriteProtected);
    assert!(file::load("test", &mut [0; 300]) == Ok(300));
    disk::select(8);
}

c64_test::tests!(no_such_file, there_already, names_that_are_not_allowed, too_many_files, the_drives_own_words, no_drive, a_full_disk, an_unfinished_file, write_protected);
