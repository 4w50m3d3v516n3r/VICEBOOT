//! c64-kernal: what can go wrong with files, with real causes. There is no drive 11 (xtask).
//! Full and write-protected disks: `kernal_disk_full`.
#![no_std]
#![no_main]

use c64::disk::Error;
use c64::file::File;
use c64::prelude::*;
use c64_test::expect_file;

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

c64_test::tests!(no_such_file, there_already, names_that_are_not_allowed, too_many_files, the_drives_own_words, no_drive);
