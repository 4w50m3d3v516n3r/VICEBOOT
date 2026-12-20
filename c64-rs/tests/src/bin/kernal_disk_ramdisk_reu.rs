//! c64::expansion::RamDisk with a 1541: files copied from a drive and back, with their types, and the errors. xtask
//! puts a disk with the file TEST (a PRG of 300 bytes) into drive 8, one with 5 free blocks into drive 9 and a
//! write-protected one into drive 10; there is no drive 11.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;

use c64::disk::Error;
use c64::expansion::ramdisk::FileType;
use c64::prelude::*;
use c64_test::{Log, log};
use common::{check, fresh, reads_pattern, write_pattern};

/// What xtask has put into TEST.
fn is_test_file(data: &[u8]) -> bool {
    data.len() == 300 && data.iter().enumerate().all(|(i, b)| *b == (i as u16).wrapping_mul(7) as u8)
}

fn copies() {
    let d = fresh(64 * 1024);
    disk::select(9);
    let from = common::cycles(|| check(d.copy_from_drive(8, "test") == Ok(())));
    check(disk::selected() == 9);
    disk::select(8);
    let e = d.directory().next().expect("the copy");
    check(e.name() == "test" && e.file_type() == FileType::Prg && e.len() == 302 && e.is_finished());
    let buffer = mem::claim(300);
    let at = buffer.region().start;
    let data = buffer.into_slice(0);
    check(d.load_to("test", at) == Ok(300));
    check(is_test_file(data));
    // Back to the drive, under another name.
    check(d.copy_to_drive("test", 8) == Err(Error::FileExists));
    check(d.rename("test", "copy") == Ok(()));
    let to = common::cycles(|| check(d.copy_to_drive("copy", 8) == Ok(())));
    // In thousands of cycles: about a millisecond each.
    log!("302 bytes from the drive: ");
    Log::number((from / 1000) as u16);
    log!(", to it: ");
    Log::number((to / 1000) as u16);
    log!(" thousand cycles ");
    data.fill(0);
    check(file::load("copy", data) == Ok(300));
    check(is_test_file(data));
    // A SEQ file there and back.
    let mut f = d.create("text").ok().expect("a new file");
    write_pattern(&mut f, 0, 500, 8, 100);
    f.close();
    check(d.copy_to_drive("text", 8) == Ok(()));
    check(d.delete("text") == Ok(()));
    check(d.copy_from_drive(8, "text") == Ok(()));
    let e = d.directory().find(|e| e.name() == "text").expect("the copy");
    check(e.file_type() == FileType::Seq && e.len() == 500);
    let mut f = d.open_file("text").ok().expect("the file");
    check(reads_pattern(&mut f, 0, 500, 8, 100));
}

fn errors() {
    let d = fresh(64 * 1024);
    check(d.copy_from_drive(8, "nothing") == Err(Error::NotFound));
    check(d.copy_from_drive(11, "test") == Err(Error::NoDrive));
    check(d.directory().count() == 0);
    check(d.copy_from_drive(8, "te*") == Err(Error::BadName));
    check(d.copy_to_drive("nothing", 8) == Err(Error::NotFound));
    // 2,000 bytes are 8 blocks of a 1541: drive 9 has 5.
    let mut f = d.create("big").ok().expect("a new file");
    write_pattern(&mut f, 0, 2000, 9, 100);
    f.close();
    check(d.copy_to_drive("big", 9) == Err(Error::DiskFull));
    check(d.copy_to_drive("big", 10) == Err(Error::WriteProtected));
    check(d.copy_from_drive(8, "test") == Ok(()));
    check(d.copy_from_drive(8, "test") == Err(Error::FileExists));
}

c64_test::tests_small!(copies, errors);
