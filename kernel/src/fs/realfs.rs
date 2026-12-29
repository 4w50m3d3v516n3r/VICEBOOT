//! `/real`: the disk in a real drive, as a D64 file (Phase 11.1f, ADRs 0084 to 0086).
//!
//! `/real/drive8.d64` is the floppy in drive 8 of the bus behind the USB adapter
//! (`usb/iec.rs`). VICE attaches it like any disk image, and its emulated 1541 runs
//! the DOS and every fast loader against it; only the blocks come from the real disk.
//! This is the way for programs that bring their own fast loader. The usual way to use a
//! real drive is the drive itself as the C64's drive 8 (`/dev/iec0`, `iecbridge::direct`,
//! ADR 0086), which needs none of this.
//!
//! **Blocks are read when VICE asks for them** (owner's rule, 2026-12-29: no reading of the
//! whole disk into memory). A block VICE asks for comes first, and the rest of its track
//! with it, on another CPU: VICE's drive takes whole tracks. Track 18 is fetched when the
//! disk is opened (the directory is what everybody reads first). Nothing else is read, and
//! the drive stands still when VICE's drive does. What was read stays in memory while the
//! disk is open. With `real.ahead` on the kernel's command line the whole disk is read
//! ahead instead, the tracks around VICE's first ([`set_whole`]): the way of ADR 0085.
//!
//! - **Another floppy** is not noticed by the kernel when it is put in. Before a block is
//!   read after a pause, block 18/0 is read and compared (`SAME_DISK_NS`): if it is another,
//!   nothing more is read (blocks of two floppies in one picture of a disk would be garbage
//!   that looks right), and `status.txt` says what to do.
//! - **The fast way** (`iecbridge::turbo`): on an XU1541 with one 1541, two small programs in
//!   the drive send its blocks over a transfer that needs no timing, several times as fast as
//!   the drive's `U1` command. Everything else (other adapters, other drives, two drives on
//!   the cable, or the fast way failing twice) uses `U1` (`iecbridge::blocks`), in the
//!   background as well.
//! - **Writing** changes the block in memory and returns; the block goes to the disk right
//!   behind (`B-P` + `U2`), before anything is read ahead. Only blocks that differ from what
//!   was read are sent: VICE writes whole tracks back, and most of their blocks are
//!   unchanged. Closing the file waits until every block is on the disk.
//! - A block the drive could not read (errors 20 to 29) reads as zeros and is never
//!   written back: VICE has only zeros for it, and writing them would destroy what is
//!   on the disk.
//! - A disk whose write-protect notch is covered can't be opened for writing (the drive's
//!   sense bit, `$1C00` bit 4, read with `M-R`). VICE then opens it read-only and its
//!   emulated drive answers `26,WRITE PROTECT ON`, as the real one would.
//! - **A disk opened again** keeps what was read if its first block of track 18 (the BAM:
//!   name, ID and which blocks are in use) is still the same: VICE opens a disk twice when it
//!   starts a program from it.
//! - When all is read and written the drive is left as it was found: our programs stopped,
//!   no channel open, its light off.
//! - **Another floppy is never written to.** A drive at rest invites changing the floppy, and
//!   the kernel does not see that. So before a block is written after a pause, block 18/0 is
//!   read and compared with what this floppy has there (`SAME_DISK_NS`). If it differs,
//!   nothing is written, VICE gets an error, and `status.txt` says what to do.
//!
//! While a drive's disk is open here, `/dev/iec0` refuses that drive (EBUSY): two users of
//! one drive would mix their channels. On an adapter that can do the fast way it refuses
//! everything: that transfer's clock is the ATN line, which all drives hear.
//!
//! **Who does what.** One lock ([`LINK`]) stands for the serial bus: whoever talks to a drive
//! holds it, for one piece of work at a time ([`step`]: one block read or written). The
//! pieces are jobs on another CPU, each queueing the next ([`job`]); VICE's CPU only says what
//! it waits for and looks into the memory ([`DISKS`], held for moments). With one CPU, or for
//! tests ([`set_background`]), VICE's CPU does the pieces itself, and only those it needs.
//!
//! **When the way to the drive fails** (USB, the adapter, the bus; not a message of the
//! drive): the fast way is left with a reset of the bus and tried once more, then given up
//! for `U1`. A `U1` or `U2` is tried again after its channel was opened anew
//! (`Blocks::recover`). A disk on which two blocks in a row fail every try, or whose drive
//! or adapter runs into a time limit there, is given up: all its blocks then fail at once,
//! where each would otherwise stop the C64 for half a minute. The log gets the last calls to
//! the adapter (`iec::log_trace`).

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use iecbridge::Bridge;
use iecbridge::blocks::{self, Blocks, D64_SIZE, Status};
use iecbridge::turbo::{self, Turbo};
use spin::Mutex;

use super::{DirEntry, Error, File, FileSystem, Kind, Metadata, OpenMode, Result};
use crate::kprintln;
use crate::usb::iec;

type BusError = iecbridge::Error;

/// Tries for a block that fails on the way.
const TRIES: u32 = 3;

/// Drive numbers looked at.
const DRIVES: core::ops::RangeInclusive<u8> = 8..=11;
const SLOTS: usize = 4;

/// How often the fast way may fail for a disk before `U1` is used for the rest of it.
const FAST_TRIES: u32 = 2;

/// With fewer blocks than this left to read, the fast way is not started: sending and
/// checking its programs takes as long as some blocks with `U1`.
const FAST_FROM: usize = 4;

/// After a block was written, the drive stays at its standard commands this long before the
/// fast way is started again for reading ahead: VICE writes a track back when its drive's head
/// leaves it, a file is several tracks, and each change of ways costs seconds.
const WRITE_GRACE_NS: u64 = 3_000_000_000;

/// After this long without a block from or to the disk, block 18/0 is read and compared before
/// anything is written: is this still the floppy that was read? When all of a disk is in memory
/// the drive stands still, its light is off, and changing the floppy is what one does at a C64.
/// Without the look, the next SAVE would put the old floppy's directory onto the new one.
/// Nobody changes a floppy in less.
const SAME_DISK_NS: u64 = 2_000_000_000;

/// A disk that is read as it is asked for keeps its drive in the fast way's loop this long
/// after the last block: VICE's drive asks track by track, with the C64's own work in between,
/// and starting the fast way anew costs seconds each time. Then the drive is left at rest, its
/// motor off.
const WARM_NS: u64 = 30_000_000_000;

/// How long what was read of a disk is kept after its file was closed (and only if the disk's
/// BAM is still the same when it is opened again).
const KEEP_NS: u64 = 600_000_000_000;

/// How long a drive is kept after its disk's file was closed, before it is left as it was found.
/// VICE opens a disk four times when it starts a program from it (to look at it, to attach
/// it, twice each): the reading ahead goes on in between, and each new open costs one block
/// instead of a new start.
const LINGER_NS: u64 = 5_000_000_000;

/// How long VICE waits for a block or for the end of the writing before it gets an error. Every
/// piece of work has time limits of its own, far shorter; this is for a worker that died.
const WAIT_NS: u64 = 180_000_000_000;

fn slot_of(device: u8) -> usize {
    (device - *DRIVES.start()) as usize
}

fn device_of_slot(slot: usize) -> u8 {
    *DRIVES.start() + slot as u8
}

fn now() -> u64 {
    crate::time::now_ns()
}

pub struct RealFs;

fn file_name(device: u8) -> String {
    format!("drive{device}.d64")
}

fn device_of(path: &str) -> Option<u8> {
    let n: u8 = path.strip_prefix("drive")?.strip_suffix(".d64")?.parse().ok()?;
    DRIVES.contains(&n).then_some(n)
}

/// How long an answer about a drive is good for: a file browser asks for the folder, then for
/// every file in it, and each question costs the drive a command. A "no" is kept only for a
/// second: the user may just have switched the drive on.
const SEEN_NS: u64 = 4_000_000_000;
const UNSEEN_NS: u64 = 1_000_000_000;

/// When each drive (8 to 11) was asked last, and whether it answered.
static SEEN: Mutex<[Option<(u64, bool)>; 4]> = Mutex::new([None; 4]);

/// Does a drive answer to its number? It must take a command (`blocks::present`): under ATN
/// every drive that is on acknowledges every number (docs/c64-notes.md, "Is a drive there?"),
/// and a TALK to a missing one would hang an XU1541 for good.
fn answers(device: u8) -> bool {
    if iec::claimed(device) {
        return true;
    }
    let slot = slot_of(device);
    let now = crate::time::now_ns();
    let before = SEEN.lock()[slot];
    // While a disk is read the bus is not ours to ask on (the fast way's clock is ATN), and it
    // may be held for seconds: what was seen last must do.
    if iec::any_claimed() {
        return before.is_some_and(|b| b.1);
    }
    if let Some((at, there)) = before
        && now - at < if there { SEEN_NS } else { UNSEEN_NS }
    {
        return there;
    }
    let r = iec::with(|b| blocks::present(b, device));
    let there = r == Some(Ok(true));
    match r {
        Some(Err(e)) => {
            kprintln!("real: drive {device}: asking whether it is there failed: {e:?}");
            iec::log_trace("asking for a drive");
        }
        Some(Ok(_)) if before.map(|b| b.1) != Some(there) => {
            kprintln!("real: drive {device}: {}", if there { "answers" } else { "no answer" });
            crate::logsave::request_drive();
        }
        _ => {}
    }
    SEEN.lock()[slot] = Some((crate::time::now_ns(), there));
    there
}

/// Forgets what is known about the drives and their disks (the adapter came or went; tests that
/// change them). Disks that are open fail from now on.
pub fn forget() {
    *SEEN.lock() = [None; 4];
    let mut link = LINK.lock();
    *link = Link::new();
    FAST_ON.store(false, Ordering::Release);
    for disk in &DISKS {
        let mut g = disk.lock();
        match g.as_mut() {
            Some(d) if d.open => d.given_up = true,
            Some(d) if d.closing => {
                d.closing = false;
                *g = None;
            }
            _ => *g = None,
        }
    }
}

/// What was counted for a disk since it was opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Blocks read the fast way and with `U1`, and the time that took.
    pub fast: u32,
    pub slow: u32,
    pub fast_ns: u64,
    pub slow_ns: u64,
    /// The longest single block.
    pub slowest_ns: u64,
    /// Blocks VICE asked for that were not in memory, and how long it waited for them.
    pub waited_for: u32,
    pub waited_ns: u64,
    /// Blocks written, and the time that took.
    pub written: u32,
    pub write_ns: u64,
    /// Changed blocks that never reached the disk.
    pub lost: u32,
    /// Times the fast way was started, and the time that took.
    pub fast_starts: u32,
    pub fast_start_ns: u64,
    /// Blocks the fast way aimed at and missed by a turn of the disk, and what it aims with now.
    pub missed: u32,
    pub lead: u32,
    /// Nanoseconds from the open until every block was in memory (0: not yet).
    pub complete_ns: u64,
}

/// What is known of the disk in one drive.
struct Disk {
    cache: Vec<Option<Box<[u8; 256]>>>,
    /// Blocks the drive could not read, with its error number.
    unreadable: BTreeMap<usize, u8>,
    /// Blocks changed in memory that are not on the disk yet.
    dirty: BTreeSet<usize>,
    /// Blocks that failed every try on the way. Reading ahead leaves them alone; VICE asking
    /// for one tries again.
    failed: BTreeSet<usize>,
    /// The block VICE waits for, and one it waited for that failed every try.
    demand: Option<usize>,
    refused: Option<usize>,
    /// The track VICE asked for last: reading ahead goes on around it.
    near: u8,
    open: bool,
    /// The file was closed, the drive is still ours ([`LINGER_NS`]).
    closing: bool,
    linger_until: u64,
    writable: bool,
    /// The notch is covered, as far as it was looked at.
    protected: Option<bool>,
    /// Blocks on their way to the disk right now.
    writing: u32,
    /// Blocks nobody asked for are read too: the rest of the track VICE asked for last (its
    /// emulated drive wants all of a track), or with `whole` every block of the disk.
    ahead: bool,
    whole: bool,
    /// Blocks in a row that gave "no sync mark": no disk in the drive?
    nothing_there: u32,
    /// Nothing more is asked of the drive for this disk.
    given_up: bool,
    /// Block 18/0 as it is on the floppy: as read, or as written last.
    on_disk_bam: Option<Box<[u8; 256]>>,
    /// Another floppy was found in the drive ([`SAME_DISK_NS`]): what is in memory is served,
    /// nothing more is read or written.
    changed: bool,
    /// A block could not be written: the drive's error number, or 0 for a failure on the way.
    write_error: Option<u8>,
    opened_at: u64,
    closed_at: u64,
    stats: Stats,
}

impl Disk {
    /// Nothing more is read from the drive or written to it for this disk.
    fn over(&self) -> bool {
        self.given_up || self.changed
    }

    /// Its file is closed, and the drive is kept a little longer.
    fn lingers(&self) -> bool {
        self.closing && !self.given_up && now() < self.linger_until
    }

    fn new() -> Self {
        Disk {
            cache: vec![None; blocks::BLOCKS],
            unreadable: BTreeMap::new(),
            dirty: BTreeSet::new(),
            failed: BTreeSet::new(),
            demand: None,
            refused: None,
            near: BAM.0,
            open: false,
            closing: false,
            linger_until: 0,
            writable: false,
            protected: None,
            writing: 0,
            ahead: false,
            whole: false,
            nothing_there: 0,
            given_up: false,
            on_disk_bam: None,
            changed: false,
            write_error: None,
            opened_at: 0,
            closed_at: 0,
            stats: Stats::default(),
        }
    }

    fn missing(&self) -> usize {
        self.cache.iter().filter(|b| b.is_none()).count()
    }

    /// The blocks of `track` that are to be read: `wanted[sector]`.
    fn wanted(&self, track: u8, also: Option<usize>) -> Vec<bool> {
        (0..blocks::sectors(track))
            .map(|s| blocks::index(track, s).is_some_and(|i| self.cache[i].is_none() && (!self.failed.contains(&i) || also == Some(i))))
            .collect()
    }

    /// The track to read ahead on: the one VICE asked for last, if blocks of it are missing.
    /// With `whole`: the nearest to it that has blocks to read.
    fn track_ahead(&self) -> Option<u8> {
        let missing = |t: &u8| self.wanted(*t, None).contains(&true);
        if self.whole { (1..=blocks::TRACKS).filter(missing).min_by_key(|&t| (t.abs_diff(self.near), t)) } else { Some(self.near).filter(missing) }
    }
}

/// The first block of the directory track: name, ID and which blocks are in use.
const BAM: (u8, u8) = (18, 0);

/// The disks, by drive. Held for moments only.
static DISKS: [Mutex<Option<Disk>>; SLOTS] = [const { Mutex::new(None) }; SLOTS];

/// The serial bus: what the drives were left doing. Held by whoever talks to one.
static LINK: Mutex<Link> = Mutex::new(Link::new());

/// The fast way runs in a drive now.
static FAST_ON: AtomicBool = AtomicBool::new(false);

/// A chain of jobs is at work on another CPU.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Tests: no other CPU, and nothing is read that VICE didn't ask for.
static BACKGROUND: AtomicBool = AtomicBool::new(true);

/// Tests: read and write in the background on another CPU (the default), or only what is asked
/// for, when it is asked for, on the CPU that asks. For disks opened afterwards.
pub fn set_background(on: bool) {
    BACKGROUND.store(on, Ordering::Release);
}

/// The whole disk is read into memory once it is opened, not only the tracks that are asked
/// for. Off unless a test turns it on or `real.ahead` stands on the kernel's command line
/// (owner, 2026-12-29: a drive that reads for a quarter of an hour by itself is no way to use
/// a floppy; ADR 0086).
static WHOLE: AtomicBool = AtomicBool::new(false);

/// Tests: the whole disk is read ahead. For disks opened afterwards.
pub fn set_whole(on: bool) {
    WHOLE.store(on, Ordering::Release);
}

fn whole() -> bool {
    WHOLE.load(Ordering::Acquire) || crate::boot::cmdline_has("real.ahead")
}

/// What was counted for the disk of drive `device` since it was opened.
pub fn stats(device: u8) -> Option<Stats> {
    DISKS[slot_of(device)].lock().as_ref().map(|d| d.stats)
}

/// How many blocks of the disk in drive `device` are in memory.
pub fn in_memory(device: u8) -> usize {
    DISKS[slot_of(device)].lock().as_ref().map_or(0, |d| blocks::BLOCKS - d.missing())
}

/// The file in `/real` that says in a sentence or two how far the disks are: for the menu, and
/// for anybody who looks into the folder.
pub const STATUS: &str = "status.txt";

/// What a user wants to know about the disks in use: how much is in memory, and whether what the
/// C64 wrote is on the floppy.
pub fn status() -> String {
    let mut text = String::new();
    for (slot, disk) in DISKS.iter().enumerate() {
        let g = disk.lock();
        let Some(d) = g.as_ref().filter(|d| d.open || d.closing) else { continue };
        let device = device_of_slot(slot);
        let have = blocks::BLOCKS - d.missing();
        let waiting = d.dirty.len() as u32 + d.writing;
        if d.changed {
            text += &format!("Drive {device}: the floppy in the drive is not the one that was read. Press F11 to use the new one.");
        } else if d.given_up {
            text += &format!("Drive {device} stopped answering. Let go of the floppy, look at the drive, and use it again.");
        } else if have == blocks::BLOCKS {
            text += &format!("Drive {device}: the whole floppy is in memory.");
        } else {
            let reading = d.demand.is_some() || d.ahead && d.track_ahead().is_some();
            let how = if reading {
                ", the drive is reading"
            } else if d.whole {
                ""
            } else {
                "; the rest is read when the C64 asks for it"
            };
            text += &format!("Drive {device}: {have} of {} blocks are in memory{how}.", blocks::BLOCKS);
        }
        let bad = d.unreadable.len() + d.failed.len();
        if bad > 0 {
            text += &format!(" {bad} blocks could not be read.");
        }
        if d.stats.lost > 0 {
            text += &format!(" {} CHANGED BLOCKS DID NOT REACH THE FLOPPY.", d.stats.lost);
        } else if waiting > 0 {
            text += &format!(" {waiting} changed blocks are on their way to the floppy: leave it in.");
        } else if d.writable && !d.changed {
            text += " All the C64 wrote is on the floppy.";
        }
        text.push('\n');
    }
    if text.is_empty() {
        text = "No real floppy is in use.\n".into();
    }
    text
}

/// [`STATUS`], as it was when it was opened.
struct StatusFile(Vec<u8>);

impl File for StatusFile {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let from = (offset as usize).min(self.0.len());
        let n = buf.len().min(self.0.len() - from);
        buf[..n].copy_from_slice(&self.0[from..from + n]);
        Ok(n)
    }
}

/// The CPU that reads the disks: not VICE's, and if there is a choice, not the network's.
fn worker_cpu() -> Option<usize> {
    let online = |i: usize| crate::percpu::cpu(i).is_some_and(|c| c.online.load(Ordering::Relaxed));
    let io = crate::net::io_cpu();
    let n = crate::percpu::count();
    (1..n).rev().filter(|&i| online(i)).find(|&i| i != io).or_else(|| (1..n).rev().find(|&i| online(i)))
}

fn background() -> bool {
    BACKGROUND.load(Ordering::Acquire) && worker_cpu().is_some()
}

/// Wakes the worker if it sleeps.
fn kick() {
    if let Some(cpu) = worker_cpu()
        && !RUNNING.swap(true, Ordering::AcqRel)
    {
        crate::smp::spawn_on(cpu, job);
    }
}

/// One piece of work, then the next as a job of its own: other jobs for this CPU get their turn
/// in between.
fn job() {
    if step() {
        crate::smp::requeue(job);
        return;
    }
    RUNNING.store(false, Ordering::Release);
    // Work that came between the look and the flag.
    if pending() && !RUNNING.swap(true, Ordering::AcqRel) {
        crate::smp::requeue(job);
    }
}

/// What a piece of work is.
enum Task {
    /// Read a block of `track`: `urgent` if VICE waits for that one, any of `wanted` otherwise.
    /// `same`: block 18/0 as this floppy has it.
    Read { slot: usize, track: u8, urgent: Option<u8>, wanted: Vec<bool>, missing: usize, same: Option<Box<[u8; 256]>> },
    /// Write a block; `same`: block 18/0 as this floppy has it.
    Write { slot: usize, block: usize, data: Box<[u8; 256]>, same: Option<Box<[u8; 256]>> },
    /// Nothing to do: leave the drives as they were found.
    Rest,
}

/// Is there a block to read or to write?
fn pending() -> bool {
    matches!(pick(false), Some(Task::Read { .. } | Task::Write { .. })) || DISKS.iter().any(|d| d.lock().as_ref().is_some_and(|d| d.closing))
}

/// The drives whose files are closed are let go: `/dev/iec0` may have them again. With the bus
/// held ([`LINK`]), so that an open does not come in between.
fn let_go() {
    for (slot, disk) in DISKS.iter().enumerate() {
        if let Some(d) = disk.lock().as_mut()
            && core::mem::take(&mut d.closing)
        {
            iec::release(device_of_slot(slot));
        }
    }
}

/// The next piece of work: a block VICE waits for, then blocks to write, then blocks to read
/// ahead. `take`: it will be done (a block to write is no longer waiting for it).
fn pick(take: bool) -> Option<Task> {
    for class in 0..3 {
        for (slot, disk) in DISKS.iter().enumerate() {
            let mut g = disk.lock();
            let Some(d) = g.as_mut().filter(|d| !d.over()) else { continue };
            match class {
                0 => {
                    if d.demand.is_some_and(|i| d.cache[i].is_some()) {
                        d.demand = None;
                    }
                    if let Some(i) = d.demand {
                        let (track, sector) = blocks::place(i)?;
                        return Some(Task::Read { slot, track, urgent: Some(sector), wanted: d.wanted(track, Some(i)), missing: d.missing(), same: d.on_disk_bam.clone() });
                    }
                }
                1 => {
                    if let Some(&block) = d.dirty.iter().next() {
                        let data = d.cache[block].clone()?;
                        if take {
                            d.dirty.remove(&block);
                            d.writing += 1;
                        }
                        return Some(Task::Write { slot, block, data, same: d.on_disk_bam.clone() });
                    }
                }
                _ => {
                    if (d.open || d.lingers())
                        && d.ahead
                        && let Some(track) = d.track_ahead()
                    {
                        return Some(Task::Read { slot, track, urgent: None, wanted: d.wanted(track, None), missing: d.missing(), same: d.on_disk_bam.clone() });
                    }
                }
            }
        }
    }
    Some(Task::Rest)
}

/// What became of a piece of work.
enum Outcome {
    /// A block came: its bytes, and the drive's error number for it (0: none).
    Read { slot: usize, block: usize, data: Box<[u8; 256]>, code: u8, fast: bool, ns: u64 },
    /// A block failed every try.
    ReadFailed { slot: usize, block: usize },
    Written { slot: usize, status: Status, ns: u64 },
    WriteFailed { slot: usize, block: usize },
    /// Nothing was written: the floppy in the drive is not the one that was read. `found`: what
    /// was there instead.
    WrongDisk { slot: usize, found: String },
    /// Nothing was read: the same, found before a block was read.
    Changed { slot: usize, found: String },
    /// Nothing came of it this time; the same work is tried again.
    Again,
    /// Nothing more is asked of this drive.
    GivenUp { slot: usize, block: Option<usize>, why: String },
    Rested,
}

/// What the drives on the bus were left doing.
struct Link {
    /// The drive (by slot) that runs the fast way's loop.
    turbo: Option<(usize, Turbo)>,
    /// Drives whose channel for blocks is open.
    channel: [bool; SLOTS],
    /// Is the fast way for this drive? Not known until it was tried.
    fast: [Option<bool>; SLOTS],
    fast_failures: [u32; SLOTS],
    /// Blocks in a row that failed every try.
    failed_in_a_row: [u32; SLOTS],
    /// A disk was given up: its drive may be anywhere. The bus is reset before the next open.
    reset_first: bool,
    /// Until then the drive stays at its standard commands ([`WRITE_GRACE_NS`]).
    quiet_until: u64,
    /// When a block last came from a drive's disk or went to it ([`SAME_DISK_NS`]).
    contact: [u64; SLOTS],
    /// The last calls to the adapter are wanted in the log, once it is let go: why.
    trace: Option<&'static str>,
    /// For the disk's numbers.
    fast_starts: u32,
    fast_start_ns: u64,
}

impl Link {
    const fn new() -> Self {
        Link {
            turbo: None,
            channel: [false; SLOTS],
            fast: [None; SLOTS],
            fast_failures: [0; SLOTS],
            failed_in_a_row: [0; SLOTS],
            reset_first: false,
            quiet_until: 0,
            contact: [0; SLOTS],
            trace: None,
            fast_starts: 0,
            fast_start_ns: 0,
        }
    }

    /// Ends the fast way's loop: before anything is said to a drive with ATN.
    fn leave_fast(&mut self, b: &mut dyn Bridge) -> core::result::Result<(), BusError> {
        let Some((slot, turbo)) = self.turbo.take() else { return Ok(()) };
        FAST_ON.store(false, Ordering::Release);
        if let Err(e) = turbo.stop(b) {
            kprintln!("real: drive {}: leaving the fast way: {e:?}; the bus is reset", device_of_slot(slot));
            self.trace = Some("leaving the fast way failed");
            b.reset()?;
        }
        Ok(())
    }

    /// The fast way failed on the way: the bus is reset (the drive forgets our programs), and
    /// after [`FAST_TRIES`] failures the rest of the disk comes with `U1`.
    fn fast_failed(&mut self, b: &mut dyn Bridge, slot: usize, what: &str, e: BusError) -> core::result::Result<(), BusError> {
        let device = device_of_slot(slot);
        self.turbo = None;
        FAST_ON.store(false, Ordering::Release);
        self.channel[slot] = false;
        self.fast_failures[slot] += 1;
        let last = self.fast_failures[slot] >= FAST_TRIES;
        kprintln!(
            "real: drive {device}: the fast way: {what}: {e:?}; the bus is reset{}",
            if last { ", and blocks come with the drive's own commands from now on" } else { "" }
        );
        self.trace = Some("the fast way failed");
        if last {
            self.fast[slot] = Some(false);
        }
        b.reset()
    }

    /// Starts the fast way for a drive. `Ok(false)`: it is not for this drive.
    fn enter_fast(&mut self, b: &mut dyn Bridge, slot: usize) -> core::result::Result<bool, BusError> {
        if self.turbo.as_ref().is_some_and(|(s, _)| *s == slot) {
            return Ok(true);
        }
        let device = device_of_slot(slot);
        self.leave_fast(b)?;
        // The programs live in the buffers of the drive's DOS: no channel may hold one.
        if core::mem::take(&mut self.channel[slot]) {
            Blocks { device }.close(b)?;
        }
        let t0 = now();
        match Turbo::start(b, device) {
            Ok(t) => {
                let took = now() - t0;
                self.fast_starts += 1;
                self.fast_start_ns += took;
                if self.fast[slot].is_none() {
                    kprintln!("real: drive {device}: the fast way is on: its programs were sent and checked in {} ms", took / 1_000_000);
                }
                self.fast[slot] = Some(true);
                self.turbo = Some((slot, t));
                FAST_ON.store(true, Ordering::Release);
                Ok(true)
            }
            Err(BusError::Unsupported) => {
                let why = match Turbo::unfit(b, device) {
                    Ok(Some(turbo::Unfit::Adapter)) => "this adapter cannot do it: it needs an XU1541 whose firmware sets single lines and has the s2 transfer".into(),
                    Ok(Some(turbo::Unfit::Drive(magic))) => format!("the drive is no 1541 that is known: ${:02X} ${:02X} at $FF40 of its ROM", magic[0], magic[1]),
                    Ok(Some(turbo::Unfit::Second(other))) => format!("drive {other} is on the cable too, and the fast way needs the bus for one drive"),
                    Ok(None) => "it was refused, and asked again it was not".into(),
                    Err(e) => format!("asking the drive why failed: {e:?}"),
                };
                kprintln!("real: drive {device}: no fast way here ({why}): blocks come with the drive's own commands");
                self.fast[slot] = Some(false);
                Ok(false)
            }
            Err(e) => {
                self.fast_failed(b, slot, "starting it", e)?;
                Ok(false)
            }
        }
    }

    /// The drive's channel for `U1` and `U2`, opened if it isn't.
    fn standard(&mut self, b: &mut dyn Bridge, slot: usize) -> core::result::Result<Status, BusError> {
        self.leave_fast(b)?;
        if self.channel[slot] {
            return Ok(Status { code: 0, track: 0, sector: 0, text: Vec::new() });
        }
        let (_, status) = Blocks::open(b, device_of_slot(slot))?;
        self.channel[slot] = status.ok();
        Ok(status)
    }

    /// One block command with the drive's own commands. A failure on the way (USB, the
    /// adapter, the bus), not one the drive reports, is tried again after the channel was
    /// opened anew: VICE has no way to ask once more, and a block it doesn't get is garbage
    /// to it. So is `70, NO CHANNEL`: the drive was switched off and on, or reset, and lost
    /// the channel. `Err(None)`: this block failed every try. `Err(Some(why))`: the disk is
    /// given up.
    fn command(
        &mut self,
        b: &mut dyn Bridge,
        slot: usize,
        what: &str,
        (t, s): (u8, u8),
        mut f: impl FnMut(&mut dyn Bridge, &Blocks) -> core::result::Result<Status, BusError>,
    ) -> core::result::Result<Status, Option<String>> {
        let device = device_of_slot(slot);
        let disk = Blocks { device };
        for attempt in 1..=TRIES {
            // A channel that can't be opened (no disk, most likely) is a failure on the way
            // too: the drive said nothing about this block.
            let (opened, r) = match self.standard(b, slot) {
                Ok(status) if status.ok() => (true, f(b, &disk)),
                other => (false, other),
            };
            let why = match r {
                Ok(status) if opened && status.code != 70 => {
                    self.failed_in_a_row[slot] = 0;
                    return Ok(status);
                }
                Ok(status) => String::from_utf8_lossy(&status.text).into_owned(),
                Err(BusError::Gone) => return Err(Some("the adapter was pulled out".into())),
                Err(e) => format!("{e:?}"),
            };
            kprintln!("real: drive {device}: {what} block {t}/{s}: {why} (try {attempt} of {TRIES})");
            if self.failed_in_a_row[slot] == 0 && attempt == 1 {
                self.trace = Some("a block failed on the way");
            }
            self.channel[slot] = false;
            match disk.recover(b) {
                Ok(status) if status.ok() => self.channel[slot] = true,
                Ok(status) => kprintln!("real: drive {device}: opening the channel anew: {}", String::from_utf8_lossy(&status.text)),
                // The drive holds the bus and never answers (or the adapter is gone): every
                // further try would take the drive's whole time limit. A drive that is
                // switched off says so at once (`NoDevice`), and trying again is cheap.
                Err(e @ (BusError::Timeout | BusError::Gone)) => {
                    self.trace = Some("the drive doesn't answer any more");
                    return Err(Some(format!("opening the channel anew: {e:?}: the drive doesn't answer any more")));
                }
                Err(e) => kprintln!("real: drive {device}: opening the channel anew: {e:?}"),
            }
        }
        self.trace = Some("a block failed every try");
        self.failed_in_a_row[slot] += 1;
        if self.failed_in_a_row[slot] >= 2 {
            return Err(Some("two blocks in a row failed every try".into()));
        }
        Err(None)
    }

    /// Reads one block of `track`.
    fn read(&mut self, b: &mut dyn Bridge, slot: usize, track: u8, urgent: Option<u8>, wanted: &[bool], missing: usize, same: Option<&[u8; 256]>) -> Outcome {
        let lost = |block, why: Option<String>| match why {
            Some(why) => Outcome::GivenUp { slot, block: Some(block), why },
            None => Outcome::ReadFailed { slot, block },
        };
        let first = urgent.or_else(|| wanted.iter().position(|&w| w).map(|s| s as u8));
        let Some(first) = first else { return Outcome::Again };
        let block_of = |sector| blocks::index(track, sector).unwrap_or(0);
        // After a pause: is it still the floppy the other blocks came from ([`SAME_DISK_NS`])?
        // Blocks of two floppies in one picture of a disk would be garbage that looks right.
        let look = same.filter(|_| now().saturating_sub(self.contact[slot]) > SAME_DISK_NS && (track, first) != BAM);
        let (track, first, urgent) = if look.is_some() { (BAM.0, BAM.1, Some(BAM.1)) } else { (track, first, urgent) };
        let looked = |outcome: Outcome| match (look, outcome) {
            (None, outcome) => outcome,
            (Some(same), Outcome::Read { data, code: 0, .. }) if *data == *same => Outcome::Again,
            (Some(_), Outcome::Read { code: 0, .. }) => Outcome::Changed { slot, found: "its block 18/0 is another".into() },
            (Some(_), Outcome::Read { code, .. }) => Outcome::Changed { slot, found: format!("block 18/0 cannot be read, error {code}") },
            (Some(_), Outcome::ReadFailed { .. }) => Outcome::Changed { slot, found: "block 18/0 cannot be read".into() },
            (Some(_), outcome) => outcome,
        };
        let wanted_bam;
        let wanted = if look.is_some() {
            wanted_bam = vec![false; blocks::sectors(BAM.0) as usize];
            &wanted_bam[..]
        } else {
            wanted
        };
        // The fast way, unless it is not for this drive, or not worth its start: for a few
        // blocks, or for one VICE waits for while blocks are being written.
        let on = self.turbo.as_ref().is_some_and(|(s, _)| *s == slot);
        let want_fast = self.fast[slot] != Some(false) && (on || (missing >= FAST_FROM && !(urgent.is_some() && now() < self.quiet_until)));
        if want_fast {
            match self.enter_fast(b, slot) {
                Ok(true) => {}
                Ok(false) => return Outcome::Again,
                Err(e) => return Outcome::GivenUp { slot, block: None, why: format!("the bus could not be reset: {e:?}") },
            }
            let (_, turbo) = self.turbo.as_mut().unwrap();
            // The block that comes under the head next. Without a place to reckon from (the
            // first block of a track), the one VICE waits for is as good as any.
            let sector = match urgent {
                Some(u) if !turbo.on_track(track) => u,
                _ => turbo.next(b, track, wanted).unwrap_or(first),
            };
            let mut data = Box::new([0u8; 256]);
            let t0 = now();
            return looked(match turbo.read(b, track, sector, &mut data) {
                Ok(0) => {
                    self.failed_in_a_row[slot] = 0;
                    self.contact[slot] = now();
                    Outcome::Read { slot, block: block_of(sector), data, code: 0, fast: true, ns: now() - t0 }
                }
                Ok(job_error) => {
                    self.failed_in_a_row[slot] = 0;
                    Outcome::Read { slot, block: block_of(sector), data: Box::new([0; 256]), code: turbo::error_number(job_error), fast: true, ns: now() - t0 }
                }
                Err(e) => match self.fast_failed(b, slot, &format!("block {track}/{sector}"), e) {
                    Ok(()) => Outcome::Again,
                    Err(e) => Outcome::GivenUp { slot, block: None, why: format!("the bus could not be reset: {e:?}") },
                },
            });
        }
        let mut data = Box::new([0u8; 256]);
        let t0 = now();
        looked(match self.command(b, slot, "reading", (track, first), |b, disk| disk.read(b, track, first, &mut data)) {
            Ok(status) => {
                if status.ok() {
                    self.contact[slot] = now();
                }
                Outcome::Read { slot, block: block_of(first), data, code: if status.ok() { 0 } else { status.code }, fast: false, ns: now() - t0 }
            }
            Err(why) => lost(block_of(first), why),
        })
    }

    /// Writes one block.
    fn write(&mut self, b: &mut dyn Bridge, slot: usize, block: usize, data: &[u8; 256], same: Option<&[u8; 256]>) -> Outcome {
        let Some((t, s)) = blocks::place(block) else { return Outcome::Again };
        let t0 = now();
        // Is it still the floppy that was read ([`SAME_DISK_NS`])?
        if let Some(same) = same
            && now().saturating_sub(self.contact[slot]) > SAME_DISK_NS
        {
            let mut there = Box::new([0u8; 256]);
            let r = self.command(b, slot, "looking at the floppy before it is written to", BAM, |b, disk| disk.read(b, BAM.0, BAM.1, &mut there));
            self.quiet_until = now() + WRITE_GRACE_NS;
            match r {
                Ok(status) if status.ok() && *there == *same => self.contact[slot] = now(),
                Ok(status) if status.ok() => return Outcome::WrongDisk { slot, found: "its block 18/0 is another".into() },
                Ok(status) => return Outcome::WrongDisk { slot, found: String::from_utf8_lossy(&status.text).into_owned() },
                Err(None) => return Outcome::WriteFailed { slot, block },
                Err(Some(why)) => return Outcome::GivenUp { slot, block: Some(block), why },
            }
        }
        // Sending the block again is harmless: `B-P` sets the buffer's pointer back.
        let r = self.command(b, slot, "writing", (t, s), |b, disk| disk.write(b, t, s, data));
        self.quiet_until = now() + WRITE_GRACE_NS;
        if r.as_ref().is_ok_and(|status| status.ok()) {
            self.contact[slot] = now();
        }
        match r {
            Ok(status) => Outcome::Written { slot, status, ns: now() - t0 },
            Err(None) => Outcome::WriteFailed { slot, block },
            Err(Some(why)) => Outcome::GivenUp { slot, block: Some(block), why },
        }
    }

    /// Leaves the drives as they were found: no program of ours running, no channel open.
    fn rest(&mut self, b: &mut dyn Bridge) -> core::result::Result<(), BusError> {
        self.leave_fast(b)?;
        for slot in 0..SLOTS {
            if core::mem::take(&mut self.channel[slot]) {
                Blocks { device: device_of_slot(slot) }.close(b)?;
            }
        }
        Ok(())
    }

    fn at_rest(&self) -> bool {
        self.turbo.is_none() && !self.channel.contains(&true)
    }
}

/// One piece of work on the bus, for whichever disk needs it most. False: there was none.
fn step() -> bool {
    let mut link = LINK.lock();
    let Some(task) = pick(true) else { return false };
    if let Task::Rest = task {
        // A file was closed a moment ago and may be opened again, or blocks were written a
        // moment ago and more may come: the drive is kept as it is.
        let lingers = DISKS.iter().any(|d| d.lock().as_ref().is_some_and(|d| d.lingers()));
        // A disk read as it is asked for: its drive stays in the fast way's loop for the next
        // track ([`WARM_NS`]).
        let warm = link.turbo.as_ref().is_some_and(|(slot, _)| {
            now().saturating_sub(link.contact[*slot]) < WARM_NS && DISKS[*slot].lock().as_ref().is_some_and(|d| d.open && d.ahead && !d.whole && !d.over())
        });
        if lingers || warm || (!link.at_rest() && link.turbo.is_none() && now() < link.quiet_until) {
            drop(link);
            crate::time::busy_wait_us(2000);
            return true;
        }
        if link.at_rest() {
            let_go();
            return false;
        }
    }
    // Reading ahead waits while blocks are being written (see `WRITE_GRACE_NS`).
    if let Task::Read { slot, urgent: None, missing, .. } = &task
        && link.turbo.is_none()
        && link.fast[*slot] != Some(false)
        && *missing >= FAST_FROM
        && now() < link.quiet_until
    {
        drop(link);
        crate::time::busy_wait_us(2000);
        return true;
    }
    let outcome = iec::with(|b| match &task {
        Task::Read { slot, track, urgent, wanted, missing, same } => link.read(b, *slot, *track, *urgent, wanted, *missing, same.as_deref()),
        Task::Write { slot, block, data, same } => link.write(b, *slot, *block, data, same.as_deref()),
        Task::Rest => match link.rest(b) {
            Ok(()) => Outcome::Rested,
            Err(e) => {
                kprintln!("real: leaving the drive as it was found: {e:?}");
                *link = Link::new();
                FAST_ON.store(false, Ordering::Release);
                link.reset_first = true;
                Outcome::Rested
            }
        },
    });
    let lead = link.turbo.as_ref().map(|(slot, t)| (*slot, t.missed, t.lead));
    let (starts, start_ns) = (core::mem::take(&mut link.fast_starts), core::mem::take(&mut link.fast_start_ns));
    let trace = link.trace.take();
    let task_slot = match &task {
        Task::Read { slot, .. } | Task::Write { slot, .. } => Some(*slot),
        Task::Rest => None,
    };
    let outcome = outcome.unwrap_or_else(|| match task_slot {
        Some(slot) => Outcome::GivenUp { slot, block: None, why: "the adapter is gone".into() },
        None => Outcome::Rested,
    });
    match &outcome {
        Outcome::GivenUp { slot, .. } => {
            // Its drive may be anywhere, the fast way's loop included.
            *link = Link::new();
            FAST_ON.store(false, Ordering::Release);
            link.reset_first = true;
            if let Some(d) = DISKS[*slot].lock().as_mut()
                && core::mem::take(&mut d.closing)
            {
                iec::release(device_of_slot(*slot));
            }
        }
        Outcome::Rested => let_go(),
        _ => {}
    }
    drop(link);
    if let Some(why) = trace {
        iec::log_trace(why);
    }
    if let Some(slot) = task_slot
        && let Some(d) = DISKS[slot].lock().as_mut()
    {
        d.stats.fast_starts += starts;
        d.stats.fast_start_ns += start_ns;
        if let Some((s, missed, lead)) = lead
            && s == slot
        {
            d.stats.missed = missed;
            d.stats.lead = lead;
        }
    }
    match outcome {
        Outcome::Read { slot, block, data, code, fast, ns } => {
            let device = device_of_slot(slot);
            let mut g = DISKS[slot].lock();
            let Some(d) = g.as_mut() else { return true };
            let (t, s) = blocks::place(block).unwrap_or((0, 0));
            if fast {
                d.stats.fast += 1;
                d.stats.fast_ns += ns;
            } else {
                d.stats.slow += 1;
                d.stats.slow_ns += ns;
            }
            d.stats.slowest_ns = d.stats.slowest_ns.max(ns);
            if d.stats.fast + d.stats.slow == 1 {
                kprintln!("real: drive {device}: the first block ({t}/{s}) came in {} ms{}", ns / 1_000_000, if fast { ", the fast way" } else { "" });
                crate::logsave::request_drive();
            }
            // "No sync mark" is what every block gives when the disk was taken out. Such a
            // block is kept (as zeros) only if VICE waits for it; two in a row end the reading
            // ahead, which would only fill the memory with them.
            let nothing_there = matches!(code, 21 | 74);
            d.nothing_there = if nothing_there { d.nothing_there + 1 } else { 0 };
            if nothing_there && d.demand != Some(block) {
                d.failed.insert(block);
                if d.nothing_there == 2 && d.ahead {
                    d.ahead = false;
                    kprintln!("real: drive {device}: block {t}/{s}: read error {code}, the second in a row: is the disk still in the drive? Nothing more is read ahead");
                }
                return true;
            }
            if code != 0 {
                kprintln!("real: drive {device}: block {t}/{s}: read error {code}");
                d.unreadable.insert(block, code);
            }
            d.failed.remove(&block);
            // Never over a block VICE changed meanwhile.
            if d.cache[block].is_none() {
                d.cache[block] = Some(data);
            }
            if d.demand == Some(block) {
                d.demand = None;
            }
            if d.missing() == 0 && d.stats.complete_ns == 0 {
                d.stats.complete_ns = (now() - d.opened_at).max(1);
                let st = d.stats;
                let each = |ns: u64, n: u32| if n == 0 { 0 } else { ns / n as u64 / 1_000_000 };
                kprintln!(
                    "real: drive {device}: the whole disk is in memory, {} s after it was opened: {} blocks the fast way ({} ms each), {} with U1 ({} ms each), slowest {} ms; VICE waited for {} blocks, {} ms in all",
                    st.complete_ns / 1_000_000_000,
                    st.fast,
                    each(st.fast_ns, st.fast),
                    st.slow,
                    each(st.slow_ns, st.slow),
                    st.slowest_ns / 1_000_000,
                    st.waited_for,
                    st.waited_ns / 1_000_000
                );
                crate::logsave::request_drive();
            }
        }
        Outcome::ReadFailed { slot, block } => {
            if let Some(d) = DISKS[slot].lock().as_mut() {
                d.failed.insert(block);
                if d.demand == Some(block) {
                    d.demand = None;
                    d.refused = Some(block);
                }
            }
        }
        Outcome::Written { slot, status, ns } => {
            let device = device_of_slot(slot);
            if let Some(d) = DISKS[slot].lock().as_mut() {
                d.writing = d.writing.saturating_sub(1);
                d.stats.write_ns += ns;
                if status.ok() {
                    d.stats.written += 1;
                    if let Task::Write { block, data, .. } = &task
                        && blocks::index(BAM.0, BAM.1) == Some(*block)
                    {
                        d.on_disk_bam = Some(data.clone());
                    }
                } else {
                    kprintln!("real: drive {device}: a block was not written: {}", String::from_utf8_lossy(&status.text));
                    d.stats.lost += 1;
                    d.write_error = Some(status.code);
                    // The notch was covered after the disk was opened, or it is another disk.
                    if status.code == 26 {
                        d.writable = false;
                    }
                }
            }
        }
        Outcome::WriteFailed { slot, block } => {
            if let Some(d) = DISKS[slot].lock().as_mut() {
                d.writing = d.writing.saturating_sub(1);
                d.dirty.insert(block);
            }
        }
        Outcome::WrongDisk { slot, found } => {
            let device = device_of_slot(slot);
            if let Some(d) = DISKS[slot].lock().as_mut() {
                d.changed = true;
                d.ahead = false;
                d.demand = None;
                // The block that was to be written, and all that wait behind it.
                let lost = d.dirty.len() as u32 + 1;
                d.stats.lost += lost;
                d.dirty.clear();
                d.writing = 0;
                d.write_error = Some(0);
                kprintln!(
                    "real: drive {device}: THE FLOPPY IN THE DRIVE IS NOT THE ONE THAT WAS READ ({found}). Nothing is written to it; {lost} changed blocks are NOT on any floppy. Let go of it and use it anew"
                );
            }
            crate::logsave::request_drive();
        }
        Outcome::Changed { slot, found } => {
            let device = device_of_slot(slot);
            if let Some(d) = DISKS[slot].lock().as_mut() {
                d.changed = true;
                d.ahead = false;
                d.demand = None;
                let lost = d.dirty.len() as u32;
                d.stats.lost += lost;
                d.dirty.clear();
                if lost > 0 {
                    d.write_error = Some(0);
                }
                kprintln!(
                    "real: drive {device}: the floppy in the drive is not the one whose blocks are in memory ({found}). Nothing more is read from it or written to it{}. Let go of it and use it anew",
                    if lost > 0 { format!("; {lost} CHANGED BLOCKS ARE NOT ON ANY FLOPPY") } else { String::new() }
                );
            }
            crate::logsave::request_drive();
        }
        Outcome::GivenUp { slot, block, why } => {
            let device = device_of_slot(slot);
            if let Some(d) = DISKS[slot].lock().as_mut() {
                d.given_up = true;
                // What was not written is lost; the block that was being written too.
                let lost = d.dirty.len() as u32 + matches!(task, Task::Write { .. }) as u32;
                d.stats.lost += lost;
                d.dirty.clear();
                d.writing = 0;
                if lost > 0 {
                    d.write_error = Some(0);
                }
                if let Some(block) = block
                    && d.demand == Some(block)
                {
                    d.demand = None;
                }
                kprintln!(
                    "real: drive {device}: {why}: this disk is given up, all its blocks fail at once now{}. Let go of it, look at the drive, and take it again. If the adapter no longer answers, pull its plug and put it in again; if the drive doesn't, switch it off and on",
                    if lost > 0 { format!("; {lost} changed blocks did NOT reach the disk") } else { String::new() }
                );
            }
            iec::log_trace("a disk was given up");
        }
        Outcome::Again => {}
        Outcome::Rested => return false,
    }
    true
}

/// Waits until `ready` has an answer about the disk in `slot`: the worker is woken and waited
/// for, or (without one) the work is done here.
fn until<R>(slot: usize, mut ready: impl FnMut(&mut Disk) -> Option<R>) -> Result<R> {
    let t0 = now();
    let mut idle = 0;
    let mut polled = t0;
    loop {
        {
            let mut g = DISKS[slot].lock();
            let d = g.as_mut().ok_or(Error::Io)?;
            if let Some(r) = ready(d) {
                return Ok(r);
            }
        }
        if background() {
            kick();
            crate::time::busy_wait_us(100);
            // VICE may wait here for a while; the log is saved meanwhile (this is its CPU).
            if now() - polled > 50_000_000 && crate::percpu::current().index == 0 {
                polled = now();
                crate::logsave::poll();
            }
        } else if step() {
            idle = 0;
        } else {
            // Nothing was to do, and yet the answer is not there.
            idle += 1;
            if idle > 2 {
                return Err(Error::Io);
            }
        }
        if now() - t0 > WAIT_NS {
            kprintln!("real: drive {}: waited {} s for the drive: giving up", device_of_slot(slot), WAIT_NS / 1_000_000_000);
            return Err(Error::Io);
        }
    }
}

/// Block `i` of the disk in `slot`, waited for if it is not in memory.
fn block(slot: usize, i: usize) -> Result<[u8; 256]> {
    let mut waited: Option<u64> = None;
    let r = until(slot, |d| {
        if let Some(b) = &d.cache[i] {
            return Some(Ok(**b));
        }
        if d.over() {
            return Some(Err(Error::Io));
        }
        if d.refused == Some(i) {
            d.refused = None;
            return Some(Err(Error::Io));
        }
        waited.get_or_insert_with(now);
        d.demand = Some(i);
        d.near = blocks::place(i).map_or(d.near, |p| p.0);
        None
    });
    if let Some(since) = waited
        && let Some(d) = DISKS[slot].lock().as_mut()
    {
        d.stats.waited_for += 1;
        d.stats.waited_ns += now() - since;
    }
    r?
}

impl FileSystem for RealFs {
    fn kind(&self) -> &'static str {
        "real drives"
    }

    fn metadata(&self, path: &str) -> Result<Metadata> {
        if path.is_empty() {
            return Ok(Metadata { kind: Kind::Dir, size: 0 });
        }
        if path == STATUS {
            return Ok(Metadata { kind: Kind::File, size: status().len() as u64 });
        }
        match device_of(path) {
            Some(d) if answers(d) => Ok(Metadata { kind: Kind::File, size: D64_SIZE }),
            _ => Err(Error::NotFound),
        }
    }

    fn read_dir(&self, path: &str) -> Result<Vec<DirEntry>> {
        if !path.is_empty() {
            return Err(Error::NotFound);
        }
        let mut entries: Vec<DirEntry> = DRIVES.filter(|&d| answers(d)).map(|d| DirEntry { name: file_name(d), kind: Kind::File, size: D64_SIZE }).collect();
        entries.push(DirEntry { name: STATUS.into(), kind: Kind::File, size: status().len() as u64 });
        Ok(entries)
    }

    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
        if path == STATUS {
            return match mode {
                OpenMode::Read => Ok(Box::new(StatusFile(status().into_bytes()))),
                OpenMode::Write { .. } => Err(Error::ReadOnly),
            };
        }
        let device = device_of(path).ok_or(Error::NotFound)?;
        let slot = slot_of(device);
        if let OpenMode::Write { truncate: true, .. } = mode {
            return Err(Error::ReadOnly);
        }
        let writable = matches!(mode, OpenMode::Write { .. });
        // The bus is ours until the disk is known: the worker, at work for another drive,
        // finishes its block first.
        let mut link = LINK.lock();
        // A drive still kept from the last close is taken over; any other must be free.
        let kept_drive = DISKS[slot].lock().as_mut().is_some_and(|d| !d.open && core::mem::take(&mut d.closing));
        if !kept_drive && !iec::claim(device) {
            return Err(Error::Busy);
        }
        // What the C64 had open on the drive itself (`/dev/iec0`) is no longer true.
        iec::forget_direct();
        // Every way out without a disk: the drive is let go.
        let refuse = |link: spin::MutexGuard<Link>, e: Error| {
            let rest = iec::with(|b| {
                let mut link = link;
                link.rest(b).is_ok() || {
                    *link = Link::new();
                    link.reset_first = true;
                    false
                }
            });
            if rest != Some(true) {
                FAST_ON.store(false, Ordering::Release);
            }
            iec::release(device);
            Err(e)
        };
        let bam_at = blocks::index(BAM.0, BAM.1).unwrap();
        let t0 = now();
        let mut bam = Box::new([0u8; 256]);
        // The drive is as the last close left it, the fast way's loop still running perhaps:
        // the BAM comes that way, and what is known of the notch still holds.
        let mut have_bam = false;
        let protected = DISKS[slot].lock().as_ref().and_then(|d| d.protected);
        if kept_drive && protected.is_some() {
            let channel = link.channel[slot];
            let turbo = link.turbo.as_mut().filter(|(s, _)| *s == slot);
            let asked = iec::with(|b| match turbo {
                Some((_, turbo)) => turbo.read(b, BAM.0, BAM.1, &mut bam).map(|job_error| job_error == 0),
                None if channel => Ok(Blocks { device }.read(b, BAM.0, BAM.1, &mut bam).is_ok_and(|status| status.ok())),
                None => Ok(false),
            });
            have_bam = match asked {
                Some(Ok(there)) => there,
                Some(Err(e)) => {
                    // The loop in the drive did not answer as it must. Nothing more is said to
                    // it that way (the adapter waits for such a drive without a time limit):
                    // the bus is reset below.
                    kprintln!("real: drive {device}: the fast way: the BAM: {e:?}; the bus is reset");
                    link.turbo = None;
                    FAST_ON.store(false, Ordering::Release);
                    link.reset_first = true;
                    false
                }
                None => false,
            };
        }
        let protected = if have_bam {
            protected.unwrap_or(false)
        } else {
            // From the start: the bus, the notch, the channel for blocks, the BAM.
            let ready = iec::with(|b| {
                if core::mem::take(&mut link.reset_first) {
                    *link = Link::new();
                    FAST_ON.store(false, Ordering::Release);
                    b.reset()?;
                }
                link.leave_fast(b)
            });
            if !matches!(ready, Some(Ok(()))) {
                kprintln!("real: drive {device}: the bus is not ready: {ready:?}");
                link.reset_first = true;
                iec::log_trace("the bus is not ready for a disk");
                return refuse(link, Error::NotFound);
            }
            link.fast[slot] = None;
            link.fast_failures[slot] = 0;
            link.failed_in_a_row[slot] = 0;
            link.channel[slot] = false;
            let Some(protected) = tried("the write-protect notch", device, |b| blocks::write_protected(b, device)) else {
                return refuse(link, Error::NotFound);
            };
            // Opening the channel makes the drive look at the disk, and its message says
            // whether one is there. Then the BAM, which tells this disk from another.
            let disk = Blocks { device };
            let opened = tried("opening the channel for blocks", device, |b| {
                let (_, status) = Blocks::open(b, device)?;
                if !status.ok() {
                    return Ok(status);
                }
                disk.read(b, BAM.0, BAM.1, &mut bam)
            });
            match opened {
                Some(status) if status.ok() => {}
                r => {
                    if let Some(status) = r {
                        kprintln!("real: drive {device}: {}", String::from_utf8_lossy(&status.text));
                    }
                    link.channel[slot] = true;
                    return refuse(link, Error::NotFound);
                }
            }
            link.channel[slot] = true;
            protected
        };
        let mut g = DISKS[slot].lock();
        let kept = g.take().filter(|d| {
            !d.open
                && !d.over()
                && d.dirty.is_empty()
                && d.writing == 0
                && now() - d.closed_at < KEEP_NS
                && !d.unreadable.contains_key(&bam_at)
                && d.cache[bam_at].as_deref() == Some(&*bam)
        });
        let same = kept.is_some();
        let mut d = kept.unwrap_or_else(Disk::new);
        d.on_disk_bam = Some(bam.clone());
        link.contact[slot] = now();
        let had = blocks::BLOCKS - d.missing();
        d.open = true;
        d.closing = false;
        d.writable = writable;
        d.protected = Some(protected);
        d.ahead = background();
        d.whole = whole();
        d.demand = None;
        d.refused = None;
        d.write_error = None;
        d.failed.clear();
        d.nothing_there = 0;
        d.near = BAM.0;
        d.opened_at = t0;
        d.stats = Stats::default();
        if !same {
            d.cache[bam_at] = Some(bam);
        } else {
            // Blocks that gave an error get another try.
            for (i, _) in core::mem::take(&mut d.unreadable) {
                d.cache[i] = None;
            }
            if d.missing() == 0 {
                d.stats.complete_ns = 1;
            }
        }
        if writable && protected {
            kprintln!("real: drive {device}: the disk is write-protected");
            // The drive is kept as it is: VICE opens the disk again at once, to read.
            d.open = false;
            d.closed_at = now();
            d.closing = background();
            d.linger_until = now() + LINGER_NS;
            *g = Some(d);
            drop(g);
            if background() {
                drop(link);
                kick();
                return Err(Error::ReadOnly);
            }
            return refuse(link, Error::ReadOnly);
        }
        *g = Some(d);
        drop(g);
        drop(link);
        kprintln!(
            "real: drive {device}: disk opened{} in {} ms{}",
            if writable { "" } else { " to read" },
            (now() - t0) / 1_000_000,
            if same { format!(": the same disk as before, {had} of its blocks are still in memory") } else { String::new() }
        );
        crate::logsave::request_drive();
        if background() {
            kick();
        }
        Ok(Box::new(D64 { device, slot }))
    }
}

/// Something asked of the drive before its disk is open, tried again when the way to it
/// fails. `None`: it failed every time (logged, with the last calls to the adapter).
fn tried<T>(what: &str, device: u8, mut f: impl FnMut(&mut dyn iecbridge::Bridge) -> core::result::Result<T, iecbridge::Error>) -> Option<T> {
    for attempt in 1..=TRIES {
        match iec::with(&mut f)? {
            Ok(v) => return Some(v),
            Err(e) => {
                kprintln!("real: drive {device}: {what}: {e:?} (try {attempt} of {TRIES})");
                if e == iecbridge::Error::Gone {
                    return None;
                }
                // A time limit took 25 s already, and the bus was reset: trying again would
                // only make the user wait longer for the same answer.
                if e == iecbridge::Error::Timeout {
                    break;
                }
                // End whatever the bus was in the middle of.
                let _ = iec::with(|b| b.untalk().and_then(|()| b.unlisten()));
            }
        }
    }
    iec::log_trace(what);
    None
}

/// The open file: all it knows is which drive.
struct D64 {
    device: u8,
    slot: usize,
}

impl File for D64 {
    fn size(&self) -> u64 {
        D64_SIZE
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let end = (offset + buf.len() as u64).min(D64_SIZE);
        let mut at = offset;
        while at < end {
            let i = (at / 256) as usize;
            // A short read rather than a wait for a block nobody asked for: stdio fills its
            // buffer of 1 KB behind every block VICE reads.
            if at > offset && DISKS[self.slot].lock().as_ref().is_none_or(|d| d.cache[i].is_none()) {
                break;
            }
            let within = (at % 256) as usize;
            let n = ((end - at) as usize).min(256 - within);
            let block = block(self.slot, i)?;
            let to = (at - offset) as usize;
            buf[to..to + n].copy_from_slice(&block[within..within + n]);
            at += n as u64;
        }
        Ok((at.max(offset) - offset) as usize)
    }

    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<usize> {
        let slot = self.slot;
        let state = |f: &dyn Fn(&mut Disk) -> Result<()>| DISKS[slot].lock().as_mut().map_or(Err(Error::Io), f);
        state(&|d| if d.writable { Ok(()) } else { Err(Error::ReadOnly) })?;
        if offset + data.len() as u64 > D64_SIZE {
            return Err(Error::NoSpace);
        }
        let mut at = offset;
        let end = offset + data.len() as u64;
        let mut changed = false;
        while at < end {
            let i = (at / 256) as usize;
            let within = (at % 256) as usize;
            let n = ((end - at) as usize).min(256 - within);
            let from = (at - offset) as usize;
            let old = block(self.slot, i)?;
            let mut new = old;
            new[within..within + n].copy_from_slice(&data[from..from + n]);
            at += n as u64;
            if new == old {
                continue;
            }
            let (t, s) = blocks::place(i).ok_or(Error::Io)?;
            let mut g = DISKS[self.slot].lock();
            let d = g.as_mut().ok_or(Error::Io)?;
            if d.over() {
                return Err(Error::Io);
            }
            if let Some(code) = d.unreadable.get(&i) {
                kprintln!("real: drive {}: block {t}/{s} not written: it gave error {code} when read", self.device);
                continue;
            }
            d.cache[i] = Some(Box::new(new));
            d.dirty.insert(i);
            changed = true;
        }
        if changed {
            if background() {
                kick();
            } else {
                self.sync()?;
            }
        }
        // A block written earlier that the drive refused: VICE hears of it now.
        state(&|d| match d.write_error.take() {
            None => Ok(()),
            Some(26) => Err(Error::ReadOnly),
            Some(_) => Err(Error::Io),
        })?;
        Ok(data.len())
    }

    /// Waits until every changed block is on the disk.
    fn sync(&mut self) -> Result<()> {
        until(self.slot, |d| ((d.dirty.is_empty() && d.writing == 0) || d.over()).then_some(()))?;
        let lost = DISKS[self.slot].lock().as_ref().is_none_or(|d| d.over() && d.stats.lost > 0);
        if lost { Err(Error::Io) } else { Ok(()) }
    }
}

impl Drop for D64 {
    fn drop(&mut self) {
        let device = self.device;
        // Every changed block first, then nothing more for this disk.
        let _ = self.sync();
        let keep = background();
        let (stats, given_up, had) = {
            let mut g = DISKS[self.slot].lock();
            match g.as_mut() {
                Some(d) => {
                    d.open = false;
                    d.demand = None;
                    d.closed_at = now();
                    // The drive is kept for a moment: the worker lets it go ([`LINGER_NS`]).
                    d.closing = keep && !d.given_up;
                    d.linger_until = now() + LINGER_NS;
                    (d.stats, d.given_up, blocks::BLOCKS - d.missing())
                }
                None => (Stats::default(), true, 0),
            }
        };
        if keep && !given_up {
            kick();
        } else {
            // The drive is left as it was found, here and now. A disk given up is not asked
            // anything: its drive doesn't answer, each call would wait for a time limit, and
            // the next open resets the bus.
            if !given_up {
                let mut link = LINK.lock();
                let r = iec::with(|b| link.rest(b));
                if !matches!(r, Some(Ok(()))) {
                    kprintln!("real: drive {device}: leaving the drive as it was found: {r:?}");
                    *link = Link::new();
                    FAST_ON.store(false, Ordering::Release);
                    link.reset_first = true;
                }
            }
            iec::release(device);
        }
        let ms = |ns: u64| ns / 1_000_000;
        let each = |ns: u64, n: u32| if n == 0 { 0 } else { ns / n as u64 / 1_000_000 };
        kprintln!(
            "real: drive {device}: disk closed with {had} of its {} blocks in memory; read: {} the fast way in {} ms ({} ms each), {} with U1 in {} ms ({} ms each), slowest {} ms; VICE waited for {} blocks, {} ms in all; {} written in {} ms ({} ms each){}",
            blocks::BLOCKS,
            stats.fast,
            ms(stats.fast_ns),
            each(stats.fast_ns, stats.fast),
            stats.slow,
            ms(stats.slow_ns),
            each(stats.slow_ns, stats.slow),
            ms(stats.slowest_ns),
            stats.waited_for,
            ms(stats.waited_ns),
            stats.written,
            ms(stats.write_ns),
            each(stats.write_ns, stats.written),
            if stats.lost > 0 { format!("; {} CHANGED BLOCKS DID NOT REACH THE DISK", stats.lost) } else { String::new() }
        );
        if stats.fast_starts > 0 {
            kprintln!(
                "real: drive {device}: the fast way was started {} times ({} ms each); {} blocks were missed by a turn, its aim is {} blocks ahead now",
                stats.fast_starts,
                each(stats.fast_start_ns, stats.fast_starts),
                stats.missed,
                stats.lead
            );
        }
        let report = iec::report();
        if !report.is_empty() {
            kprintln!("iec.stats: {report}");
        }
        crate::logsave::request_drive();
    }
}
