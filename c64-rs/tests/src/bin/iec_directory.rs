//! c64::drive::Directory on two drives.
#![no_std]
#![no_main]

use c64::drive::{Directory, FileKind};
use c64::prelude::*;

fn one_file() {
    let mut d = Directory::open().unwrap();
    assert!(d.title().as_str() == "tests" && d.free_blocks() == 0);
    let e = d.next().unwrap().unwrap();
    assert!(e.name.as_str() == "test" && e.kind == FileKind::Prg && e.blocks == 2 && e.finished && !e.locked);
    assert!(d.next() == Ok(None) && d.next() == Ok(None) && d.free_blocks() == 662);
}

fn many_files() {
    // A name with 16 characters, one with spaces, and an unfinished one.
    File::create("abcdefghijklmnop").unwrap().write(&[1, 2]).unwrap();
    File::create("to do").unwrap().write(&[0; 600]).unwrap();
    let mut open = File::create("not yet").unwrap();
    open.write(&[0; 300]).unwrap();
    let mut d = Directory::open().unwrap();
    for (name, kind, blocks, finished) in [("test", FileKind::Prg, 2, true), ("abcdefghijklmnop", FileKind::Seq, 1, true), ("to do", FileKind::Seq, 3, true), ("not yet", FileKind::Seq, 0, false)] {
        let e = d.next().unwrap().unwrap();
        c64_test::log!("[{:16}|{}|{}|{}] ", e.name, e.kind, e.blocks, e.finished);
        assert!(e.name.as_str() == name && e.kind == kind && e.blocks == blocks && e.finished == finished);
    }
    assert!(d.next() == Ok(None) && d.free_blocks() > 0);
    drop(d);
    open.close().unwrap();
    let mut d = Directory::matching("t*").unwrap();
    assert!(d.next().unwrap().unwrap().name.as_str() == "test");
    assert!(d.next().unwrap().unwrap().name.as_str() == "to do");
    assert!(d.next() == Ok(None) && d.free_blocks() == 662 - 1 - 3 - 2);
}

/// Two disks at the same time.
fn two_drives() {
    let mut a = Directory::open().unwrap();
    disk::select(9);
    let mut b = Directory::open().unwrap();
    let (mut na, mut nb) = (0, 0);
    loop {
        let (x, y) = (a.next().unwrap(), b.next().unwrap());
        (na, nb) = (na + x.is_some() as u8, nb + y.is_some() as u8);
        if x.is_none() && y.is_none() {
            break;
        }
    }
    assert!(na == 4 && nb == 1 && b.free_blocks() == 5, "{} {} {}", na, nb, b.free_blocks());
    disk::select(8);
}

fn a_locked_file() {
    // The drive has no command for it: bit 6 of the first file's type.
    let mut s = drive::Sectors::open().unwrap();
    let mut b = [0; 256];
    s.read(18, 1, &mut b).unwrap();
    assert!(b[2] == 0x82);
    b[2] = 0xC2;
    s.write(18, 1, &b).unwrap();
    s.close().unwrap();
    let mut d = Directory::open().unwrap();
    let e = d.next().unwrap().unwrap();
    assert!(e.locked && e.finished && e.kind == FileKind::Prg);
    assert!(!d.next().unwrap().unwrap().locked);
}

fn errors() {
    use disk::Error;
    assert!(Directory::matching("nothing*").unwrap().next() == Ok(None));
    assert!(Directory::matching("").err() == Some(Error::BadName) && Directory::matching("a,b").err() == Some(Error::BadName));
    disk::select(11);
    assert!(Directory::open().err() == Some(Error::NoDrive));
    disk::select(8);
}

c64_test::tests!(one_file, many_files, two_drives, a_locked_file, errors);
