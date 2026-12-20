//! c64::expansion with what x64sc gets for this name (georam): see expansion_common.rs.
#![no_std]
#![no_main]

use c64::expansion::Kind;

#[path = "../expansion_common.rs"]
mod common;

const KIND: Kind = Kind::GeoRam;
const SIZE: u32 = 512 * 1024;

fn found() {
    common::found(KIND, SIZE);
}

fn parts_and_window() {
    common::parts_and_window(KIND);
}

fn speed() {
    common::speed(1600, 175, 270);
}

use common::{banks, borders, claims, contents_kept, georam_registers, moves, records};

c64_test::tests_small!(found, contents_kept, claims, moves, borders, parts_and_window, banks, records, georam_registers, speed);
