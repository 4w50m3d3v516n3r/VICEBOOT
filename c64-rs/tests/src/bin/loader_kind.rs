//! c64::loader with other kinds of drive (xtask: a 1571 in drive 8 and a 1570 in drive 10, both with the loader's disk;
//! a 1581 in drive 9): the 1571 and 1570 run it as a 1541 does, the 1581 can't.
#![no_std]
#![no_main]

use c64::loader::Loader;
use c64::prelude::*;

static mut ROOM: [u8; 600] = [0; 600];

/// Loads "b507" (xtask `loader_disk`) and compares it.
fn b507(loader: &mut Loader) {
    // SAFETY: only one test runs at a time.
    let room = unsafe { &mut *core::ptr::addr_of_mut!(ROOM) };
    assert!(loader.load("b507", room) == Ok(507), "the length");
    assert!((0..507usize).all(|i| room[i] == i.wrapping_mul(31).wrapping_add(507 * 7).wrapping_add(i >> 8) as u8), "the bytes");
}

fn a_1571() {
    let mut loader = Loader::install().unwrap();
    b507(&mut loader);
    drop(loader);
    // The DOS has its drive back.
    assert!(file::load("b507", &mut [0; 600]) == Ok(507));
}

fn a_1581() {
    disk::select(9);
    assert!(drive::kind(9) == Ok(drive::Kind::C1581));
    assert!(matches!(Loader::install(), Err(disk::Error::WrongDrive)));
}

fn a_1570() {
    disk::select(10);
    let mut loader = Loader::install().unwrap();
    assert!(loader.device() == 10);
    b507(&mut loader);
}

c64_test::tests_small!(a_1571, a_1581, a_1570);
