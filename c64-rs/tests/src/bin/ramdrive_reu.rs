//! The RAM disk as a KERNAL drive, with a 512 KB REU: LOAD, VERIFY and SAVE (see ramdrive_common.rs). Files through
//! OPEN: ramdrive_files_reu; with a GeoRAM: ramdrive_georam; a file name in the work area: ramdrive_names_reu.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::{errors, loads_and_saves, removed, work_area};

fn speed() {
    drive::speed(63_000, 122_000);
}

c64_test::tests_small!(stack_top = 0xCE00; loads_and_saves, work_area, errors, removed, speed);
