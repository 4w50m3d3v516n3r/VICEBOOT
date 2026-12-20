//! The RAM disk as a KERNAL drive, with a 512 KB REU: the SDK's own file API (c64-kernal) on device 12 (see
//! ramdrive_common.rs). With a GeoRAM: ramdrive_kernal_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::kernal_api;

c64_test::tests_small!(stack_top = 0xCE00; kernal_api);
