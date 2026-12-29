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
use kernel::fs::realfs;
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
    fn read_stalling(&mut self, buf: &mut [u8], stall_ms: u32) -> Result<usize, Error> {
        self.0.lock().read_stalling(buf, stall_ms)
    }
    fn eoi(&mut self) -> Result<bool, Error> {
        self.0.lock().eoi()
    }
    fn patience(&mut self, rounds: u32) {
        self.0.lock().patience(rounds)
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
    fn fast(&self) -> bool {
        self.0.lock().fast()
    }
    fn lines(&mut self) -> Result<u8, Error> {
        self.0.lock().lines()
    }
    fn set_lines(&mut self, set: u8, release: u8) -> Result<(), Error> {
        self.0.lock().set_lines(set, release)
    }
    fn s2_write(&mut self, data: &[u8]) -> Result<(), Error> {
        self.0.lock().s2_write(data)
    }
    fn s2_read(&mut self, buf: &mut [u8]) -> Result<(), Error> {
        self.0.lock().s2_read(buf)
    }
    fn sleep_ms(&mut self, ms: u32) {
        self.0.lock().sleep_ms(ms)
    }
    fn now_ms(&self) -> u64 {
        self.0.lock().now_ms()
    }
}

/// A simulated XU1541 with drive 8, holding the test disk. Its drive takes 200 ms for a block, and it minds being
/// asked while bytes move, as the real one does (`iecbridge::sim::XuDevice`).
fn xu_adapter() -> XuSim {
    xu_adapter_with(true)
}

/// `fast`: its firmware has the `s2` transfer, as the real one's has. Without it, blocks come with the drive's own
/// commands.
fn xu_adapter_with(fast: bool) -> XuSim {
    // As on a real PC: only what VICE asks for is read. Tests of the whole disk in memory turn it on.
    realfs::set_whole(false);
    let image = fs::read("/vice-test/media/real.d64").expect("the test disk");
    let mut bus = Bus::with_drive();
    bus.drive(8).image = Some(image);
    bus.drive(8).job_ms = 200;
    let mut device = XuDevice::new(bus);
    if !fast {
        device.capabilities &= !iecbridge::xu1541::CAP_S2;
    }
    let x = Xu1541::open(device).ok().expect("open the simulated XU1541");
    let sim = Arc::new(Mutex::new(x));
    iec::install(Box::new(Shared(sim.clone())), "simulated XU1541");
    sim
}

/// Waits until the whole disk of drive 8 is in memory (it is read ahead on another CPU).
fn whole_disk_in_memory() {
    let t0 = time::now_ns();
    while realfs::in_memory(8) < blocks::BLOCKS {
        assert!(time::now_ns() - t0 < 60_000_000_000, "only {} blocks in memory after a minute", realfs::in_memory(8));
        time::busy_wait_us(1000);
    }
}

/// Waits until `/real` has let drive 8 go: it keeps a drive for some seconds after its disk's file was closed.
fn drive_let_go() {
    let t0 = time::now_ns();
    while iec::claimed(8) {
        assert!(time::now_ns() - t0 < 30_000_000_000, "drive 8 is still kept, half a minute after its file was closed");
        time::busy_wait_us(1000);
    }
}

/// Waits until the simulated drive is at its own commands again (the worker leaves it so when nothing is to do).
fn drive_at_rest(sim: &XuSim) {
    let t0 = time::now_ns();
    while sim.lock().usb_mut().bus.drive(8).turbo != iecbridge::sim::Turbo::Off {
        assert!(time::now_ns() - t0 < 30_000_000_000, "the drive still runs the fast way's loop");
        time::busy_wait_us(1000);
    }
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
    // Nothing read ahead here: this test counts what VICE itself asks for.
    realfs::set_background(false);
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
    // And the first block of track 18 (the BAM) more often: once for each time VICE opens the disk, and once before
    // blocks are written after a pause of 2 s. Both tell the kernel that it is still the same floppy.
    let bam = sim.lock().usb_mut().bus.drive(8).block_reads.iter().filter(|&&b| b == (18, 0)).count();
    assert!(reads - bam <= 59, "{} blocks read besides the BAM: more of the disk than its drive needed", reads - bam);
    assert!(bam <= 1 + 3 + writes.len(), "the BAM was read {bam} times");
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
    realfs::set_background(true);
}

/// The same with the owner's adapter, as it runs on a real PC: the disk is read ahead the fast way on another CPU
/// while VICE runs, and what the emulated DOS writes goes to the disk behind it. When VICE has let go of the disk,
/// everything is on it, and the drive is at its own commands again.
#[test_case]
fn the_emulated_1541_works_on_the_real_disk_read_ahead() {
    let sim = xu_adapter();
    let before = sim.lock().usb_mut().bus.drive(8).image.clone().unwrap();
    let (code, log) = run_vice(&["-8", "/real/drive8.d64", "/vice-test/media/real.prg"]);
    if code != 42 {
        show_log(&log);
    }
    assert_eq!(code, 42, "{} (exit {code})", step(code));
    let stats = realfs::stats(8).expect("the disk's numbers");
    drive_let_go();
    let mut s = sim.lock();
    let d = s.usb_mut();
    assert!(!d.wedged, "the adapter hangs");
    assert_eq!((d.disturbed, d.s2_waited), (0, 0));
    let drive = d.bus.drive(8);
    assert_eq!(drive.turbo, iecbridge::sim::Turbo::Off, "the drive was left in the fast way's loop");
    let after = drive.image.clone().unwrap();
    let writes = drive.block_writes.clone();
    kprintln!("vicereal: read ahead: {stats:?}; {} blocks read by the fast way's loop, written: {writes:?}", drive.fast_reads);
    drop(s);
    assert!(stats.fast > 0, "no block came the fast way: {stats:?}");
    assert_eq!(stats.lost, 0);
    let mut now = names(&after);
    now.sort();
    assert_eq!(now, ["DATA", "NEW", "NOTE", "START"], "the directory on the real disk");
    assert_eq!(blocks::file(&after, b"NEW").as_deref(), Some(&b"HELLO"[..]));
    assert_eq!(blocks::file(&after, b"NOTE").as_deref(), Some(&b"WRITTEN"[..]));
    assert_eq!(blocks::file(&after, b"DATA"), blocks::file(&before, b"DATA"));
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
    drive_let_go();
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
        "vicereal: XU1541: {} blocks read in {} s of the drive's time; {stats:?}; asked at work {} times, {} while bytes moved, {} at an address",
        d.bus.drive(8).block_reads.len(),
        d.now_ms() / 1000,
        d.asked_at_work,
        d.disturbed,
        d.disturbed_atn
    );
    assert!(!d.wedged, "the adapter hangs");
    assert_eq!((d.disturbed, d.s2_waited), (0, 0));
    assert_eq!(pace, (iecbridge::xu1541::SEND_US, iecbridge::xu1541::RECEIVE_US));
    assert!(d.bus.drive(8).fast_reads > 0, "no block came the fast way");
    drop(s);
    iec::remove();
}

/// The disk comes into memory on another CPU, the fast way, without anybody asking for its blocks: every block
/// once, every byte right. While that goes on `/dev/iec0` is refused altogether (the fast way's clock is the ATN
/// line). A block written goes to the disk behind the writer's back; closing the file waits for it. Afterwards the
/// drive is at its own commands again, with no channel open.
#[test_case]
fn the_whole_disk_comes_into_memory_by_itself() {
    let sim = xu_adapter();
    realfs::set_whole(true);
    let image = sim.lock().usb_mut().bus.drive(8).image.clone().unwrap();
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Write { create: false, truncate: false }).expect("open the real disk");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_TALK, 9 | 15 << 8), Err(16), "the bus is taken while a disk is read the fast way");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_UNLISTEN, 0), Err(16));
    // What the menu shows the user ("How far is it?").
    let status = || String::from_utf8(fs::read("/real/status.txt").expect("the status file")).unwrap();
    assert!(fs::read_dir("/real").unwrap().iter().any(|e| e.name == realfs::STATUS));
    let early = status();
    assert!(early.starts_with("Drive 8: ") && early.contains("blocks are in memory") || early.contains("the whole floppy"), "{early}");
    whole_disk_in_memory();
    drive_at_rest(&sim);
    assert_eq!(status(), "Drive 8: the whole floppy is in memory. All the C64 wrote is on the floppy.\n");
    let stats = realfs::stats(8).unwrap();
    {
        let mut s = sim.lock();
        let d = s.usb_mut();
        let drive = d.bus.drive(8);
        // The first block of track 18 came at the open, with the drive's own command.
        assert_eq!(drive.block_reads.len(), blocks::BLOCKS, "every block once");
        assert_eq!(drive.fast_reads as usize, blocks::BLOCKS - 1);
        assert_eq!((stats.fast as usize, stats.slow, stats.waited_for), (blocks::BLOCKS - 1, 0, 0), "{stats:?}");
        assert!(stats.complete_ns > 0);
        let ms = d.now_ms();
        kprintln!("vicereal: the whole disk in {ms} ms of the simulated drive's time, the fast way; {} blocks missed by a turn, aim {}", stats.missed, stats.lead);
        assert!(ms < 200_000, "{ms} ms");
        assert!(!d.wedged);
        assert_eq!((d.disturbed, d.s2_waited), (0, 0));
    }
    // All of it from memory now.
    let before = sim.lock().stats.operations;
    let mut all = alloc::vec![0u8; blocks::D64_SIZE as usize];
    let mut at = 0;
    while at < all.len() {
        at += f.read_at(at as u64, &mut all[at..]).unwrap();
    }
    assert!(all == image, "the bytes in memory are not the disk's");
    assert_eq!(sim.lock().stats.operations, before, "the drive was asked again");
    // A block changed: it is on the disk when the file is closed, and only that one.
    let place = blocks::index(1, 5).unwrap();
    assert_eq!(f.write_at(place as u64 * 256, &[0x5a; 256]), Ok(256));
    assert_eq!(f.write_at(place as u64 * 256 + 256, &image[(place + 1) * 256..][..256]), Ok(256), "a block that didn't change");
    drop(f);
    let mut s = sim.lock();
    let drive = s.usb_mut().bus.drive(8);
    assert_eq!(drive.block_writes, [(1, 5)]);
    assert_eq!(drive.image.as_ref().unwrap()[place * 256..][..256], [0x5a; 256]);
    assert_eq!(drive.turbo, iecbridge::sim::Turbo::Off);
    drop(s);
    // The drive is kept a little longer (VICE opens a disk several times in a row), then let go.
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_LISTEN, 8 | 15 << 8), Err(16), "the drive is still kept");
    assert_eq!(status(), "Drive 8: the whole floppy is in memory. All the C64 wrote is on the floppy.\n", "the menu asks right after the close");
    drive_let_go();
    assert_eq!(status(), "No real floppy is in use.\n");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_LISTEN, 8 | 15 << 8), Ok(0), "the drive listens to its commands again");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_UNLISTEN, 0), Ok(0));
    iec::remove();
}

/// The owner's rule (2026-12-29): the disk is not read into memory by itself. What comes is what was asked for: the
/// directory's track when the disk is opened, then the track of every block VICE's drive wants, and nothing else.
/// The drive stays in the fast way's loop for the next track meanwhile. And since the kernel reads now and then
/// for as long as the disk is in use, a floppy changed in between must not be mixed into the first one's blocks.
#[test_case]
fn only_the_tracks_asked_for_are_read() {
    let sim = xu_adapter();
    let image = sim.lock().usb_mut().bus.drive(8).image.clone().unwrap();
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    let status = || String::from_utf8(fs::read("/real/status.txt").expect("the status file")).unwrap();
    let settled = |want: usize| {
        let t0 = time::now_ns();
        while realfs::in_memory(8) < want {
            assert!(time::now_ns() - t0 < 30_000_000_000, "only {} of {want} blocks in memory after half a minute", realfs::in_memory(8));
            time::busy_wait_us(1000);
        }
        // Nothing more follows.
        time::busy_wait_us(300_000);
        assert_eq!(realfs::in_memory(8), want);
        assert_eq!(sim.lock().usb_mut().bus.drive(8).block_reads.len(), want, "blocks the drive was asked for");
    };
    let track_18 = blocks::sectors(18) as usize;
    settled(track_18);
    assert_eq!(status(), format!("Drive 8: {track_18} of 683 blocks are in memory; the rest is read when the C64 asks for it.\n"));
    // One block of track 1: it comes, and its track with it.
    let at = blocks::index(1, 3).unwrap();
    let mut block = [0u8; 256];
    assert_eq!(f.read_at(at as u64 * 256, &mut block), Ok(256));
    assert_eq!(block[..], image[at * 256..][..256]);
    let both = track_18 + blocks::sectors(1) as usize;
    settled(both);
    let ops = sim.lock().stats.operations;
    for sector in 0..blocks::sectors(1) {
        let at = blocks::index(1, sector).unwrap();
        assert_eq!(f.read_at(at as u64 * 256, &mut block), Ok(256));
        assert_eq!(block[..], image[at * 256..][..256], "block 1/{sector}");
    }
    assert_eq!(sim.lock().stats.operations, ops, "blocks in memory were asked of the drive again");
    {
        let mut s = sim.lock();
        let d = s.usb_mut();
        assert_eq!(d.bus.drive(8).turbo, iecbridge::sim::Turbo::Ready, "the fast way's loop was left between two tracks");
        assert_eq!((d.disturbed, d.s2_waited), (0, 0));
        assert!(!d.wedged);
    }
    let stats = realfs::stats(8).unwrap();
    kprintln!("vicereal: on demand: {stats:?}");
    assert_eq!(stats.fast_starts, 1, "{stats:?}");
    // Another floppy is put in while nothing is read. The next block asked for is not taken from it.
    time::busy_wait_us(2_200_000);
    {
        let mut s = sim.lock();
        let other = s.usb_mut().bus.drive(8).image.as_mut().unwrap();
        other[blocks::index(18, 0).unwrap() * 256 + 0x90] ^= 1;
    }
    let at = blocks::index(5, 0).unwrap();
    assert_eq!(f.read_at(at as u64 * 256, &mut block), Err(fs::Error::Io), "a block of another floppy was handed out");
    assert_eq!(status(), "Drive 8: the floppy in the drive is not the one that was read. Press F11 to use the new one.\n");
    assert_eq!(realfs::in_memory(8), both);
    // What is in memory is still served.
    assert_eq!(f.read_at(blocks::index(1, 3).unwrap() as u64 * 256, &mut block), Ok(256));
    drop(f);
    drive_let_go();
    drive_at_rest(&sim);
    assert!(sim.lock().usb_mut().bus.drive(8).block_writes.is_empty());
    iec::remove();
}

/// VICE opens a disk twice when it starts a program from it, and a user takes a disk again. What was read is kept
/// if the disk's BAM is still the same: the second open costs that one block. Another disk in the drive is read
/// afresh.
#[test_case]
fn a_disk_opened_again_is_not_read_again() {
    let sim = xu_adapter();
    realfs::set_whole(true);
    let f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    whole_disk_in_memory();
    drop(f);
    let reads = sim.lock().usb_mut().bus.drive(8).block_reads.len();
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk again");
    assert_eq!(realfs::in_memory(8), blocks::BLOCKS);
    let mut block = [0u8; 256];
    assert_eq!(f.read_at(5 * 256, &mut block), Ok(256));
    drop(f);
    assert_eq!(sim.lock().usb_mut().bus.drive(8).block_reads.len(), reads + 1, "only the BAM is read at the second open");
    // Opened again while the disk is still being read (as VICE does): the fast way's loop is not even stopped, the
    // BAM comes through it.
    drive_let_go();
    iec::remove();
    let sim = xu_adapter();
    realfs::set_whole(true);
    realfs::set_background(false);
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    assert_eq!(f.read_at(5 * 256, &mut block), Ok(256));
    realfs::set_background(true);
    drop(f);
    let ops = sim.lock().stats.operations;
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Write { create: false, truncate: false }).expect("open the real disk at once again");
    assert_eq!(sim.lock().stats.operations, ops, "the second open used the drive's own commands");
    assert_eq!(sim.lock().usb_mut().bus.drive(8).turbo, iecbridge::sim::Turbo::Ready);
    assert_eq!(f.read_at(5 * 256, &mut block), Ok(256));
    whole_disk_in_memory();
    drop(f);
    drive_let_go();
    assert_eq!(sim.lock().usb_mut().bus.drive(8).fast_reads as usize, blocks::BLOCKS, "682 blocks and the BAM once more");
    // Another disk: one byte of its BAM differs (the name), and so does a block elsewhere.
    {
        let mut s = sim.lock();
        let image = s.usb_mut().bus.drive(8).image.as_mut().unwrap();
        image[blocks::index(18, 0).unwrap() * 256 + 0x90] ^= 1;
        image[5 * 256] ^= 0xff;
    }
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open another disk");
    assert_eq!(f.read_at(5 * 256, &mut block), Ok(256));
    assert_eq!(block[..], sim.lock().usb_mut().bus.drive(8).image.as_ref().unwrap()[5 * 256..][..256], "a block of the disk before");
    drop(f);
    iec::remove();
}

/// The fast way stops working in the middle of a disk (the drive's program dies, twice): the bus is reset, and the
/// rest of the disk comes with the drive's own commands. The adapter is never left waiting for the drive in its
/// firmware, where it would hang for good.
#[test_case]
fn the_fast_way_fails_and_the_disk_still_comes() {
    let sim = xu_adapter();
    let image = sim.lock().usb_mut().bus.drive(8).image.clone().unwrap();
    // One block in the foreground first, so that the failure comes in the middle.
    realfs::set_background(false);
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    let mut block = [0u8; 256];
    assert_eq!(f.read_at(0, &mut block), Ok(256));
    assert_eq!(sim.lock().usb_mut().bus.drive(8).fast_reads, 1);
    sim.lock().usb_mut().bus.drive(8).turbo_dies = true;
    for i in 1..40 {
        assert_eq!(f.read_at(i * 256, &mut block), Ok(256), "block {i}");
        assert_eq!(block[..], image[i as usize * 256..][..256], "block {i}");
    }
    let stats = realfs::stats(8).unwrap();
    kprintln!("vicereal: the fast way failed: {stats:?}");
    assert_eq!((stats.fast, stats.slow), (1, 39));
    let mut s = sim.lock();
    assert!(!s.usb_mut().wedged, "the adapter hangs");
    assert_eq!(s.usb_mut().s2_waited, 0);
    assert_eq!(s.stats.resets, 2);
    drop(s);
    drop(f);
    realfs::set_background(true);
    iec::remove();
}

/// The drive is switched off while its disk is read: the disk is given up, the blocks fail at once, the adapter
/// still answers, and closing the file does not wait for anything.
#[test_case]
fn a_drive_switched_off_while_its_disk_is_read() {
    let sim = xu_adapter();
    realfs::set_background(false);
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    let mut block = [0u8; 256];
    assert_eq!(f.read_at(0, &mut block), Ok(256));
    sim.lock().usb_mut().bus.drive(8).powered = false;
    assert_eq!(f.read_at(256, &mut block), Err(fs::Error::Io));
    assert_eq!(f.read_at(512, &mut block), Err(fs::Error::Io));
    let asked = sim.lock().stats.operations;
    for i in 3..20 {
        assert_eq!(f.read_at(i * 256, &mut block), Err(fs::Error::Io));
    }
    assert_eq!(sim.lock().stats.operations, asked, "a disk given up is not asked again");
    assert_eq!(f.read_at(0, &mut block), Ok(256), "what was read stays");
    let status = String::from_utf8(fs::read("/real/status.txt").unwrap()).unwrap();
    assert!(status.starts_with("Drive 8 stopped answering."), "{status}");
    drop(f);
    assert!(!sim.lock().usb_mut().wedged, "the adapter hangs");
    // Switched on again (it has forgotten everything), the disk is read as before.
    {
        let mut s = sim.lock();
        s.usb_mut().bus.drive(8).powered = true;
        s.reset().unwrap();
    }
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk again");
    assert_eq!(f.read_at(256, &mut block), Ok(256));
    drop(f);
    realfs::set_background(true);
    iec::remove();
}

/// A drive that sends more slowly than assumed: the first tries lose their place, the kernel gives its bytes more
/// time and tries again. Every block is right in the end.
/// What the menu's screens said, one text for each `DUMP` of a key script (and one for its end): the 25 rows of a
/// screen joined, frames and runs of spaces taken out.
fn screens(log: &str) -> Vec<String> {
    let rows: Vec<&str> = log.lines().filter_map(|l| l.split_once("VBUI|").map(|(_, r)| r.trim_end_matches('|'))).collect();
    rows.chunks(25)
        .map(|screen| {
            let text: String = screen.iter().flat_map(|r| r.chars().chain([' '])).map(|c| if c == '#' { ' ' } else { c }).collect();
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .collect()
}

/// The menu's six entries for the real drive, pressed by a key script. What each of them tells the user is read
/// from the screen. The first two make the real drive the C64's drive 8 and take it back (ADR 0086); the other
/// four are for programs with their own fast loader: *Emulated 1541 on the floppy*, *How far is it?*, *New floppy
/// is in (F11)* and *Let go of the floppy*. Then the first again while the emulated drive holds the floppy: it lets
/// go of it by itself.
#[test_case]
fn the_menu_takes_the_real_drive_and_lets_go_of_it() {
    let sim = xu_adapter();
    // *Real floppy drive (USB)* is the 16th entry of the main menu. Each entry answers with a message, which is
    // put into the log (DUMP) and confirmed (RET). The cursor skips the lines of text between the entries.
    let script = format!(
        "{}RET,RET,DUMP,RET,DOWN,RET,DUMP,RET,DOWN,RET,DUMP,RET,DOWN,RET,DUMP,RET,DOWN,RET,DUMP,RET,DOWN,RET,DUMP,RET,UP,UP,UP,RET,RET,UP,UP,RET,DUMP,RET,DOWN,RET,DUMP,RET",
        "DOWN,".repeat(15)
    );
    let (code, log) = run_vice(&["-vbuiscript", &script]);
    if !log.contains("VICEBOOT: UI script done") {
        show_log(&log);
    }
    assert!(log.contains("VICEBOOT: UI script done"), "the script did not finish (exit {code})");
    let said = screens(&log);
    // The worker on the other CPU writes to the log while it lets the drive go: after it.
    drive_let_go();
    for s in &said {
        kprintln!("vicereal: menu| {s}");
    }
    for l in log.lines().filter(|l| l.contains("VICEBOOT:") || l.contains("eal device") || l.contains("opencbm")) {
        kprintln!("vicereal: vice| {l}");
    }
    assert!(said.len() >= 8, "{} screens", said.len());
    assert!(said[0].contains("Drive 8 is your real drive now."), "{}", said[0]);
    assert!(log.contains("VICEBOOT: drive 8 is the real drive"));
    assert!(said[1].contains("Drive 8 is VICE's own drive again"), "{}", said[1]);
    assert!(said[2].contains("VICE's own 1541 now works on your real floppy"), "{}", said[2]);
    assert!(log.contains("VICEBOOT: the real disk is in drive 8"));
    assert!(said[3].contains("Drive 8: ") && said[3].contains("blocks are in memory"), "{}", said[3]);
    assert!(said[4].contains("VICE's 1541 has the floppy that is in the drive now. OK"), "{}", said[4]);
    assert!(said[5].contains("Drive 8 has let go of the real floppy. What the C64 wrote is on it."), "{}", said[5]);
    assert!(log.contains("VICEBOOT: the real disk was taken out of drive 8"));
    // The emulated drive took the floppy once more, and the real drive was picked right away.
    assert!(said[6].contains("Drive 8 is your real drive now."), "{}", said[6]);
    // (VICE's log has every line as often as it has outputs.) Taken out: for the new floppy, by *Let go*, and for
    // the real drive.
    let copies = log.matches("VICEBOOT: UI script done").count();
    assert_eq!(log.matches("VICEBOOT: the real disk was taken out of drive 8").count(), 3 * copies);
    assert!(said[7].contains("Drive 8 is VICE's own drive again"), "{}", said[7]);
    drive_let_go();
    {
        let mut s = sim.lock();
        let d = s.usb_mut();
        assert!(!d.wedged);
        assert!(d.bus.drive(8).block_writes.is_empty(), "something was written to a floppy nobody wrote to");
        assert_eq!(d.bus.drive(8).turbo, iecbridge::sim::Turbo::Off, "the drive was not left as it was found");
    }
    iec::remove();
}

/// The key for a changed floppy (owner, 2026-12-29: "Assign a key, to indicate disk change"): F11, pressed while
/// the C64 runs with VICE's 1541 on the real floppy. The key goes the whole way a real one does, from the kernel's
/// input queue through `/dev/vbinput` to VICE. Another floppy is put in first. VICE lets go of the old one and
/// takes the new one: the kernel reads the new floppy's directory track, and nothing of the old one is left.
/// The message is confirmed with RETURN.
#[test_case]
fn f11_says_that_a_new_floppy_is_in() {
    use core::sync::atomic::{AtomicBool, Ordering};
    use kernel::input::{self, Event, Source};
    static DONE: AtomicBool = AtomicBool::new(false);
    static SIM: Mutex<Option<XuSim>> = Mutex::new(None);
    // The keys come from CPU 1, which must not be the one that reads the disk (the highest).
    if kernel::percpu::count() < 3 {
        kprintln!("REPORT-ONLY: {} CPUs: no CPU free to press keys while VICE runs and the disk is read", kernel::percpu::count());
        return;
    }
    DONE.store(false, Ordering::SeqCst);
    let sim = xu_adapter();
    *SIM.lock() = Some(sim.clone());
    input::clear();
    kernel::smp::spawn_on(1, || {
        let key = |usage: u8| {
            input::push(Event::Key { usage, down: true, source: Source::Ps2 });
            time::busy_wait_us(60_000);
            input::push(Event::Key { usage, down: false, source: Source::Ps2 });
        };
        let wait = |ms: u64| {
            let t0 = time::now_ns();
            while !DONE.load(Ordering::SeqCst) && time::now_ns() - t0 < ms * 1_000_000 {
                time::busy_wait_us(20_000);
            }
        };
        // VICE has started and its drive has read the directory's track.
        wait(5000);
        if let Some(sim) = SIM.lock().as_ref() {
            let mut s = sim.lock();
            let other = s.usb_mut().bus.drive(8).image.as_mut().unwrap();
            other[blocks::index(18, 0).unwrap() * 256 + 0x90] = b'2';
            other[blocks::index(18, 1).unwrap() * 256 + 5] = b'2';
        }
        key(0x44);
        // RETURN for the message, until VICE is through (a RETURN too many is an empty line for BASIC).
        for _ in 0..40 {
            wait(1500);
            if DONE.load(Ordering::SeqCst) {
                break;
            }
            key(0x28);
        }
    });
    // 20 C64 seconds; they stand still while the message is on the screen.
    let (code, log) = run_vice(&["-limitcycles", "19704960", "-8", "/real/drive8.d64"]);
    DONE.store(true, Ordering::SeqCst);
    *SIM.lock() = None;
    drive_let_go();
    for l in log.lines().filter(|l| l.contains("VICEBOOT: a new") || l.contains("VICEBOOT: the real")) {
        kprintln!("vicereal: vice| {l}");
    }
    assert_eq!(code, 1, "VICE did not run to its cycle limit (exit {code})");
    assert!(log.contains("VICEBOOT: a new floppy is in the real drive, the user says"), "F11 did not reach VICE");
    assert!(log.contains("VICEBOOT: the real disk was taken out of drive 8") && log.contains("VICEBOOT: the real disk is in drive 8"));
    let mut s = sim.lock();
    let d = s.usb_mut();
    let reads = d.bus.drive(8).block_reads.clone();
    let of = |t: u8, sec: u8| reads.iter().filter(|&&b| b == (t, sec)).count();
    kprintln!("vicereal: F11: {} blocks read, 18/0 {} times, 18/1 {} times", reads.len(), of(18, 0), of(18, 1));
    assert_eq!(of(18, 1), 2, "the directory of the new floppy was not read: {reads:?}");
    assert!(d.bus.drive(8).block_writes.is_empty(), "something was written to the new floppy");
    assert!(!d.wedged);
    drop(s);
    iec::remove();
}

/// When all of a disk is in memory, the drive stands still and its light is off: the moment to change the floppy,
/// as at a C64. Nothing of the old floppy may be written onto the new one. The kernel looks at block 18/0 before it
/// writes after a pause (`SAME_DISK_NS` in `realfs.rs`, 2 s).
#[test_case]
fn a_changed_floppy_is_not_written_to() {
    let sim = xu_adapter();
    realfs::set_whole(true);
    let image = sim.lock().usb_mut().bus.drive(8).image.clone().unwrap();
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Write { create: false, truncate: false }).expect("open the real disk");
    whole_disk_in_memory();
    drive_at_rest(&sim);
    let pause = || time::busy_wait_us(2_200_000);
    let reads = |sim: &XuSim| sim.lock().usb_mut().bus.drive(8).block_reads.clone();
    let writes = |sim: &XuSim| sim.lock().usb_mut().bus.drive(8).block_writes.clone();
    let place = |t, s| blocks::index(t, s).unwrap() as u64 * 256;

    // The same floppy after a pause: one look at block 18/0, then the block.
    pause();
    let before = reads(&sim).len();
    assert_eq!(f.write_at(place(1, 5), &[0x5a; 256]), Ok(256));
    assert_eq!(f.sync(), Ok(()));
    assert_eq!(writes(&sim), [(1, 5)]);
    assert_eq!(reads(&sim)[before..], [(18, 0)], "one look at the floppy before it is written to");
    // At once after it: no second look.
    assert_eq!(f.write_at(place(1, 6), &[0x5b; 256]), Ok(256));
    assert_eq!(f.sync(), Ok(()));
    assert_eq!(reads(&sim).len(), before + 1);
    // Block 18/0 itself changes (every SAVE does that): the next look compares with what was written.
    let mut bam = image[place(18, 0) as usize..][..256].to_vec();
    bam[0x90] ^= 1;
    assert_eq!(f.write_at(place(18, 0), &bam), Ok(256));
    assert_eq!(f.sync(), Ok(()));
    pause();
    assert_eq!(f.write_at(place(1, 7), &[0x5c; 256]), Ok(256));
    assert_eq!(f.sync(), Ok(()), "the floppy's own new block 18/0 was taken for another floppy's");
    assert_eq!(writes(&sim), [(1, 5), (1, 6), (18, 0), (1, 7)]);

    // Another floppy is put in while the drive rests.
    pause();
    let mut other = image.clone();
    other[place(18, 0) as usize + 0xa2] ^= 0x01; // its ID
    for b in &mut other[place(1, 0) as usize..place(2, 0) as usize] {
        *b = 0xee;
    }
    sim.lock().usb_mut().bus.drive(8).image = Some(other.clone());
    // The write itself returns (it goes to memory); VICE hears of the failure when it asks whether all is written,
    // and at its next write.
    assert_eq!(f.write_at(place(1, 8), &[0x5d; 256]), Ok(256));
    assert_eq!(f.sync(), Err(fs::Error::Io));
    assert_eq!(f.write_at(place(1, 9), &[0x5e; 256]), Err(fs::Error::Io));
    assert_eq!(writes(&sim).len(), 4, "something was written to the other floppy");
    assert!(sim.lock().usb_mut().bus.drive(8).image.as_ref().unwrap() == &other, "the other floppy was changed");
    let status = String::from_utf8(fs::read("/real/status.txt").unwrap()).unwrap();
    assert!(status.contains("is not the one that was read") && status.contains("1 CHANGED BLOCKS DID NOT REACH THE FLOPPY"), "{status}");
    assert_eq!(realfs::stats(8).unwrap().lost, 1);
    // What is in memory is still served; the drive is at rest when the file is closed.
    let mut block = [0u8; 256];
    assert_eq!(f.read_at(place(1, 5), &mut block), Ok(256));
    assert_eq!(block, [0x5a; 256]);
    drop(f);
    drive_let_go();
    {
        let mut s = sim.lock();
        let d = s.usb_mut();
        assert!(!d.wedged);
        assert_eq!(d.bus.drive(8).turbo, iecbridge::sim::Turbo::Off);
    }
    // Taken anew, it is the other floppy that is read: nothing of the first is left in memory.
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the other floppy");
    assert_eq!(f.read_at(place(1, 5), &mut block), Ok(256));
    assert_eq!(block, [0xee; 256]);
    whole_disk_in_memory();
    let mut all = alloc::vec![0u8; blocks::D64_SIZE as usize];
    let mut at = 0;
    while at < all.len() {
        at += f.read_at(at as u64, &mut all[at..]).unwrap();
    }
    assert!(all == other, "the bytes in memory are not the other floppy's");
    drop(f);
    drive_let_go();
    iec::remove();
}

/// The drive is switched off while its program runs the fast way's loop. The adapter's `s2` routines wait for a
/// drive without a time limit, so nothing may be sent to it that way: not the next block, not the BAM for an open,
/// not the end of the loop.
#[test_case]
fn a_drive_switched_off_in_the_fast_way() {
    let sim = xu_adapter();
    realfs::set_whole(true);
    let f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk");
    while realfs::stats(8).map_or(0, |s| s.fast) < 5 {
        core::hint::spin_loop();
    }
    {
        // The worker waits at its next call to the adapter while this is held.
        let mut s = sim.lock();
        assert!(realfs::in_memory(8) < blocks::BLOCKS - 100, "too late: the disk is in memory");
        s.usb_mut().bus.drive(8).powered = false;
    }
    // The file is closed and opened again at once, as VICE does: whoever comes to the drive first, the worker
    // with its next block or the open with the BAM, finds it gone.
    drop(f);
    assert_eq!(fs::open("/real/drive8.d64", fs::OpenMode::Read).err(), Some(fs::Error::NotFound));
    drive_let_go();
    {
        let mut s = sim.lock();
        let d = s.usb_mut();
        assert!(!d.wedged, "the adapter hangs");
        assert_eq!(d.s2_waited, 0, "the adapter was sent to wait for a drive that is off");
        // Switched on again: it knows nothing of our programs.
        d.bus.drive(8).powered = true;
        s.reset().unwrap();
    }
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Read).expect("open the real disk again");
    let mut block = [0u8; 256];
    assert_eq!(f.read_at(256, &mut block), Ok(256));
    whole_disk_in_memory();
    let stats = realfs::stats(8).unwrap();
    assert!(stats.fast > 0, "the fast way was not tried again: {stats:?}");
    drop(f);
    drive_let_go();
    assert!(!sim.lock().usb_mut().wedged);
    iec::remove();
}

#[test_case]
fn a_slow_drive_costs_tries_not_blocks() {
    let sim = xu_adapter_with(false);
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
    // In the foreground: the blocks fail when they are asked for, in this order.
    realfs::set_background(false);
    let sim = xu_adapter_with(false);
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
    realfs::set_background(true);
    iec::remove();
}
