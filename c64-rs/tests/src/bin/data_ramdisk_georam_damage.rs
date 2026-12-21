//! c64::data on a RAM disk in a 512 KB GeoRAM: a torn page, other files, a database file left unfinished
//! (data_ramdisk.rs).
#![no_std]
#![no_main]

#[path = "../data_ramdisk.rs"]
#[allow(dead_code)]
mod common;

use common::{other_files, torn};

c64_test::tests_small!(stack_top = 0xD000; torn, other_files);
