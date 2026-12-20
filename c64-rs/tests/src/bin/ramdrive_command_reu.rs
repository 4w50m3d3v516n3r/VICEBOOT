//! The RAM disk as a KERNAL drive, with a 512 KB REU: the command channel: its status and its commands (see
//! ramdrive_common.rs). With a GeoRAM: ramdrive_command_georam.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;
#[path = "../ramdrive_common.rs"]
#[allow(dead_code)]
mod drive;

use drive::command_channel;

c64_test::tests_small!(stack_top = 0xCE00; command_channel);
