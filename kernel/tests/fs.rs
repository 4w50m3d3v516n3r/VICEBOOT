//! VFS + ramdisk tests (Phase 4a). xtask puts the `/selftest` fixture
//! (testpattern::RAMDISK_FIXTURE) into every ramdisk; this reads it back through
//! the VFS and checks every byte, the directory structure and the error cases.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use kernel::fs::{self, Error, Kind, OpenMode};
use kernel::kprintln;
use testpattern::{RAMDISK_FIXTURE, ramdisk_fixture_byte};

kernel::test_entry!(test_main);

#[test_case]
fn ramdisk_is_mounted_at_root() {
    let r = fs::ramdisk_info();
    assert_eq!(r.problem, None);
    assert!(r.files >= RAMDISK_FIXTURE.len(), "{r:?}");
    assert!(fs::mounts().iter().any(|(at, kind)| at == "/" && *kind == "ramfs"), "{:?}", fs::mounts());
}

#[test_case]
fn every_fixture_file_reads_back_exactly() {
    for (n, &(name, len)) in RAMDISK_FIXTURE.iter().enumerate() {
        let path = format!("/{name}");
        let m = fs::metadata(&path).unwrap_or_else(|e| panic!("{path}: {e:?}"));
        assert_eq!((m.kind, m.size), (Kind::File, len as u64), "{path}");
        let data = fs::read(&path).unwrap();
        assert_eq!(data.len(), len, "{path}");
        if let Some(i) = (0..len).find(|&i| data[i] != ramdisk_fixture_byte(n, i)) {
            panic!("{path}: byte {i} differs");
        }
    }
    kprintln!("fs: {} fixture files verified byte by byte", RAMDISK_FIXTURE.len());
}

#[test_case]
fn reads_at_offsets_and_past_the_end() {
    let n = RAMDISK_FIXTURE.iter().position(|f| f.0 == "selftest/odd").unwrap();
    let mut f = fs::open("/selftest/odd", OpenMode::Read).unwrap();
    assert_eq!(f.size(), 1234);
    let mut buf = [0u8; 100];
    assert_eq!(f.read_at(1200, &mut buf).unwrap(), 34, "short read at the end");
    assert!((0..34).all(|i| buf[i] == ramdisk_fixture_byte(n, 1200 + i)));
    assert_eq!(f.read_at(1234, &mut buf).unwrap(), 0, "read at EOF");
    assert_eq!(f.read_at(u64::MAX, &mut buf).unwrap(), 0, "read far past EOF");
    assert_eq!(f.read_at(5, &mut []).unwrap(), 0, "empty buffer");
    let mut empty = fs::open("/selftest/empty", OpenMode::Read).unwrap();
    assert_eq!(empty.read_at(0, &mut buf).unwrap(), 0);
}

#[test_case]
fn directories_list_their_direct_children() {
    let names = |p: &str| -> Vec<String> { fs::read_dir(p).unwrap().into_iter().map(|e| e.name).collect() };
    let top = names("/selftest");
    let expect = [
        "a-directory-name-that-is-quite-long-on-purpose",
        "big.bin",
        "empty",
        "odd",
        "one-block",
        "sub",
    ];
    assert_eq!(top, expect, "listing of /selftest");
    assert_eq!(names("/selftest/sub"), ["dir"]);
    let d = fs::read_dir("/selftest/sub/dir").unwrap();
    assert_eq!(d.len(), 1);
    assert_eq!((d[0].name.as_str(), d[0].kind, d[0].size), ("deep.txt", Kind::File, 77));
    assert!(names("/").contains(&String::from("selftest")));
    assert_eq!(fs::metadata("/selftest/sub").unwrap().kind, Kind::Dir);
    assert_eq!(fs::metadata("/").unwrap().kind, Kind::Dir);
}

#[test_case]
fn paths_are_normalized() {
    for p in ["/selftest//odd", "/selftest/./odd", "/selftest/sub/../odd", "/../selftest/odd", "/selftest/odd/"] {
        assert_eq!(fs::metadata(p).map(|m| m.size), Ok(1234), "{p}");
    }
    assert_eq!(fs::normalize("relative/path"), Err(Error::InvalidPath));
    assert_eq!(fs::metadata("selftest/odd"), Err(Error::InvalidPath));
    assert_eq!(fs::metadata("/selftest/o\0dd"), Err(Error::InvalidPath));
}

#[test_case]
fn errors_are_the_right_ones() {
    assert_eq!(fs::metadata("/selftest/missing").err(), Some(Error::NotFound));
    assert_eq!(fs::read("/selftest").err(), Some(Error::IsADirectory));
    assert_eq!(fs::read_dir("/selftest/odd").err(), Some(Error::NotADirectory));
    assert_eq!(fs::read_dir("/nope").err(), Some(Error::NotFound));
    // Read-only: writes are refused, nothing changes.
    assert_eq!(fs::open("/selftest/odd", OpenMode::Write { create: false, truncate: false }).err(), Some(Error::ReadOnly));
    assert_eq!(fs::open("/selftest/new", OpenMode::Write { create: true, truncate: true }).err(), Some(Error::ReadOnly));
    assert_eq!(fs::open("/selftest/new", OpenMode::Write { create: false, truncate: false }).err(), Some(Error::NotFound));
    assert_eq!(fs::create_dir("/selftest/x"), Err(Error::ReadOnly));
    assert_eq!(fs::remove("/selftest/odd"), Err(Error::ReadOnly));
    assert_eq!(fs::rename("/selftest/odd", "/selftest/odd2"), Err(Error::ReadOnly));
    assert_eq!(fs::metadata("/selftest/odd").map(|m| m.size), Ok(1234));
}

#[test_case]
fn mounts_take_the_longest_prefix() {
    // A second ramfs (built in memory) mounted below the first one.
    let mut w = ustar::Writer::new();
    w.file("hello.txt", b"from the second mount").unwrap();
    let ar: &'static [u8] = alloc::boxed::Box::leak(w.finish().into_boxed_slice());
    let second = fs::ramfs::RamFs::from_ustar(ar).unwrap();
    fs::mount("/mnt/two", Arc::new(second)).unwrap();
    assert_eq!(fs::read("/mnt/two/hello.txt").unwrap(), b"from the second mount");
    assert_eq!(fs::metadata("/mnt/two").unwrap().kind, Kind::Dir);
    // The root ramdisk has no /mnt; the listing of / still shows nothing for it,
    // but /mnt lists the mount point.
    assert!(fs::metadata("/mnt").is_err(), "/mnt only exists as a mount-point parent");
    // Mount-point prefix must end at a path separator.
    assert_eq!(fs::metadata("/mnt/twofold").err(), Some(Error::NotFound));
    fs::unmount("/mnt/two").unwrap();
    assert_eq!(fs::metadata("/mnt/two/hello.txt").err(), Some(Error::NotFound));
    assert_eq!(fs::unmount("/mnt/two"), Err(Error::NotFound));
}

#[test_case]
fn corrupt_archives_are_rejected() {
    let mut w = ustar::Writer::new();
    w.file("a", b"abc").unwrap();
    let mut ar = w.finish();
    ar[0] ^= 0x20; // header no longer matches its checksum
    let ar: &'static [u8] = alloc::boxed::Box::leak(ar.into_boxed_slice());
    assert!(matches!(fs::ramfs::RamFs::from_ustar(ar), Err(ustar::Error::Checksum(0))));
}
