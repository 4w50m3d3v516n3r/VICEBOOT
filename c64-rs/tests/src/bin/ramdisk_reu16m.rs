//! c64::expansion::RamDisk with a 16 MB REU: a disk of 65,535 blocks, files in its highest ones, a search for a free
//! block that goes round; how fast. The rest: ramdisk_reu, ramdisk_reu_files.
#![no_std]
#![no_main]

#[path = "../ramdisk_common.rs"]
#[allow(dead_code)]
mod common;

use c64::disk::Error;
use c64::expansion::RamDisk;
use common::{check, cycles, fresh_region, pattern, reads_pattern, write_pattern};

fn big() {
    let region = fresh_region(0xFFFF * 256);
    let d = RamDisk::on(region);
    // A header, 512 blocks for the table, 1 for the directory.
    check(d.free_blocks() == 0xFFFF - 514);
    // The blocks up to 60,000 taken, by hand in the table: the next file lies above them.
    region.fill(256 + 514 * 2, (60_000 - 514) * 2, 0xFF);
    let mut f = d.create("high").ok().expect("a new file");
    write_pattern(&mut f, 0, 3000, 6, 128);
    f.close();
    let mut b = [0u8; 2];
    region.read(60_000 * 256, &mut b);
    check(b == [pattern(0, 6), pattern(1, 6)]);
    region.read(60_011 * 256 + (3000 - 11 * 256) - 2, &mut b);
    check(b == [pattern(2998, 6), pattern(2999, 6)]);
    let mut f = d.open_file("high").ok().expect("the file");
    check(reads_pattern(&mut f, 0, 3000, 6, 128));
    drop(f);
    // Only the last block free: found, and then none.
    region.fill(256 + 60_012 * 2, (0xFFFE - 60_012) * 2, 0xFF);
    let mut f = d.create("last").ok().expect("a new file");
    write_pattern(&mut f, 0, 256, 7, 128);
    region.read(0xFFFE * 256 + 254, &mut b);
    check(b == [pattern(254, 7), pattern(255, 7)]);
    check(f.write(&[1]) == Err(Error::DiskFull));
    f.close();
    check(d.free_blocks() == 0);
    let format = cycles(|| d.format());
    c64_test::log!("format 16 MB: ");
    c64_test::Log::number((format / 1000).min(65535) as u16);
    c64_test::log!(" thousand cycles ");
    check(d.free_blocks() == 0xFFFF - 514 && d.directory().count() == 0);
}

fn speed() {
    common::speed(330_000, 115_000, 2_100);
}

c64_test::tests_small!(big, speed);
