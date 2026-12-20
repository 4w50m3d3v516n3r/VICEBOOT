//! c64::expansion::RamDisk with a 512 KB REU: files read and written, names, many files, a full disk, an unfinished file. The rest:
//! ramdisk_reu.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;

use common::{files, full, many, names, unfinished};

c64_test::tests_small!(files, names, many, full, unfinished);
