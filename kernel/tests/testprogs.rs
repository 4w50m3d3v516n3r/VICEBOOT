//! VICE testprogs accuracy check (Phase 9, ADR 0018): a subset of VICE's own
//! emulation test programs (CPU, CIA, VIC-II), each run by `/bin/x64sc` on
//! VICEBOOT; the exit code (written by the program to the debug cartridge)
//! must be the one the same binary gave on Linux.
//!
//! `/testprogs/list` (from xtask/src/testprogs.rs): one test per line,
//! `<Linux exit code>\t<name>\t<program>\t<option>\t<option>...`.
//! VICE autostarts its last argument, so the program goes after
//! `-directory /vice` (which goes after the options: `-default` resets it).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use kernel::{fs, kprintln, user};

kernel::test_entry!(test_main);

const HOME: &str = "/tmp/vicehome";

#[test_case]
fn testprogs_give_the_same_results_as_on_linux() {
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    let list = String::from_utf8(fs::read("/testprogs/list").expect("/testprogs/list (no C64 ROMs in roms/?)")).unwrap();
    let home = format!("HOME={HOME}");
    let (mut n, mut failed) = (0, Vec::new());
    let t_all = kernel::time::now_ns();
    for line in list.lines().filter(|l| !l.is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let (want, name, prg) = (f[0].parse::<i32>().unwrap(), f[1], f[2]);
        // Every one of these tests passes in VICE (exit 0); xtask refuses a
        // Linux reference where one didn't, so "both failed the same way" can't pass.
        assert_eq!(want, 0, "{name}: the Linux reference did not pass");
        let mut args: Vec<&str> = alloc::vec!["x64sc"];
        args.extend_from_slice(&f[3..]);
        args.extend_from_slice(&["-directory", "/vice", prg]);
        let t0 = kernel::time::now_ns();
        let e = user::run("/bin/x64sc", &args, &[&home]).expect("start x64sc");
        let ms = (kernel::time::now_ns() - t0) / 1_000_000;
        let verdict = if e.code == want && e.fault.is_none() { "same as Linux" } else { "DIFFERS" };
        kprintln!("testprogs: {name}: exit {} (Linux {want}), {ms} ms: {verdict}", e.code);
        if verdict != "same as Linux" {
            failed.push(format!("{name}: exit {} {:?}, Linux {want}", e.code, e.fault));
        }
        n += 1;
    }
    kprintln!("testprogs: {} of {n} as on Linux, {} s", n - failed.len(), (kernel::time::now_ns() - t_all) / 1_000_000_000);
    assert!(n >= 60, "only {n} tests listed");
    assert!(failed.is_empty(), "{} differ: {failed:?}", failed.len());
}
