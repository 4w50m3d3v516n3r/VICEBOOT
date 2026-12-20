//! The RAM disk as a KERNAL drive, with a 512 KB GeoRAM: how fast CHRIN and CHROUT are (see ramdrive_common.rs). With an
//! REU: ramdrive_speed_reu.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

fn byte_speed() {
    drive::byte_speed(1_650, 1_750);
}

c64_test::tests_small!(stack_top = 0xCE00; byte_speed);
