//! Real drives in VICE (Phase 11.1c, ADR 0031): unit 8 of VICE is the real drive behind `/dev/iec0`, and a C64
//! BASIC program uses it through the KERNAL as any program would (`xtask/src/c64media.rs`, `iec_prg`): the status
//! after power-on, the directory, a LOAD to $C000 and the sum of its bytes, a SEQ file written and read back, a
//! scratch and a missing file. Behind `/dev/iec0` sits a simulated adapter with the simulated drive of
//! `iecbridge::sim::testdisk`, as in `tests/iec.rs`.
//!
//! The path: VICE's bus device (or its KERNAL traps), `src/serial/serial-iec-bus.c`, `src/serial/realdevice.c`,
//! `src/opencbmlib.c`, the 13 functions of `vice-port/vbui/opencbm_vb.c` (handed out by
//! `vice-port/arch/shared/dynlib.c`), the ioctls, `iecbridge`'s host code, the simulated adapter and drive. Not
//! covered: the xHCI side and a real adapter (QEMU has none).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use iecbridge::sim::testdisk::bus;
use iecbridge::sim::{XuDevice, XumDevice};
use iecbridge::xu1541::Xu1541;
use iecbridge::xum1541::Xum1541;
use iecbridge::{Bridge, Error};
use kernel::usb::iec;
use kernel::{fs, kprintln, time, user};

kernel::test_entry!(test_main);

/// What VICE asked of the adapter, call by call (a read with up to 16 of its bytes): counted by `check`, shown when a
/// test fails.
static TRACE: spin::Mutex<Vec<String>> = spin::Mutex::new(Vec::new());

fn note(s: String) {
    let mut t = TRACE.lock();
    if t.len() < 4000 {
        t.push(s);
    }
}

/// An adapter that writes down every call (`TRACE`) and passes it on.
struct Traced<B>(B);

impl<B: Bridge> Bridge for Traced<B> {
    fn info(&self) -> iecbridge::Info {
        self.0.info()
    }
    fn listen(&mut self, d: u8, s: u8) -> Result<(), Error> {
        let r = self.0.listen(d, s);
        note(format!("LISTEN {d},{s} {r:?}"));
        r
    }
    fn talk(&mut self, d: u8, s: u8) -> Result<(), Error> {
        let r = self.0.talk(d, s);
        note(format!("TALK {d},{s} {r:?}"));
        r
    }
    fn open(&mut self, d: u8, s: u8) -> Result<(), Error> {
        let r = self.0.open(d, s);
        note(format!("OPEN {d},{s} {r:?}"));
        r
    }
    fn close(&mut self, d: u8, s: u8) -> Result<(), Error> {
        let r = self.0.close(d, s);
        note(format!("CLOSE {d},{s} {r:?}"));
        r
    }
    fn unlisten(&mut self) -> Result<(), Error> {
        let r = self.0.unlisten();
        note(format!("UNLISTEN {r:?}"));
        r
    }
    fn untalk(&mut self) -> Result<(), Error> {
        let r = self.0.untalk();
        note(format!("UNTALK {r:?}"));
        r
    }
    fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        let r = self.0.write(data);
        note(format!("WRITE {data:02x?} {r:?}"));
        r
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let r = self.0.read(buf);
        let n = *r.as_ref().unwrap_or(&0);
        note(format!("READ {} {:02x?} {r:?}", buf.len(), &buf[..n.min(buf.len()).min(16)]));
        r
    }
    fn read_stalling(&mut self, buf: &mut [u8], stall_ms: u32) -> Result<usize, Error> {
        let r = self.0.read_stalling(buf, stall_ms);
        let n = *r.as_ref().unwrap_or(&0);
        note(format!("READ {} {:02x?} {r:?}", buf.len(), &buf[..n.min(buf.len()).min(16)]));
        r
    }
    fn eoi(&mut self) -> Result<bool, Error> {
        let r = self.0.eoi();
        note(format!("EOI {r:?}"));
        r
    }
    fn patience(&mut self, rounds: u32) {
        self.0.patience(rounds)
    }
    fn lines(&mut self) -> Result<u8, Error> {
        self.0.lines()
    }
    fn sleep_ms(&mut self, ms: u32) {
        self.0.sleep_ms(ms)
    }
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
    fn report(&self) -> String {
        self.0.report()
    }
    fn reset(&mut self) -> Result<(), Error> {
        let r = self.0.reset();
        note(format!("RESET {r:?}"));
        r
    }
    fn shutdown(&mut self) {
        self.0.shutdown()
    }
}

/// VICE's log, without the lines that would drown it: drive ROMs it doesn't have, VIC-II tables, traps, menu screens.
fn show_log(log: &str) {
    for l in log.lines().filter(|l| !l.trim().is_empty() && !["DriveROM", "VIC-II", "Trap '", "VBUI|"].iter().any(|n| l.contains(n))).take(300) {
        kprintln!("vice| {l}");
    }
}

fn show_trace() {
    let t = TRACE.lock();
    kprintln!("viceiec: {} calls of VICE to the adapter:", t.len());
    for l in t.iter() {
        kprintln!("iec| {l}");
    }
}

const HOME: &str = "/tmp/vicehome";
/// VICE's whole log, in a file: only its errors came out on its stdout here.
const LOG: &str = "/tmp/viceiec.log";
/// 30 C64 seconds: the program needs about 10, the start of the C64 2.3.
const CYCLES: &str = "29557440";

/// Unit 8 on the real drive, as the drive menu sets it ("real drive"): VICE's bus device (`BusDevice8`) answers the
/// C64's serial bus and hands every command to the adapter. True drive emulation off, or the emulated 1541 would
/// answer instead. KERNAL traps stay off, as they are by default (`with_kernal_traps` turns them on).
const REAL_DRIVE: [&str; 5] = ["-busdevice8", "-devicebackend8", "2", "+drive8truedrive", "-debugcart"];

fn rc() -> String {
    format!("{HOME}/.config/vice/vicerc")
}

/// x64sc with these arguments; the program to start comes last. `defaults`: `-default`, so a saved vicerc is not read.
fn run_vice(defaults: bool, args: &[&str]) -> (i32, String) {
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    let mut all: Vec<&str> = alloc::vec!["x64sc"];
    if defaults {
        all.push("-default");
    }
    // The program goes straight into memory: VICE's default puts it on a disk image in unit 8, which would stand in
    // for the real drive until the image is detached.
    all.extend_from_slice(&["-sounddev", "dummy", "-directory", "/vice", "-limitcycles", CYCLES, "-autostartprgmode", "1", "-logfile", LOG]);
    all.extend_from_slice(args);
    let home = format!("HOME={HOME}");
    TRACE.lock().clear();
    let _ = fs::remove(LOG);
    let t0 = time::now_ns();
    let e = user::run("/bin/x64sc", &all, &[&home]).expect("start x64sc");
    kprintln!("viceiec: exit {} after {} ms, fault {:?}", e.code, (time::now_ns() - t0) / 1_000_000, e.fault);
    let file = fs::read(LOG).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let log = format!("{}{}{file}", e.output, e.errout);
    assert!(e.fault.is_none(), "x64sc crashed: {:?}\n{log}", e.fault);
    (e.code, log)
}

/// What the program's exit code says went wrong (`iec_prg`).
fn step(code: i32) -> &'static str {
    match code {
        42 => "all steps passed",
        10 => "the status after power-on is not 73",
        11 => "the directory doesn't have its 111 bytes",
        12 => "LOAD reported an error",
        13 => "LOAD ended at another address",
        14 => "the loaded bytes have another sum",
        15 => "writing a SEQ file gave an error",
        16 => "the SEQ file read back differs",
        17 => "the scratch didn't report 1 file",
        18 => "a missing file didn't give error 62",
        1 => "the cycle limit came first: the program hangs or the drive never answered",
        _ => "unknown",
    }
}

fn check(code: i32, log: &str, what: &str) {
    if code != 42 {
        show_trace();
        show_log(log);
    }
    assert_eq!(code, 42, "{what}: {} (exit {code})", step(code));
    // The adapter itself must have answered: VICE's own file system device answers unit 8 too, with "73" as well, when
    // VICE doesn't hand the unit to the real drive (Phase 11.1c, vice-port/patches/0007).
    let (calls, talks, listens, reads) = {
        let t = TRACE.lock();
        let n = |p: &str| t.iter().filter(|l| l.starts_with(p)).count();
        (t.len(), n("TALK 8,"), n("LISTEN 8,"), t.iter().filter(|l| l.starts_with("READ") && !l.ends_with("Ok(0)")).count())
    };
    if talks == 0 || listens == 0 || reads == 0 {
        show_trace();
    }
    assert!(talks > 0 && listens > 0 && reads > 0, "{what}: the adapter was hardly asked: {talks} TALK, {listens} LISTEN, {reads} reads");
    kprintln!("viceiec: {what}: directory, LOAD, SEQ file, scratch and error channel through VICE ({calls} calls to the adapter: {talks} TALK, {listens} LISTEN, {reads} reads)");
}

#[test_case]
fn a_basic_program_uses_a_zoomfloppy_through_vice() {
    let x = Xum1541::open(XumDevice::new(bus())).ok().expect("open the simulated xum1541");
    iec::install(Box::new(Traced(x)), "simulated xum1541");
    let mut args = REAL_DRIVE.to_vec();
    args.push("/vice-test/media/iec.prg");
    let (code, log) = run_vice(true, &args);
    check(code, &log, "xum1541 (ZoomFloppy), simulated");
    // What `OPEN2,8,0,"$"` and the first two `GET#2` ask of the adapter (docs/protocols/iec-bridge.md shows it).
    let t = TRACE.lock();
    if let Some(start) = t.iter().position(|l| l.starts_with("OPEN 8,0")) {
        for l in t.iter().skip(start).take(14) {
            kprintln!("viceiec: directory call: {l}");
        }
    }
}

/// A simulated XU1541 whose drive stops where a 1541 does while it sends a file (it reads the next block ahead)
/// and a directory (every 256 bytes), and takes a minute and a half to format a disk. Its adapter loses bytes when
/// it is asked something while they move, as the real one does.
fn xu1541() -> Xu1541<XuDevice> {
    let mut bus = bus();
    let drive = bus.drive(8);
    drive.ahead_ms = 150;
    drive.dir_ms = 120;
    drive.format_ms = 90_000;
    Xu1541::open(XuDevice::new(bus)).ok().expect("open the simulated XU1541")
}

/// What went between the C64 and the drive through `iecbridge::direct`: nothing was lost on the way.
fn direct(what: &str) -> iecbridge::direct::Stats {
    let s = iec::direct_stats().expect("the adapter");
    let report = iec::with(|b| b.report()).unwrap_or_default();
    kprintln!("viceiec: {what}: {s:?}; adapter: {report}");
    assert!(s.given > 0 && s.sent > 0, "{what}: nothing went through the buffers: {s:?}");
    assert_eq!((s.again, s.lost, s.refused), (0, 0, 0), "{what}: {s:?}");
    s
}

/// The owner's adapter. VICE asks for every byte with a call of its own; `iecbridge::direct` turns that into
/// requests the XU1541 can do without losing bytes (ADR 0086).
#[test_case]
fn a_basic_program_uses_an_xu1541_through_vice() {
    iec::install(Box::new(Traced(xu1541())), "simulated XU1541");
    let mut args = REAL_DRIVE.to_vec();
    args.push("/vice-test/media/iec.prg");
    let (code, log) = run_vice(true, &args);
    check(code, &log, "XU1541, simulated");
    let s = direct("XU1541, simulated");
    let t = TRACE.lock();
    let reads = t.iter().filter(|l| l.starts_with("READ ")).count() as u64;
    assert!(reads * 8 < s.given, "{reads} reads for {} bytes: the bytes were not fetched ahead", s.given);
}

/// As the menu's *Use the real drive as drive 8* sets it: KERNAL traps as well.
#[test_case]
fn a_basic_program_uses_an_xu1541_through_vice_with_kernal_traps() {
    iec::install(Box::new(Traced(xu1541())), "simulated XU1541");
    let mut args = REAL_DRIVE.to_vec();
    args.extend_from_slice(&["-trapdevice8", "/vice-test/media/iec.prg"]);
    let (code, log) = run_vice(true, &args);
    check(code, &log, "XU1541 with KERNAL traps, simulated");
    direct("XU1541 with KERNAL traps, simulated");
}

/// A fresh floppy in the real drive, as at a C64: format it, SAVE, VERIFY, rename, read, initialise
/// (`c64media::iec_direct_prg`). The drive formats for a minute and a half, longer than the adapter waits for a drive
/// by itself: the C64 stands still meanwhile and then goes on, the bus is not reset.
fn a_fresh_floppy(traps: bool, what: &str) {
    iec::install(Box::new(Traced(xu1541())), "simulated XU1541");
    let mut args = REAL_DRIVE.to_vec();
    if traps {
        args.push("-trapdevice8");
    }
    args.push("/vice-test/media/iec-direct.prg");
    TRACE.lock().clear();
    let (code, log) = run_vice(true, &args);
    if code != 42 {
        show_log(&log);
        show_trace();
    }
    assert_eq!(code, 42, "{what}: exit {code} (10: format, 11: SAVE, 13: rename, 14: reading it back, 15: initialise; 1: the time limit, or ?VERIFY ERROR)");
    let s = direct(what);
    let t = TRACE.lock();
    // VICE resets the bus when it opens the adapter. Not afterwards: a reset while the drive formats would end that.
    let first = t.iter().position(|l| l.starts_with("WRITE ")).expect("a command for the drive");
    assert!(!t[first..].iter().any(|l| l.starts_with("RESET")), "{what}: the bus was reset while the drive worked");
    // The file went to the drive in pieces, not byte by byte: with a request for each byte, each would be the
    // last of a request, and the XU1541 marks that one as the end of the file.
    let writes = t.iter().filter(|l| l.starts_with("WRITE ")).count() as u64;
    assert!(writes * 4 < s.sent, "{what}: {writes} writes for {} bytes", s.sent);
    kprintln!("viceiec: {what}: format, SAVE, VERIFY, rename, read and initialise through VICE ({} calls to the adapter)", t.len());
}

#[test_case]
fn a_fresh_floppy_in_the_real_drive() {
    a_fresh_floppy(false, "a fresh floppy, XU1541 simulated");
}

#[test_case]
fn a_fresh_floppy_in_the_real_drive_with_kernal_traps() {
    a_fresh_floppy(true, "a fresh floppy with KERNAL traps, XU1541 simulated");
}

/// The real drive in the saved settings: VICE switches unit 8 over and opens the adapter at its start.
#[test_case]
fn the_real_drive_from_the_saved_settings() {
    let x = Xum1541::open(XumDevice::new(bus())).ok().expect("open the simulated xum1541");
    iec::install(Box::new(Traced(x)), "simulated xum1541");
    fs::write_atomic(&rc(), b"[C64SC]\nBusDevice8=1\nFileSystemDevice8=2\nDrive8TrueEmulation=0\n").expect("write vicerc");
    let (code, log) = run_vice(false, &["-debugcart", "/vice-test/media/iec.prg"]);
    let _ = fs::remove(&rc());
    check(code, &log, "saved settings, simulated xum1541");
}

/// The drive menu, as a user picks it: Disk drives > Drive 8 settings (19th item) > Drive 8 type > Real drive (3rd).
/// VICE starts with its defaults, true drive emulation on: the menu must switch it off (vice-port/patches/0008). The
/// script opens the menu 10 frames (0.2 s) after READY, which autostart reaches at once (VICEBOOT's fast cold start):
/// the program waits a second before its first drive command (`iec-wait.prg`). Closing the menu saves the settings
/// (`VicebootAutoSave`): they go again afterwards.
#[test_case]
fn the_real_drive_picked_in_the_menu() {
    let x = Xum1541::open(XumDevice::new(bus())).ok().expect("open the simulated xum1541");
    iec::install(Box::new(Traced(x)), "simulated xum1541");
    let script = format!("RET,{}RET,RET,DOWN,DOWN,RET,STOP,DUMP,RUN", "DOWN,".repeat(18));
    let (code, log) = run_vice(true, &["-debugcart", "-vbuiscript", &script, "/vice-test/media/iec-wait.prg"]);
    let _ = fs::remove(&rc());
    let row = |what: &str| log.lines().rev().find(|l| l.starts_with("VBUI|") && l.contains(what)).map(String::from).unwrap_or_default();
    let (kind, tde) = (row("Drive 8 type"), row("Drive 8 True Drive Emulation"));
    kprintln!("viceiec: menu: `{kind}`, `{tde}`");
    check(code, &log, "picked in the menu, simulated xum1541");
    assert!(kind.contains("real drive"), "the menu doesn't call unit 8 a real drive: `{kind}`");
    assert!(tde.trim_end_matches(['#', '|']).ends_with("Off"), "true drive emulation is still on: `{tde}`");
}

/// KERNAL traps on: VICE catches the KERNAL's serial routines before they reach the bus and calls the adapter itself.
#[test_case]
fn with_kernal_traps() {
    let x = Xum1541::open(XumDevice::new(bus())).ok().expect("open the simulated xum1541");
    iec::install(Box::new(Traced(x)), "simulated xum1541");
    let mut args = REAL_DRIVE.to_vec();
    args.extend_from_slice(&["-trapdevice8", "/vice-test/media/iec.prg"]);
    let (code, log) = run_vice(true, &args);
    check(code, &log, "KERNAL traps, simulated xum1541");
}

/// Without an adapter VICE can't open it and falls back to its file system device: the C64 still has a drive 8, and
/// reads its status "73" (exit 43 of `iec_none_prg`). Neither a crash nor a hang.
fn no_adapter(defaults: bool, args: &[&str], what: &str) {
    iec::remove();
    assert!(!iec::present());
    let (code, log) = run_vice(defaults, args);
    let fell_back = log.contains("Falling back to fs device");
    if code != 43 || !fell_back {
        show_log(&log);
    }
    assert!(fell_back, "{what}: no fallback in VICE's log (exit {code})");
    assert_eq!(code, 43, "{what}: exit {code} (20: the status wasn't 73; 1: the cycle limit)");
    kprintln!("viceiec: {what}: VICE falls back to its file system device, which answers");
}

#[test_case]
fn the_real_drive_from_the_saved_settings_without_an_adapter() {
    fs::write_atomic(&rc(), b"[C64SC]\nBusDevice8=1\nFileSystemDevice8=2\nDrive8TrueEmulation=0\n").expect("write vicerc");
    no_adapter(false, &["-debugcart", "/vice-test/media/iec-none.prg"], "no adapter, saved settings");
    let _ = fs::remove(&rc());
}

#[test_case]
fn the_real_drive_on_the_command_line_without_an_adapter() {
    let mut args = REAL_DRIVE.to_vec();
    args.push("/vice-test/media/iec-none.prg");
    no_adapter(true, &args, "no adapter, command line");
}
