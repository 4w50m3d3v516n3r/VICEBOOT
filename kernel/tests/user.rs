//! User programs (Phase 8): every static musl program in `/bin/tests` (built
//! and run on Linux by xtask, which recorded the expected result next to it)
//! runs here in ring 3 and must give exactly the same exit status, stdout and
//! stderr. The writable scratch directory is `/disks`.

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

fn programs() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir("/bin/tests").expect("/bin/tests").into_iter().map(|e| e.name).filter(|n| !n.ends_with(".expected")).collect();
    v.sort();
    v
}

fn run_one(name: &str) -> Result<(), String> {
    let path = format!("/bin/tests/{name}");
    let expected = String::from_utf8(fs::read(&format!("{path}.expected")).map_err(|e| format!("{e:?}"))?).unwrap();
    let t0 = kernel::time::now_ns();
    let e = user::run(&path, &[&path, "/disks"], &["VICEBOOT_TEST=1"])?;
    let ms = (kernel::time::now_ns() - t0) / 1_000_000;
    let got = format!("exit {}\n--- stdout\n{}--- stderr\n{}", e.code, e.output, e.errout);
    if got == expected {
        kprintln!("user: {name}: same as on Linux (exit {}, {} bytes of output, {ms} ms){}", e.code, e.output.len() + e.errout.len(), e.fault.map_or(String::new(), |f| format!(", ended by {f}")));
        return Ok(());
    }
    // Show the first differing line.
    let (g, x): (Vec<&str>, Vec<&str>) = (got.lines().collect(), expected.lines().collect());
    let i = g.iter().zip(&x).position(|(a, b)| a != b).unwrap_or(g.len().min(x.len()));
    Err(format!("{name}: differs from Linux at line {}: got {:?}, want {:?}", i + 1, g.get(i), x.get(i)))
}

#[test_case]
fn programs_behave_as_on_linux() {
    let list = programs();
    assert!(list.len() >= 6, "test programs missing: {list:?}");
    let mut failures = Vec::new();
    for p in &list {
        if let Err(e) = run_one(p) {
            kprintln!("user: {e}");
            failures.push(e);
        }
    }
    assert!(failures.is_empty(), "{} of {} programs differ", failures.len(), list.len());
}

#[test_case]
fn the_kernel_survives_crashes_and_cleans_up() {
    // Run the crashing program a few times: frames must come back each time.
    let (_, free0) = kernel::memory::phys::stats();
    for _ in 0..3 {
        let e = user::run("/bin/tests/crash", &["crash"], &[]).unwrap();
        assert_eq!(e.code, 139);
        assert!(e.fault.as_deref().is_some_and(|f| f.contains("PAGE FAULT")), "{:?}", e.fault);
    }
    let (_, free1) = kernel::memory::phys::stats();
    kprintln!("user: free frames before {free0}, after three crashes {free1}");
    assert!(free1 + 16 >= free0, "frames leaked: {} pages", free0 - free1);
    // Not a program at all.
    assert!(user::run("/selftest/odd", &["x"], &[]).is_err());
}
