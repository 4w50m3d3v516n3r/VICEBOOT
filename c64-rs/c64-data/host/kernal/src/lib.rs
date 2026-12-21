//! What c64-data uses of c64-kernal, with disk drives that only exist in the PC's memory.
//!
//! A drive keeps the last record in its memory and writes it when it goes to another one, as a 1541 does. `power_off_at`
//! lets the power go at a write: `panic!` with `PowerCut`, and the record is written, is not written, or is torn.

use std::cell::RefCell;
use std::collections::BTreeMap;

pub mod clock {
    pub fn ticks() -> u32 {
        super::with(|w| {
            w.ticks += 12345;
            w.ticks
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Record {
    Empty,
    Written(Vec<u8>),
    Torn,
}

#[derive(Clone, Debug)]
pub enum Content {
    Text(Vec<u8>),
    Records { size: usize, records: Vec<Record> },
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub files: BTreeMap<String, Content>,
    /// Blocks on the disk.
    pub room: usize,
    pub there: bool,
    pub protected: bool,
    /// A changed record that isn't on the disk yet: file, number, bytes.
    pub pending: Option<(String, usize, Vec<u8>)>,
    pub open: usize,
}

impl Drive {
    pub fn used(&self) -> usize {
        self.files.values().map(|f| match f {
            Content::Text(t) => t.len().div_ceil(254),
            Content::Records { size, records } => (records.len() * size).div_ceil(254),
        }).sum()
    }

    /// What was written last gets onto the disk, unless it is this record.
    pub fn flush(&mut self, except: usize) {
        if let Some((name, number, data)) = self.pending.take() {
            if number == except {
                self.pending = Some((name, number, data));
            } else if let Some(Content::Records { records, .. }) = self.files.get_mut(&name) {
                records[number - 1] = Record::Written(data);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    /// The drive had no time to write what it had in its memory.
    Lost,
    /// It had.
    Written,
    /// The power went in the middle of the block.
    Torn,
}

pub struct PowerCut;

/// A file of the RAM disk (`c64-expansion-host`): its bytes, also those after its length that a program wrote while it
/// grew; the length in its directory entry; finished.
#[derive(Clone, Debug)]
pub struct RamFile {
    pub bytes: Vec<u8>,
    pub len: usize,
    pub finished: bool,
}

pub struct World {
    pub drives: BTreeMap<u8, Drive>,
    pub selected: u8,
    pub ticks: u32,
    pub writes: usize,
    pub reads: usize,
    pub cut: Option<(usize, Cut)>,
    /// The power is off.
    pub dead: bool,
    /// All accesses fail from here on, for this many.
    pub fail: Option<(usize, usize, disk::Error)>,
    /// With `fail`: writing works, and fails only afterwards.
    pub late: bool,
    /// The RAM disk's files, and its blocks.
    pub ram: BTreeMap<String, RamFile>,
    pub ram_room: usize,
}

thread_local! {
    static WORLD: RefCell<World> = const { RefCell::new(World { drives: BTreeMap::new(), selected: 8, ticks: 0, writes: 0, reads: 0, cut: None, dead: false, fail: None, late: false, ram: BTreeMap::new(), ram_room: 0 }) };
}

pub fn with<R>(f: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with(|w| f(&mut w.borrow_mut()))
}

/// Empty disks of this size in these drives, and an empty RAM disk of this size.
pub fn new_disks(drives: &[u8], room: usize) {
    with(|w| {
        (w.ram, w.ram_room) = (BTreeMap::new(), room);
        w.drives = drives.iter().map(|d| (*d, Drive { files: BTreeMap::new(), room, there: true, protected: false, pending: None, open: 0 })).collect();
        (w.selected, w.writes, w.reads, w.cut, w.dead, w.fail, w.late) = (drives[0], 0, 0, None, false, None, false);
    });
}

/// The C64 and the drives are switched on again.
pub fn power_on() {
    with(|w| {
        (w.cut, w.dead) = (None, false);
        for d in w.drives.values_mut() {
            (d.pending, d.open) = (None, 0);
        }
    });
}

impl World {
    /// Before a write: does the power go now?
    pub fn count_write(&mut self) {
        if self.cut_now().is_some() {
            std::panic::panic_any(PowerCut);
        }
    }

    /// Before a write: does the power go now? Then the drives are done with, and the caller does its part of the cut
    /// and panics with `PowerCut`.
    pub fn cut_now(&mut self) -> Option<Cut> {
        self.writes += 1;
        if let Some((at, how)) = self.cut
            && self.writes > at
        {
            for d in self.drives.values_mut() {
                match how {
                    Cut::Lost => d.pending = None,
                    Cut::Written => d.flush(0),
                    Cut::Torn => {
                        if let Some((name, number, _)) = d.pending.take()
                            && let Some(Content::Records { records, .. }) = d.files.get_mut(&name)
                        {
                            records[number - 1] = Record::Torn;
                        }
                    }
                }
            }
            self.dead = true;
            return Some(how);
        }
        None
    }

    /// For writing: the error that comes when it is done.
    pub fn late_error(&mut self) -> Option<disk::Error> {
        match &mut self.fail {
            Some((after @ 0, count, e)) if self.late && *count > 0 => {
                *count -= 1;
                // Not for the `access` that comes now.
                *after = 1;
                Some(*e)
            }
            _ => None,
        }
    }

    pub fn access(&mut self, drive: u8) -> Result<&mut Drive, disk::Error> {
        if self.dead {
            return Err(disk::Error::NoDrive);
        }
        if let Some((after, count, e)) = &mut self.fail {
            if *after > 0 {
                *after -= 1;
            } else if *count > 0 {
                *count -= 1;
                return Err(*e);
            }
        }
        let d = self.drives.get_mut(&drive).ok_or(disk::Error::NoDrive)?;
        if d.there { Ok(d) } else { Err(disk::Error::NoDisk) }
    }
}

pub mod disk {
    use core::fmt;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Error {
        NoDrive, NoDisk, NotFound, FileExists, DiskFull, Unfinished, WriteProtected, WrongType, TooManyFiles, BadName, TooBig, ReadError, RecordSize, NoSuchBlock, WrongDrive, Drive(u8),
    }

    impl fmt::Display for Error {
        fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
            write!(f, "{self:?}")
        }
    }

    pub fn select(drive: u8) {
        super::with(|w| w.selected = drive);
    }

    pub fn check_name(name: &str, _pattern: bool) -> Result<(), Error> {
        if name.is_empty() || name.len() > 16 { Err(Error::BadName) } else { Ok(()) }
    }

    pub fn selected() -> u8 {
        super::with(|w| w.selected)
    }
}

pub mod file {
    use super::disk::Error;
    use super::{Content, with};

    pub struct File {
        drive: u8,
        name: String,
        at: usize,
        data: Vec<u8>,
        writing: bool,
    }

    impl File {
        pub fn open(name: &str) -> Result<File, Error> {
            with(|w| {
                let drive = w.selected;
                let d = w.access(drive)?;
                match d.files.get(name) {
                    None => Err(Error::NotFound),
                    // Without a type, a 1541 opens it as what it is.
                    Some(Content::Records { .. }) => {
                        d.open += 1;
                        Ok(File { drive, name: name.into(), at: 0, data: Vec::new(), writing: false })
                    }
                    Some(Content::Text(t)) => {
                        let data = t.clone();
                        d.open += 1;
                        Ok(File { drive, name: name.into(), at: 0, data, writing: false })
                    }
                }
            })
        }

        pub fn special(before: &[u8], name: &str, mode: &[u8]) -> Result<File, Error> {
            assert!(before.is_empty() && mode == b",S,R");
            let relative = with(|w| {
                let drive = w.selected;
                Ok(matches!(w.access(drive)?.files.get(name), Some(Content::Records { .. })))
            })?;
            if relative { Err(Error::WrongType) } else { File::open(name) }
        }

        pub fn create(name: &str) -> Result<File, Error> {
            with(|w| {
                let drive = w.selected;
                let d = w.access(drive)?;
                if d.files.contains_key(name) {
                    return Err(Error::FileExists);
                }
                d.open += 1;
                Ok(File { drive, name: name.into(), at: 0, data: Vec::new(), writing: true })
            })
        }

        pub fn read_line<'a>(&mut self, buffer: &'a mut [u8]) -> Result<Option<&'a str>, Error> {
            let mut n = 0;
            while n < buffer.len() && self.at < self.data.len() {
                buffer[n] = self.data[self.at];
                self.at += 1;
                n += 1;
                if buffer[n - 1] == b'\n' {
                    return Ok(Some(std::str::from_utf8(&buffer[..n - 1]).unwrap()));
                }
            }
            Ok(if n == 0 { None } else { Some(std::str::from_utf8(&buffer[..n]).unwrap()) })
        }

        pub fn close(mut self) -> Result<(), Error> {
            let (drive, name, data) = (self.drive, self.name.clone(), std::mem::take(&mut self.data));
            if self.writing {
                with(|w| w.access(drive).map(|d| d.files.insert(name, Content::Text(data)))).map(|_| ())
            } else {
                Ok(())
            }
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            with(|w| w.drives.get_mut(&self.drive).map(|d| d.open = d.open.saturating_sub(1)));
        }
    }

    impl core::fmt::Write for File {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            self.data.extend(s.bytes());
            Ok(())
        }
    }
}
