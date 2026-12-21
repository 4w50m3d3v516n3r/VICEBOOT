//! c64::data on a RAM disk in a 512 KB GeoRAM: how long things take, a program that stops (data_ramdisk.rs). The rest:
//! data_ramdisk_georam_damage.
#![no_std]
#![no_main]

#[path = "../data_ramdisk.rs"]
#[allow(dead_code)]
mod common;

use common::{speed, stops};

c64_test::tests_small!(stack_top = 0xD000; speed, stops);
