//! The RAM disk as a KERNAL drive, with a 512 KB REU: see ramdrive_common.rs. With a GeoRAM: ramdrive_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
mod drive;

use drive::{errors, loads_and_saves, removed, work_area};

fn speed() {
    drive::speed(68_000, 125_000);
}

c64_test::tests_small!(stack_top = 0xCE00; loads_and_saves, work_area, errors, removed, speed);
