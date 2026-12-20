//! The RAM disk as a KERNAL drive, with a 512 KB GeoRAM: what isn't there, the KERNAL's own errors, the drive taken
//! out again, and by the next program (see ramdrive_common.rs). LOAD and SAVE: ramdrive_georam; with an REU:
//! ramdrive_errors_reu.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::{errors, removed, vectors_released};

c64_test::tests_small!(stack_top = 0xCE00; errors, removed, vectors_released);
