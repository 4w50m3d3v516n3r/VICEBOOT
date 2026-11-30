//! Virtual filesystem (Phase 4, ADR 0012): a mount table of filesystems, looked
//! up by longest path prefix. Paths are absolute, `/`-separated, UTF-8.
//!
//! - Phase 4a: the read-only ramdisk (Limine module, ustar) mounted at `/`.
//! - Phase 4b: FAT32 partitions on block devices join the table.
//!
//! Filesystems see paths relative to their mount point, normalized: no leading or
//! trailing `/`, no `.`/`..`, `""` = the filesystem's root.

pub mod ramfs;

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
    m.sort_by(|a, b| b.at.len().cmp(&a.at.len()));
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

pub fn report() {
    let r = ramdisk_info();
    match &r.problem {
        None => kprintln!("fs.ramdisk: {} files, {} KiB, mounted at /", r.files, r.bytes / 1024),
        Some(p) => kprintln!("fs.ramdisk: none ({p})"),
    }
    let roms: Vec<String> = read_dir("/roms").map(|v| v.into_iter().map(|e| e.name).collect()).unwrap_or_default();
    if roms.is_empty() {
        kprintln!("fs.roms: none");
    } else {
        kprintln!("fs.roms: {}", roms.join(" "));
    }
    for (at, kind) in mounts() {
        kprintln!("fs.mount: {at} {kind}");
    }
}
