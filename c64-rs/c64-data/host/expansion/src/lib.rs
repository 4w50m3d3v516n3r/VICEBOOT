//! What c64-data uses of c64-expansion: a RAM disk in the PC's memory, in the world of `c64-kernal-host`.
//!
//! Its files behave as `c64_expansion::ramdisk`'s: a file that grows is unfinished until it is closed (or flushed),
//! `open_file` refuses one then, and `finish` gives it back the length it had when it was finished last. `power_off_at`
//! lets the power go at a write: it is lost, done, or done half. (A real REU or GeoRAM forgets everything without power;
//! here the power cut stands for a program that stops, and the RAM disk keeps what it has.)

use c64_kernal::disk::Error;
use c64_kernal::{Cut, PowerCut, RamFile, with};

/// The RAM disk of the world: `new_disks` empties it.
#[derive(Clone, Copy)]
pub struct RamDisk(());

pub mod ramdisk {
    pub use super::{File, RamDisk};
}

/// What one block has.
const BLOCK: usize = 256;

impl RamDisk {
    /// For the tests.
    pub fn mock() -> RamDisk {
        RamDisk(())
    }

    pub fn free_blocks(&self) -> u16 {
        with(|w| (w.ram_room - w.ram.values().map(|f| f.bytes.len().div_ceil(BLOCK)).sum::<usize>()) as u16)
    }

    pub fn create(&self, name: &str) -> Result<File, Error> {
        check(name)?;
        with(|w| {
            if w.dead {
                return Err(Error::NoDrive);
            }
            if w.ram.contains_key(name) {
                return Err(Error::FileExists);
            }
            w.ram.insert(name.into(), RamFile { bytes: Vec::new(), len: 0, finished: false });
            Ok(File { name: name.into(), at: 0, len: 0, written: true })
        })
    }

    pub fn open_file(&self, name: &str) -> Result<File, Error> {
        check(name)?;
        with(|w| match w.ram.get(name) {
            None => Err(Error::NotFound),
            Some(f) if !f.finished => Err(Error::Unfinished),
            Some(f) => Ok(File { name: name.into(), at: 0, len: f.len, written: false }),
        })
    }

    pub fn finish(&self, name: &str) -> Result<(), Error> {
        check(name)?;
        with(|w| match w.ram.get_mut(name) {
            None => Err(Error::NotFound),
            Some(f) => {
                f.finished = true;
                Ok(())
            }
        })
    }
}

fn check(name: &str) -> Result<(), Error> {
    if name.is_empty() || name.len() > 16 { Err(Error::BadName) } else { Ok(()) }
}

pub struct File {
    name: String,
    at: usize,
    len: usize,
    written: bool,
}

impl File {
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        with(|w| {
            if w.dead {
                return Err(Error::NoDrive);
            }
            w.reads += 1;
            let f = &w.ram[&self.name];
            let n = buffer.len().min(self.len - self.at);
            buffer[..n].copy_from_slice(&f.bytes[self.at..self.at + n]);
            self.at += n;
            Ok(n)
        })
    }

    pub fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        // After a power cut, as the drives: the program is gone, but what it leaves behind still tries.
        if with(|w| w.dead) {
            return Err(Error::NoDrive);
        }
        let cut = with(|w| w.cut_now());
        let data = match cut {
            Some(Cut::Lost) => std::panic::panic_any(PowerCut),
            Some(Cut::Torn) => &data[..data.len() / 2],
            _ => data,
        };
        let r = with(|w| {
            let used: usize = w.ram.values().map(|f| f.bytes.len().div_ceil(BLOCK)).sum();
            let room = w.ram_room;
            let f = w.ram.get_mut(&self.name).expect("the file is gone");
            // As many as there are blocks for.
            let mut end = self.at + data.len();
            let mut full = false;
            let have = f.bytes.len().div_ceil(BLOCK);
            if end.div_ceil(BLOCK) > have && end.div_ceil(BLOCK) - have > room - used {
                end = (have + room - used) * BLOCK;
                full = true;
            }
            if f.bytes.len() < end {
                f.bytes.resize(end, 0);
            }
            f.bytes[self.at..end].copy_from_slice(&data[..end - self.at]);
            self.at = end;
            if end > self.len {
                self.len = end;
                if !self.written {
                    self.written = true;
                    f.finished = false;
                }
            }
            if full { Err(Error::DiskFull) } else { Ok(()) }
        });
        if cut.is_some() {
            std::panic::panic_any(PowerCut);
        }
        r
    }

    pub fn seek(&mut self, at: u32) {
        self.at = (at as usize).min(self.len);
    }

    pub fn position(&self) -> u32 {
        self.at as u32
    }

    pub fn len(&self) -> u32 {
        self.len as u32
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn flush(&mut self) {
        if self.written && !with(|w| w.dead) {
            with(|w| {
                let f = w.ram.get_mut(&self.name).expect("the file is gone");
                (f.len, f.finished) = (self.len, true);
            });
            self.written = false;
        }
    }

    pub fn close(self) {}
}

impl Drop for File {
    fn drop(&mut self) {
        self.flush();
    }
}
