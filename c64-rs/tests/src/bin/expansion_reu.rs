//! c64::expansion with what x64sc gets for this name (reu): see expansion_common.rs.
#![no_std]
#![no_main]

use c64::expansion::Kind;

#[path = "../expansion_common.rs"]
mod common;

const KIND: Kind = Kind::Reu;
const SIZE: u32 = 512 * 1024;

fn found() {
    common::found(KIND, SIZE);
}

fn parts_and_window() {
    common::parts_and_window(KIND);
}

fn speed() {
    common::speed(800, 22, 14);
}

use common::{banks, borders, claims, contents_kept, moves, records, reu_registers};

c64_test::tests_small!(found, contents_kept, claims, moves, borders, parts_and_window, banks, records, reu_registers, speed);
