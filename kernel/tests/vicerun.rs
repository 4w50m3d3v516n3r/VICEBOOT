//! The VICE supervisor (Phase 9, ADR 0018): a program that crashes is shown
//! on the error screen, described in `/logs/crash.txt`, and started again;
//! the error screen hands the screen back to the next program's frames.
//! (The crashing program is Phase 8's `/bin/tests/crash`, a deliberate segfault.)

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use kernel::{fs, kprintln, vicerun};

kernel::test_entry!(test_main);

#[test_case]
fn a_crash_shows_the_error_screen_and_restarts() {
    vicerun::prepare();
    let _ = fs::remove(vicerun::CRASH_LOG);
    let t0 = kernel::time::now_ns();
    let ended = vicerun::supervise("/bin/tests/crash", &["crash"], &[], Some(2), 300);
    let ms = (kernel::time::now_ns() - t0) / 1_000_000;
    assert_eq!(ended.len(), 2, "both runs happened");
    for e in &ended {
        assert_eq!(e.exit.code, 139);
        assert!(e.exit.fault.is_some());
    }
    // Two error screens of 300 ms each.
    assert!(ms >= 600, "error screen not shown long enough ({ms} ms)");
    let report = alloc::string::String::from_utf8(fs::read(vicerun::CRASH_LOG).expect("crash report")).unwrap();
    kprintln!("vicerun: crash report:\n{report}");
    assert!(report.starts_with("VICE crashed: "), "{report}");
    assert!(report.contains("(start 2)"));
    // The error screen is on the framebuffer (title bar and body colours).
    assert!(kernel::panic_screen::verify_drawn_title("VICE STOPPED"), "error screen not drawn");
}

#[test_case]
fn a_normal_end_restarts_without_the_error_screen() {
    let _ = fs::remove(vicerun::CRASH_LOG);
    // float (Phase 8) exits with 0.
    let ended = vicerun::supervise("/bin/tests/float", &["float"], &[], Some(2), 300);
    assert_eq!(ended.len(), 2);
    assert!(ended.iter().all(|e| e.exit.code == 0));
    assert!(fs::metadata(vicerun::CRASH_LOG).is_err(), "no crash report for a normal end");
}

#[test_case]
fn vice_options_leave_the_monitor_to_the_settings() {
    // The monitor on 0.0.0.0:6502 is VICE's default on VICEBOOT (overlay
    // ui.c); a forced option would override "off" from the menu (ADR 0019).
    // vice-keyboard-monitor checks that it listens.
    let a = vicerun::args().join(" ");
    assert!(!a.contains("binarymonitor"), "{a}");
    assert!(a.contains("-sounddev viceboot"), "{a}");
    assert!(a.ends_with("-directory /vice:/romset"), "-directory must come last, with the stick's ROMs (ADR 0035): {a}");
}
