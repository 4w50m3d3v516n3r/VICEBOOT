//! c64::expansion::RamDisk with a 512 KB GeoRAM: reading and writing files, saving and loading, and how fast (see ramdisk_common.rs). The rest of the
//! RAM disk doesn't depend on the kind of expansion: ramdisk_reu and ramdisk_reu_files.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;

use common::files;

fn speed() {
    common::speed(700_000, 300_000, 3_500);
}

c64_test::tests_small!(files, speed);
