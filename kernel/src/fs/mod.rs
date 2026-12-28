//! Virtual filesystem (Phase 4, ADR 0012): a mount table of filesystems, looked
//! up by longest path prefix. Paths are absolute, `/`-separated, UTF-8.
//!
//! - Phase 4a: the read-only ramdisk (Limine module, ustar) mounted at `/`.
//! - Phase 4b: the FAT32 boot partition (ADR 0013) at `/vol/boot`, and its
//!   `config`, `disks` and `logs` directories at `/config`, `/disks`, `/logs`.
//!
//! Filesystems see paths relative to their mount point, normalized: no leading or
//! trailing `/`, no `.`/`..`, `""` = the filesystem's root.

pub mod etcfs;
pub mod fat;
pub mod memfs;
pub mod ramfs;
pub mod realfs;

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;

use spin::RwLock;

use crate::kprintln;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotFound,
    NotADirectory,
    IsADirectory,
    ReadOnly,
    /// Not absolute, or contains NUL.
    InvalidPath,
    AlreadyExists,
    NotEmpty,
    NoSpace,
    /// The file is open, or it's a mount point.
    Busy,
    /// The device or the filesystem structures failed (details in the log).
    Io,
}

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub kind: Kind,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    Read,
    /// Read + write; `create`: make the file if missing; `truncate`: start empty.
    Write { create: bool, truncate: bool },
}

/// An open file. Offsets are explicit (the syscall layer keeps the position).
pub trait File: Send {
    fn size(&self) -> u64;
    /// Reads up to `buf.len()` bytes at `offset`; 0 at or past the end.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize>;
    fn write_at(&mut self, _offset: u64, _buf: &[u8]) -> Result<usize> {
        Err(Error::ReadOnly)
    }
    fn set_len(&mut self, _len: u64) -> Result<()> {
        Err(Error::ReadOnly)
    }
    /// Make everything written so far durable.
    fn sync(&mut self) -> Result<()> {
        Ok(())
    }
}

pub trait FileSystem: Send + Sync {
    /// Short type name for the log ("ramfs", "fat32").
    fn kind(&self) -> &'static str;
    fn metadata(&self, path: &str) -> Result<Metadata>;
    fn read_dir(&self, path: &str) -> Result<Vec<DirEntry>>;
    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>>;
    fn create_dir(&self, _path: &str) -> Result<()> {
        Err(Error::ReadOnly)
    }
    /// Removes a file or an empty directory.
    fn remove(&self, _path: &str) -> Result<()> {
        Err(Error::ReadOnly)
    }
    /// Renames within this filesystem, replacing an existing file at `to`.
    fn rename(&self, _from: &str, _to: &str) -> Result<()> {
        Err(Error::ReadOnly)
    }
    fn read_only(&self) -> bool {
        true
    }
}

/// Normalizes an absolute path: returns it without leading/trailing `/`, `.`
/// removed, `..` applied (`/..` stays `/`, as in POSIX). `""` = root.
pub fn normalize(path: &str) -> Result<String> {
    if !path.starts_with('/') || path.contains('\0') {
        return Err(Error::InvalidPath);
    }
    let mut parts: Vec<&str> = Vec::new();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    Ok(parts.join("/"))
}

struct Mount {
    /// Normalized mount point ("" = `/`).
    at: String,
    fs: Arc<dyn FileSystem>,
}

static MOUNTS: RwLock<Vec<Mount>> = RwLock::new(Vec::new());

/// Mounts `fs` at `at` (absolute path). A later mount at the same point replaces
/// the earlier one.
pub fn mount(at: &str, fs: Arc<dyn FileSystem>) -> Result<()> {
    let at = normalize(at)?;
    let mut m = MOUNTS.write();
    m.retain(|x| x.at != at);
    m.push(Mount { at, fs });
    // Longest mount point first, so the first prefix match is the right one.
    m.sort_by_key(|x| core::cmp::Reverse(x.at.len()));
    Ok(())
}

pub fn unmount(at: &str) -> Result<()> {
    let at = normalize(at)?;
    let mut m = MOUNTS.write();
    let before = m.len();
    m.retain(|x| x.at != at);
    if m.len() == before { Err(Error::NotFound) } else { Ok(()) }
}

/// (mount point, filesystem kind) of every mount, longest path first.
pub fn mounts() -> Vec<(String, &'static str)> {
    MOUNTS.read().iter().map(|m| (alloc::format!("/{}", m.at), m.fs.kind())).collect()
}

/// The filesystem responsible for `path`, and the path relative to it.
fn resolve(path: &str) -> Result<(Arc<dyn FileSystem>, String)> {
    let p = normalize(path)?;
    let m = MOUNTS.read();
    for x in m.iter() {
        if x.at.is_empty() {
            return Ok((x.fs.clone(), p));
        }
        if p == x.at {
            return Ok((x.fs.clone(), String::new()));
        }
        if p.len() > x.at.len() && p.starts_with(x.at.as_str()) && p.as_bytes()[x.at.len()] == b'/' {
            return Ok((x.fs.clone(), p[x.at.len() + 1..].to_string()));
        }
    }
    Err(Error::NotFound)
}

pub fn metadata(path: &str) -> Result<Metadata> {
    let (fs, rel) = resolve(path)?;
    fs.metadata(&rel)
}

/// Directory listing, sorted by name. Mount points directly below `path` are
/// listed too (as directories), even if the parent filesystem has no such entry.
pub fn read_dir(path: &str) -> Result<Vec<DirEntry>> {
    let (fs, rel) = resolve(path)?;
    let mut v = fs.read_dir(&rel)?;
    let here = normalize(path)?;
    for m in MOUNTS.read().iter() {
        let parent = m.at.rsplit_once('/').map_or("", |(p, _)| p);
        if !m.at.is_empty() && parent == here {
            let name = m.at.rsplit('/').next().unwrap_or("");
            if !v.iter().any(|e| e.name == name) {
                v.push(DirEntry { name: name.to_string(), kind: Kind::Dir, size: 0 });
            }
        }
    }
    v.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(v)
}

pub fn open(path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
    let (fs, rel) = resolve(path)?;
    fs.open(&rel, mode)
}

/// The whole file.
pub fn read(path: &str) -> Result<Vec<u8>> {
    let mut f = open(path, OpenMode::Read)?;
    let mut v = alloc::vec![0u8; f.size() as usize];
    let mut done = 0;
    while done < v.len() {
        let n = f.read_at(done as u64, &mut v[done..])?;
        if n == 0 {
            v.truncate(done); // shrank meanwhile
            break;
        }
        done += n;
    }
    Ok(v)
}

pub fn create_dir(path: &str) -> Result<()> {
    let (fs, rel) = resolve(path)?;
    fs.create_dir(&rel)
}

pub fn remove(path: &str) -> Result<()> {
    let (fs, rel) = resolve(path)?;
    fs.remove(&rel)
}

/// Rename within one filesystem (no cross-mount moves).
pub fn rename(from: &str, to: &str) -> Result<()> {
    let (fa, ra) = resolve(from)?;
    let (fb, rb) = resolve(to)?;
    if !Arc::ptr_eq(&fa, &fb) {
        return Err(Error::InvalidPath);
    }
    fa.rename(&ra, &rb)
}

/// Writes a whole file so that a power cut leaves either the old or the new
/// content (SPEC Phase 4): write `<path>.tmp~`, sync, rename over `path`.
/// A leftover temp file from an earlier cut is removed first (the FAT driver
/// knows it may share its clusters with the target, ADR 0013).
pub fn write_atomic(path: &str, data: &[u8]) -> Result<()> {
    let p = normalize(path)?;
    if p.is_empty() {
        return Err(Error::IsADirectory);
    }
    let tmp = alloc::format!("/{p}.tmp~");
    match remove(&tmp) {
        Ok(()) | Err(Error::NotFound) => {}
        Err(e) => return Err(e),
    }
    {
        let mut f = open(&tmp, OpenMode::Write { create: true, truncate: true })?;
        let mut done = 0;
        while done < data.len() {
            done += f.write_at(done as u64, &data[done..])?;
        }
        f.sync()?;
    }
    rename(&tmp, &alloc::format!("/{p}"))
}

// ---------------------------------------------------------------- boot

/// Module string of the ramdisk (boot/limine.conf).
pub const RAMDISK_MODULE: &str = "viceboot-ramdisk";

#[derive(Clone, Debug, Default)]
pub struct RamdiskInfo {
    pub files: usize,
    pub bytes: u64,
    /// Why there is no ramdisk, if there isn't one.
    pub problem: Option<String>,
}

static RAMDISK: spin::Once<RamdiskInfo> = spin::Once::new();

/// Mounts the ramdisk at `/`. A missing or corrupt ramdisk is logged, not fatal
/// (SPEC: degrade gracefully; the menu will say what's missing).
pub fn init() {
    let info = match crate::boot::info().modules.iter().find(|m| m.string == RAMDISK_MODULE) {
        None => RamdiskInfo { problem: Some("module not loaded".into()), ..Default::default() },
        Some(m) => match ramfs::RamFs::from_ustar(m.data) {
            Ok(fs) => {
                let info = RamdiskInfo { files: fs.file_count(), bytes: fs.total_bytes(), problem: None };
                mount("/", Arc::new(fs)).expect("mount /");
                info
            }
            Err(e) => RamdiskInfo { problem: Some(alloc::format!("corrupt archive: {e:?}")), ..Default::default() },
        },
    };
    RAMDISK.call_once(|| info);
}

pub fn ramdisk_info() -> RamdiskInfo {
    RAMDISK.get().cloned().unwrap_or_default()
}

// ---------------------------------------------------------------- boot volume

/// Directories of the boot partition that get their own mount point.
pub const DATA_DIRS: [&str; 4] = ["config", "disks", "logs", "output"];
/// Where the whole boot partition is mounted.
pub const BOOT_VOLUME: &str = "/vol/boot";

#[derive(Clone, Debug, Default)]
pub struct StorageInfo {
    /// "ahci0.p0 #1" etc.
    pub partition: Option<String>,
    /// How it was found ("partition GUID from Limine", ...).
    pub found_by: &'static str,
    pub label: String,
    pub was_dirty: bool,
    pub free_bytes: u64,
    /// Why there is no writable storage, if there isn't.
    pub problem: Option<String>,
    /// Other FAT32 partitions, read-only under /disks: one line each, or why
    /// a partition was left out.
    pub drives: Vec<String>,
}

static STORAGE: spin::Once<StorageInfo> = spin::Once::new();

/// The partition we booted from, if a driver can see it.
fn find_boot_partition() -> core::result::Result<(crate::block::PartitionInfo, &'static str), String> {
    let media = crate::boot::info().boot_media;
    let parts = crate::block::partitions();
    use crate::block::Scheme;
    if media.gpt_part != [0; 16] {
        let want = gpt::Guid(media.gpt_part);
        return parts
            .into_iter()
            .find(|p| matches!(p.scheme, Scheme::Gpt { unique_guid, .. } if unique_guid == want))
            .map(|p| (p, "partition GUID from Limine"))
            .ok_or_else(|| alloc::format!("boot partition {want} is on a drive no driver can see"));
    }
    if media.gpt_disk != [0; 16] && media.partition_index != 0 {
        let want = gpt::Guid(media.gpt_disk);
        if let Some(p) = parts.iter().find(|p| matches!(p.scheme, Scheme::Gpt { disk_guid, .. } if disk_guid == want) && p.index == media.partition_index) {
            return Ok((p.clone(), "disk GUID + partition number from Limine"));
        }
    }
    // MBR stick (e.g. written by Rufus in ISO mode): disk signature + partition number.
    if media.media_type == 0 && media.mbr_disk_id != 0 && media.partition_index != 0 {
        let found: Vec<_> = parts
            .iter()
            .filter(|p| matches!(p.scheme, Scheme::Mbr { disk_id, .. } if disk_id == media.mbr_disk_id) && p.index == media.partition_index)
            .collect();
        match found.len() {
            1 => return Ok((found[0].clone(), "MBR disk ID + partition number from Limine")),
            0 => {
                return Err(alloc::format!(
                    "boot partition (MBR disk {:08x}, partition {}) is on a drive no driver can see",
                    media.mbr_disk_id,
                    media.partition_index
                ));
            }
            // Two disks with the same signature (a cloned stick): don't guess.
            n => return Err(alloc::format!("{n} drives have the MBR disk ID {:08x}: not guessing", media.mbr_disk_id)),
        }
    }
    // Not booted from a partition we can identify (CD/ISO): take a VICEBOOT
    // partition if there is exactly one.
    let named: Vec<_> = parts.into_iter().filter(|p| p.name == "VICEBOOT" && matches!(p.scheme, Scheme::Gpt { type_guid, .. } if type_guid == gpt::TYPE_ESP)).collect();
    match named.len() {
        0 if media.media_type == 1 => Err("booted from CD/ISO, and no drive has a VICEBOOT partition".into()),
        0 => Err(alloc::format!(
            "no VICEBOOT partition found (Limine: partition {}, MBR disk {:08x}, no GPT GUID)",
            media.partition_index,
            media.mbr_disk_id
        )),
        1 => Ok((named.into_iter().next().unwrap(), "name VICEBOOT (Limine gave no partition GUID)")),
        n => Err(alloc::format!("{n} VICEBOOT partitions and no partition GUID from Limine: not guessing")),
    }
}

/// A filesystem seen read-only: the user's own drives (VICEBOOT never writes
/// to a partition it didn't make).
pub struct ReadOnlyFs(pub Arc<dyn FileSystem>);

impl FileSystem for ReadOnlyFs {
    fn kind(&self) -> &'static str {
        "fat32 read-only"
    }
    fn metadata(&self, path: &str) -> Result<Metadata> {
        self.0.metadata(path)
    }
    fn read_dir(&self, path: &str) -> Result<Vec<DirEntry>> {
        self.0.read_dir(path)
    }
    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
        match mode {
            OpenMode::Read => self.0.open(path, mode),
            OpenMode::Write { .. } => Err(Error::ReadOnly),
        }
    }
}

/// A volume label as a directory name: letters, digits, `-` and `_` kept,
/// anything else `_`; "DRIVE<n>" when there's none; unique among `taken`.
pub fn drive_dir_name(label: &str, n: usize, taken: &[String]) -> String {
    let clean: String = label.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let base = if clean.trim_matches('_').is_empty() { alloc::format!("DRIVE{n}") } else { clean };
    let mut name = base.clone();
    let mut k = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name = alloc::format!("{base}-{k}");
        k += 1;
    }
    name
}

fn same_partition(a: &crate::block::PartitionInfo, b: &crate::block::PartitionInfo) -> bool {
    Arc::as_ptr(&a.dev) as *const () == Arc::as_ptr(&b.dev) as *const () && a.first_lba == b.first_lba
}

/// Every FAT32 partition except the boot partition and EFI system partitions
/// (the PC's own ESPs), mounted read-only at /disks/<label>: C64 files the
/// owner put on the stick (or on another one) with Windows.
fn mount_other_drives(boot: Option<&crate::block::PartitionInfo>) -> Vec<String> {
    use crate::block::Scheme;
    let mut lines = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    for (i, p) in crate::block::partitions().into_iter().enumerate() {
        if boot.is_some_and(|b| same_partition(b, &p)) {
            continue;
        }
        let what = alloc::format!("{} #{}", p.dev.name(), p.index);
        let esp = match p.scheme {
            Scheme::Gpt { type_guid, .. } => type_guid == gpt::TYPE_ESP,
            Scheme::Mbr { kind, .. } => kind == 0xEF,
        };
        if esp {
            lines.push(alloc::format!("{what}: EFI system partition, not shown"));
            continue;
        }
        let vol = match fat::FatFs::mount(crate::block::PartitionDisk::new(&p)) {
            Ok(v) => v,
            Err(e) => {
                lines.push(alloc::format!("{what}: not FAT32 ({e:?}), not shown"));
                continue;
            }
        };
        let label = vol.info().label;
        let dir = drive_dir_name(&label, i + 1, &taken);
        let at = alloc::format!("/disks/{dir}");
        match mount(&at, Arc::new(ReadOnlyFs(Arc::new(vol)))) {
            Ok(()) => {
                lines.push(alloc::format!("{what} \"{label}\" at {at}, read-only"));
                taken.push(dir);
            }
            Err(e) => lines.push(alloc::format!("{what}: mount {at}: {e:?}")),
        }
    }
    lines
}

fn mount_storage() -> (StorageInfo, Option<crate::block::PartitionInfo>) {
    let (part, found_by) = match find_boot_partition() {
        Ok(x) => x,
        Err(problem) => return (StorageInfo { problem: Some(problem), ..Default::default() }, None),
    };
    let name = alloc::format!("{} #{}", part.dev.name(), part.index);
    let vol = match fat::FatFs::mount(crate::block::PartitionDisk::new(&part)) {
        Ok(v) => Arc::new(v),
        Err(e) => {
            return (StorageInfo { partition: Some(name), found_by, problem: Some(alloc::format!("not mountable: {e:?}")), ..Default::default() }, Some(part));
        }
    };
    let info = vol.info();
    let free_bytes = vol.free_bytes().unwrap_or(0);
    let fsys: Arc<dyn FileSystem> = vol;
    if let Err(e) = mount(BOOT_VOLUME, fsys.clone()) {
        return (StorageInfo { partition: Some(name), found_by, problem: Some(alloc::format!("mount: {e:?}")), ..Default::default() }, Some(part));
    }
    let mut problem = None;
    for d in DATA_DIRS {
        let r = match fsys.metadata(d) {
            Ok(m) if m.kind == Kind::Dir => Ok(()),
            Ok(_) => Err(Error::NotADirectory),
            Err(Error::NotFound) => fsys.create_dir(d),
            Err(e) => Err(e),
        };
        match r {
            Ok(()) => mount(&alloc::format!("/{d}"), Arc::new(fat::SubdirFs::new(fsys.clone(), d))).expect("mount data dir"),
            Err(e) => problem = Some(alloc::format!("/{d}: {e:?}")),
        }
    }
    (StorageInfo { partition: Some(name), found_by, label: info.label, was_dirty: info.was_dirty, free_bytes, problem, drives: Vec::new() }, Some(part))
}

/// Mounts the boot partition (after the block drivers ran). Missing storage is
/// logged, not fatal: VICE still runs from the ramdisk, just without saving.
pub fn init_storage() {
    STORAGE.call_once(|| {
        let (mut info, boot) = mount_storage();
        // /tmp, and the data directories the boot partition couldn't provide
        // (ISO boot), live in RAM: VICE needs somewhere to write (Phase 9).
        let _ = mount("/tmp", Arc::new(memfs::MemFs::new(MEMFS_LIMIT)));
        // /etc/resolv.conf, /etc/hosts, generated (DNS for user programs).
        let _ = mount("/etc", Arc::new(etcfs::EtcFs));
        let have: Vec<String> = mounts().into_iter().map(|(at, _)| at).collect();
        for d in DATA_DIRS {
            let at = alloc::format!("/{d}");
            if !have.contains(&at) {
                let _ = mount(&at, Arc::new(memfs::MemFs::new(MEMFS_LIMIT)));
            }
        }
        // After /disks exists (on the stick or in RAM).
        info.drives = mount_other_drives(boot.as_ref());
        info
    });
}

/// Upper bound for the contents of each RAM filesystem.
const MEMFS_LIMIT: usize = 16 << 20;

pub fn storage_info() -> StorageInfo {
    STORAGE.get().cloned().unwrap_or_default()
}

pub fn report() {
    let s = storage_info();
    match (&s.partition, &s.problem) {
        (Some(p), None) => kprintln!(
            "fs.boot-volume: {p} \"{}\" found by {}, {} MiB free{}",
            s.label,
            s.found_by,
            s.free_bytes >> 20,
            if s.was_dirty { ", was not cleanly unmounted" } else { "" }
        ),
        (Some(p), Some(e)) => kprintln!("fs.boot-volume: {p}: {e}"),
        (None, Some(e)) => kprintln!("fs.boot-volume: none ({e})"),
        (None, None) => kprintln!("fs.boot-volume: not searched yet"),
    }
    for d in &s.drives {
        kprintln!("fs.drive: {d}");
    }
    let r = ramdisk_info();
    match &r.problem {
        None => kprintln!("fs.ramdisk: {} files, {} KiB, mounted at /", r.files, r.bytes / 1024),
        Some(p) => kprintln!("fs.ramdisk: none ({p})"),
    }
    // The ROMs VICE sees: built into the ramdisk (development images) and
    // copied from the stick's `roms` folder (ADR 0035; empty until VICE's
    // start has looked).
    let count = |d: &str| read_dir(d).map(|v| v.iter().filter(|e| e.name.ends_with(".bin")).count()).unwrap_or(0);
    let stick = if crate::romset::searched() { alloc::format!("{} + {}", count("/romset/C64"), count("/romset/DRIVES")) } else { "not searched yet".into() };
    kprintln!("fs.roms: built in {} + {}, from the stick {stick} (C64 + drives)", count("/vice/C64"), count("/vice/DRIVES"));
    for (at, kind) in mounts() {
        kprintln!("fs.mount: {at} {kind}");
    }
}
