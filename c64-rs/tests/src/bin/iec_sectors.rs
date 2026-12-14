//! c64::drive::Sectors: single blocks.
#![no_std]
#![no_main]

use c64::drive::Sectors;
use c64::prelude::*;
use disk::Error;

fn pattern(track: u8, sector: u8) -> [u8; 256] {
    core::array::from_fn(|i| (i as u8).wrapping_mul(7) ^ track.wrapping_mul(16) ^ sector)
}

fn reads_and_writes() {
    let mut s = Sectors::open().unwrap();
    let mut b = [0; 256];
    s.read(18, 0, &mut b).unwrap();
    // The directory is in 18, 1; the disk's name from byte 144 on.
    assert!(b[..3] == [18, 1, 0x41] && &b[144..149] == b"TESTS");
    for (t, n) in [(1, 0), (35, 16), (17, 20), (19, 18)] {
        s.write(t, n, &pattern(t, n)).unwrap();
    }
    for (t, n) in [(19, 18), (1, 0), (35, 16), (17, 20)] {
        s.read(t, n, &mut b).unwrap();
        assert!(b == pattern(t, n), "{},{}", t, n);
    }
    for (t, n) in [(0, 0), (36, 0), (1, 21), (35, 17)] {
        assert!(s.read(t, n, &mut b) == Err(Error::NoSuchBlock) && s.write(t, n, &b) == Err(Error::NoSuchBlock), "{},{}", t, n);
    }
    // After an error it goes on.
    s.read(1, 0, &mut b).unwrap();
    assert!(b == pattern(1, 0));
    s.close().unwrap();
}

fn takes_blocks() {
    let before = disk::free_blocks().unwrap();
    let mut s = Sectors::open().unwrap();
    assert!(s.allocate(1, 0) == Ok((1, 0)));
    assert!(s.allocate(1, 0) == Ok((1, 1)));
    // From the end of track 17 on: the directory's track is left out.
    assert!(s.allocate(17, 20) == Ok((17, 20)) || s.allocate(17, 20).is_ok());
    for sector in 0..19 {
        assert!(s.allocate(18, sector).is_ok_and(|(t, _)| t == 19));
    }
    assert!(s.allocate(1, 99) == Err(Error::NoSuchBlock));
    s.free(1, 0).unwrap();
    assert!(s.allocate(1, 0) == Ok((1, 0)));
    for n in 0..17 {
        assert!(s.allocate(35, n) == Ok((35, n)), "{}", n);
    }
    assert!(s.allocate(35, 0) == Err(Error::DiskFull));
    s.close().unwrap();
    // The drive reads the disk anew: they are still taken.
    disk::command("i").unwrap();
    let after = disk::free_blocks().unwrap();
    c64_test::log!("{} free, then {} ... ", before, after);
    assert!(before - after == 2 + 1 + 19 + 17);
}

fn a_file_beside_it() {
    let mut s = Sectors::open().unwrap();
    let mut f = File::open("test").unwrap();
    let (mut b, mut c) = ([0; 256], [0; 2]);
    s.read(18, 0, &mut b).unwrap();
    f.read(&mut c).unwrap();
    assert!(c == [0x34, 0x12] && b[0] == 18);
    disk::select(10);
    assert!(Sectors::open().unwrap().write(1, 0, &b) == Err(Error::WriteProtected));
    disk::select(8);
}

c64_test::tests!(reads_and_writes, takes_blocks, a_file_beside_it);
