//! Storage tests (Phase 4b): block drivers, GPT, FAT32 through the VFS.
//!
//! - The boot partition (the test image itself, on the q35 SATA controller) is
//!   mounted at /config, /disks, /logs and writable (QEMU runs the image with
//!   snapshot=on, so nothing persists; `xtask` has a separate persistence case).
//! - Every fixture disk xtask attaches (partition `VBTEST-<tag>`, FAT32 made by
//!   mkfs.fat, files copied in by mtools) is read through its driver and
//!   compared byte by byte with the ramdisk's `/selftest`, then written to,
//!   plus raw block I/O in the free space after the partition.
//!   Each prints `storage: fixture VBTEST-<tag> ok on <device>`; xtask checks
//!   that the expected ones are there.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use kernel::block::{self, BlockError, PartitionDisk};
use kernel::fs::{self, Error, Kind, OpenMode};
use kernel::kprintln;
use testpattern::{RAMDISK_FIXTURE, ramdisk_fixture_byte};

kernel::test_entry!(test_main);

fn pattern(len: usize, seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

fn write_file(path: &str, data: &[u8]) {
    let mut f = fs::open(path, OpenMode::Write { create: true, truncate: true }).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    // Uneven chunks: writes that start and end inside sectors and clusters.
    let mut done = 0;
    let mut step = 1;
    while done < data.len() {
        let n = step.min(data.len() - done);
        assert_eq!(f.write_at(done as u64, &data[done..done + n]).unwrap(), n);
        done += n;
        step = step * 3 + 7;
    }
    f.sync().unwrap();
}

#[test_case]
fn boot_partition_is_found_and_mounted() {
    let s = fs::storage_info();
    assert_eq!(s.problem, None, "{s:?}");
    assert_eq!(s.found_by, "partition GUID from Limine");
    let m = fs::mounts();
    for d in ["/vol/boot", "/config", "/disks", "/logs"] {
        assert!(m.iter().any(|(at, kind)| at == d && *kind == "fat32"), "{d} not mounted: {m:?}");
        assert_eq!(fs::metadata(d).unwrap().kind, Kind::Dir);
    }
    // The boot files are visible through the whole-volume mount.
    assert!(fs::metadata("/vol/boot/boot/kernel").unwrap().size > 100_000);
    assert!(fs::read_dir("/vol/boot/boot/limine").unwrap().iter().any(|e| e.name == "limine.conf"));
    // Mount points can't be removed or renamed.
    assert_eq!(fs::remove("/config"), Err(Error::Busy));
}

#[test_case]
fn config_writes_are_atomic_replacements() {
    fs::write_atomic("/config/ktest.cfg", b"first version\n").unwrap();
    assert_eq!(fs::read("/config/ktest.cfg").unwrap(), b"first version\n");
    let second = pattern(3000, 1);
    fs::write_atomic("/config/ktest.cfg", &second).unwrap();
    assert_eq!(fs::read("/config/ktest.cfg").unwrap(), second);
    assert_eq!(fs::metadata("/config/ktest.cfg.tmp~"), Err(Error::NotFound));
    // A leftover temp file (as a power cut would leave it) is cleaned up.
    write_file("/config/ktest.cfg.tmp~", b"half-written");
    fs::write_atomic("/config/ktest.cfg", b"third").unwrap();
    assert_eq!(fs::read("/config/ktest.cfg").unwrap(), b"third");
    assert_eq!(fs::metadata("/config/ktest.cfg.tmp~"), Err(Error::NotFound));
    // Same file through the whole-volume mount.
    assert_eq!(fs::read("/vol/boot/config/ktest.cfg").unwrap(), b"third");
    fs::remove("/config/ktest.cfg").unwrap();
}

#[test_case]
fn disk_images_with_long_names() {
    let name = "/disks/Giana Sisters (1987) [Rainbow Arts].d64";
    let data = pattern(174_848, 2);
    write_file(name, &data);
    assert_eq!(fs::read(name).unwrap(), data);
    // In-place sector writes, as VICE does when a program saves to disk.
    let mut f = fs::open(name, OpenMode::Write { create: false, truncate: false }).unwrap();
    f.write_at(91_392, &[0xA5; 256]).unwrap();
    f.sync().unwrap();
    drop(f);
    let back = fs::read(name).unwrap();
    assert_eq!(back.len(), 174_848);
    assert!(back[91_392..91_648].iter().all(|&b| b == 0xA5));
    assert_eq!(back[..91_392], data[..91_392]);
    assert!(fs::read_dir("/disks").unwrap().iter().any(|e| e.name == "Giana Sisters (1987) [Rainbow Arts].d64"));
    assert_eq!(fs::metadata("/disks/giana sisters (1987) [rainbow arts].D64").unwrap().size, 174_848);
    fs::create_dir("/disks/Sammlung").unwrap();
    fs::rename(name, "/disks/Sammlung/Giana.d64").unwrap();
    assert_eq!(fs::read("/disks/Sammlung/Giana.d64").unwrap().len(), 174_848);
    assert_eq!(fs::remove("/disks/Sammlung"), Err(Error::NotEmpty));
    fs::remove("/disks/Sammlung/Giana.d64").unwrap();
    fs::remove("/disks/Sammlung").unwrap();
    assert_eq!(fs::metadata("/disks/Sammlung"), Err(Error::NotFound));
}

#[test_case]
fn fixture_disks_through_every_driver() {
    // GPT fixtures are named VBTEST-<tag>; MBR partitions have no name, so MBR
    // fixtures carry it as their FAT volume label instead.
    let mut fixtures = Vec::new();
    for p in block::partitions() {
        if let Some(t) = p.name.strip_prefix("VBTEST-") {
            fixtures.push((String::from(t), p));
        } else if matches!(p.scheme, block::Scheme::Mbr { .. })
            && let Ok(v) = fs::fat::FatFs::mount(PartitionDisk::new(&p))
            && let Some(t) = v.info().label.strip_prefix("VBTEST-")
        {
            fixtures.push((String::from(t), p));
        }
    }
    kprintln!("storage: {} fixture disk(s)", fixtures.len());
    for (tag, p) in fixtures {
        let full = format!("VBTEST-{tag}");
        let tag = tag.to_lowercase();
        let dev = p.dev.clone();
        let at = format!("/mnt/{tag}");
        let vol = fs::fat::FatFs::mount(PartitionDisk::new(&p)).unwrap_or_else(|e| panic!("{full}: mount: {e:?}"));
        assert!(vol.info().label.starts_with("VBTEST"), "{}", vol.info().label);
        let free = vol.free_bytes().unwrap();
        let vol = Arc::new(vol);
        fs::mount(&at, vol.clone()).unwrap();

        // Files written by mtools, read through the driver.
        for (n, &(name, len)) in RAMDISK_FIXTURE.iter().enumerate() {
            let path = format!("{at}/{name}");
            let data = fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e:?}"));
            assert_eq!(data.len(), len, "{path}");
            if let Some(i) = (0..len).find(|&i| data[i] != ramdisk_fixture_byte(n, i)) {
                panic!("{path}: byte {i} differs");
            }
        }
        // Write, read back, remove: the free space comes back.
        let big = pattern(1_000_003, 3);
        write_file(&format!("{at}/written by the kernel.bin"), &big);
        assert_eq!(fs::read(&format!("{at}/written by the kernel.bin")).unwrap(), big);
        fs::remove(&format!("{at}/written by the kernel.bin")).unwrap();
        assert_eq!(vol.free_bytes().unwrap(), free);

        // Raw blocks after the partition: several bounce-buffer chunks at once.
        let bs = dev.block_size();
        let lba = p.last_lba + 1;
        let raw = pattern(300 * 1024 / bs * bs, 4);
        dev.write(lba, &raw).unwrap();
        dev.flush().unwrap();
        let mut back = vec![0u8; raw.len()];
        dev.read(lba, &mut back).unwrap();
        assert!(back == raw, "{}: raw blocks differ", dev.name());
        let mut one = vec![0u8; bs];
        dev.read(lba + 7, &mut one).unwrap();
        assert_eq!(one[..], raw[7 * bs..8 * bs]);
        assert_eq!(dev.read(dev.blocks(), &mut one), Err(BlockError::OutOfRange));
        assert_eq!(dev.read(dev.blocks() - 1, &mut vec![0u8; 2 * bs]), Err(BlockError::OutOfRange));
        assert_eq!(dev.read(0, &mut [0u8; 100]), Err(BlockError::BadBuffer));

        fs::unmount(&at).unwrap();
        kprintln!("storage: fixture {full} ok ({bs} B blocks) on {}", dev.name());
    }
}
