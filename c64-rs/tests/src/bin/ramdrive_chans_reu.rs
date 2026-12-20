//! The RAM disk as a KERNAL drive, with a 512 KB REU: four files at once, and CLALL (see
//! ramdrive_common.rs). With a GeoRAM: ramdrive_chans_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::channels;

c64_test::tests_small!(stack_top = 0xCE00; channels);
