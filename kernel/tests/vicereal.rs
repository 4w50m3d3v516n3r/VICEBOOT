//! The real disk behind VICE's emulated drive (Phase 11.1f, ADR 0084): unit 8 of VICE is its own emulated 1541 (true
//! drive emulation, as by default), and its disk is `/real/drive8.d64`, the floppy in drive 8 behind the USB adapter
//! (`kernel/src/fs/realfs.rs`). Here the adapter is a simulated xum1541 whose drive holds `c64media::real_d64`.
//!
//! The C64 program (`c64media::real_prg`) initialises the disk, LOADs a program, runs drive code that reads a block
//! through the job queue (as fast loaders do), renames, scratches and writes a file. Afterwards the simulated disk
//! must show all of it: the emulated DOS did it with block writes, which reached the "real" disk.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use iecbridge::blocks;
use iecbridge::sim::{Bus, XuDevice, XumDevice};
use iecbridge::xu1541::Xu1541;
use iecbridge::xum1541::Xum1541;
use iecbridge::{Bridge, Error};
use kernel::usb::iec;
use kernel::user::dev::{self, Dev};
use kernel::{fs, kprintln, time, user};
use spin::Mutex;

kernel::test_entry!(test_main);

type Sim = Arc<Mutex<Xum1541<XumDevice>>>;
type XuSim = Arc<Mutex<Xu1541<XuDevice>>>;

/// The adapter, shared: the kernel uses it through `/real`, the test looks at its disk afterwards.
struct Shared<B>(Arc<Mutex<B>>);

impl<B: Bridge + Send> Bridge for Shared<B> {
    fn info(&self) -> iecbridge::Info {
        self.0.lock().info()
    }
    fn listen(&mut self, d: u8, s: u8) -> Result<(), Error> {
        self.0.lock().listen(d, s)
    }
    fn talk(&mut self, d: u8, s: u8) -> Result<(), Error> {
        self.0.lock().talk(d, s)
    }
    fn open(&mut self, d: u8, s: u8) -> Result<(), Error> {
        self.0.lock().open(d, s)
    }
    fn close(&mut self, d: u8, s: u8) -> Result<(), Error> {
        self.0.lock().close(d, s)
    }
    fn unlisten(&mut self) -> Result<(), Error> {
        self.0.lock().unlisten()
    }
    fn untalk(&mut self) -> Result<(), Error> {
        self.0.lock().untalk()
    }
    fn write(&mut self, data: &[u8]) -> Result<usize, Error> {
        self.0.lock().write(data)
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.0.lock().read(buf)
    }
    fn eoi(&mut self) -> Result<bool, Error> {
        self.0.lock().eoi()
    }
    fn reset(&mut self) -> Result<(), Error> {
        self.0.lock().reset()
    }
    fn shutdown(&mut self) {
        self.0.lock().shutdown()
    }
    fn report(&self) -> String {
        self.0.lock().report()
    }
}

/// A simulated XU1541 with drive 8, holding the test disk. Its drive takes 200 ms for a block, and it minds being
/// asked while bytes move, as the real one does (`iecbridge::sim::XuDevice`).
fn xu_adapter() -> XuSim {
    let image = fs::read("/vice-test/media/real.d64").expect("the test disk");
    let mut bus = Bus::with_drive();
    bus.drive(8).image = Some(image);
    bus.drive(8).job_ms = 200;
    let x = Xu1541::open(XuDevice::new(bus)).ok().expect("open the simulated XU1541");
    let sim = Arc::new(Mutex::new(x));
    iec::install(Box::new(Shared(sim.clone())), "simulated XU1541");
    sim
}

/// A simulated ZoomFloppy with drive 8, holding the test disk.
fn adapter(write_protect: bool) -> Sim {
    let image = fs::read("/vice-test/media/real.d64").expect("the test disk");
    assert_eq!(image.len() as u64, blocks::D64_SIZE);
    let mut bus = Bus::with_drive();
    bus.drive(8).image = Some(image);
    bus.drive(8).write_protect = write_protect;
    let x = Xum1541::open(XumDevice::new(bus)).ok().expect("open the simulated xum1541");
    let sim = Arc::new(Mutex::new(x));
    iec::install(Box::new(Shared(sim.clone())), "simulated xum1541");
    sim
}

fn disk(sim: &Sim) -> Vec<u8> {
    sim.lock().usb_mut().bus.drive(8).image.clone().unwrap()
}

fn show_log(log: &str) {
    for l in log.lines().filter(|l| !l.trim().is_empty() && !["DriveROM", "VIC-II", "Trap '", "VBUI|"].iter().any(|n| l.contains(n))).take(300) {
        kprintln!("vice| {l}");
    }
}

const HOME: &str = "/tmp/vicehome";
const LOG: &str = "/tmp/vicereal.log";
/// 60 C64 seconds.
const CYCLES: &str = "59114880";

fn run_vice(args: &[&str]) -> (i32, String) {
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
    let mut all: Vec<&str> = alloc::vec!["x64sc", "-default", "-sounddev", "dummy", "-directory", "/vice", "-limitcycles", CYCLES, "-autostartprgmode", "1", "-logfile", LOG, "-debugcart"];
    all.extend_from_slice(args);
    let home = format!("HOME={HOME}");
    let _ = fs::remove(LOG);
    let t0 = time::now_ns();
    let e = user::run("/bin/x64sc", &all, &[&home]).expect("start x64sc");
    kprintln!("vicereal: exit {} after {} ms, fault {:?}", e.code, (time::now_ns() - t0) / 1_000_000, e.fault);
    let file = fs::read(LOG).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let log = format!("{}{}{file}", e.output, e.errout);
    assert!(e.fault.is_none(), "x64sc crashed: {:?}\n{log}", e.fault);
    (e.code, log)
}

fn step(code: i32) -> &'static str {
    match code {
        42 => "all steps passed",
        50 => "initialising the disk (I0) gave an error",
        51 => "LOAD of DATA failed or ended elsewhere",
        52 => "the loaded bytes have another sum",
        53 => "rename OLD to NEW failed",
        54 => "the scratch of GONE didn't report 1 file",
        55 => "writing NOTE failed",
        56 => "the drive code's job didn't end with OK",
        57 => "the drive code's sum of block 18/0 differs",
        1 => "the cycle limit came first",
        _ => "unknown",
    }
}

fn names(image: &[u8]) -> Vec<String> {
    blocks::directory(image).iter().map(|e| String::from_utf8_lossy(&e.name).into_owned()).collect()
}

#[test_case]
fn the_emulated_1541_works_on_the_real_disk() {
    let sim = adapter(false);
    let before = disk(&sim);
    let (code, log) = run_vice(&["-8", "/real/drive8.d64", "/vice-test/media/real.prg"]);
    if code != 42 {
        show_log(&log);
    }
    for l in log.lines().filter(|l| l.contains("/real/")) {
        kprintln!("vicereal: vice| {l}");
    }
    assert_eq!(code, 42, "{} (exit {code})", step(code));
    let after = disk(&sim);
    let (reads, writes) = {
        let mut s = sim.lock();
        let d = s.usb_mut().bus.drive(8);
        (d.block_reads.len(), d.block_writes.clone())
    };
    let tracks = {
        let mut s = sim.lock();
        let mut t: Vec<u8> = s.usb_mut().bus.drive(8).block_reads.iter().map(|&(t, _)| t).collect();
        t.sort();
        t.dedup();
        t
    };
    kprintln!("vicereal: {reads} blocks read from the drive (tracks {tracks:?}), {} written: {:?}", writes.len(), writes);
    kprintln!("vicereal: blocks read, in order: {:?}", sim.lock().usb_mut().bus.drive(8).block_reads);
    // VICE converts a track only when its drive's head comes to it (vice-port/patches/0009), and the kernel reads no
    // block nobody asked for: 1 block for VICE's probe of the file, then the whole tracks the emulated head came to:
    // 18 (directory), 19 (the head steps to 18.5 at power-on, src/drive/iecieee/via2d.c), 17 (DATA and NOTE).
    // 1 + 19 + 19 + 21 = 60. Without the patch: 688.
    assert!(reads <= 60, "{reads} blocks read: more of the disk than its drive needed");
    kprintln!("vicereal: the disk afterwards: {:?}", names(&after));
    assert_eq!(names(&before), ["START", "DATA", "OLD", "GONE"]);
    let mut now = names(&after);
    now.sort();
    assert_eq!(now, ["DATA", "NEW", "NOTE", "START"], "the directory on the real disk");
    assert_eq!(blocks::file(&after, b"NEW").as_deref(), Some(&b"HELLO"[..]));
    assert_eq!(blocks::file(&after, b"NOTE").as_deref(), Some(&b"WRITTEN"[..]));
    assert_eq!(blocks::file(&after, b"DATA"), blocks::file(&before, b"DATA"));
    // Only blocks that changed went to the drive: the BAM (18/0), the directory (18/1) and NOTE's one block. Some of
    // them more than once: VICE writes a track back each time its head leaves it, and the DOS goes between the
    // directory track and the file's.
    let mut written = writes.clone();
    written.sort();
    written.dedup();
    let note = blocks::directory(&after).iter().find(|e| e.name == b"NOTE").map(|e| e.start).unwrap();
    let mut want = alloc::vec![(18, 0), (18, 1), note];
    want.sort();
    assert_eq!(written, want, "blocks written: {writes:?}");
    iec::remove();
}

/// What a user does: pick the real disk in VICE's file browser and start it. VICE autostarts the first program,
/// `START`, which exits with 44; its emulated drive loads it from the real disk.
#[test_case]
fn a_program_starts_from_the_real_disk() {
    let sim = adapter(false);
    let (code, log) = run_vice(&["/real/drive8.d64"]);
    if code != 44 {
        show_log(&log);
    }
    assert_eq!(code, 44, "the program on the real disk didn't run (exit {code})");
    let reads = sim.lock().usb_mut().bus.drive(8).block_reads.len();
    kprintln!("vicereal: autostart from the real disk: {reads} blocks read");
    iec::remove();
}

/// The notch covered: the kernel refuses to open the disk for writing, VICE opens it read-only, and its emulated
/// drive refuses to write, as a real one: the program stops at the rename with 53. Nothing reaches the disk.
#[test_case]
fn a_write_protected_real_disk() {
    let sim = adapter(true);
    let before = disk(&sim);
    let (code, log) = run_vice(&["-8", "/real/drive8.d64", "/vice-test/media/real.prg"]);
    if code != 53 {
        show_log(&log);
    }
    assert_eq!(code, 53, "{} (exit {code})", step(code));
    assert_eq!(disk(&sim), before);
    assert!(sim.lock().usb_mut().bus.drive(8).block_writes.is_empty());
    iec::remove();
}

/// While `/real` has the disk of drive 8 open, `/dev/iec0` may not address drive 8, nor reset the bus; drive 9 it
/// may. A second open of the disk is refused too.
#[test_case]
fn one_user_of_a_drive_at_a_time() {
    let _sim = adapter(false);
    assert!(fs::read_dir("/real").unwrap().iter().any(|e| e.name == "drive8.d64"));
    let f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    assert_eq!(f.size(), blocks::D64_SIZE);
    assert_eq!(fs::open("/real/drive8.d64", fs::OpenMode::Read).err(), Some(fs::Error::Busy));
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_LISTEN, 8 | 15 << 8), Err(16), "LISTEN 8 while its disk is open");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_RESET, 0), Err(16), "a reset while a disk is open");
    // Drive 9 is not there: the simulated bus says so, not the claim.
    assert_ne!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_TALK, 9 | 15 << 8), Err(16));
    drop(f);
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_LISTEN, 8 | 15 << 8), Ok(0));
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_UNLISTEN, 0), Ok(0));
    kprintln!("vicereal: /dev/iec0 waits while /real has drive 8 open");
    iec::remove();
}

/// Read once, kept: the whole disk read twice through one open costs 683 block reads, not 1366. The bytes are the
/// disk's.
#[test_case]
fn every_block_is_read_once() {
    let sim = adapter(false);
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    let mut all = alloc::vec![0u8; blocks::D64_SIZE as usize];
    for _ in 0..2 {
        // In pieces that don't fit the blocks: 1000 bytes at a time.
        let mut at = 0;
        while at < all.len() {
            let n = f.read_at(at as u64, &mut all[at..(at + 1000).min(blocks::D64_SIZE as usize)]).unwrap();
            assert!(n > 0);
            at += n;
        }
    }
    drop(f);
    assert_eq!(all, disk(&sim));
    assert_eq!(sim.lock().usb_mut().bus.drive(8).block_reads.len(), blocks::BLOCKS);
    iec::remove();
}

/// The owner's adapter is an XU1541: the same user's path with it. Its simulation counts every USB request that
/// reaches it while data bytes are on the serial bus, which costs the real one bytes: there must be none.
#[test_case]
fn a_program_starts_from_the_real_disk_on_an_xu1541() {
    let sim = xu_adapter();
    let (code, log) = run_vice(&["/real/drive8.d64"]);
    if code != 44 {
        show_log(&log);
    }
    assert_eq!(code, 44, "the program on the real disk didn't run (exit {code})");
    let mut s = sim.lock();
    let stats = s.stats;
    let pace = s.pace();
    let d = s.usb_mut();
    kprintln!(
        "vicereal: XU1541: {} blocks read in {} s of the drive's time; {stats:?}; asked at work {} times, {} while bytes moved",
        d.bus.drive(8).block_reads.len(),
        d.now_ms() / 1000,
        d.asked_at_work,
        d.disturbed
    );
    assert_eq!(d.disturbed, 0);
    assert_eq!(pace, (iecbridge::xu1541::SEND_US, iecbridge::xu1541::RECEIVE_US));
    drop(s);
    iec::remove();
}

/// A drive that sends more slowly than assumed: the first tries lose their place, the kernel gives its bytes more
/// time and tries again. Every block is right in the end.
#[test_case]
fn a_slow_drive_costs_tries_not_blocks() {
    let sim = xu_adapter();
    sim.lock().usb_mut().talk_us = 4000;
    let image = sim.lock().usb_mut().bus.drive(8).image.clone().unwrap();
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk with a slow drive");
    let at = blocks::index(18, 0).unwrap() * 256;
    let mut track = alloc::vec![0u8; 19 * 256];
    let mut done = 0;
    while done < track.len() {
        let n = f.read_at((at + done) as u64, &mut track[done..]).expect("a block of the slow drive");
        assert!(n > 0);
        done += n;
    }
    drop(f);
    assert_eq!(track[..], image[at..at + 19 * 256]);
    let mut s = sim.lock();
    assert!(s.pace().1 > 4000, "{:?}", s.pace());
    let pace = s.pace().1;
    kprintln!("vicereal: a slow drive: {} requests spoilt a transfer, then a byte got {pace} us", s.usb_mut().disturbed);
    drop(s);
    iec::remove();
}

/// A drive whose blocks fail every try (here: far slower than any drive) is given up after two of them: the blocks
/// after that fail at once, instead of stopping the C64 for half a minute each.
#[test_case]
fn a_disk_that_keeps_failing_is_given_up() {
    let sim = xu_adapter();
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    let mut block = [0u8; 256];
    assert_eq!(f.read_at(0, &mut block), Ok(256));
    sim.lock().usb_mut().talk_us = 50_000;
    assert_eq!(f.read_at(256, &mut block), Err(fs::Error::Io));
    assert_eq!(f.read_at(512, &mut block), Err(fs::Error::Io));
    let asked = sim.lock().stats.operations;
    for i in 3..20 {
        assert_eq!(f.read_at(i * 256, &mut block), Err(fs::Error::Io));
    }
    assert_eq!(sim.lock().stats.operations, asked, "a disk given up is not asked again");
    // What was read before stays.
    assert_eq!(f.read_at(0, &mut block), Ok(256));
    drop(f);
    // A new open starts afresh.
    sim.lock().usb_mut().talk_us = 2000;
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk again");
    assert_eq!(f.read_at(256, &mut block), Ok(256));
    drop(f);
    iec::remove();
}
