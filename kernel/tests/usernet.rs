//! Socket programs in ring 3 (Phase 8b). `/bin/nettests/*` run with the
//! host side reachable at 10.0.2.2 (QEMU user NAT; xtask/src/sockhost.rs)
//! and must print exactly what they printed on Linux against the same host
//! side on localhost.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use kernel::{fs, kprintln, net, time, user};

kernel::test_entry!(test_main);

/// xtask/src/sockhost.rs
const TCP_ECHO: &str = "47011";
const UDP_ECHO: &str = "47012";
const LISTEN: &str = "7070";

#[test_case]
fn socket_programs_behave_as_on_linux() {
    let end = time::now_ns() + 10_000_000_000;
    while net::stack::config().is_none_or(|c| c.address.is_none()) {
        assert!(time::now_ns() < end, "no network address");
        kernel::cpu::idle();
    }
    let mut names: Vec<String> = fs::read_dir("/bin/nettests").unwrap().into_iter().map(|e| e.name).filter(|n| !n.ends_with(".expected")).collect();
    names.sort();
    assert!(!names.is_empty());
    for name in names {
        let path = format!("/bin/nettests/{name}");
        let expected = String::from_utf8(fs::read(&format!("{path}.expected")).unwrap()).unwrap();
        let t0 = time::now_ns();
        let e = user::run(&path, &[&path, "10.0.2.2", TCP_ECHO, UDP_ECHO, LISTEN], &["VICEBOOT_TEST=1"]).unwrap();
        let got = format!("exit {}\n--- stdout\n{}--- stderr\n{}", e.code, e.output, e.errout);
        if got != expected {
            let (g, x): (Vec<&str>, Vec<&str>) = (got.lines().collect(), expected.lines().collect());
            let i = g.iter().zip(&x).position(|(a, b)| a != b).unwrap_or(g.len().min(x.len()));
            panic!("{name}: differs from Linux at line {}: got {:?}, want {:?}", i + 1, g.get(i), x.get(i));
        }
        kprintln!("user: {name}: same as on Linux ({} ms)", (time::now_ns() - t0) / 1_000_000);
    }
}
