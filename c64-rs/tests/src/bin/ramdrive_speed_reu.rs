//! The RAM disk as a KERNAL drive, with a 512 KB REU: how fast CHRIN and CHROUT are (see ramdrive_common.rs). With a
//! GeoRAM: ramdrive_speed_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

fn byte_speed() {
    drive::byte_speed(480, 580);
}

c64_test::tests_small!(stack_top = 0xCE00; byte_speed);
