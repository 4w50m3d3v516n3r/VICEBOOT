//! WiC64 on the user port (docs/vice-features.md §2): VICE's WiC64 emulation
//! (libcurl + mbedTLS) through VICEBOOT's network stack. `/vice-test/media/wic64.prg`
//! (xtask/src/wic64test.rs) speaks the WiC64 protocol over the emulated user
//! port: version, IP address, HTTP GET, HTTPS GET, TCP open/write/read/close,
//! local time, against the host side xtask runs on 10.0.2.2. It exits VICE
//! with 42 when every step passed, otherwise with 10 * step + kind.
//!
//! Booted with `nonet` (review V1), `/vice-test/media/wic64-offline.prg` asks
//! for the version and the IP instead, and the IP must be 0.0.0.0, as a real
//! WiC64 reports it without a network (not a made-up 192.168.x.y).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;

use kernel::{boot, fs, kprintln, net, time, user};

kernel::test_entry!(test_main);

const HOME: &str = "/tmp/vicehome";

/// Runs x64sc with the WiC64 and `prg`; returns the exit code and the time.
fn run_vice(prg: &str) -> (i64, u64) {
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    let home = format!("HOME={HOME}");
    let args = [
        "x64sc",
        "-default",
        "-debugcart",
        "-sounddev",
        "dummy",
        "-userportdevice",
        "wic64",
        // The WiC64 learns its IP from a connection to this server (no internet needed).
        "-wic64server",
        "http://10.0.2.2:47031/",
        "-wic64trace",
        // level 2: also curl's own messages (connect errors) in the log
        "-wic64tracelevel",
        "2",
        // 60 C64 seconds at most.
        "-limitcycles",
        "59114880",
        "-directory",
        "/vice",
        prg,
    ];
    let t0 = time::now_ns();
    let e = user::run("/bin/x64sc", &args, &[&home]).expect("start x64sc");
    let ms = (time::now_ns() - t0) / 1_000_000;
    let log = format!("{}{}", e.output, e.errout);
    if e.code != 42 {
        // VICE's WiC64 log, and curl's verbose lines ("* ", "> ", "< ").
        for l in log.lines().filter(|l| l.contains("WiC64") || l.contains("wic64") || l.contains("rror") || l.starts_with("* ") || l.starts_with("> ") || l.starts_with("< ")) {
            kprintln!("vice| {l}");
        }
    }
    kprintln!("wic64: exit {} after {ms} ms, fault {:?}", e.code, e.fault);
    assert!(e.fault.is_none(), "x64sc crashed: {:?}", e.fault);
    (e.code as i64, ms)
}

#[test_case]
fn a_c64_program_uses_the_wic64() {
    if boot::cmdline_has("nonet") {
        kprintln!("wic64: online steps skipped (nonet)");
        return;
    }
    let end = time::now_ns() + 10_000_000_000;
    while net::stack::config().is_none_or(|c| c.address.is_none()) {
        assert!(time::now_ns() < end, "no network address");
        kernel::cpu::idle();
    }
    let (code, _) = run_vice("/vice-test/media/wic64.prg");
    // xtask explains other codes (wic64test::explain).
    assert_eq!(code, 42, "WiC64 test program failed with {code}");
    kprintln!("wic64: version, IP, HTTP, HTTPS, TCP, time: all passed");
}

#[test_case]
fn without_a_network_the_wic64_reports_0_0_0_0() {
    if !boot::cmdline_has("nonet") {
        kprintln!("wic64: offline steps skipped (network on)");
        return;
    }
    let (code, ms) = run_vice("/vice-test/media/wic64-offline.prg");
    assert_eq!(code, 42, "WiC64 offline program failed with {code} (step 2 kind 3: IP is not 0.0.0.0)");
    kprintln!("wic64: offline: version, IP 0.0.0.0: passed in {ms} ms");
}
