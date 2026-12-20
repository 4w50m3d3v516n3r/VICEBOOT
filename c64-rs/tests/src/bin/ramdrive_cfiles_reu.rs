//! The RAM disk as a KERNAL drive, with a 512 KB REU: open files and the command channel: S and N end them, CLOSE 15
//! closes them (see ramdrive_common.rs). With a GeoRAM: ramdrive_cfiles_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::command_and_files;

c64_test::tests_small!(stack_top = 0xCE00; command_and_files);
