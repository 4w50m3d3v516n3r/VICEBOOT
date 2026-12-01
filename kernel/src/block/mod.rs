//! Block devices (Phase 4b, ADR 0013): AHCI, NVMe and USB mass storage all
//! register here; GPT partitions are found on every device; the FAT32 boot
//! partition is mounted into the VFS (`fs::storage`).
//!
//! Drivers poll (no interrupts yet): storage I/O happens at boot and on config
//! or disk-image writes, never in a hot path.

pub mod ahci;
pub mod nvme;

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use spin::Mutex;

use crate::kprintln;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockError {
    /// Request outside the device (or partition).
    OutOfRange,
    /// Buffer is not a whole number of blocks.
    BadBuffer,
    /// The device reported an error (details in the log).
    Device,
    Timeout,
    NoMemory,
}

impl fmt::Display for BlockError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = match self {
            BlockError::OutOfRange => "out of range",
            BlockError::BadBuffer => "buffer not a multiple of the block size",
            BlockError::Device => "device error",
            BlockError::Timeout => "timeout",
            BlockError::NoMemory => "no memory",
        };
        f.write_str(s)
    }
}

pub type Result<T> = core::result::Result<T, BlockError>;

pub trait BlockDevice: Send + Sync {
    /// Short unique name for the log: "ahci0.p1", "nvme0.n1", "usb3".
    fn name(&self) -> &str;
    /// Model/product string as the device reports it.
    fn model(&self) -> &str;
    fn block_size(&self) -> usize;
    fn blocks(&self) -> u64;
    /// Reads whole blocks starting at `lba`.
    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<()>;
    fn write(&self, lba: u64, buf: &[u8]) -> Result<()>;
    /// Everything written is on stable storage (the drive's write cache flushed).
    fn flush(&self) -> Result<()>;
}

/// Checks a request against the device: whole blocks, inside the device.
pub fn check(dev: &dyn BlockDevice, lba: u64, len: usize) -> Result<u64> {
    let bs = dev.block_size();
    if !len.is_multiple_of(bs) {
        return Err(BlockError::BadBuffer);
    }
    let n = (len / bs) as u64;
    if lba.checked_add(n).is_none_or(|end| end > dev.blocks()) {
        return Err(BlockError::OutOfRange);
    }
    Ok(n)
}

#[derive(Clone)]
pub struct PartitionInfo {
    pub dev: Arc<dyn BlockDevice>,
    pub gpt: gpt::Partition,
    pub disk_guid: gpt::Guid,
}

static DEVICES: Mutex<Vec<Arc<dyn BlockDevice>>> = Mutex::new(Vec::new());
static PARTITIONS: Mutex<Vec<PartitionInfo>> = Mutex::new(Vec::new());
/// One line per device that has no usable GPT (why), for the report.
static NO_GPT: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Adds a device and reads its partition table.
pub fn register(dev: Arc<dyn BlockDevice>) {
    let bs = dev.block_size();
    let r = gpt::read(bs, dev.blocks(), |lba, buf| dev.read(lba, buf));
    match r {
        Ok(g) => {
            if g.used_backup {
                kprintln!("block: {}: primary GPT damaged, using the backup table", dev.name());
            }
            let mut p = PARTITIONS.lock();
            for part in g.partitions {
                p.push(PartitionInfo { dev: dev.clone(), gpt: part, disk_guid: g.disk_guid });
            }
        }
        Err(gpt::Error::Invalid { primary: gpt::Problem::NoSignature, backup: gpt::Problem::NoSignature }) => {
            NO_GPT.lock().push(format!("{}: no GPT", dev.name()));
        }
        Err(e) => NO_GPT.lock().push(format!("{}: GPT unusable: {e:?}", dev.name())),
    }
    DEVICES.lock().push(dev);
}

pub fn devices() -> Vec<Arc<dyn BlockDevice>> {
    DEVICES.lock().clone()
}

pub fn partitions() -> Vec<PartitionInfo> {
    PARTITIONS.lock().clone()
}

/// Finds all controllers and their drives.
pub fn init() {
    ahci::init();
    nvme::init();
    crate::usb::msc::attach_all();
}

fn size_text(bytes: u64) -> String {
    if bytes >= 10 << 30 {
        format!("{} GiB", bytes >> 30)
    } else {
        format!("{} MiB", bytes >> 20)
    }
}

pub fn report() {
    let devs = devices();
    if devs.is_empty() {
        kprintln!("block: no drives");
    }
    for d in &devs {
        kprintln!(
            "block.dev: {} \"{}\" {} x {} B ({})",
            d.name(),
            d.model(),
            d.blocks(),
            d.block_size(),
            size_text(d.blocks() * d.block_size() as u64)
        );
    }
    for l in NO_GPT.lock().iter() {
        kprintln!("block.gpt: {l}");
    }
    for p in partitions() {
        let kind = match p.gpt.type_guid {
            gpt::TYPE_ESP => "ESP",
            gpt::TYPE_BASIC_DATA => "basic-data",
            _ => "other",
        };
        kprintln!(
            "block.part: {} #{} \"{}\" {kind} LBA {}..{} ({}) guid {}",
            p.dev.name(),
            p.gpt.index,
            p.gpt.name,
            p.gpt.first_lba,
            p.gpt.last_lba,
            size_text(p.gpt.blocks() * p.dev.block_size() as u64),
            p.gpt.unique_guid
        );
    }
}

/// A partition as a `fat32::Disk`: block numbers relative to its start,
/// bounds-checked against its end.
pub struct PartitionDisk {
    dev: Arc<dyn BlockDevice>,
    first: u64,
    count: u64,
}

impl PartitionDisk {
    pub fn new(p: &PartitionInfo) -> PartitionDisk {
        PartitionDisk { dev: p.dev.clone(), first: p.gpt.first_lba, count: p.gpt.blocks() }
    }

    fn range(&self, block: u64, len: usize) -> core::result::Result<u64, fat32::DiskError> {
        let n = (len / self.dev.block_size()) as u64;
        if !len.is_multiple_of(self.dev.block_size()) || block.checked_add(n).is_none_or(|e| e > self.count) {
            return Err(fat32::DiskError);
        }
        Ok(self.first + block)
    }
}

impl fat32::Disk for PartitionDisk {
    fn block_size(&self) -> usize {
        self.dev.block_size()
    }
    fn blocks(&self) -> u64 {
        self.count
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> core::result::Result<(), fat32::DiskError> {
        let lba = self.range(block, buf.len())?;
        self.dev.read(lba, buf).map_err(|e| {
            kprintln!("block: {} read LBA {lba} x{}: {e}", self.dev.name(), buf.len() / self.dev.block_size());
            fat32::DiskError
        })
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> core::result::Result<(), fat32::DiskError> {
        let lba = self.range(block, buf.len())?;
        self.dev.write(lba, buf).map_err(|e| {
            kprintln!("block: {} write LBA {lba} x{}: {e}", self.dev.name(), buf.len() / self.dev.block_size());
            fat32::DiskError
        })
    }
    fn flush(&mut self) -> core::result::Result<(), fat32::DiskError> {
        self.dev.flush().map_err(|e| {
            kprintln!("block: {} flush: {e}", self.dev.name());
            fat32::DiskError
        })
    }
}

/// A block device in RAM (tests).
pub struct RamDisk {
    name: String,
    bs: usize,
    data: Mutex<Vec<u8>>,
}

impl RamDisk {
    pub fn new(name: &str, bs: usize, data: Vec<u8>) -> RamDisk {
        assert!(data.len().is_multiple_of(bs));
        RamDisk { name: name.into(), bs, data: Mutex::new(data) }
    }
    pub fn zeroed(name: &str, bs: usize, blocks: usize) -> RamDisk {
        RamDisk::new(name, bs, vec![0; bs * blocks])
    }
    pub fn contents(&self) -> Vec<u8> {
        self.data.lock().clone()
    }
}

impl BlockDevice for RamDisk {
    fn name(&self) -> &str {
        &self.name
    }
    fn model(&self) -> &str {
        "RAM disk"
    }
    fn block_size(&self) -> usize {
        self.bs
    }
    fn blocks(&self) -> u64 {
        (self.data.lock().len() / self.bs) as u64
    }
    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<()> {
        check(self, lba, buf.len())?;
        let o = lba as usize * self.bs;
        buf.copy_from_slice(&self.data.lock()[o..o + buf.len()]);
        Ok(())
    }
    fn write(&self, lba: u64, buf: &[u8]) -> Result<()> {
        check(self, lba, buf.len())?;
        let o = lba as usize * self.bs;
        self.data.lock()[o..o + buf.len()].copy_from_slice(buf);
        Ok(())
    }
    fn flush(&self) -> Result<()> {
        Ok(())
    }
}
