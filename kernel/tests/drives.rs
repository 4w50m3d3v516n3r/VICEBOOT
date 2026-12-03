//! The owner's own FAT32 drives (2026-12-03): a partition they added to the
//! boot stick with Windows ("MYDISK") shows up read-only at /disks/MYDISK, the
//! PC's EFI system partition doesn't, and VICE can start a program from it.
//! xtask (`ktest-drives`) builds the disks and checks afterwards that the
//! user partition is byte for byte unchanged.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use kernel::fs::{self, Error, OpenMode};
use kernel::{kprintln, user};

kernel::test_entry!(test_main);

fn names(dir: &str) -> Vec<String> {
    fs::read_dir(dir).expect("read_dir").into_iter().map(|e| e.name).collect()
}

#[test_case]
fn the_user_partition_is_under_disks() {
    for d in &fs::storage_info().drives {
        kprintln!("drives: {d}");
    }
    let n = names("/disks");
    kprintln!("drives: /disks: {n:?}");
    assert!(n.iter().any(|x| x == "MYDISK"), "no MYDISK in /disks: {n:?}");
    assert_eq!(names("/disks/MYDISK"), ["C64", "TEST.PRG"]);
    assert_eq!(fs::read("/disks/MYDISK/C64/HELLO.TXT").expect("read"), b"HELLO FROM WINDOWS\r\n");
    let prg = fs::read("/disks/MYDISK/TEST.PRG").expect("read");
    assert_eq!(&prg[..2], &[0x01, 0x08], "not a PRG at $0801");
}

#[test_case]
fn the_pcs_efi_system_partition_is_not_shown() {
    let n = names("/disks");
    assert!(!n.iter().any(|x| x.contains("PCESP")), "an EFI system partition is shown: {n:?}");
    let d = &fs::storage_info().drives;
    assert!(d.iter().any(|l| l.contains("EFI system partition, not shown")), "the PC disk was not seen: {d:?}");
}

#[test_case]
fn the_user_partition_is_read_only() {
    assert_eq!(fs::open("/disks/MYDISK/NEW.PRG", OpenMode::Write { create: true, truncate: true }).err(), Some(Error::ReadOnly));
    assert_eq!(fs::open("/disks/MYDISK/TEST.PRG", OpenMode::Write { create: false, truncate: false }).err(), Some(Error::ReadOnly));
    assert_eq!(fs::create_dir("/disks/MYDISK/DIR"), Err(Error::ReadOnly));
    assert_eq!(fs::remove("/disks/MYDISK/TEST.PRG"), Err(Error::ReadOnly));
    assert_eq!(fs::rename("/disks/MYDISK/TEST.PRG", "/disks/MYDISK/X.PRG"), Err(Error::ReadOnly));
    // The boot partition's /disks stays writable.
    fs::write_atomic("/disks/written.txt", b"ok").expect("write to /disks");
    assert_eq!(fs::read("/disks/written.txt").expect("read back"), b"ok");
    fs::remove("/disks/written.txt").expect("remove");
}

#[test_case]
fn label_names_are_usable_directory_names() {
    let taken = [String::from("MYDISK")];
    assert_eq!(fs::drive_dir_name("MYDISK", 3, &taken), "MYDISK-2");
    assert_eq!(fs::drive_dir_name("  C64 GAMES ", 3, &[]), "C64_GAMES");
    assert_eq!(fs::drive_dir_name("", 4, &[]), "DRIVE4");
    assert_eq!(fs::drive_dir_name("NO NAME", 5, &[]), "NO_NAME");
}

#[test_case]
fn vice_starts_a_program_from_the_user_partition() {
    const HOME: &str = "/tmp/vicehome";
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    let home = format!("HOME={HOME}");
    // TEST.PRG writes 44 to the debug cartridge; 20 C64 seconds at most.
    let args = ["x64sc", "-default", "-debugcart", "-sounddev", "dummy", "-limitcycles", "19704960", "-directory", "/vice", "/disks/MYDISK/TEST.PRG"];
    let e = user::run("/bin/x64sc", &args, &[&home]).expect("start x64sc");
    kprintln!("drives: VICE exit {}, fault {:?}", e.code, e.fault);
    assert!(e.fault.is_none());
    assert_eq!(e.code, 44, "the program from MYDISK did not run");
}

#[test_case]
fn the_file_browser_starts_a_program_from_the_user_partition() {
    const HOME: &str = "/tmp/vicehome";
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    let home = format!("HOME={HOME}");
    // The owner's path: F12, File browser (autostart), MYDISK, TEST.PRG.
    // Rows in /disks: "..", "MYDISK"; in MYDISK: "..", "C64", "TEST.PRG".
    let script = format!("{}RET,DUMP,DOWN,RET,DUMP,DOWN,DOWN,RET,RUN", "DOWN,".repeat(11));
    let args = ["x64sc", "-default", "-debugcart", "-sounddev", "dummy", "-limitcycles", "19704960", "-vbuiscript", script.as_str(), "-directory", "/vice"];
    let e = user::run("/bin/x64sc", &args, &[&home]).expect("start x64sc");
    let log = format!("{}{}", e.output, e.errout);
    let rows: Vec<&str> = log.lines().filter(|r| r.starts_with("VBUI|")).collect();
    for r in rows.iter().filter(|r| r.contains('"') || r.contains("/disks")) {
        kprintln!("drives: {r}");
    }
    kprintln!("drives: VICE exit {}, fault {:?}", e.code, e.fault);
    assert!(rows.iter().any(|r| r.contains("\"MYDISK\"") && r.contains("DIR")), "no MYDISK folder in the browser");
    assert!(rows.iter().any(|r| r.contains("\"TEST.PRG\"")), "TEST.PRG not listed in MYDISK");
    assert!(e.fault.is_none());
    assert_eq!(e.code, 44, "the program picked in the browser did not run");
}
