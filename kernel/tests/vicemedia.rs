//! VICE on VICEBOOT with media and sound (Phase 9c, ADR 0018). The test files
//! come from xtask (`xtask/src/c64media.rs`) in `/vice-test/media/`:
//! - `test.d64`: a disk whose program writes 42 to VICE's debug cartridge;
//!   autostarted through the emulated 1541, VICE must exit with 42;
//! - `test.crt`: an 8K cartridge that writes 43 at power-on: exit 43;
//! - `tone.prg`: a 440 Hz SID tone; xtask checks the HD Audio recording.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::vec::Vec;

use kernel::{fs, kprintln, user};

kernel::test_entry!(test_main);

const HOME: &str = "/tmp/vicehome";

fn run_vice(extra: &[&str], last: Option<&str>) -> user::Exit {
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    let mut args: Vec<&str> = alloc::vec!["x64sc"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["-directory", "/vice"]);
    // VICE autostarts its last argument.
    args.extend(last);
    let home = format!("HOME={HOME}");
    let t0 = kernel::time::now_ns();
    let e = user::run("/bin/x64sc", &args, &[&home]).expect("start x64sc");
    kprintln!("vicemedia: {:?}: exit {} after {} ms, fault {:?}", args, e.code, (kernel::time::now_ns() - t0) / 1_000_000, e.fault);
    assert!(e.fault.is_none(), "x64sc crashed: {:?}", e.fault);
    e
}

#[test_case]
fn a_disk_image_autostarts_through_the_drive() {
    // 60 C64 seconds at most (in warp): loading through the true 1541 emulation.
    let e = run_vice(&["-default", "-debugcart", "-warp", "-sounddev", "dummy", "-limitcycles", "59114880"], Some("/vice-test/media/test.d64"));
    assert_eq!(e.code, 42, "the program on the disk did not run (cycle limit, or a load error)");
}

#[test_case]
fn a_cartridge_runs_at_power_on() {
    let e = run_vice(&["-default", "-debugcart", "-cartcrt", "/vice-test/media/test.crt", "-sounddev", "dummy", "-limitcycles", "4926240"], None);
    assert_eq!(e.code, 43, "the cartridge's code did not run");
}

#[test_case]
fn a_gamepad_drives_control_port_2() {
    use kernel::input::{self, Event, PadState, Source};
    // QEMU has no USB gamepad: the event enters the kernel's input queue where
    // the HID driver would put it, and takes the real path from there
    // (`dev::pad_bits` -> /dev/vbinput -> VICE's port 2). D-pad up + button 1.
    input::clear();
    input::push(Event::Gamepad { pad: 0, state: PadState { axes: [0; 6], hat: 0, buttons: 1 }, source: Source::Usb(1) });
    // joy.prg reads $DC00 and exits with the pressed bits: up (1) + fire (16) = 17.
    let e = run_vice(&["-default", "-debugcart", "-warp", "-sounddev", "dummy", "-limitcycles", "19704960"], Some("/vice-test/media/joy.prg"));
    assert_eq!(e.code, 17, "port 2 read {:#04x} (bits up 1, down 2, left 4, right 8, fire 16), want up + fire", e.code);
    // Release, for the tests after this one.
    input::push(Event::Gamepad { pad: 0, state: PadState::default(), source: Source::Usb(1) });
}

/// F5: the PC mouse drives VICE's 1351 emulation on control port 1. The
/// events enter the kernel's input queue (as the PS/2 or USB driver would put
/// them) from another CPU while VICE runs here, so they arrive while the C64
/// program is waiting: moves to the right, from 2 s on with the left button
/// held. mouse.prg exits with 51 once POTX changed and the button is down.
#[test_case]
fn a_pc_mouse_drives_a_1351_on_control_port_1() {
    use core::sync::atomic::{AtomicBool, Ordering};
    use kernel::input::{self, Event, Source};
    static DONE: AtomicBool = AtomicBool::new(false);
    DONE.store(false, Ordering::SeqCst);
    input::clear();
    kernel::smp::spawn_on(1, || {
        let t0 = kernel::time::now_ns();
        let mut pressed = false;
        while !DONE.load(Ordering::SeqCst) && kernel::time::now_ns() - t0 < 120_000_000_000 {
            kernel::time::busy_wait_us(50_000);
            input::push(Event::MouseMove { dx: 4, dy: 0, source: Source::Ps2 });
            if !pressed && kernel::time::now_ns() - t0 > 2_000_000_000 {
                input::push(Event::MouseButton { button: 0, down: true, source: Source::Ps2 });
                pressed = true;
            }
        }
        input::push(Event::MouseButton { button: 0, down: false, source: Source::Ps2 });
    });
    // 1351 = control port device 3 (VICE's JOYPORT_ID_MOUSE_1351).
    let e = run_vice(
        &["-default", "-debugcart", "-warp", "-sounddev", "dummy", "-mouse", "-controlport1device", "3", "-limitcycles", "197049600"],
        Some("/vice-test/media/mouse.prg"),
    );
    DONE.store(true, Ordering::SeqCst);
    // Let the other CPU finish and release the button before the next test.
    kernel::time::busy_wait_us(200_000);
    input::clear();
    assert_eq!(e.code, 51, "the 1351 on port 1 did not move or press (exit 1 = cycle limit reached)");
}

#[test_case]
fn a_sid_tone_reaches_the_sound_device() {
    // Autostart (warp while loading), then real time: 10 C64 seconds in all.
    let e = run_vice(&["-default", "-sounddev", "viceboot", "-limitcycles", "9852480"], Some("/vice-test/media/tone.prg"));
    assert_eq!(e.code, 1, "VICE should end at the cycle limit");
    let a = kernel::audio::stats();
    kprintln!("vicemedia: tone played; audio output: {}", if a.is_some() { "HD Audio" } else { "none (null sink)" });
    // The recording is checked by xtask (440 Hz, at least 3 s, steady).
    kprintln!("vicemedia: tone program done");
}
