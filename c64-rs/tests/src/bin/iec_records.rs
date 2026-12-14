//! c64::drive::Records: REL files. What is on the disk at the end is compared on the PC.
#![no_std]
#![no_main]

use c64::drive::Records;
use c64::prelude::*;
use disk::Error;

fn cards() {
    let mut r = Records::open("cards", 30).unwrap();
    assert!(r.size() == 30);
    let mut b = [1; 30];
    assert!(r.read(1, &mut b) == Ok(false) && b == [0; 30]);
    r.write(7, b"Ada, London").unwrap();
    assert!(r.read(7, &mut b) == Ok(true) && b.starts_with(b"Ada, London\0") && b[11..] == [0; 19]);
    // Those before it are there, and empty; those far behind aren't.
    assert!(r.read(6, &mut b) == Ok(false) && b == [0; 30] && r.read(5000, &mut b) == Ok(false));
    // Full length, with zeros in the middle and at the end.
    let full: [u8; 30] = core::array::from_fn(|i| if i > 20 || i == 5 { 0 } else { 0x81 + i as u8 });
    r.write(1, &full).unwrap();
    assert!(r.read(1, &mut b) == Ok(true) && b == full);
    // Shorter than before: nothing of the old one is left.
    r.write(1, &[9]).unwrap();
    assert!(r.read(1, &mut b) == Ok(true) && b[0] == 9 && b[1..] == [0; 29]);
    r.write(2, &[]).unwrap();
    assert!(r.read(2, &mut b) == Ok(true) && b == [0; 30]);
    let mut short = [0; 3];
    assert!(r.read(7, &mut short) == Ok(true) && &short == b"Ada");
    let room = r.room().unwrap();
    // One block has 254 bytes: 8 cards of 30.
    assert!(room == 8, "{}", room);
    r.close().unwrap();
    // Again, and the wrong way.
    assert!(Records::open("cards", 31).err() == Some(Error::RecordSize));
    assert!(Records::open("test", 30).err() == Some(Error::WrongType));
    let mut r = Records::open("cards", 30).unwrap();
    assert!(r.read(7, &mut short) == Ok(true) && &short == b"Ada");
}

/// Sizes that are commas, quotes and the like for the drive's ears.
fn all_sizes() {
    for size in [1u8, 2, 13, 34, 36, 43, 44, 59, 61, 64, 127, 141, 160, 253, 254] {
        c64_test::log!("{} ", size);
        let mut r = Records::open("size", size).unwrap();
        let mut b = [0; 254];
        let b = &mut b[..size as usize];
        for n in [3, 1, 2] {
            b.fill(n as u8 + 1);
            r.write(n, b).unwrap();
        }
        for n in 1..=3 {
            assert!(r.read(n, b) == Ok(true) && b.iter().all(|c| *c == n as u8 + 1), "size {} card {}", size, n);
        }
        r.close().unwrap();
        let mut r = Records::open("size", size).unwrap();
        assert!(r.read(3, b) == Ok(true) && b.iter().all(|c| *c == 4), "size {} again", size);
        r.close().unwrap();
        disk::delete("size").unwrap();
    }
}

fn errors() {
    disk::select(9); // 5 blocks free
    let mut r = Records::open("big", 100).unwrap();
    r.write(1, &[1]).unwrap();
    assert!(r.write(100, &[2]) == Err(Error::DiskFull));
    let mut b = [0];
    assert!(r.read(1, &mut b) == Ok(true) && b == [1]);
    r.close().unwrap();
    disk::select(10);
    assert!(Records::open("new", 10).err() == Some(Error::WriteProtected));
    disk::select(11);
    assert!(Records::open("new", 10).err() == Some(Error::NoDrive));
    disk::select(8);
    assert!(Records::open("a:b", 10).err() == Some(Error::BadName));
}

c64_test::tests!(cards, all_sizes, errors);
