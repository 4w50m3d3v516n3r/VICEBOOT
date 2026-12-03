//! VICE's printer, RS232, screenshot and sound-recording features on VICEBOOT
//! (docs/vice-features.md, menu-only features). The C64 programs come from
//! xtask (`xtask/src/c64media.rs`) in `/vice-test/media/`; the screenshot and
//! the recording go through the settings menu as a user would. xtask runs a
//! TCP server on the host for RS232 (10.0.2.2:47034).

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

const HOME: &str = "/tmp/vicehome";

fn run_vice(args: &[&str]) -> (user::Exit, String) {
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    // VICE autostarts its last argument: the caller's arguments come last.
    let mut all: Vec<&str> = alloc::vec!["x64sc", "-default", "-sounddev", "dummy", "-directory", "/vice"];
    all.extend_from_slice(args);
    let home = format!("HOME={HOME}");
    let t0 = time::now_ns();
    let e = user::run("/bin/x64sc", &all, &[&home]).expect("start x64sc");
    kprintln!("vicedevices: exit {} after {} ms, fault {:?}", e.code, (time::now_ns() - t0) / 1_000_000, e.fault);
    assert!(e.fault.is_none(), "x64sc crashed: {:?}", e.fault);
    let log = format!("{}{}", e.output, e.errout);
    // A quick exit is a start-up failure: show everything.
    if (time::now_ns() - t0) < 300_000_000 {
        for l in log.lines() {
            kprintln!("vice| {l}");
        }
    }
    (e, log)
}

fn show(log: &str, keys: &[&str]) {
    for l in log.lines().filter(|l| keys.iter().any(|k| l.contains(k))) {
        kprintln!("vice| {l}");
    }
}

/// Main menu: 13 = "Screenshots and recording" (0-based, see vbui_main.c).
const MEDIA: usize = 13;

#[test_case]
fn printer_output_goes_to_the_output_folder() {
    let _ = fs::remove("/output/print.dump");
    // Device 4: file system printer, ASCII driver, text output to
    // PrinterTextDevice1 ("print.dump" in VICE's working directory, /output).
    let (e, log) = run_vice(&[
        "-debugcart",
        "-devicebackend4",
        "1",
        "-trapdevice4",
        "-pr4drv",
        "ascii",
        "-pr4output",
        "text",
        "-pr4txtdev",
        "0",
        "-limitcycles",
        "19704960",
        "/vice-test/media/printer.prg",
    ]);
    if e.code != 42 {
        show(&log, &["rint", "rror"]);
    }
    assert_eq!(e.code, 42, "the BASIC program did not finish");
    let out = fs::read("/output/print.dump").expect("no /output/print.dump");
    let text = String::from_utf8_lossy(&out);
    kprintln!("vicedevices: print.dump: {:?}", text);
    assert!(text.to_ascii_uppercase().contains("HELLO PRINTER"), "printer output: {text:?}");
}

#[test_case]
fn rs232_talks_to_a_tcp_server() {
    let end = time::now_ns() + 10_000_000_000;
    while net::stack::config().is_none_or(|c| c.address.is_none()) {
        assert!(time::now_ns() < end, "no network address");
        kernel::cpu::idle();
    }
    // User port RS232 ("modem" cable) at 1200 baud, device 1 = a TCP address.
    let (e, log) = run_vice(&[
        "-debugcart",
        "-userportdevice",
        "modem",
        "-rsuserdev",
        "0",
        "-rsuserbaud",
        "1200",
        "-rsdev1",
        "10.0.2.2:47034",
        "-limitcycles",
        "39409920",
        "/vice-test/media/rs232.prg",
    ]);
    if e.code != 42 {
        show(&log, &["RS232", "rs232", "rror"]);
    }
    assert_eq!(e.code, 42, "no reply over RS232 (exit {})", e.code);
    kprintln!("vicedevices: rs232: sent the text, got the reply");
}

fn bmp_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 26 || &b[..2] != b"BM" {
        return None;
    }
    let w = u32::from_le_bytes(b[18..22].try_into().ok()?);
    let h = i32::from_le_bytes(b[22..26].try_into().ok()?).unsigned_abs();
    Some((w, h))
}

#[test_case]
fn a_screenshot_from_the_menu() {
    let _ = fs::remove("/disks/SHOT.bmp");
    // Screenshots and recording > Save a screenshot > Save BMP screenshot
    // (row 8 without separators) > <new file> > "SHOT", then back to the C64.
    let script = format!("{}RET,RET,{}RET,RET,T:SHOT,RET,RUN", "DOWN,".repeat(MEDIA), "DOWN,".repeat(8));
    let (_, log) = run_vice(&["-limitcycles", "8000000", "-vbuiscript", &script]);
    show(&log, &["creenshot", "VICEBOOT: UI"]);
    let b = fs::read("/disks/SHOT.bmp").expect("no /disks/SHOT.bmp");
    let (w, h) = bmp_size(&b).expect("not a BMP");
    kprintln!("vicedevices: screenshot {w}x{h}, {} bytes", b.len());
    assert!(w >= 320 && h >= 200, "screenshot {w}x{h}");
    let _ = fs::remove("/disks/SHOT.bmp");
}

#[test_case]
fn a_sound_recording_from_the_menu() {
    let _ = fs::remove("/disks/REC.wav");
    // Screenshots and recording > Sound recording > RIFF/WAV (row 4) >
    // <new file> > "REC"; the menu closes, the tone program plays.
    let script = format!("{}RET,DOWN,RET,{}RET,RET,T:REC,RET,RUN", "DOWN,".repeat(MEDIA), "DOWN,".repeat(4));
    // Playback through VICE's AIFF writer (the recording must be another device): with -sounddev dummy, VICE 3.10
    // produces no samples at all (sound_open() sets the channel count only
    // for devices with an init function; dummy has none), so nothing would
    // reach the recording either. VICEBOOT's own device has one. No warp
    // (VICE records nothing in warp), the program injected into memory.
    let (_, log) = run_vice(&[
        "-sounddev",
        "aiff",
        "-soundarg",
        "/tmp/playback.aiff",
        "+autostart-warp",
        "-autostartprgmode",
        "1",
        "-limitcycles",
        "12000000",
        "-vbuiscript",
        &script,
        "/vice-test/media/tone.prg",
    ]);
    let _ = fs::remove("/tmp/playback.aiff");
    show(&log, &["ecord", "VICEBOOT: UI"]);
    let b = fs::read("/disks/REC.wav").expect("no /disks/REC.wav");
    kprintln!("vicedevices: recording {} bytes", b.len());
    assert!(b.len() > 44 && &b[..4] == b"RIFF" && &b[8..12] == b"WAVE", "not a WAV file");
    // Not silence: the tone program plays a 440 Hz tone.
    let data = &b[44..];
    let loud = data.chunks_exact(2).filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 1000).count();
    kprintln!("vicedevices: {} of {} samples above 1000", loud, data.len() / 2);
    assert!(loud > data.len() / 2 / 10, "the recording is (nearly) silent");
    let _ = fs::remove("/disks/REC.wav");
}
