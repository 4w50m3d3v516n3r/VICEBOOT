//! FAT32 volumes in the VFS (Phase 4b, ADR 0013), and `SubdirFs`, which mounts
//! one directory of a filesystem somewhere else (`/config` = `config/` on the
//! boot partition).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use spin::Mutex;

use super::{DirEntry, Error, File, FileSystem, Kind, Metadata, OpenMode, Result};
use crate::block::PartitionDisk;

fn map(e: fat32::Error) -> Error {
    match e {
        fat32::Error::NotFound => Error::NotFound,
        fat32::Error::NotADirectory => Error::NotADirectory,
        fat32::Error::IsADirectory => Error::IsADirectory,
        fat32::Error::AlreadyExists => Error::AlreadyExists,
        fat32::Error::NotEmpty => Error::NotEmpty,
        fat32::Error::NoSpace => Error::NoSpace,
        fat32::Error::InvalidName => Error::InvalidPath,
        fat32::Error::Busy => Error::Busy,
        fat32::Error::TooLarge => Error::NoSpace,
        fat32::Error::BadHandle => Error::ReadOnly,
        fat32::Error::Corrupt(why) => {
            crate::kprintln!("fat32: corrupt: {why}");
            Error::Io
        }
        fat32::Error::NotFat32(_) | fat32::Error::Io => Error::Io,
    }
}

fn clock() -> fat32::DateTime {
    let t = crate::rtc::datetime();
    fat32::DateTime { year: t.year, month: t.month, day: t.day, hour: t.hour, minute: t.minute, second: t.second }
}

pub type Volume = fat32::Fs<PartitionDisk>;

pub struct FatFs {
    vol: Arc<Mutex<Volume>>,
}

impl FatFs {
    pub fn mount(disk: PartitionDisk) -> core::result::Result<FatFs, fat32::Error> {
        Ok(FatFs { vol: Arc::new(Mutex::new(fat32::Fs::mount(disk, clock)?)) })
    }

    pub fn info(&self) -> fat32::Info {
        self.vol.lock().info()
    }

    pub fn free_bytes(&self) -> Result<u64> {
        let mut v = self.vol.lock();
        let c = v.free_clusters().map_err(map)?;
        Ok(c as u64 * v.info().bytes_per_cluster as u64)
    }
}

struct FatFile {
    vol: Arc<Mutex<Volume>>,
    h: fat32::Handle,
}

impl File for FatFile {
    fn size(&self) -> u64 {
        self.vol.lock().size(self.h).unwrap_or(0) as u64
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<usize> {
        self.vol.lock().read_at(self.h, offset, buf).map_err(map)
    }
    fn write_at(&mut self, offset: u64, buf: &[u8]) -> Result<usize> {
        self.vol.lock().write_at(self.h, offset, buf).map_err(map)
    }
    fn set_len(&mut self, len: u64) -> Result<()> {
        self.vol.lock().set_len(self.h, len).map_err(map)
    }
    fn sync(&mut self) -> Result<()> {
        self.vol.lock().sync().map_err(map)
    }
}

impl Drop for FatFile {
    fn drop(&mut self) {
        if let Err(e) = self.vol.lock().close(self.h) {
            crate::kprintln!("fat32: closing a file: {e:?}");
        }
    }
}

impl FileSystem for FatFs {
    fn kind(&self) -> &'static str {
        "fat32"
    }
    fn metadata(&self, path: &str) -> Result<Metadata> {
        let s = self.vol.lock().metadata(path).map_err(map)?;
        Ok(Metadata { kind: if s.is_dir { Kind::Dir } else { Kind::File }, size: s.size as u64 })
    }
    fn read_dir(&self, path: &str) -> Result<Vec<DirEntry>> {
        let v = self.vol.lock().read_dir(path).map_err(map)?;
        Ok(v.into_iter()
            .map(|e| DirEntry { name: e.name, kind: if e.is_dir { Kind::Dir } else { Kind::File }, size: e.size as u64 })
            .collect())
    }
    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
        let (w, c, t) = match mode {
            OpenMode::Read => (false, false, false),
            OpenMode::Write { create, truncate } => (true, create, truncate),
        };
        let h = self.vol.lock().open(path, w, c, t).map_err(map)?;
        Ok(Box::new(FatFile { vol: self.vol.clone(), h }))
    }
    fn create_dir(&self, path: &str) -> Result<()> {
        self.vol.lock().create_dir(path).map_err(map)
    }
    fn remove(&self, path: &str) -> Result<()> {
        self.vol.lock().remove(path).map_err(map)
    }
    fn rename(&self, from: &str, to: &str) -> Result<()> {
        self.vol.lock().rename(from, to).map_err(map)
    }
    fn read_only(&self) -> bool {
        false
    }
}

/// A directory of another filesystem, as a filesystem of its own.
pub struct SubdirFs {
    fs: Arc<dyn FileSystem>,
    dir: String,
}

impl SubdirFs {
    pub fn new(fs: Arc<dyn FileSystem>, dir: &str) -> SubdirFs {
        SubdirFs { fs, dir: dir.into() }
    }
    fn p(&self, path: &str) -> String {
        if path.is_empty() { self.dir.clone() } else { format!("{}/{path}", self.dir) }
    }
}

impl FileSystem for SubdirFs {
    fn kind(&self) -> &'static str {
        self.fs.kind()
    }
    fn metadata(&self, path: &str) -> Result<Metadata> {
        self.fs.metadata(&self.p(path))
    }
    fn read_dir(&self, path: &str) -> Result<Vec<DirEntry>> {
        self.fs.read_dir(&self.p(path))
    }
    fn open(&self, path: &str, mode: OpenMode) -> Result<Box<dyn File>> {
        self.fs.open(&self.p(path), mode)
    }
    fn create_dir(&self, path: &str) -> Result<()> {
        if path.is_empty() {
            return Err(Error::AlreadyExists);
        }
        self.fs.create_dir(&self.p(path))
    }
    fn remove(&self, path: &str) -> Result<()> {
        if path.is_empty() {
            return Err(Error::Busy); // the mount point itself
        }
        self.fs.remove(&self.p(path))
    }
    fn rename(&self, from: &str, to: &str) -> Result<()> {
        if from.is_empty() || to.is_empty() {
            return Err(Error::Busy);
        }
        self.fs.rename(&self.p(from), &self.p(to))
    }
    fn read_only(&self) -> bool {
        self.fs.read_only()
    }
}
