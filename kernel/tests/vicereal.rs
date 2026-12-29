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
    // And the first block of track 18 once more for each time VICE opens the disk: that tells the kernel that it is
    // still the same disk (VICE opens it to look at it, then to attach it).
    assert!(reads <= 60 + 3, "{reads} blocks read: more of the disk than its drive needed");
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
    let image = sim.lock().usb_mut().bus.drive(8).image.clone().unwrap();
    let mut f = fs::open("/real/drive8.d64", fs::OpenMode::Write { create: false, truncate: false }).expect("open the real disk");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_TALK, 9 | 15 << 8), Err(16), "the bus is taken while a disk is read the fast way");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_UNLISTEN, 0), Err(16));
    whole_disk_in_memory();
    drive_at_rest(&sim);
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
    drive_let_go();
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_LISTEN, 8 | 15 << 8), Ok(0), "the drive listens to its commands again");
    assert_eq!(dev::ioctl(Dev::Iec, dev::VB_IOC_IEC_UNLISTEN, 0), Ok(0));
    iec::remove();
}

/// VICE opens a disk twice when it starts a program from it, and a user takes a disk again. What was read is kept
/// if the disk's BAM is still the same: the second open costs that one block. Another disk in the drive is read
/// afresh.
#[test_case]
fn a_disk_opened_again_is_not_read_again() {
    let sim = xu_adapter();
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
