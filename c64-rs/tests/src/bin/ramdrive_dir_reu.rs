//! The RAM disk as a KERNAL drive, with a 512 KB REU: its directory, through LOAD and OPEN (see
//! ramdrive_common.rs). With a GeoRAM: ramdrive_dir_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::listing;

c64_test::tests_small!(stack_top = 0xCE00; listing);
