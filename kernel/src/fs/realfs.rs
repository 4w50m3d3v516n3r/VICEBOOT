//! `/real`: the disk in a real drive, as a D64 file (Phase 11.1f, ADR 0084).
//!
//! `/real/drive8.d64` is the floppy in drive 8 of the bus behind the USB adapter
//! (`usb/iec.rs`). VICE attaches it like any disk image, and its emulated 1541 runs
//! the DOS and every fast loader against it; only the blocks come from the real disk.
//!
//! - **Reading** a part of the file reads its blocks with the drive's `U1` command
//!   (`iecbridge::blocks`), once: they stay in memory while the file is open. A new
//!   open starts empty, so a floppy changed in between is read afresh. A read fetches
//!   the block it starts in, and goes on only through blocks already read: the rest
//!   comes as a short read. stdio reads 1 KB behind each block VICE asks for, which
//!   would cost up to four drive commands for blocks nobody needs.
//! - **Writing** compares each block with what was read and sends only those that
//!   changed (`B-P` + `U2`). VICE writes whole tracks back after its drive wrote to one;
//!   most of their blocks are unchanged.
//! - A block the drive could not read (errors 20 to 29) reads as zeros and is never
//!   written back: VICE has only zeros for it, and writing them would destroy what is
//!   on the disk.
//!
//! - A disk whose write-protect notch is covered can't be opened for writing (the drive's
//!   sense bit, `$1C00` bit 4, read with `M-R`). VICE then opens it read-only and its
//!   emulated drive answers `26,WRITE PROTECT ON`, as the real one would.
//!
//! While a drive's disk is open here, `/dev/iec0` refuses that drive (EBUSY): two
//! users of one drive would mix their channels.
//!
//! **When the way to the drive fails** (USB, the adapter, the bus; not a message of the
//! drive), the block is tried again after the channel was opened anew
//! (`Blocks::recover`). VICE cannot ask twice. A disk on which two blocks in a row fail
//! every try, or whose drive runs into a time limit when the channel is opened anew, is given up:
//! all its blocks then fail at once, where each would otherwise stop the C64 for half a
//! minute. The log gets the last calls to the adapter
//! (`iec::log_trace`).

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use iecbridge::blocks::{self, Blocks, D64_SIZE, Status};
use spin::Mutex;

use super::{DirEntry, Error, File, FileSystem, Kind, Metadata, OpenMode, Result};
use crate::kprintln;
use crate::usb::iec;

/// Tries for a block that fails on the way.
const TRIES: u32 = 3;

/// Drive numbers looked at.
const DRIVES: core::ops::RangeInclusive<u8> = 8..=11;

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
    let slot = (device - *DRIVES.start()) as usize;
    let now = crate::time::now_ns();
    let before = SEEN.lock()[slot];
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

/// Forgets what is known about the drives (tests that change them).
pub fn forget() {
    *SEEN.lock() = [None; 4];
}

impl FileSystem for RealFs {
    fn kind(&self) -> &'static str {
        "real drives"
    }

    fn metadata(&self, path: &str) -> Result<Metadata> {
        if path.is_empty() {
            return Ok(Metadata { kind: Kind::Dir, size: 0 });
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
        Ok(DRIVES.filter(|&d| answers(d)).map(|d| DirEntry { name: file_name(d), kind: Kind::File, size: D64_SIZE }).collect())
    }

    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
        let device = device_of(path).ok_or(Error::NotFound)?;
        if let OpenMode::Write { truncate: true, .. } = mode {
            return Err(Error::ReadOnly);
        }
        if !iec::claim(device) {
            return Err(Error::Busy);
        }
        let writable = matches!(mode, OpenMode::Write { .. });
        if writable {
            match tried("the write-protect notch", device, |b| blocks::write_protected(b, device)) {
                Some(false) => {}
                r => {
                    iec::release(device);
                    if r.is_none() {
                        return Err(Error::NotFound);
                    }
                    kprintln!("real: drive {device}: the disk is write-protected");
                    return Err(Error::ReadOnly);
                }
            }
        }
        let blocks = match tried("opening the channel for blocks", device, |b| Blocks::open(b, device)) {
            Some((blocks, status)) if status.ok() => blocks,
            r => {
                iec::release(device);
                if let Some((blocks, status)) = r {
                    kprintln!("real: drive {device}: {}", String::from_utf8_lossy(&status.text));
                    let _ = iec::with(|b| blocks.close(b));
                }
                return Err(Error::NotFound);
            }
        };
        kprintln!("real: drive {device}: disk opened{}", if writable { "" } else { " to read" });
        crate::logsave::request_drive();
        Ok(Box::new(D64 {
            device,
            blocks: Some(blocks),
            cache: vec![None; blocks::BLOCKS],
            unreadable: BTreeMap::new(),
            writable,
            failed_in_a_row: 0,
            given_up: false,
            reads: 0,
            writes: 0,
            read_ns: 0,
            write_ns: 0,
            slowest_read_ns: 0,
        }))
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

struct D64 {
    device: u8,
    blocks: Option<Blocks>,
    cache: Vec<Option<Box<[u8; 256]>>>,
    /// Blocks the drive could not read, with its error number.
    unreadable: BTreeMap<usize, u8>,
    writable: bool,
    /// Blocks in a row that failed every try, and whether the disk was given up for it.
    failed_in_a_row: u32,
    given_up: bool,
    reads: u32,
    writes: u32,
    /// Time spent reading and writing blocks, and the longest single block read (ns): the owner's
    /// measurement on real hardware (Phase 11.1f step f).
    read_ns: u64,
    write_ns: u64,
    slowest_read_ns: u64,
}

impl D64 {
    /// One block command with the drive. A failure on the way (USB, the adapter, the bus), not
    /// one the drive reports, is tried again after the channel was opened anew: VICE has no
    /// way to ask once more, and a block it doesn't get is garbage to it. So is `70, NO
    /// CHANNEL`: the drive was switched off and on, or reset, and lost the channel.
    fn command(&mut self, what: &str, t: u8, s: u8, mut f: impl FnMut(&mut dyn iecbridge::Bridge, &Blocks) -> core::result::Result<Status, iecbridge::Error>) -> Result<Status> {
        if self.given_up || self.blocks.is_none() {
            return Err(Error::Io);
        }
        let disk = Blocks { device: self.device };
        for attempt in 1..=TRIES {
            let why = match iec::with(|b| f(b, &disk)).ok_or(Error::Io)? {
                Ok(status) if status.code != 70 => {
                    self.failed_in_a_row = 0;
                    return Ok(status);
                }
                Ok(status) => String::from_utf8_lossy(&status.text).into_owned(),
                Err(iecbridge::Error::Gone) => {
                    kprintln!("real: drive {}: the adapter was pulled out", self.device);
                    self.given_up = true;
                    return Err(Error::Io);
                }
                Err(e) => format!("{e:?}"),
            };
            kprintln!("real: drive {}: {what} block {t}/{s}: {why} (try {attempt} of {TRIES})", self.device);
            if self.failed_in_a_row == 0 && attempt == 1 {
                iec::log_trace("a block failed on the way");
            }
            match iec::with(|b| disk.recover(b)) {
                Some(Ok(status)) if status.ok() => {}
                Some(Ok(status)) => kprintln!("real: drive {}: opening the channel anew: {}", self.device, String::from_utf8_lossy(&status.text)),
                // The drive holds the bus and never answers (or the adapter is gone): every
                // further try would stop the C64 for the drive's whole time limit. A drive that
                // is switched off says so at once (`NoDevice`), and trying again is cheap.
                Some(Err(e @ (iecbridge::Error::Timeout | iecbridge::Error::Gone))) => {
                    kprintln!(
                        "real: drive {}: opening the channel anew: {e:?}: the drive doesn't answer any more. This disk is given up, all its blocks fail at once now. Detach it, look at the drive, attach it again",
                        self.device
                    );
                    self.given_up = true;
                    iec::log_trace("the drive doesn't answer any more");
                    return Err(Error::Io);
                }
                Some(Err(e)) => kprintln!("real: drive {}: opening the channel anew: {e:?}", self.device),
                None => {}
            }
        }
        self.failed_in_a_row += 1;
        if self.failed_in_a_row >= 2 {
            self.given_up = true;
            kprintln!(
                "real: drive {}: two blocks in a row failed every try: this disk is given up, all its blocks fail at once now. Detach it, look at the drive, attach it again",
                self.device
            );
        }
        iec::log_trace("a block failed every try");
        Err(Error::Io)
    }

    /// Block `i`, read from the drive the first time.
    fn block(&mut self, i: usize) -> Result<&[u8; 256]> {
        if self.cache[i].is_none() {
            let (t, s) = blocks::place(i).ok_or(Error::Io)?;
            let mut buf = Box::new([0u8; 256]);
            let t0 = crate::time::now_ns();
            let r = self.command("reading", t, s, |b, disk| disk.read(b, t, s, &mut buf));
            let took = crate::time::now_ns() - t0;
            self.read_ns += took;
            self.slowest_read_ns = self.slowest_read_ns.max(took);
            let status = r?;
            self.reads += 1;
            if self.reads == 1 {
                kprintln!("real: drive {}: the first block ({t}/{s}) came in {} ms", self.device, took / 1_000_000);
                crate::logsave::request_drive();
            }
            if !status.ok() {
                kprintln!("real: drive {}: block {t}/{s}: {}", self.device, String::from_utf8_lossy(&status.text));
                self.unreadable.insert(i, status.code);
            }
            self.cache[i] = Some(buf);
        }
        Ok(self.cache[i].as_ref().unwrap())
    }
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
            // A short read rather than a block nobody asked for: stdio fills its buffer of 1 KB
            // behind every block VICE reads, and each block costs a drive command.
            if at > offset && self.cache[i].is_none() {
                break;
            }
            let within = (at % 256) as usize;
            let n = ((end - at) as usize).min(256 - within);
            let block = self.block(i)?;
            let to = (at - offset) as usize;
            buf[to..to + n].copy_from_slice(&block[within..within + n]);
            at += n as u64;
        }
        Ok((at.max(offset) - offset) as usize)
    }

    fn write_at(&mut self, offset: u64, data: &[u8]) -> Result<usize> {
        if !self.writable {
            return Err(Error::ReadOnly);
        }
        if offset + data.len() as u64 > D64_SIZE {
            return Err(Error::NoSpace);
        }
        let mut at = offset;
        let end = offset + data.len() as u64;
        while at < end {
            let i = (at / 256) as usize;
            let within = (at % 256) as usize;
            let n = ((end - at) as usize).min(256 - within);
            let from = (at - offset) as usize;
            let mut new = *self.block(i)?;
            new[within..within + n].copy_from_slice(&data[from..from + n]);
            at += n as u64;
            if new == *self.block(i)? {
                continue;
            }
            let (t, s) = blocks::place(i).ok_or(Error::Io)?;
            if let Some(code) = self.unreadable.get(&i) {
                kprintln!("real: drive {}: block {t}/{s} not written: it gave error {code} when read", self.device);
                continue;
            }
            let t0 = crate::time::now_ns();
            // Sending the block again is harmless: `B-P` sets the buffer's pointer back.
            let r = self.command("writing", t, s, |b, disk| disk.write(b, t, s, &new));
            self.write_ns += crate::time::now_ns() - t0;
            let status = r?;
            self.writes += 1;
            if !status.ok() {
                kprintln!("real: drive {}: writing block {t}/{s}: {}", self.device, String::from_utf8_lossy(&status.text));
                return Err(if status.code == 26 { Error::ReadOnly } else { Error::Io });
            }
            self.cache[i] = Some(Box::new(new));
        }
        Ok(data.len())
    }
}

impl Drop for D64 {
    fn drop(&mut self) {
        // A disk given up is not closed: its drive doesn't answer, each call would wait for a
        // time limit, and the next open closes all of the drive's channels anyway.
        if let Some(blocks) = self.blocks.take()
            && !self.given_up
        {
            let _ = iec::with(|b| blocks.close(b));
        }
        iec::release(self.device);
        let ms = |ns: u64| ns / 1_000_000;
        let each = |ns: u64, n: u32| if n == 0 { 0 } else { ns / n as u64 / 1_000_000 };
        kprintln!(
            "real: drive {}: disk closed; {} blocks read in {} ms ({} ms each, slowest {} ms), {} written in {} ms ({} ms each)",
            self.device,
            self.reads,
            ms(self.read_ns),
            each(self.read_ns, self.reads),
            ms(self.slowest_read_ns),
            self.writes,
            ms(self.write_ns),
            each(self.write_ns, self.writes)
        );
        let report = iec::report();
        if !report.is_empty() {
            kprintln!("iec.stats: {report}");
        }
        crate::logsave::request_drive();
    }
}

