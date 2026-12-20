//! The RAM disk as a KERNAL drive, with a 512 KB REU: a file name in the part of $8800-$9FFF that the drive swaps,
//! and LOAD and SAVE across its end. A small program, so that this memory is free: see
//! ramdrive_common.rs. With a GeoRAM: ramdrive_names_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::names_in_work_area;

c64_test::tests_small!(stack_top = 0xCE00; names_in_work_area);
