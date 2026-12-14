//! c64::drive: which drives there are. 8 is a 1541, 9 a 1571, 10 a 1581, 11 a 1570 (xtask).
#![no_std]
#![no_main]

use c64::drive::Kind;
use c64::prelude::*;

fn four_different_ones() {
    assert!(drive::all().eq(8..=11));
    for (n, k) in (8..).zip([Kind::C1541, Kind::C1571, Kind::C1581, Kind::C1570]) {
        let is = drive::kind(n).unwrap();
        assert!(is == k, "{} is {}", n, is);
    }
    assert!(drive::kind(12) == Err(disk::Error::NoDrive));
    // The selected one hasn't changed, and has no message left.
    assert!(disk::selected() == 8 && disk::status().is_ok());
}

/// It doesn't disturb an open file.
fn files_stay_open() {
    let mut f = File::open("test").unwrap();
    let mut b = [0; 100];
    assert!(f.read(&mut b) == Ok(100));
    assert!(b[..3] == [0x34, 0x12, 0] && b[99] == (97 * 7u16) as u8);
    assert!(drive::kind(8) == Ok(Kind::C1541));
    let mut all = 100;
    while let Ok(n @ 1..) = f.read(&mut b) {
        for (i, c) in b[..n].iter().enumerate() {
            assert!(*c == ((all + i as u16 - 2) * 7) as u8, "byte {}", all + i as u16);
        }
        all += n as u16;
    }
    assert!(all == 302 && f.close().is_ok());
}

c64_test::tests!(four_different_ones, files_stay_open);
