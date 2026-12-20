//! The RAM disk as a KERNAL drive, with a 512 KB GeoRAM: see ramdrive_common.rs. With an REU: ramdrive_reu.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
mod drive;

use drive::{loads_and_saves, work_area};

fn speed() {
    drive::speed(555_000, 670_000);
}

c64_test::tests_small!(stack_top = 0xCE00; loads_and_saves, work_area, speed);
