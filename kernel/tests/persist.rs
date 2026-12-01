//! Persistence across reboots (Phase 4b). `xtask` boots this binary twice from
//! the same, writable disk image and looks at the image with mtools + fsck.fat
//! in between:
//!
//! - Boot 1 (no `/config/persist.txt` yet): writes it with `write_atomic`,
//!   plus a disk image in `/disks` and a line in `/logs`.
//!   Prints `persist: wrote <token>`.
//! - Boot 2: reads the file, prints `persist: found <token>`, checks the other
//!   files, then replaces it (`persist: replaced with <token2>`).
//!
//! xtask checks that boot 2 found what boot 1 wrote, and that the host tools
//! read exactly the same content.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use kernel::fs::{self, Error};
use kernel::kprintln;

kernel::test_entry!(test_main);

const CONFIG: &str = "/config/persist.txt";
const DISK: &str = "/disks/Persistence Test Disk.d64";

fn token() -> String {
    let t = kernel::rtc::datetime();
    format!(
        "token-{:04}{:02}{:02}-{:02}{:02}{:02}-{:x}",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        kernel::time::rdtsc() & 0xFFFF_FFFF
    )
}

fn disk_image(tok: &str) -> Vec<u8> {
    // 174848 bytes like a D64; the token at the start and every 4 KiB.
    let mut v: Vec<u8> = (0..174_848u32).map(|i| (i * 7 + i / 251) as u8).collect();
    for o in (0..v.len() - 64).step_by(4096) {
        v[o..o + tok.len()].copy_from_slice(tok.as_bytes());
    }
    v
}

#[test_case]
fn survives_a_reboot() {
    assert_eq!(fs::storage_info().problem, None);
    match fs::read(CONFIG) {
        Err(Error::NotFound) => {
            let tok = token();
            fs::write_atomic(CONFIG, tok.as_bytes()).unwrap();
            fs::write_atomic(DISK, &disk_image(&tok)).unwrap();
            fs::write_atomic("/logs/persist.log", format!("boot 1 wrote {tok}\n").as_bytes()).unwrap();
            kprintln!("persist: wrote {tok}");
        }
        Ok(data) => {
            let tok = String::from_utf8(data).expect("persist.txt is not text");
            assert!(tok.starts_with("token-"), "{tok}");
            kprintln!("persist: found {tok}");
            assert!(fs::read(DISK).unwrap() == disk_image(&tok), "disk image differs");
            assert_eq!(fs::read("/logs/persist.log").unwrap(), format!("boot 1 wrote {tok}\n").as_bytes());
            let tok2 = format!("{}-2", token());
            fs::write_atomic(CONFIG, tok2.as_bytes()).unwrap();
            kprintln!("persist: replaced with {tok2}");
        }
        Err(e) => panic!("{CONFIG}: {e:?}"),
    }
}
