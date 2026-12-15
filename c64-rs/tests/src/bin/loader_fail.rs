//! Must fail in test 2: the comparison of loaded files finds a wrong byte (the data of another length).
#![no_std]
#![no_main]

use c64::loader::Loader;
use c64::prelude::*;

static mut ROOM: [u8; 300] = [0; 300];

/// Loads "b253" (xtask `loader_disk`) and compares it with the data of a file of `len` bytes.
fn compare(len: usize) {
    let mut loader = Loader::install().unwrap();
    // SAFETY: only one test runs at a time.
    let room = unsafe { &mut *core::ptr::addr_of_mut!(ROOM) };
    assert!(loader.load("b253", room) == Ok(253), "the length");
    assert!((0..253usize).all(|i| room[i] == i.wrapping_mul(31).wrapping_add(len.wrapping_mul(7)).wrapping_add(i >> 8) as u8), "a wrong byte");
}

fn right() {
    compare(253);
}

fn wrong() {
    compare(254);
}

c64_test::tests_small!(right, wrong);
