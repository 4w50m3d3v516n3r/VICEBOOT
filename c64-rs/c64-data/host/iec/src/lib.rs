//! Relative files as c64-iec's `Records` gives them, on the disks of `c64-kernal-host`.

use c64_kernal::disk::Error;
use c64_kernal::{Content, Record, with};

pub struct Records {
    drive: u8,
    name: String,
    size: usize,
}

impl Records {
    pub fn open(name: &str, size: u8) -> Result<Records, Error> {
        with(|w| {
            let drive = w.selected;
            let d = w.access(drive)?;
            if d.open != 0 {
                return Err(Error::TooManyFiles);
            }
            if !d.files.contains_key(name) {
                if d.protected {
                    return Err(Error::WriteProtected);
                }
                d.files.insert(name.into(), Content::Records { size: size as usize, records: vec![Record::Empty] });
            }
            match d.files.get(name) {
                Some(Content::Records { size: s, .. }) if *s == size as usize => {}
                Some(Content::Records { .. }) => return Err(Error::RecordSize),
                _ => return Err(Error::WrongType),
            }
            d.open += 1;
            Ok(Records { drive, name: name.into(), size: size as usize })
        })
    }

    pub fn read(&mut self, number: u16, buffer: &mut [u8]) -> Result<bool, Error> {
        with(|w| {
            w.reads += 1;
            let d = w.access(self.drive)?;
            d.flush(number as usize);
            buffer.fill(0);
            let data = match &d.pending {
                Some((_, _, data)) => data.clone(),
                None => {
                    let Some(Content::Records { records, .. }) = d.files.get(&self.name) else { panic!("{} is gone", self.name) };
                    match records.get(number as usize - 1) {
                        None | Some(Record::Empty) => return Ok(false),
                        Some(Record::Torn) => {
                            // Something of it may have come already.
                            buffer.iter_mut().take(9).for_each(|b| *b = 0x55);
                            return Err(Error::ReadError);
                        }
                        Some(Record::Written(data)) => data.clone(),
                    }
                }
            };
            // The drive leaves out the zeros at the end.
            let end = data.iter().rposition(|b| *b != 0).map_or(1, |i| i + 1).min(buffer.len());
            buffer[..end].copy_from_slice(&data[..end]);
            Ok(!(end == 1 && buffer[0] == 0xFF))
        })
    }

    pub fn write(&mut self, number: u16, data: &[u8]) -> Result<(), Error> {
        assert!(number >= 1 && data.len() <= self.size && !data.is_empty());
        with(|w| {
            let late = w.late_error();
            let d = w.access(self.drive)?;
            if d.protected {
                return Err(Error::WriteProtected);
            }
            d.flush(number as usize);
            let (room, used, open) = (d.room, d.used(), d.open);
            let Some(Content::Records { records, .. }) = d.files.get_mut(&self.name) else { panic!("{} is gone", self.name) };
            let more = (number as usize).saturating_sub(records.len());
            if more > 0 {
                if open > 1 {
                    return Err(Error::TooManyFiles);
                }
                if used + more > room {
                    return Err(Error::DiskFull);
                }
                records.resize(number as usize, Record::Empty);
            }
            let mut b = data.to_vec();
            b.resize(self.size, 0);
            let pending = d.pending.take();
            assert!(pending.is_none_or(|p| p.1 == number as usize));
            d.pending = Some((self.name.clone(), number as usize, b));
            w.count_write();
            late.map_or(Ok(()), Err)
        })
    }

    pub fn turn_to(&mut self, number: u16) -> Result<bool, Error> {
        with(|w| {
            let late = w.late_error();
            let d = w.access(self.drive)?;
            d.flush(number as usize);
            let Some(Content::Records { records, .. }) = d.files.get(&self.name) else { panic!("{} is gone", self.name) };
            late.map_or(Ok(number as usize <= records.len()), Err)
        })
    }

    pub fn close(self) -> Result<(), Error> {
        with(|w| {
            w.access(self.drive)?.flush(0);
            Ok(())
        })
    }
}

impl Drop for Records {
    fn drop(&mut self) {
        with(|w| w.drives.get_mut(&self.drive).map(|d| {
            d.flush(0);
            d.open = d.open.saturating_sub(1);
        }));
    }
}
