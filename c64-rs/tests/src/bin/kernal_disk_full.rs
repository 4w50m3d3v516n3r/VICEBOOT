//! c64-kernal: full and write-protected disks: drive 9 has a disk with 5 free blocks, the one in drive 10 is
//! write-protected (xtask). More errors: `kernal_disk_errors`.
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

c64_test::tests!(a_full_disk, an_unfinished_file, write_protected);
