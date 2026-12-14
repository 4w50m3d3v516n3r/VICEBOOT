//! c64::drive in programs with functions, data and buffers under the KERNAL (`mem::under_kernal!`).
#![no_std]
#![no_main]

use c64::drive::{Kind, Records, Sectors};
use c64::prelude::*;

mem::prepare!(mem::Config::Io);

/// What a Rust slice into the RAM under the KERNAL is made from.
struct Buffer(core::cell::UnsafeCell<[u8; 256]>);

// SAFETY: one program, and no interrupt uses it.
unsafe impl Sync for Buffer {}

mem::under_kernal! {
    static DATA: [u8; 256] = pattern();
    static BACK: Buffer = Buffer(core::cell::UnsafeCell::new([0; 256]));

    fn cards(back: &mut [u8; 256]) {
        let mut r = Records::open("high", 200).unwrap();
        r.write(3, &DATA[..200]).unwrap();
        assert!(r.read(3, &mut back[..]) == Ok(true));
        assert!(back[..200] == DATA[..200] && back[200..] == [0; 56]);
        r.close().unwrap();
    }

    fn blocks(back: &mut [u8; 256]) {
        let mut s = Sectors::open().unwrap();
        let (t, n) = s.allocate(30, 0).unwrap();
        s.write(t, n, &DATA).unwrap();
        s.read(t, n, back).unwrap();
        assert!(*back == DATA);
    }

    fn the_drives_memory(back: &mut [u8; 256]) {
        back.fill(0);
        drive::write_memory(0x0500, &DATA).unwrap();
        drive::read_memory(0x0500, back).unwrap();
        assert!(*back == DATA && drive::kind(8) == Ok(Kind::C1541));
        let mut d = drive::Directory::open().unwrap();
        assert!(d.next().unwrap().unwrap().name.as_str() == "test");
    }
}

const fn pattern() -> [u8; 256] {
    let mut p = [0; 256];
    let mut i = 0;
    while i < 256 {
        p[i] = (i as u8).wrapping_mul(5) ^ 0xA7;
        i += 1;
    }
    p
}

fn everything_from_there() {
    assert!(&raw const DATA as u16 >= 0xE000 && &raw const BACK as u16 >= 0xE000);
    // SAFETY: the only place that uses it.
    let back = unsafe { &mut *BACK.0.get() };
    cards(back);
    blocks(back);
    the_drives_memory(back);
}

c64_test::tests!(everything_from_there);
