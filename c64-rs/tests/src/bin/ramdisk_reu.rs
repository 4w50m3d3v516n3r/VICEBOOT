//! c64::expansion::RamDisk with a 512 KB REU: see ramdisk_common.rs. Files, names, many files, a full disk:
//! ramdisk_reu_files; how fast: ramdisk_reu16m.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;

use common::{empty, programs};


c64_test::tests_small!(empty, programs);
