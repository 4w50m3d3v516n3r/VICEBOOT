//! FAT32 read/write (Phase 4b, ADR 0013): the VICEBOOT partition holds `/config`,
//! `/disks` and `/logs`, so this code writes to the stick people boot from. It
//! is careful in this order:
//!
//! 1. **Strict on input.** BPB fields, cluster links and chain lengths are
//!    checked; a broken volume gives `Error::Corrupt`, never a panic or a loop.
//! 2. **Ordered writes.** Data reaches the disk before the FAT, and the FAT before
//!    the directory entry that points to it (the sector cache enforces this on
//!    eviction and on `sync`). A crash then leaves at worst lost clusters, never a
//!    directory entry that points to garbage.
//! 3. **Atomic replace.** `rename` onto an existing file rewrites the target's
//!    directory entry in place (one sector write), so "write temp file, rename"
//!    gives either the old or the new file after a power cut.
//! 4. **Dirty flag.** FAT[1]'s "clean shutdown" bit is cleared before the first
//!    write and set again after `sync`, so Windows/fsck check the volume after a
//!    crash in between.
//!
//! Long names (VFAT LFN) are read and written; names that fit 8.3 are stored
//! as short entries (with the NT lower-case flags where needed), as Windows does.
//! Lookups are case-insensitive and match both long and short names.
//!
//! The filesystem sees paths relative to its root, `/`-separated, normalized
//! (no `.`, `..`, empty parts), `""` = root.

#![no_std]

extern crate alloc;

pub mod name;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskError;

/// The partition the filesystem lives on, in device blocks.
pub trait Disk: Send {
    /// Device block size (512 or 4096). The FAT sector size must be a multiple.
    fn block_size(&self) -> usize;
    /// Number of blocks in the partition.
    fn blocks(&self) -> u64;
    fn read(&mut self, block: u64, buf: &mut [u8]) -> core::result::Result<(), DiskError>;
    fn write(&mut self, block: u64, buf: &[u8]) -> core::result::Result<(), DiskError>;
    /// Everything written so far is on stable storage when this returns.
    fn flush(&mut self) -> core::result::Result<(), DiskError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotFound,
    NotADirectory,
    IsADirectory,
    AlreadyExists,
    NotEmpty,
    NoSpace,
    /// Not a valid FAT name, or a directory moved into itself.
    InvalidName,
    /// The file is open (remove/rename refused).
    Busy,
    /// FAT32 files are at most 4 GiB - 1.
    TooLarge,
    /// Unknown handle, or a write through a read-only handle.
    BadHandle,
    /// The on-disk structures are inconsistent (what was wrong).
    Corrupt(&'static str),
    /// Not a FAT32 volume we can mount (why).
    NotFat32(&'static str),
    Io,
}

impl From<DiskError> for Error {
    fn from(_: DiskError) -> Error {
        Error::Io
    }
}

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl DateTime {
    fn fat_date(&self) -> u16 {
        let y = self.year.clamp(1980, 2107) - 1980;
        (y << 9) | ((self.month.clamp(1, 12) as u16) << 5) | self.day.clamp(1, 31) as u16
    }
    fn fat_time(&self) -> u16 {
        ((self.hour.min(23) as u16) << 11) | ((self.minute.min(59) as u16) << 5) | (self.second.min(59) as u16 / 2)
    }
    pub fn from_fat(date: u16, time: u16) -> DateTime {
        DateTime {
            year: 1980 + (date >> 9),
            month: ((date >> 5) & 0xF) as u8,
            day: (date & 0x1F) as u8,
            hour: (time >> 11) as u8,
            minute: ((time >> 5) & 0x3F) as u8,
            second: ((time & 0x1F) * 2) as u8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stat {
    pub is_dir: bool,
    pub size: u32,
    pub modified: DateTime,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u32,
}

#[derive(Clone, Debug)]
pub struct Info {
    pub label: String,
    pub bytes_per_sector: usize,
    pub bytes_per_cluster: usize,
    pub clusters: u32,
    /// The clean-shutdown bit was clear at mount: the last session didn't end
    /// cleanly (a power cut while writing, or a dirty unmount elsewhere).
    pub was_dirty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle(u64);

const ATTR_READ_ONLY: u8 = 0x01;
const ATTR_VOLUME: u8 = 0x08;
const ATTR_DIR: u8 = 0x10;
const ATTR_ARCHIVE: u8 = 0x20;
const ATTR_LFN: u8 = 0x0F;

const EOC: u32 = 0x0FFF_FFFF;
const BAD: u32 = 0x0FFF_FFF7;
const CLEAN_BIT: u32 = 0x0800_0000;
/// FAT directories are limited to 65536 entries (2 MiB).
const MAX_DIR_SLOTS: usize = 65536;
const CACHE_SECTORS: usize = 64;

/// Position of a 32-byte directory slot on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Loc {
    sector: u64,
    off: u16,
}

/// LFN entries collected so far: checksum, next expected sequence number,
/// the 13-unit parts (last part first), their slots.
type Lfn = (u8, u8, Vec<[u16; 13]>, Vec<Loc>);

/// A directory entry as found on disk.
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    short: [u8; 11],
    attr: u8,
    cluster: u32,
    size: u32,
    raw: [u8; 32],
    /// LFN slots (if any), then the short entry (last). Empty for the root.
    slots: Vec<Loc>,
}

impl Entry {
    fn is_dir(&self) -> bool {
        self.attr & ATTR_DIR != 0
    }
    fn loc(&self) -> Option<Loc> {
        self.slots.last().copied()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Data,
    Fat,
    Dir,
}

struct Slot {
    sector: u64,
    kind: Kind,
    dirty: bool,
    used: u64,
    data: Vec<u8>,
}

/// State shared by all handles of one open file.
struct Node {
    loc: Loc,
    cluster: u32,
    size: u32,
    /// Clusters in the chain, and the last one (0 if none).
    count: u32,
    last: u32,
    /// (index in chain, cluster) of the most recent lookup: sequential access is O(1).
    cursor: (u32, u32),
    refs: u32,
}

struct Open {
    node: Loc,
    writable: bool,
}

pub struct Fs<D: Disk> {
    disk: D,
    clock: fn() -> DateTime,
    bps: usize,
    spc: u64,
    /// Device blocks per FAT sector.
    ratio: u64,
    fat_start: u64,
    /// FAT copies to write (all of them, or only the active one if mirroring is off).
    fat_copies: Vec<u64>,
    data_start: u64,
    clusters: u32,
    root: u32,
    fsinfo: Option<u64>,
    free: Option<u32>,
    next_free: u32,
    label: String,
    was_dirty: bool,
    /// We cleared the clean bit and must set it again on sync.
    marked_dirty: bool,
    cache: Vec<Slot>,
    tick: u64,
    nodes: BTreeMap<Loc, Node>,
    handles: BTreeMap<Handle, Open>,
    next_handle: u64,
    zeros: Vec<u8>,
}

fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn split_parent(path: &str) -> Result<(&str, &str)> {
    if path.is_empty() {
        return Err(Error::InvalidName); // the root has no parent
    }
    Ok(path.rsplit_once('/').unwrap_or(("", path)))
}

impl<D: Disk> Fs<D> {
    pub fn mount(mut disk: D, clock: fn() -> DateTime) -> Result<Fs<D>> {
        let bs = disk.block_size();
        if !(512..=4096).contains(&bs) || !bs.is_power_of_two() {
            return Err(Error::NotFat32("device block size"));
        }
        let mut b = vec![0u8; bs];
        disk.read(0, &mut b)?;
        if b[510] != 0x55 || b[511] != 0xAA || !(b[0] == 0xEB || b[0] == 0xE9) {
            return Err(Error::NotFat32("no boot sector signature"));
        }
        let bps = le16(&b, 11) as usize;
        let spc = b[13] as u64;
        let reserved = le16(&b, 14) as u64;
        let nfats = b[16] as u64;
        let root_entries = le16(&b, 17);
        let total16 = le16(&b, 19) as u64;
        let fat16 = le16(&b, 22);
        let total32 = le32(&b, 32) as u64;
        let fat_size = le32(&b, 36) as u64;
        let ext_flags = le16(&b, 40);
        let version = le16(&b, 42);
        let root = le32(&b, 44);
        let fsinfo = le16(&b, 48) as u64;
        if ![512, 1024, 2048, 4096].contains(&bps) {
            return Err(Error::NotFat32("bytes per sector"));
        }
        if bps < bs {
            return Err(Error::NotFat32("FAT sector smaller than the device block"));
        }
        if spc == 0 || !spc.is_power_of_two() || spc * bps as u64 > 65536 {
            return Err(Error::NotFat32("sectors per cluster"));
        }
        if root_entries != 0 || fat16 != 0 || fat_size == 0 {
            return Err(Error::NotFat32("FAT12/16 (only FAT32 is supported)"));
        }
        if reserved == 0 || nfats == 0 || version != 0 {
            return Err(Error::NotFat32("BPB"));
        }
        let total = if total16 != 0 { total16 } else { total32 };
        let ratio = (bps / bs) as u64;
        if total.checked_mul(ratio).is_none_or(|t| t > disk.blocks()) {
            return Err(Error::NotFat32("volume larger than the partition"));
        }
        let data_start = reserved + nfats * fat_size;
        if data_start >= total {
            return Err(Error::NotFat32("no data area"));
        }
        let clusters = ((total - data_start) / spc).min(0x0FFF_FFF5) as u32;
        if fat_size * bps as u64 / 4 < clusters as u64 + 2 {
            return Err(Error::Corrupt("FAT too small for the volume"));
        }
        if root < 2 || root > clusters + 1 {
            return Err(Error::Corrupt("root cluster out of range"));
        }
        let fat_copies = if ext_flags & 0x80 != 0 {
            let active = (ext_flags & 0xF) as u64;
            if active >= nfats {
                return Err(Error::Corrupt("active FAT out of range"));
            }
            vec![reserved + active * fat_size]
        } else {
            (0..nfats).map(|i| reserved + i * fat_size).collect()
        };
        let bpb_label = if b[66] == 0x29 { name::display_short(b[71..82].try_into().unwrap(), 0) } else { String::new() };
        let mut fs = Fs {
            disk,
            clock,
            bps,
            spc,
            ratio,
            fat_start: fat_copies[0],
            fat_copies,
            data_start,
            clusters,
            root,
            fsinfo: None,
            free: None,
            next_free: 2,
            label: bpb_label,
            was_dirty: false,
            marked_dirty: false,
            cache: Vec::new(),
            tick: 0,
            nodes: BTreeMap::new(),
            handles: BTreeMap::new(),
            next_handle: 1,
            zeros: vec![0u8; spc as usize * bps],
        };
        // FSInfo: hints only (free count, next free), used if they're plausible.
        if fsinfo != 0 && fsinfo != 0xFFFF && fsinfo < reserved {
            let mut s = vec![0u8; bps];
            fs.disk_read(fsinfo, &mut s)?;
            if le32(&s, 0) == 0x4161_5252 && le32(&s, 484) == 0x6141_7272 && le32(&s, 508) == 0xAA55_0000 {
                fs.fsinfo = Some(fsinfo);
                let (free, next) = (le32(&s, 488), le32(&s, 492));
                if free <= clusters {
                    fs.free = Some(free);
                }
                if (2..=clusters + 1).contains(&next) {
                    fs.next_free = next;
                }
            }
        }
        fs.was_dirty = fs.fat_raw(1)? & CLEAN_BIT == 0;
        // The volume label Windows shows is the root directory's label entry.
        let mut label = None;
        fs.scan_dir(root, |raw, _| {
            if raw[11] & ATTR_VOLUME != 0 && raw[11] != ATTR_LFN && raw[0] != 0xE5 {
                label = Some(name::display_short(raw[..11].try_into().unwrap(), 0));
            }
        })?;
        if let Some(l) = label {
            fs.label = l;
        }
        Ok(fs)
    }

    pub fn info(&self) -> Info {
        Info {
            label: self.label.clone(),
            bytes_per_sector: self.bps,
            bytes_per_cluster: self.cluster_bytes(),
            clusters: self.clusters,
            was_dirty: self.was_dirty,
        }
    }

    pub fn disk(&self) -> &D {
        &self.disk
    }

    /// Writes everything back and returns the device (tests inspect the image).
    pub fn into_disk(mut self) -> Result<D> {
        self.sync()?;
        Ok(self.disk)
    }

    fn cluster_bytes(&self) -> usize {
        self.spc as usize * self.bps
    }

    // ------------------------------------------------------------ sectors

    fn disk_read(&mut self, sector: u64, buf: &mut [u8]) -> Result<()> {
        Ok(self.disk.read(sector * self.ratio, buf)?)
    }

    fn disk_write(&mut self, sector: u64, buf: &[u8]) -> Result<()> {
        Ok(self.disk.write(sector * self.ratio, buf)?)
    }

    fn write_slot(&mut self, i: usize) -> Result<()> {
        let (sector, kind) = (self.cache[i].sector, self.cache[i].kind);
        let data = core::mem::take(&mut self.cache[i].data);
        let r = if kind == Kind::Fat {
            let rel = sector - self.fat_start;
            let copies = self.fat_copies.clone();
            copies.iter().try_for_each(|&f| self.disk_write(f + rel, &data))
        } else {
            self.disk_write(sector, &data)
        };
        self.cache[i].data = data;
        r?;
        self.cache[i].dirty = false;
        Ok(())
    }

    fn flush_kind(&mut self, kind: Kind) -> Result<()> {
        let mut idx: Vec<usize> = (0..self.cache.len()).filter(|&i| self.cache[i].dirty && self.cache[i].kind == kind).collect();
        idx.sort_by_key(|&i| self.cache[i].sector);
        for i in idx {
            self.write_slot(i)?;
        }
        Ok(())
    }

    /// Writes dirty sectors in the safe order: data, FAT, directories.
    fn flush_ordered(&mut self) -> Result<()> {
        self.flush_kind(Kind::Data)?;
        self.flush_kind(Kind::Fat)?;
        self.flush_kind(Kind::Dir)?;
        Ok(self.disk.flush()?)
    }

    /// Cache slot holding `sector` (loaded if needed).
    fn slot(&mut self, sector: u64, kind: Kind) -> Result<usize> {
        self.tick += 1;
        if let Some(i) = self.cache.iter().position(|s| s.sector == sector) {
            self.cache[i].used = self.tick;
            return Ok(i);
        }
        let i = if self.cache.len() < CACHE_SECTORS {
            self.cache.push(Slot { sector, kind, dirty: false, used: 0, data: vec![0u8; self.bps] });
            self.cache.len() - 1
        } else {
            let i = (0..self.cache.len()).min_by_key(|&i| self.cache[i].used).unwrap();
            if self.cache[i].dirty {
                // Keep the on-disk order: whatever a directory or FAT sector may
                // point to goes out first.
                match self.cache[i].kind {
                    Kind::Dir => {
                        self.flush_kind(Kind::Data)?;
                        self.flush_kind(Kind::Fat)?;
                    }
                    Kind::Fat => self.flush_kind(Kind::Data)?,
                    Kind::Data => {}
                }
                self.write_slot(i)?;
            }
            self.cache[i].sector = sector;
            self.cache[i].kind = kind;
            i
        };
        let mut data = core::mem::take(&mut self.cache[i].data);
        let r = self.disk_read(sector, &mut data);
        self.cache[i].data = data;
        if let Err(e) = r {
            self.cache.swap_remove(i);
            return Err(e);
        }
        self.cache[i].used = self.tick;
        self.cache[i].dirty = false;
        Ok(i)
    }

    // ------------------------------------------------------------ FAT

    fn fat_pos(&self, c: u32) -> (u64, usize) {
        let byte = c as u64 * 4;
        (self.fat_start + byte / self.bps as u64, (byte % self.bps as u64) as usize)
    }

    fn fat_raw(&mut self, c: u32) -> Result<u32> {
        let (s, o) = self.fat_pos(c);
        let i = self.slot(s, Kind::Fat)?;
        Ok(le32(&self.cache[i].data, o))
    }

    fn fat_set_raw(&mut self, c: u32, v: u32) -> Result<()> {
        let (s, o) = self.fat_pos(c);
        let i = self.slot(s, Kind::Fat)?;
        self.cache[i].data[o..o + 4].copy_from_slice(&v.to_le_bytes());
        self.cache[i].dirty = true;
        Ok(())
    }

    fn valid_cluster(&self, c: u32) -> bool {
        (2..=self.clusters + 1).contains(&c)
    }

    fn fat_get(&mut self, c: u32) -> Result<u32> {
        Ok(self.fat_raw(c)? & 0x0FFF_FFFF)
    }

    fn fat_set(&mut self, c: u32, v: u32) -> Result<()> {
        let old = self.fat_raw(c)?;
        self.fat_set_raw(c, (old & 0xF000_0000) | (v & 0x0FFF_FFFF))
    }

    /// The cluster after `c`, or None at the end of the chain.
    fn next(&mut self, c: u32) -> Result<Option<u32>> {
        let v = self.fat_get(c)?;
        if v >= 0x0FFF_FFF8 {
            return Ok(None);
        }
        if v == BAD {
            return Err(Error::Corrupt("bad cluster in a chain"));
        }
        if !self.valid_cluster(v) {
            return Err(Error::Corrupt("cluster link out of range"));
        }
        Ok(Some(v))
    }

    /// Every cluster of a chain (loop-guarded). For directories.
    fn chain(&mut self, start: u32) -> Result<Vec<u32>> {
        if !self.valid_cluster(start) {
            return Err(Error::Corrupt("chain start out of range"));
        }
        let mut v = vec![start];
        let mut c = start;
        while let Some(n) = self.next(c)? {
            if v.len() > self.clusters as usize {
                return Err(Error::Corrupt("cluster chain loops"));
            }
            v.push(n);
            c = n;
        }
        Ok(v)
    }

    /// Clears the clean-shutdown bit before the first change after a sync.
    fn mark_dirty(&mut self) -> Result<()> {
        if self.marked_dirty || self.was_dirty {
            return Ok(());
        }
        let v = self.fat_raw(1)?;
        self.fat_set_raw(1, v & !CLEAN_BIT)?;
        let (s, _) = self.fat_pos(1);
        let i = self.slot(s, Kind::Fat)?;
        self.write_slot(i)?;
        self.disk.flush()?;
        self.marked_dirty = true;
        Ok(())
    }

    fn alloc_cluster(&mut self, prev: Option<u32>, zero: bool) -> Result<u32> {
        if self.free == Some(0) {
            return Err(Error::NoSpace);
        }
        let max = self.clusters + 1;
        let start = match prev {
            Some(p) if p < max => p + 1,
            _ => self.next_free.clamp(2, max),
        };
        let mut found = None;
        for c in (start..=max).chain(2..start) {
            if self.fat_get(c)? == 0 {
                found = Some(c);
                break;
            }
        }
        let Some(c) = found else {
            self.free = Some(0);
            return Err(Error::NoSpace);
        };
        if zero {
            let z = core::mem::take(&mut self.zeros);
            let r = self.write_cluster(c, 0, &z);
            self.zeros = z;
            r?;
        }
        self.fat_set(c, EOC)?;
        if let Some(p) = prev {
            self.fat_set(p, c)?;
        }
        self.free = self.free.map(|f| f - 1);
        self.next_free = if c < max { c + 1 } else { 2 };
        Ok(c)
    }

    fn free_chain(&mut self, start: u32) -> Result<()> {
        if start == 0 {
            return Ok(());
        }
        let mut c = start;
        let mut n = 0u32;
        loop {
            if !self.valid_cluster(c) {
                return Err(Error::Corrupt("freeing a cluster out of range"));
            }
            let next = self.next(c)?;
            self.fat_set(c, 0)?;
            n += 1;
            if n > self.clusters {
                return Err(Error::Corrupt("cluster chain loops"));
            }
            match next {
                Some(x) => c = x,
                None => break,
            }
        }
        self.free = self.free.map(|f| (f + n).min(self.clusters));
        Ok(())
    }

    /// Number of free clusters (counted once if FSInfo had no valid hint).
    pub fn free_clusters(&mut self) -> Result<u32> {
        if let Some(f) = self.free {
            return Ok(f);
        }
        let mut n = 0;
        for c in 2..=self.clusters + 1 {
            if self.fat_get(c)? == 0 {
                n += 1;
            }
        }
        self.free = Some(n);
        Ok(n)
    }

    // ------------------------------------------------------------ data

    fn cluster_sector(&self, c: u32) -> u64 {
        self.data_start + (c as u64 - 2) * self.spc
    }

    fn read_cluster(&mut self, c: u32, off: usize, buf: &mut [u8]) -> Result<()> {
        debug_assert!(off + buf.len() <= self.cluster_bytes());
        let base = self.cluster_sector(c);
        let bps = self.bps;
        let mut done = 0;
        while done < buf.len() {
            let pos = off + done;
            let (sec, so) = (base + (pos / bps) as u64, pos % bps);
            let rest = buf.len() - done;
            if so == 0 && rest >= bps {
                let n = rest / bps;
                self.disk_read(sec, &mut buf[done..done + n * bps])?;
                // Newer data may sit in the cache.
                for s in &self.cache {
                    if s.sector >= sec && s.sector < sec + n as u64 {
                        let o = done + (s.sector - sec) as usize * bps;
                        buf[o..o + bps].copy_from_slice(&s.data);
                    }
                }
                done += n * bps;
            } else {
                let len = (bps - so).min(rest);
                let i = self.slot(sec, Kind::Data)?;
                buf[done..done + len].copy_from_slice(&self.cache[i].data[so..so + len]);
                done += len;
            }
        }
        Ok(())
    }

    fn write_cluster(&mut self, c: u32, off: usize, buf: &[u8]) -> Result<()> {
        debug_assert!(off + buf.len() <= self.cluster_bytes());
        let base = self.cluster_sector(c);
        let bps = self.bps;
        let mut done = 0;
        while done < buf.len() {
            let pos = off + done;
            let (sec, so) = (base + (pos / bps) as u64, pos % bps);
            let rest = buf.len() - done;
            if so == 0 && rest >= bps {
                let n = rest / bps;
                self.disk_write(sec, &buf[done..done + n * bps])?;
                for s in self.cache.iter_mut() {
                    if s.sector >= sec && s.sector < sec + n as u64 {
                        let o = done + (s.sector - sec) as usize * bps;
                        s.data.copy_from_slice(&buf[o..o + bps]);
                        s.dirty = false; // equal to the disk now
                    }
                }
                done += n * bps;
            } else {
                let len = (bps - so).min(rest);
                let i = self.slot(sec, Kind::Data)?;
                self.cache[i].data[so..so + len].copy_from_slice(&buf[done..done + len]);
                self.cache[i].dirty = true;
                done += len;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ directories

    /// Calls `f(raw entry, location)` for every slot up to the end marker.
    fn scan_dir(&mut self, dir: u32, mut f: impl FnMut(&[u8; 32], Loc)) -> Result<()> {
        let per = self.bps / 32;
        let mut buf = [0u8; 32];
        let mut slots = 0;
        for c in self.chain(dir)? {
            let s0 = self.cluster_sector(c);
            for s in s0..s0 + self.spc {
                let i = self.slot(s, Kind::Dir)?;
                for k in 0..per {
                    buf.copy_from_slice(&self.cache[i].data[k * 32..k * 32 + 32]);
                    if buf[0] == 0 {
                        return Ok(());
                    }
                    f(&buf, Loc { sector: s, off: (k * 32) as u16 });
                    slots += 1;
                    if slots > MAX_DIR_SLOTS {
                        return Err(Error::Corrupt("directory too large"));
                    }
                }
            }
        }
        Ok(())
    }

    /// The entries of a directory (without `.`, `..` and volume labels).
    fn entries(&mut self, dir: u32) -> Result<Vec<Entry>> {
        let mut out = Vec::new();
        // LFN accumulation: (checksum, next expected sequence, units, slots)
        let mut lfn: Option<Lfn> = None;
        self.scan_dir(dir, |raw, loc| {
            if raw[0] == 0xE5 {
                lfn = None;
                return;
            }
            if raw[11] & 0x3F == ATTR_LFN {
                let seq = raw[0] & 0x1F;
                if raw[0] & 0x40 != 0 {
                    lfn = (seq >= 1).then(|| (raw[13], seq, vec![name::lfn_units(raw)], vec![loc]));
                } else if let Some((sum, expect, units, locs)) = lfn.as_mut() {
                    if *sum == raw[13] && seq + 1 == *expect && seq >= 1 {
                        *expect = seq;
                        units.push(name::lfn_units(raw));
                        locs.push(loc);
                    } else {
                        lfn = None;
                    }
                }
                return;
            }
            let acc = lfn.take();
            if raw[11] & ATTR_VOLUME != 0 || raw[0] == b'.' {
                return; // label, "." or ".."
            }
            let short: [u8; 11] = raw[..11].try_into().unwrap();
            let mut slots = Vec::new();
            let mut long = None;
            if let Some((sum, expect, units, locs)) = acc
                && expect == 1
                && sum == name::lfn_checksum(&short)
            {
                let mut u: Vec<u16> = Vec::new();
                for part in units.iter().rev() {
                    u.extend_from_slice(part);
                }
                let end = u.iter().position(|&x| x == 0).unwrap_or(u.len());
                long = Some(char::decode_utf16(u[..end].iter().copied()).map(|r| r.unwrap_or('_')).collect::<String>());
                slots = locs;
            }
            slots.push(loc);
            let name = long.unwrap_or_else(|| name::display_short(&short, raw[12]));
            let cluster = (le16(raw, 20) as u32) << 16 | le16(raw, 26) as u32;
            out.push(Entry { name, short, attr: raw[11], cluster, size: le32(raw, 28), raw: *raw, slots });
        })?;
        Ok(out)
    }

    fn find(&mut self, dir: u32, name: &str) -> Result<Option<Entry>> {
        Ok(self.entries(dir)?.into_iter().find(|e| name::same(&e.name, name) || name::same(&name::display_short(&e.short, 0), name)))
    }

    fn root_entry(&self) -> Entry {
        Entry { name: String::new(), short: [b' '; 11], attr: ATTR_DIR, cluster: self.root, size: 0, raw: [0; 32], slots: Vec::new() }
    }

    /// The cluster of a directory entry (`..` entries say 0 for the root).
    fn dir_cluster(&self, e: &Entry) -> u32 {
        if e.cluster == 0 { self.root } else { e.cluster }
    }

    fn lookup(&mut self, path: &str) -> Result<Entry> {
        let mut cur = self.root_entry();
        if path.is_empty() {
            return Ok(cur);
        }
        for part in path.split('/') {
            if !cur.is_dir() {
                return Err(Error::NotADirectory);
            }
            let dir = self.dir_cluster(&cur);
            cur = self.find(dir, part)?.ok_or(Error::NotFound)?;
        }
        Ok(cur)
    }

    fn lookup_dir(&mut self, path: &str) -> Result<u32> {
        let e = self.lookup(path)?;
        if !e.is_dir() {
            return Err(Error::NotADirectory);
        }
        Ok(self.dir_cluster(&e))
    }

    fn with_slot(&mut self, loc: Loc, f: impl FnOnce(&mut [u8])) -> Result<()> {
        let i = self.slot(loc.sector, Kind::Dir)?;
        let o = loc.off as usize;
        f(&mut self.cache[i].data[o..o + 32]);
        self.cache[i].dirty = true;
        Ok(())
    }

    fn set_entry_cluster_size(e: &mut [u8], cluster: u32, size: u32) {
        e[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
        e[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
        e[28..32].copy_from_slice(&size.to_le_bytes());
    }

    fn touch(e: &mut [u8], now: DateTime) {
        e[22..24].copy_from_slice(&now.fat_time().to_le_bytes());
        e[24..26].copy_from_slice(&now.fat_date().to_le_bytes());
        e[18..20].copy_from_slice(&now.fat_date().to_le_bytes());
    }

    fn delete_slots(&mut self, slots: &[Loc]) -> Result<()> {
        for &l in slots {
            self.with_slot(l, |e| e[0] = 0xE5)?;
        }
        Ok(())
    }

    /// Creates the entries for `name` in `dir` from `template` (attributes,
    /// times, cluster, size). Returns the slots (short entry last).
    fn create_entry(&mut self, dir: u32, name: &str, template: &[u8; 32]) -> Result<Vec<Loc>> {
        if !name::valid_long(name) {
            return Err(Error::InvalidName);
        }
        let existing = self.entries(dir)?;
        let taken = |sn: &[u8; 11]| existing.iter().any(|e| &e.short == sn);
        let (short, case, lfn) = match name::exact_short(name) {
            Some((sn, case)) if !taken(&sn) => (sn, case, Vec::new()),
            _ => {
                let sn = name::generate_short(name, taken).ok_or(Error::NoSpace)?;
                (sn, 0, name::lfn_entries(name, name::lfn_checksum(&sn)))
            }
        };
        let need = lfn.len() + 1;
        // Every slot of the directory, and whether it's free.
        let mut slots: Vec<(Loc, bool)> = Vec::new();
        let per = self.bps / 32;
        let chain = self.chain(dir)?;
        let mut ended = false;
        for &c in &chain {
            let s0 = self.cluster_sector(c);
            for s in s0..s0 + self.spc {
                let i = self.slot(s, Kind::Dir)?;
                for k in 0..per {
                    let b0 = self.cache[i].data[k * 32];
                    ended |= b0 == 0;
                    slots.push((Loc { sector: s, off: (k * 32) as u16 }, ended || b0 == 0xE5));
                }
            }
        }
        let mut start = None;
        let mut run = 0;
        for (i, &(_, free)) in slots.iter().enumerate() {
            run = if free { run + 1 } else { 0 };
            if run == need {
                start = Some(i + 1 - need);
                break;
            }
        }
        let start = match start {
            Some(s) => s,
            None => {
                let tail = slots.iter().rev().take_while(|s| s.1).count();
                let per_cluster = per * self.spc as usize;
                let more = (need - tail).div_ceil(per_cluster);
                if slots.len() + more * per_cluster > MAX_DIR_SLOTS {
                    return Err(Error::NoSpace);
                }
                let mut last = *chain.last().unwrap();
                for _ in 0..more {
                    last = self.alloc_cluster(Some(last), true)?;
                    let s0 = self.cluster_sector(last);
                    for s in s0..s0 + self.spc {
                        for k in 0..per {
                            slots.push((Loc { sector: s, off: (k * 32) as u16 }, true));
                        }
                    }
                }
                slots.len() - more * per_cluster - tail
            }
        };
        let locs: Vec<Loc> = slots[start..start + need].iter().map(|s| s.0).collect();
        for (l, e) in locs.iter().zip(lfn.iter()) {
            self.with_slot(*l, |d| d.copy_from_slice(e))?;
        }
        let mut sh = *template;
        sh[..11].copy_from_slice(&short);
        sh[12] = case;
        self.with_slot(*locs.last().unwrap(), |d| d.copy_from_slice(&sh))?;
        Ok(locs)
    }

    fn new_template(&self, attr: u8, cluster: u32) -> [u8; 32] {
        let now = (self.clock)();
        let mut t = [0u8; 32];
        t[11] = attr;
        t[14..16].copy_from_slice(&now.fat_time().to_le_bytes());
        t[16..18].copy_from_slice(&now.fat_date().to_le_bytes());
        Self::touch(&mut t, now);
        Self::set_entry_cluster_size(&mut t, cluster, 0);
        t
    }

    // ------------------------------------------------------------ public API

    pub fn metadata(&mut self, path: &str) -> Result<Stat> {
        let e = self.lookup(path)?;
        let size = self.nodes.get(&e.loc().unwrap_or(Loc { sector: 0, off: 0 })).map_or(e.size, |n| n.size);
        Ok(Stat {
            is_dir: e.is_dir(),
            size: if e.is_dir() { 0 } else { size },
            modified: DateTime::from_fat(le16(&e.raw, 24), le16(&e.raw, 22)),
        })
    }

    pub fn read_dir(&mut self, path: &str) -> Result<Vec<DirEntry>> {
        let dir = self.lookup_dir(path)?;
        let mut v: Vec<DirEntry> = self
            .entries(dir)?
            .into_iter()
            .map(|e| DirEntry { is_dir: e.is_dir(), size: if e.is_dir() { 0 } else { e.size }, name: e.name })
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(v)
    }

    pub fn create_dir(&mut self, path: &str) -> Result<()> {
        let (parent, name) = split_parent(path)?;
        let pdir = self.lookup_dir(parent)?;
        if self.find(pdir, name)?.is_some() {
            return Err(Error::AlreadyExists);
        }
        if !name::valid_long(name) {
            return Err(Error::InvalidName);
        }
        self.mark_dirty()?;
        let c = self.alloc_cluster(None, true)?;
        let mut dot = self.new_template(ATTR_DIR, c);
        dot[..11].copy_from_slice(b".          ");
        let mut dotdot = self.new_template(ATTR_DIR, if pdir == self.root { 0 } else { pdir });
        dotdot[..11].copy_from_slice(b"..         ");
        let s = self.cluster_sector(c);
        self.with_slot(Loc { sector: s, off: 0 }, |d| d.copy_from_slice(&dot))?;
        self.with_slot(Loc { sector: s, off: 32 }, |d| d.copy_from_slice(&dotdot))?;
        let t = self.new_template(ATTR_DIR, c);
        if let Err(e) = self.create_entry(pdir, name, &t) {
            let _ = self.free_chain(c);
            return Err(e);
        }
        self.sync()
    }

    fn is_open(&self, e: &Entry) -> bool {
        e.loc().is_some_and(|l| self.nodes.contains_key(&l))
    }

    /// Removes a file or an empty directory.
    pub fn remove(&mut self, path: &str) -> Result<()> {
        let (parent, _) = split_parent(path)?;
        let e = self.lookup(path)?;
        if self.is_open(&e) {
            return Err(Error::Busy);
        }
        let pdir = self.lookup_dir(parent)?;
        self.mark_dirty()?;
        if e.is_dir() {
            if !self.entries(e.cluster)?.is_empty() {
                return Err(Error::NotEmpty);
            }
            self.delete_slots(&e.slots)?;
            self.flush_ordered()?;
            self.free_chain(e.cluster)?;
        } else {
            // A crash inside `rename` can leave a second entry pointing to the
            // same chain. "Write temp file, rename" keeps both in one directory,
            // so that's where we look: then only the entry goes, the chain
            // belongs to the other file.
            let shared = e.cluster != 0 && self.entries(pdir)?.iter().any(|o| o.cluster == e.cluster && o.slots != e.slots);
            self.delete_slots(&e.slots)?;
            self.flush_ordered()?;
            if !shared {
                self.free_chain(e.cluster)?;
            }
        }
        self.sync()
    }

    /// Renames/moves `from` to `to`. An existing file at `to` is replaced
    /// atomically: its directory entry is rewritten in one sector write to
    /// point to the new data, so a power cut leaves either the old or the new
    /// file. Directories can be moved, but not onto an existing name.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let (fparent, _) = split_parent(from)?;
        let (tparent, tname) = split_parent(to)?;
        let src = self.lookup(from)?;
        if self.is_open(&src) {
            return Err(Error::Busy);
        }
        let sdir = self.lookup_dir(fparent)?;
        let tdir = self.lookup_dir(tparent)?;
        if !name::valid_long(tname) {
            return Err(Error::InvalidName);
        }
        if src.is_dir() {
            // Not into itself or below itself.
            let mut d = tdir;
            for _ in 0..4096 {
                if d == src.cluster {
                    return Err(Error::InvalidName);
                }
                if d == self.root {
                    break;
                }
                let dd = self.find_dotdot(d)?;
                d = dd;
            }
        }
        match self.find(tdir, tname)? {
            Some(t) if t.slots == src.slots => {
                if t.name == tname {
                    return Ok(());
                }
                // Same file, different spelling: new entries, then drop the old ones.
                self.mark_dirty()?;
                let tpl = src.raw;
                self.create_entry(tdir, tname, &tpl)?;
                self.flush_ordered()?;
                self.delete_slots(&src.slots)?;
                self.sync()
            }
            Some(t) => {
                if t.is_dir() {
                    return Err(if src.is_dir() { Error::AlreadyExists } else { Error::IsADirectory });
                }
                if src.is_dir() {
                    return Err(Error::AlreadyExists);
                }
                if self.is_open(&t) {
                    return Err(Error::Busy);
                }
                self.mark_dirty()?;
                // 1. Data and FAT of the source are on disk.
                self.flush_ordered()?;
                // 2. The target's entry points to the new data (one sector).
                let (c, size) = (src.cluster, src.size);
                let (time, date) = (le16(&src.raw, 22), le16(&src.raw, 24));
                self.with_slot(t.loc().unwrap(), |e| {
                    Self::set_entry_cluster_size(e, c, size);
                    e[22..24].copy_from_slice(&time.to_le_bytes());
                    e[24..26].copy_from_slice(&date.to_le_bytes());
                })?;
                self.flush_ordered()?;
                // 3. The source entry goes (a crash before this leaves two
                //    entries to one chain; `remove` of the leftover is safe).
                self.delete_slots(&src.slots)?;
                self.flush_ordered()?;
                // 4. The old data is freed (a crash before this leaks clusters).
                if t.cluster != 0 && t.cluster != src.cluster {
                    self.free_chain(t.cluster)?;
                }
                self.sync()
            }
            None => {
                self.mark_dirty()?;
                self.flush_ordered()?;
                let tpl = src.raw;
                self.create_entry(tdir, tname, &tpl)?;
                self.flush_ordered()?;
                self.delete_slots(&src.slots)?;
                if src.is_dir() && sdir != tdir {
                    let s = self.cluster_sector(src.cluster);
                    let up = if tdir == self.root { 0 } else { tdir };
                    self.with_slot(Loc { sector: s, off: 32 }, |e| {
                        e[20..22].copy_from_slice(&((up >> 16) as u16).to_le_bytes());
                        e[26..28].copy_from_slice(&(up as u16).to_le_bytes());
                    })?;
                }
                self.sync()
            }
        }
    }

    /// The parent of directory cluster `d`, from its `..` entry.
    fn find_dotdot(&mut self, d: u32) -> Result<u32> {
        let s = self.cluster_sector(d);
        let i = self.slot(s, Kind::Dir)?;
        let e = &self.cache[i].data[32..64];
        if &e[..2] != b".." {
            return Err(Error::Corrupt("directory without .. entry"));
        }
        let c = (le16(e, 20) as u32) << 16 | le16(e, 26) as u32;
        Ok(if c == 0 { self.root } else { c })
    }

    /// Opens a file. `write`: the handle may write; `create`: make it if
    /// missing; `truncate`: empty it.
    pub fn open(&mut self, path: &str, write: bool, create: bool, truncate: bool) -> Result<Handle> {
        let e = match self.lookup(path) {
            Ok(e) => e,
            Err(Error::NotFound) if create && write => {
                let (parent, name) = split_parent(path)?;
                let pdir = self.lookup_dir(parent)?;
                self.mark_dirty()?;
                let t = self.new_template(ATTR_ARCHIVE, 0);
                self.create_entry(pdir, name, &t)?;
                self.lookup(path)?
            }
            Err(e) => return Err(e),
        };
        if e.is_dir() {
            return Err(Error::IsADirectory);
        }
        if write && e.attr & ATTR_READ_ONLY != 0 {
            return Err(Error::BadHandle);
        }
        let loc = e.loc().unwrap();
        if !self.nodes.contains_key(&loc) {
            // Walk the chain once: checks it and finds its end.
            let (mut count, mut last) = (0u32, 0u32);
            if e.cluster != 0 {
                if !self.valid_cluster(e.cluster) {
                    return Err(Error::Corrupt("file cluster out of range"));
                }
                let mut c = e.cluster;
                count = 1;
                while let Some(n) = self.next(c)? {
                    count += 1;
                    if count > self.clusters {
                        return Err(Error::Corrupt("cluster chain loops"));
                    }
                    c = n;
                }
                last = c;
            }
            if (count as u64) * (self.cluster_bytes() as u64) < e.size as u64 {
                return Err(Error::Corrupt("cluster chain shorter than the file"));
            }
            self.nodes.insert(loc, Node { loc, cluster: e.cluster, size: e.size, count, last, cursor: (0, e.cluster), refs: 0 });
        }
        self.nodes.get_mut(&loc).unwrap().refs += 1;
        let h = Handle(self.next_handle);
        self.next_handle += 1;
        self.handles.insert(h, Open { node: loc, writable: write });
        if truncate
            && write
            && let Err(err) = self.set_len(h, 0)
        {
            let _ = self.close(h);
            return Err(err);
        }
        Ok(h)
    }

    /// Closes a handle; writes everything back.
    pub fn close(&mut self, h: Handle) -> Result<()> {
        let o = self.handles.remove(&h).ok_or(Error::BadHandle)?;
        let n = self.nodes.get_mut(&o.node).unwrap();
        n.refs -= 1;
        if n.refs == 0 {
            self.nodes.remove(&o.node);
        }
        if o.writable { self.sync() } else { Ok(()) }
    }

    fn node_of(&self, h: Handle, write: bool) -> Result<Loc> {
        let o = self.handles.get(&h).ok_or(Error::BadHandle)?;
        if write && !o.writable {
            return Err(Error::BadHandle);
        }
        Ok(o.node)
    }

    pub fn size(&self, h: Handle) -> Result<u32> {
        let l = self.node_of(h, false)?;
        Ok(self.nodes[&l].size)
    }

    /// Cluster number `idx` of a file's chain (`idx` < count).
    fn nth(&mut self, key: Loc, idx: u32) -> Result<u32> {
        let n = &self.nodes[&key];
        debug_assert!(idx < n.count);
        if idx == n.count - 1 {
            return Ok(n.last);
        }
        let (mut i, mut c) = if n.cursor.0 <= idx && n.cursor.1 != 0 { n.cursor } else { (0, n.cluster) };
        while i < idx {
            c = self.next(c)?.ok_or(Error::Corrupt("chain ended early"))?;
            i += 1;
        }
        self.nodes.get_mut(&key).unwrap().cursor = (idx, c);
        Ok(c)
    }

    pub fn read_at(&mut self, h: Handle, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let key = self.node_of(h, false)?;
        let size = self.nodes[&key].size as u64;
        if offset >= size || buf.is_empty() {
            return Ok(0);
        }
        let len = buf.len().min((size - offset) as usize);
        let cb = self.cluster_bytes() as u64;
        let mut done = 0usize;
        while done < len {
            let pos = offset + done as u64;
            let c = self.nth(key, (pos / cb) as u32)?;
            let o = (pos % cb) as usize;
            let n = (cb as usize - o).min(len - done);
            self.read_cluster(c, o, &mut buf[done..done + n])?;
            done += n;
        }
        Ok(len)
    }

    /// Makes the chain at least `bytes` long. New clusters are zeroed unless
    /// `covered` (a byte range about to be written) covers them completely.
    fn grow_chain(&mut self, key: Loc, bytes: u64, covered: (u64, u64)) -> Result<()> {
        let cb = self.cluster_bytes() as u64;
        let need = bytes.div_ceil(cb) as u32;
        while self.nodes[&key].count < need {
            let n = &self.nodes[&key];
            let idx = n.count as u64;
            let full = covered.0 <= idx * cb && (idx + 1) * cb <= covered.1;
            let prev = (n.count > 0).then_some(n.last);
            let c = self.alloc_cluster(prev, !full)?;
            let n = self.nodes.get_mut(&key).unwrap();
            if n.count == 0 {
                n.cluster = c;
                n.cursor = (0, c);
            }
            n.count += 1;
            n.last = c;
        }
        Ok(())
    }

    fn update_entry(&mut self, key: Loc) -> Result<()> {
        let n = &self.nodes[&key];
        let (c, size, loc) = (n.cluster, n.size, n.loc);
        let now = (self.clock)();
        self.with_slot(loc, |e| {
            Self::set_entry_cluster_size(e, c, size);
            Self::touch(e, now);
            e[11] |= ATTR_ARCHIVE;
        })
    }

    pub fn write_at(&mut self, h: Handle, offset: u64, buf: &[u8]) -> Result<usize> {
        let key = self.node_of(h, true)?;
        if buf.is_empty() {
            return Ok(0);
        }
        let end = offset.checked_add(buf.len() as u64).ok_or(Error::TooLarge)?;
        if end > u32::MAX as u64 {
            return Err(Error::TooLarge);
        }
        self.mark_dirty()?;
        if offset > self.nodes[&key].size as u64 {
            self.set_len(h, offset)?;
        }
        self.grow_chain(key, end, (offset, end))?;
        let cb = self.cluster_bytes() as u64;
        let mut done = 0usize;
        while done < buf.len() {
            let pos = offset + done as u64;
            let c = self.nth(key, (pos / cb) as u32)?;
            let o = (pos % cb) as usize;
            let n = (cb as usize - o).min(buf.len() - done);
            self.write_cluster(c, o, &buf[done..done + n])?;
            done += n;
        }
        let n = self.nodes.get_mut(&key).unwrap();
        n.size = n.size.max(end as u32);
        self.update_entry(key)?;
        Ok(buf.len())
    }

    pub fn set_len(&mut self, h: Handle, len: u64) -> Result<()> {
        let key = self.node_of(h, true)?;
        if len > u32::MAX as u64 {
            return Err(Error::TooLarge);
        }
        self.mark_dirty()?;
        let cb = self.cluster_bytes() as u64;
        let old = self.nodes[&key].size as u64;
        if len > old {
            // Bytes between the old end and the end of its cluster may hold old
            // data: zero them.
            let in_last = old % cb;
            if in_last != 0 {
                let c = self.nth(key, (old / cb) as u32)?;
                let n = ((cb - in_last).min(len - old)) as usize;
                let z = vec![0u8; n];
                self.write_cluster(c, in_last as usize, &z)?;
            }
            self.grow_chain(key, len, (0, 0))?;
        } else if len < old {
            let keep = len.div_ceil(cb) as u32;
            let n = &self.nodes[&key];
            if keep < n.count {
                if keep == 0 {
                    let first = n.cluster;
                    self.free_chain(first)?;
                    let n = self.nodes.get_mut(&key).unwrap();
                    (n.cluster, n.count, n.last, n.cursor) = (0, 0, 0, (0, 0));
                } else {
                    let c = self.nth(key, keep - 1)?;
                    let rest = self.next(c)?;
                    self.fat_set(c, EOC)?;
                    if let Some(r) = rest {
                        self.free_chain(r)?;
                    }
                    let n = self.nodes.get_mut(&key).unwrap();
                    (n.count, n.last) = (keep, c);
                    if n.cursor.0 >= keep {
                        n.cursor = (0, n.cluster);
                    }
                }
            }
        }
        self.nodes.get_mut(&key).unwrap().size = len as u32;
        self.update_entry(key)
    }

    /// Writes all cached changes in the safe order, updates FSInfo, flushes the
    /// device, and marks the volume clean.
    pub fn sync(&mut self) -> Result<()> {
        self.flush_ordered()?;
        if !self.marked_dirty {
            return Ok(());
        }
        if let Some(s) = self.fsinfo {
            let mut b = vec![0u8; self.bps];
            self.disk_read(s, &mut b)?;
            b[488..492].copy_from_slice(&self.free.unwrap_or(u32::MAX).to_le_bytes());
            b[492..496].copy_from_slice(&self.next_free.to_le_bytes());
            self.disk_write(s, &b)?;
        }
        self.disk.flush()?;
        let v = self.fat_raw(1)?;
        self.fat_set_raw(1, v | CLEAN_BIT)?;
        self.flush_kind(Kind::Fat)?;
        self.disk.flush()?;
        self.marked_dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
