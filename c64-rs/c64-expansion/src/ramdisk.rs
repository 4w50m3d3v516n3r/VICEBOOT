//! A RAM disk in the expansion: files with names, as on a floppy, two hundred times as fast (ADR 0083).
//!
//! **New to the C64?** A disk drive is slow: a 1541 reads about 400 bytes a second. An REU or a GeoRAM holds as much
//! as a stack of floppies, and nothing of it is lost when a program ends or the C64 is reset; only switching it off
//! loses it. A RAM disk uses it the way programs already use a disk: files with names, a directory, load and save. Copy
//! your work to a real disk ([`RamDisk::copy_to_drive`]) before the power goes off.
//!
//! ```ignore
//! let mut found = expansion::find().expect("an expansion");
//! let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
//! ram.save("picture", 0x2000, 8000)?;
//! ram.load("picture")?;
//! # Ok::<(), disk::Error>(())
//! ```
//!
//! # Where to find what
//!
//! | You want to | Look at |
//! |---|---|
//! | the RAM disk, made new if there is none | [`RamDisk::open`], [`RamDisk::on`] |
//! | save and load memory, as with LOAD and SAVE | [`RamDisk::save`], [`RamDisk::load`], [`RamDisk::load_to`] |
//! | read and write a file a piece at a time, anywhere in it | [`File`] ([`RamDisk::create`], [`RamDisk::open_file`]) |
//! | see what is on it | [`RamDisk::directory`], [`RamDisk::free_blocks`] |
//! | delete and rename | [`RamDisk::delete`], [`RamDisk::rename`] |
//! | copy files from and to a disk drive | [`RamDisk::copy_from_drive`], [`RamDisk::copy_to_drive`] |
//!
//! # How it is stored
//!
//! In blocks of 256 bytes, all of them for data: unlike a 1541, which keeps the link to a file's next block in the
//! block itself (and so 254 bytes of data in each), the links are in a table of their own.
//!
//! - **Block 0:** `C64RSRD` and the version, 1; the number of blocks, how many are free, where to look for a free one,
//!   the first block of the directory; the disk's name.
//! - **Blocks 1 on: the table**, 2 bytes for each block: the next block of the file, 0 if the block is free, `$FFFF`
//!   after the last one. 512 blocks for a disk of 16 MB.
//! - **The directory**, a chain of blocks like a file's, 8 entries of 32 bytes in each: the type (as in a 1541's
//!   directory: `$81` SEQ, `$82` PRG, `$83` USR, bit 7 clear while it is written), the first block, the length in
//!   bytes (3 bytes), and from byte 16 the name, 16 characters in PETSCII, with `$A0` after it.
//!
//! Names follow the rules of the KERNAL's [`disk`](c64_kernal::disk#file-names): up to 16 characters, small and capital
//! letters the same, `*` at the end of a name to read stands for the rest.

use c64_kernal::disk::{self, Error, check_name, name_byte};
use c64_kernal::petscii;

use crate::region::{FETCH, STASH};
use crate::{Expansion, Region};

const SIGNATURE: [u8; 8] = *b"C64RSRD\x01";
/// The link after a file's last block.
const END: u16 = 0xFFFF;
/// Where the table begins in the region: block 1.
const TABLE: u32 = 256;
/// The header's fields.
const BLOCKS: u32 = 8;
const FREE: u32 = 10;
const HINT: u32 = 12;
const DIRECTORY: u32 = 14;
const DISK_NAME: u32 = 16;
/// An entry's fields.
const TYPE: u32 = 0;
const FIRST: u32 = 1;
const LEN: u32 = 3;
const NAME: u32 = 16;
/// The types, as in a 1541's directory; bit 7: finished.
const SEQ: u8 = 1;
const PRG: u8 = 2;
const USR: u8 = 3;
const FINISHED: u8 = 0x80;

/// A RAM disk in a region of the expansion: what [`RamDisk::open`] gives.
///
/// ```ignore
/// let mut found = expansion::find().expect("an expansion");
/// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
/// println!("{} blocks free", ram.free_blocks());
/// ```
///
/// Like a [`Region`], it is only a description: copies of it are the same disk. Everything that matters is in the
/// expansion, and so it is still there for the next program.
///
/// **How fast** (measured with the screen off in the test programs `ramdisk_reu16m` and `ramdisk_georam`):
///
/// | | REU | GeoRAM | a 1541, for comparison |
/// |---|---|---|---|
/// | save 8,000 bytes | 273,800 cycles (0.28 s) | 577,300 (0.59 s) | about 49 s |
/// | load 8,000 bytes | 95,800 cycles (0.10 s) | 245,600 (0.25 s) | about 22 s |
/// | read 64 bytes of a file | 2,800 cycles | 4,400 | |
/// | each entry of the directory a name is looked for in | 1,700 cycles | 2,900 | |
///
/// Most of it is not the copying but the steps around it: every access to the expansion costs 700 to 1,500 cycles
/// before the first byte moves ([how long it takes](Region#how-long-it-takes)), and a new block needs six.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RamDisk {
    region: Region,
    blocks: u16,
    directory: u16,
}

/// A file on the RAM disk, open to read and write a piece at a time, anywhere in it: [`RamDisk::create`],
/// [`RamDisk::open_file`], [`RamDisk::append`].
///
/// ```ignore
/// # let mut found = expansion::find().expect("an expansion");
/// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
/// let mut log = ram.create("log").expect("a new file");
/// log.write(b"started")?;
/// log.close();
/// # Ok::<(), disk::Error>(())
/// ```
///
/// While a file is written, the directory shows it as unfinished, as a 1541 does with a `*`; [`close`](File::close) (or
/// the end of the variable) finishes it. Open each file only once at a time: two `File`s that write the same file
/// don't know of each other.
pub struct File {
    disk: RamDisk,
    /// Its entry in the directory, as a place in the region.
    entry: u32,
    first: u16,
    len: u32,
    at: u32,
    /// The block with the bytes from `index * 256`; 0: none chosen yet.
    block: u16,
    index: u16,
    /// Written to: the entry needs its new length.
    written: bool,
}

/// A file in the directory of a RAM disk: what [`RamDisk::directory`] gives.
///
/// ```ignore
/// # let mut found = expansion::find().expect("an expansion");
/// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
/// for entry in ram.directory() {
///     println!("{:16} {:?} {}", entry.name(), entry.file_type(), entry.len());
/// }
/// # Ok::<(), disk::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    name: [u8; 16],
    name_len: u8,
    kind: u8,
    len: u32,
}

/// The type of a file, as a 1541's directory shows it.
///
/// ```ignore
/// # let mut found = expansion::find().expect("an expansion");
/// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
/// use expansion::ramdisk::FileType;
/// for e in ram.directory() {
///     let kind = match e.file_type() {
///         FileType::Seq => "SEQ",
///         FileType::Prg => "PRG",
///         FileType::Usr => "USR",
///     };
///     println!("{:16} {kind}", e.name());
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileType {
    /// Data, a byte after the other: what [`RamDisk::create`] makes.
    Seq,
    /// A program, or data with the address it belongs at in its first two bytes: what [`RamDisk::save`] makes.
    Prg,
    /// A type that programs use for their own files.
    Usr,
}

/// The files of a RAM disk, one after the other: what [`RamDisk::directory`] gives.
///
/// ```ignore
/// # let mut found = expansion::find().expect("an expansion");
/// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
/// let files = ram.directory().count();
/// ```
pub struct Directory {
    disk: RamDisk,
    block: u16,
    slot: u8,
}

impl RamDisk {
    /// The RAM disk of this expansion: the part claimed with the name `ramdisk`, or, if there is none yet, a new one
    /// in all that is free.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found)?;
    /// println!("{} blocks free", ram.free_blocks());
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Claim a smaller part yourself for a smaller disk, before: `found.claim("ramdisk", 256 * 1024)`. Errors as for
    /// [`Expansion::claim`]; [`Error::Full`](crate::Error::Full) also if less than 1 KB is free.
    pub fn open(expansion: &mut Expansion) -> Result<RamDisk, crate::Error> {
        let region = match expansion.claimed("ramdisk") {
            Some(r) => r,
            None => {
                let free = expansion.free().min(0xFFFF * 256);
                if free < 1024 {
                    return Err(crate::Error::Full);
                }
                expansion.claim("ramdisk", free)?
            }
        };
        Ok(RamDisk::on(region))
    }

    /// A RAM disk in any region: the one that is there, or a new, empty one if the region holds none of this size.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let small = expansion::RamDisk::on(found.claim("scratch", 64 * 1024)?);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics if the region has fewer than 4 blocks (1 KB): the header, the table, the directory and one for data.
    pub fn on(region: Region) -> RamDisk {
        let blocks = (region.len() / 256).min(0xFFFF) as u16;
        assert!(blocks >= 4, "expansion::RamDisk: a RAM disk needs at least 1 KB");
        let disk = RamDisk { region, blocks, directory: 1 + table_blocks(blocks) };
        let mut head = [0u8; 10];
        region.read(0, &mut head);
        if head[..8] != SIGNATURE || u16::from_le_bytes([head[8], head[9]]) != blocks {
            disk.format();
        }
        disk
    }

    /// Empties the disk: all files are lost.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// ram.format();
    /// assert_eq!(ram.directory().count(), 0);
    /// ```
    ///
    /// It writes the header, the table and an empty directory block: 142,000 cycles for 16 MB with an REU, a seventh of
    /// a second (measured in `ramdisk_reu16m`).
    pub fn format(&self) {
        let r = &self.region;
        let used = self.directory as u32 + 1;
        r.fill(0, 256, 0);
        // Header, table and the directory's first block are in use, each a chain of its own.
        r.fill(TABLE, used * 2, 0xFF);
        r.fill(TABLE + used * 2, (self.blocks as u32 - used) * 2, 0);
        r.fill(self.directory as u32 * 256, 256, 0);
        r.write(0, &SIGNATURE);
        self.set16(BLOCKS, self.blocks);
        self.set16(FREE, self.blocks - used as u16);
        self.set16(HINT, used as u16);
        self.set16(DIRECTORY, self.directory);
        let mut name = [0xA0u8; 16];
        name[..8].copy_from_slice(b"RAM DISK");
        r.write(DISK_NAME, &name);
    }

    /// How many blocks of 256 bytes are free.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// if ram.free_blocks() < 32 {
    ///     println!("Less than 8 KB left");
    /// }
    /// ```
    pub fn free_blocks(&self) -> u16 {
        self.get16(FREE)
    }

    /// The files on the disk, in the order of the directory.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// for entry in ram.directory() {
    ///     println!("{:16} {} bytes", entry.name(), entry.len());
    /// }
    /// ```
    pub fn directory(&self) -> Directory {
        Directory { disk: *self, block: self.directory, slot: 0 }
    }

    /// Makes a new file of the type SEQ, to write. [`Error::FileExists`] if there is one with this name,
    /// [`Error::BadName`] for a name that isn't allowed (no `*` here), [`Error::DiskFull`] if the directory needs a new
    /// block and none is free.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut notes = ram.create("notes").expect("a new file");
    /// notes.write(b"Buy milk")?;
    /// notes.close();
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn create(&self, name: &str) -> Result<File, Error> {
        self.create_typed(name, SEQ)
    }

    /// Opens a file to read it, and to write into it if you want: from its beginning, also over what is there.
    /// [`Error::NotFound`] if there is none; `*` at the end of the name stands for the rest. [`Error::Unfinished`] for a
    /// file that is being written, or was never finished (the program stopped while it wrote).
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut notes = ram.open_file("notes")?;
    /// let mut text = [0u8; 80];
    /// let n = notes.read(&mut text)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn open_file(&self, name: &str) -> Result<File, Error> {
        check_name(name, true)?;
        let (entry, kind) = self.find(name).ok_or(Error::NotFound)?;
        if kind & FINISHED == 0 {
            return Err(Error::Unfinished);
        }
        let mut f = [0u8; 5];
        self.region.read(entry + FIRST, &mut f);
        Ok(File {
            disk: *self,
            entry,
            first: u16::from_le_bytes([f[0], f[1]]),
            len: u32::from_le_bytes([f[2], f[3], f[4], 0]),
            at: 0,
            block: 0,
            index: 0,
            written: false,
        })
    }

    /// Opens a file to write more at its end. What is there stays. Errors as for [`open_file`](RamDisk::open_file).
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut log = ram.append("log")?;
    /// log.write(b"one more line\r")?;
    /// log.close();
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn append(&self, name: &str) -> Result<File, Error> {
        let mut f = self.open_file(name)?;
        f.seek(f.len);
        Ok(f)
    }

    /// Deletes a file and frees its blocks: also one that was never finished. [`Error::NotFound`] if there is none;
    /// one name, one file (no `*`).
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// ram.delete("old notes")?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn delete(&self, name: &str) -> Result<(), Error> {
        check_name(name, false)?;
        let (entry, _) = self.find(name).ok_or(Error::NotFound)?;
        let mut first = [0u8; 2];
        self.region.read(entry + FIRST, &mut first);
        self.region.fill(entry, 32, 0);
        self.free_chain(u16::from_le_bytes(first));
        Ok(())
    }

    /// Gives a file a new name. [`Error::NotFound`] if there is no file `old`, [`Error::FileExists`] if there is one
    /// called `new` already.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// ram.rename("notes", "old notes")?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn rename(&self, old: &str, new: &str) -> Result<(), Error> {
        check_name(old, false)?;
        check_name(new, false)?;
        let (entry, _) = self.find(old).ok_or(Error::NotFound)?;
        if self.find(new).is_some() {
            return Err(Error::FileExists);
        }
        self.region.write(entry + NAME, &stored_name(new));
        Ok(())
    }

    /// Saves `len` bytes of memory from `address` into a new file of the type PRG, with the address in its first two
    /// bytes, as BASIC's SAVE does. It reads the RAM, also under BASIC, the KERNAL and the chips.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// ram.save("screen", 0x0400, 1000)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    ///
    /// [`Error::FileExists`] if there is a file with this name ([`replace`](RamDisk::replace) overwrites);
    /// [`Error::DiskFull`] before anything is written, if it doesn't fit. Panics if `address + len` runs past `$FFFF`.
    pub fn save(&self, name: &str, address: u16, len: u16) -> Result<(), Error> {
        check_name(name, false)?;
        if self.find(name).is_some() {
            return Err(Error::FileExists);
        }
        self.write_program(name, address, len)
    }

    /// Saves as [`save`](RamDisk::save) does, and deletes an older file with this name first, if the new one fits.
    /// Otherwise you get [`Error::DiskFull`], and the old file stays.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// ram.replace("screen", 0x0400, 1000)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn replace(&self, name: &str, address: u16, len: u16) -> Result<(), Error> {
        check_name(name, false)?;
        if let Some((entry, _)) = self.find(name) {
            let mut l = [0u8; 3];
            self.region.read(entry + LEN, &mut l);
            let old = u32::from_le_bytes([l[0], l[1], l[2], 0]).div_ceil(256);
            if (self.free_blocks() as u32 + old) < blocks_for(len) {
                return Err(Error::DiskFull);
            }
            self.delete(name)?;
        }
        self.write_program(name, address, len)
    }

    /// Loads a file of the type PRG to the address in its first two bytes, as `LOAD "name",8,1` does, and gives that
    /// address and the number of bytes. It writes into the RAM, also under BASIC, the KERNAL and the chips.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let (address, len) = ram.load("screen")?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    ///
    /// [`Error::NotFound`]; [`Error::TooBig`] if it would run past `$FFFF`; [`Error::WrongType`] for a file shorter than
    /// an address. Panics if it would land in the program
    /// itself, its stack or the first 512 bytes of memory (as [`Region::fetch`]).
    pub fn load(&self, name: &str) -> Result<(u16, u16), Error> {
        let mut f = self.open_file(name)?;
        let mut address = [0u8; 2];
        if f.read(&mut address)? < 2 {
            return Err(Error::WrongType);
        }
        let address = u16::from_le_bytes(address);
        f.load_rest(address).map(|len| (address, len))
    }

    /// Loads a file of the type PRG to `address`, whatever address it has itself, as `LOAD "name",8` does for
    /// programs, and gives the number of bytes. Errors and panics as for [`load`](RamDisk::load).
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let buffer = mem::claim(1000);
    /// let len = ram.load_to("screen", buffer.region().start)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn load_to(&self, name: &str, address: u16) -> Result<u16, Error> {
        let mut f = self.open_file(name)?;
        if f.len < 2 {
            return Err(Error::WrongType);
        }
        f.seek(2);
        f.load_rest(address)
    }

    /// Copies a file from a disk drive (8 to 30) onto the RAM disk, with its name and type. From there it loads two
    /// hundred times as fast.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// ram.copy_from_drive(8, "level 1")?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    ///
    /// The drive's errors as for [`file::load`](c64_kernal::file::load); [`Error::FileExists`] if the RAM disk has a
    /// file with this name, [`Error::Unfinished`] for one with a `*` on the drive, [`Error::WrongType`] for a REL file.
    /// If something goes wrong in the middle, the RAM disk keeps nothing of it. The selected drive ([`disk::select`])
    /// stays as it was.
    ///
    /// It reads the drive's directory first, for the file's type, then the file: 302 bytes took 4.1 seconds from a
    /// 1541 (measured in `kernal_disk_ramdisk_reu`), then about 365 bytes a second, as [`file::load`](c64_kernal::file::load).
    pub fn copy_from_drive(&self, drive: u8, name: &str) -> Result<(), Error> {
        check_name(name, false)?;
        on_drive(drive, || {
            if self.find(name).is_some() {
                return Err(Error::FileExists);
            }
            let kind = drive_type(name)?;
            let mut from = c64_kernal::file::File::special(b"", name, &[b',', mode_letter(kind), b',', b'R'])?;
            let mut to = self.create_typed(name, kind)?;
            let copied = copy(|b| from.read(b), |b| to.write(b));
            to.close();
            let closed = from.close();
            let r = copied.and(closed);
            if r.is_err() {
                let _ = self.delete(name);
            }
            r
        })
    }

    /// Copies a file of the RAM disk onto a disk in a drive (8 to 30), with its name and type: so that it is still
    /// there when the C64 is switched off.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// ram.copy_to_drive("level 1", 8)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    ///
    /// [`Error::NotFound`] if the RAM disk has no such file; [`Error::DiskFull`] before anything is written if the disk
    /// hasn't room for it; the drive's errors as for [`file::save`](c64_kernal::file::save) ([`Error::FileExists`],
    /// [`Error::WriteProtected`], ...). It asks the drive how many blocks are free, then writes: 302 bytes took 4.4
    /// seconds to a 1541 (measured in `kernal_disk_ramdisk_reu`); [`file::save`](c64_kernal::file::save) writes 1,000
    /// in 6.1.
    ///
    /// A 1541 can't keep a file of 0 or 1 bytes as it is: it gives an empty one back with a RETURN in it, one with a
    /// single byte with four.
    pub fn copy_to_drive(&self, name: &str, drive: u8) -> Result<(), Error> {
        check_name(name, false)?;
        let mut from = self.open_file(name)?;
        let mut kind = [0u8; 1];
        self.region.read(from.entry, &mut kind);
        on_drive(drive, || {
            // A block of a 1541 holds 254 bytes.
            if (disk::free_blocks()? as u32) < from.len / 254 + 1 {
                return Err(Error::DiskFull);
            }
            let mut to = c64_kernal::file::File::special(b"", name, &[b',', mode_letter(kind[0] & 7), b',', b'W'])?;
            let copied = copy(|b| from.read(b), |b| to.write(b));
            copied.and(to.close())
        })
    }

    fn create_typed(&self, name: &str, kind: u8) -> Result<File, Error> {
        check_name(name, false)?;
        if self.find(name).is_some() {
            return Err(Error::FileExists);
        }
        let entry = self.free_entry()?;
        let mut e = [0u8; 32];
        e[TYPE as usize] = kind;
        e[NAME as usize..].copy_from_slice(&stored_name(name));
        self.region.write(entry, &e);
        Ok(File { disk: *self, entry, first: 0, len: 0, at: 0, block: 0, index: 0, written: true })
    }

    fn write_program(&self, name: &str, address: u16, len: u16) -> Result<(), Error> {
        if (address as u32 + len as u32) > 0x1_0000 {
            panic!("expansion::RamDisk::save: that runs past the last address, $FFFF");
        }
        // The entry first: the directory may need a block of its own.
        let mut f = self.create_typed(name, PRG)?;
        if (self.free_blocks() as u32) < blocks_for(len) {
            f.written = false;
            self.region.fill(f.entry, 32, 0);
            return Err(Error::DiskFull);
        }
        f.write(&address.to_le_bytes())?;
        f.copy(address, len, STASH)?;
        f.close();
        Ok(())
    }

    /// The entry of the first file whose name fits `name`, as a place in the region, and its type.
    fn find(&self, name: &str) -> Option<(u32, u8)> {
        let mut block = self.directory;
        loop {
            for slot in 0..8u32 {
                let at = block as u32 * 256 + slot * 32;
                let mut e = [0u8; 32];
                self.region.read(at, &mut e);
                if e[0] != 0 && fits(name, &e[NAME as usize..]) {
                    return Some((at, e[0]));
                }
            }
            block = self.link(block);
            if block == END {
                return None;
            }
        }
    }

    /// A free entry in the directory; a new block for it if all are taken.
    fn free_entry(&self) -> Result<u32, Error> {
        let mut block = self.directory;
        loop {
            for slot in 0..8u32 {
                let at = block as u32 * 256 + slot * 32;
                let mut kind = [0u8; 1];
                self.region.read(at, &mut kind);
                if kind[0] == 0 {
                    return Ok(at);
                }
            }
            let next = self.link(block);
            if next == END {
                let new = self.allocate()?;
                self.region.fill(new as u32 * 256, 256, 0);
                self.set_link(block, new);
                return Ok(new as u32 * 256);
            }
            block = next;
        }
    }

    /// A free block, now marked as the last of a chain.
    fn allocate(&self) -> Result<u16, Error> {
        // The count and the hint side by side: one copy each way instead of two (ramdisk_reu16m: saving 8,000 bytes
        // took 346,400 cycles with nine copies for each new block).
        let mut head = [0u8; 4];
        self.region.read(FREE, &mut head);
        let free = u16::from_le_bytes([head[0], head[1]]);
        if free == 0 {
            return Err(Error::DiskFull);
        }
        let mut b = u16::from_le_bytes([head[2], head[3]]);
        let mut left = self.blocks;
        let mut links = [0u8; 64];
        while left > 0 {
            if b >= self.blocks {
                b = 0;
            }
            let n = (self.blocks - b).min(32).min(left);
            let part = links.get_mut(..n as usize * 2).unwrap_or(&mut []);
            self.region.read(TABLE + b as u32 * 2, part);
            if let Some(i) = part.chunks(2).position(|l| *l == [0, 0]) {
                let found = b + i as u16;
                self.set_link(found, END);
                let (f, h) = ((free - 1).to_le_bytes(), (found + 1).to_le_bytes());
                self.region.write(FREE, &[f[0], f[1], h[0], h[1]]);
                return Ok(found);
            }
            b += n;
            left -= n;
        }
        // The count was wrong: the table has nothing free.
        self.set16(FREE, 0);
        Err(Error::DiskFull)
    }

    /// Frees a chain of blocks.
    fn free_chain(&self, mut block: u16) {
        if block == 0 {
            return;
        }
        let (mut free, mut lowest) = (self.free_blocks(), block);
        while block != END && block != 0 && block < self.blocks {
            let next = self.link(block);
            self.set_link(block, 0);
            free += 1;
            lowest = lowest.min(block);
            block = next;
        }
        self.set16(FREE, free);
        if lowest < self.get16(HINT) {
            self.set16(HINT, lowest);
        }
    }

    // Not inlined, these four: each call would carry its own 32-bit arithmetic (RamDisk::copy was 2.3 KB with them).
    #[inline(never)]
    fn link(&self, block: u16) -> u16 {
        self.get16(TABLE + block as u32 * 2)
    }

    #[inline(never)]
    fn set_link(&self, block: u16, to: u16) {
        self.set16(TABLE + block as u32 * 2, to);
    }

    #[inline(never)]
    fn get16(&self, at: u32) -> u16 {
        let mut b = [0u8; 2];
        self.region.read(at, &mut b);
        u16::from_le_bytes(b)
    }

    #[inline(never)]
    fn set16(&self, at: u32, value: u16) {
        self.region.write(at, &value.to_le_bytes());
    }
}

impl File {
    /// Reads the next bytes into `buffer` and gives their number: as many as fit, fewer at the end of the file, 0
    /// after it.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut f = ram.open_file("notes")?;
    /// let mut buffer = [0u8; 64];
    /// while f.read(&mut buffer)? > 0 {}
    /// # Ok::<(), disk::Error>(())
    /// ```
    ///
    /// 64 bytes take 2,800 cycles with an REU, 4,400 with a GeoRAM; each new block of the file 1,100 or 1,900 more (see
    /// [`RamDisk`]). An `Err` comes only from a damaged disk ([`Error::ReadError`]).
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        let n = (buffer.len() as u32).min(self.len - self.at) as u16;
        self.copy(buffer.as_mut_ptr() as u16, n, FETCH).map(|()| n as usize)
    }

    /// Writes `data` where the file is at (see [`seek`](File::seek)): over what is there, and on at its end.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut f = ram.create("numbers").expect("a new file");
    /// f.write(&[1, 2, 3])?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    ///
    /// [`Error::DiskFull`] if no block is free for it; what fitted is written, and the file stays usable. As fast as
    /// [`read`](File::read).
    pub fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        self.copy(data.as_ptr() as u16, data.len() as u16, STASH)
    }

    /// Goes to byte `at` of the file, for the next [`read`](File::read) or [`write`](File::write); to its end if `at`
    /// lies beyond it.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut scores = ram.open_file("scores")?;
    /// scores.seek(10 * 4);
    /// scores.write(&9000u32.to_le_bytes())?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    ///
    /// Going back, or forward by more than a block, follows the file's blocks from its first one (or from where it is):
    /// 1,100 cycles for each with an REU, 1,900 with a GeoRAM.
    pub fn seek(&mut self, at: u32) {
        self.at = at.min(self.len);
    }

    /// Where the file is at: the place of the next byte to read or write.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut f = ram.open_file("notes")?;
    /// let mut b = [0u8; 10];
    /// f.read(&mut b)?;
    /// assert_eq!(f.position(), 10);
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn position(&self) -> u32 {
        self.at
    }

    /// How many bytes the file has.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let f = ram.open_file("notes")?;
    /// println!("{} bytes", f.len());
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn len(&self) -> u32 {
        self.len
    }

    /// Whether the file has no bytes.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// assert!(ram.create("new").expect("a new file").is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Finishes the file: its length goes into the directory, and the directory shows it as finished. The end of the
    /// variable does the same; this says it where you can see it.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut f = ram.create("numbers").expect("a new file");
    /// f.write(&[1, 2, 3])?;
    /// f.close();
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn close(self) {}

    /// `len` bytes between the file and `address`: `op` is `FETCH` (read) or `STASH` (write).
    #[inline(never)]
    fn copy(&mut self, mut address: u16, mut len: u16, op: u8) -> Result<(), Error> {
        if op == STASH && len > 0 && !self.written {
            // Unfinished until it is closed.
            let mut kind = [0u8; 1];
            self.disk.region.read(self.entry, &mut kind);
            self.disk.region.write(self.entry, &[kind[0] & !FINISHED]);
            self.written = true;
        }
        while len > 0 {
            let block = self.block_for((self.at >> 8) as u16)?;
            let n = len.min(256 - (self.at & 0xFF) as u16);
            self.disk.region.go(block as u32 * 256 + (self.at & 0xFF), address, n, op);
            self.at += n as u32;
            self.len = self.len.max(self.at);
            address = address.wrapping_add(n);
            len -= n;
        }
        Ok(())
    }

    /// The block with the file's bytes from `index * 256`; a new one at the end when writing.
    fn block_for(&mut self, index: u16) -> Result<u16, Error> {
        let disk = self.disk;
        if self.first == 0 {
            let b = disk.allocate()?;
            disk.set16(self.entry + FIRST, b);
            self.first = b;
        }
        if self.block == 0 || index < self.index {
            self.block = self.first;
            self.index = 0;
        }
        while self.index < index {
            // The file's last block links to nothing: a finished file has as many blocks as its length needs, and only
            // a write adds one. One copy less for each new block.
            let last = self.len <= (self.index as u32 + 1) * 256;
            let mut next = if last { END } else { disk.link(self.block) };
            if next == END {
                next = disk.allocate()?;
                disk.set_link(self.block, next);
            } else if next == 0 || next >= disk.blocks {
                return Err(Error::ReadError);
            }
            self.block = next;
            self.index += 1;
        }
        Ok(self.block)
    }

    /// Loads from where it is to the end, to `address`.
    fn load_rest(&mut self, address: u16) -> Result<u16, Error> {
        let rest = self.len - self.at;
        if address as u32 + rest > 0x1_0000 {
            return Err(Error::TooBig);
        }
        c64_mem::check_target(address, rest as u16);
        self.copy(address, rest as u16, FETCH).map(|()| rest as u16)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if self.written {
            let mut e = [0u8; 6];
            self.disk.region.read(self.entry, &mut e);
            e[TYPE as usize] |= FINISHED;
            e[LEN as usize..].copy_from_slice(&self.len.to_le_bytes()[..3]);
            self.disk.region.write(self.entry, &e);
        }
    }
}

impl Entry {
    /// The file's name, as it was given (small letters for the letters a C64 shows as capitals).
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let names_with_a = ram.directory().filter(|e| e.name().starts_with('a')).count();
    /// ```
    pub fn name(&self) -> &str {
        // SAFETY: `petscii::to_ascii` gave nothing but ASCII (`Directory::next`).
        unsafe { core::str::from_utf8_unchecked(self.name.get(..self.name_len as usize).unwrap_or(&[])) }
    }

    /// How many bytes it has: for a PRG file, the two of its address included.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let bytes: u32 = ram.directory().map(|e| e.len()).sum();
    /// ```
    pub fn len(&self) -> u32 {
        self.len
    }

    /// Whether it has no bytes.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let empty = ram.directory().filter(|e| e.is_empty()).count();
    /// ```
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Its type: SEQ, PRG or USR.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let texts = ram.directory().filter(|e| e.file_type() == expansion::ramdisk::FileType::Seq).count();
    /// ```
    pub fn file_type(&self) -> FileType {
        match self.kind & 7 {
            PRG => FileType::Prg,
            USR => FileType::Usr,
            _ => FileType::Seq,
        }
    }

    /// Whether it is finished: `false` while a [`File`] writes it, and if the program stopped before it was closed (a
    /// 1541 shows a `*` then). [`RamDisk::delete`] removes such a file.
    ///
    /// ```ignore
    /// # let mut found = expansion::find().expect("an expansion");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// for e in ram.directory().filter(|e| !e.is_finished()) {
    ///     println!("{} was never finished", e.name());
    /// }
    /// ```
    pub fn is_finished(&self) -> bool {
        self.kind & FINISHED != 0
    }
}

impl Iterator for Directory {
    type Item = Entry;

    fn next(&mut self) -> Option<Entry> {
        loop {
            if self.slot == 8 {
                self.block = self.disk.link(self.block);
                self.slot = 0;
            }
            if self.block == END || self.block == 0 {
                return None;
            }
            let mut e = [0u8; 32];
            self.disk.region.read(self.block as u32 * 256 + self.slot as u32 * 32, &mut e);
            self.slot += 1;
            if e[0] != 0 {
                let mut name = [0u8; 16];
                let mut name_len = 0;
                for (to, &c) in name.iter_mut().zip(&e[NAME as usize..]) {
                    if c == 0xA0 {
                        break;
                    }
                    *to = petscii::to_ascii(c).unwrap_or(b'?');
                    name_len += 1;
                }
                return Some(Entry { name, name_len, kind: e[0], len: u32::from_le_bytes([e[3], e[4], e[5], 0]) });
            }
        }
    }
}

/// How many blocks the table needs: 2 bytes for each block.
fn table_blocks(blocks: u16) -> u16 {
    (blocks as u32 * 2).div_ceil(256) as u16
}

/// Blocks for a PRG file of `len` bytes, its address included.
fn blocks_for(len: u16) -> u32 {
    (len as u32 + 2).div_ceil(256)
}

/// The name as the directory keeps it: PETSCII, `$A0` after it.
fn stored_name(name: &str) -> [u8; 16] {
    let mut n = [0xA0u8; 16];
    for (to, c) in n.iter_mut().zip(name.bytes()) {
        *to = name_byte(c);
    }
    n
}

/// Whether a stored name fits `name`, where `*` stands for the rest.
fn fits(name: &str, stored: &[u8]) -> bool {
    let mut i = 0;
    for c in name.bytes() {
        if c == b'*' {
            return true;
        }
        if stored.get(i) != Some(&name_byte(c)) {
            return false;
        }
        i += 1;
    }
    stored.get(i).is_none_or(|&c| c == 0xA0)
}

/// The letter of the type for OPEN: `,S`, `,P`, `,U`.
fn mode_letter(kind: u8) -> u8 {
    match kind {
        PRG => b'P',
        USR => b'U',
        _ => b'S',
    }
}

/// `f` with `drive` selected, and the selection as before afterwards.
fn on_drive<T>(drive: u8, f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    let before = disk::selected();
    disk::select(drive);
    let r = f();
    disk::select(before);
    r
}

/// Copies from `read` to `write` in pieces, until `read` gives nothing more.
fn copy(mut read: impl FnMut(&mut [u8]) -> Result<usize, Error>, mut write: impl FnMut(&[u8]) -> Result<(), Error>) -> Result<(), Error> {
    let mut buffer = [0u8; 64];
    loop {
        let n = read(&mut buffer)?;
        if n == 0 {
            return Ok(());
        }
        write(buffer.get(..n).unwrap_or(&[]))?;
    }
}

/// The type of a file on the selected drive, from its directory, as one of ours (`SEQ`, `PRG`, `USR`).
fn drive_type(name: &str) -> Result<u8, Error> {
    // The directory comes as a BASIC program (see `disk::look_up` in c64-kernal): two bytes address; each line two
    // bytes link, two bytes number, the text, a 0. Line 0 is the disk's name, line 1 the file if there is one.
    let mut f = c64_kernal::file::File::directory(name)?;
    let mut b = [0u8; 2];
    f.read(&mut b)?;
    let mut line = 0u8;
    let mut found = None;
    loop {
        if f.read(&mut b)? < 2 || b[1] == 0 {
            break;
        }
        f.read(&mut b)?;
        // The text: after the second quote, spaces, maybe a `*`, then the type.
        let (mut quotes, mut text, mut n) = (0u8, [0u8; 4], 0usize);
        while f.read(&mut b[..1])? == 1 && b[0] != 0 {
            if b[0] == b'"' {
                quotes += 1;
            } else if quotes >= 2 && b[0] != b' ' && n < 4 {
                text[n] = b[0];
                n += 1;
            }
        }
        if line == 1 && quotes >= 2 && found.is_none() {
            found = Some(text);
        }
        line = line.saturating_add(1);
    }
    f.close()?;
    let text = found.ok_or(Error::NotFound)?;
    match &text {
        [b'*', ..] => Err(Error::Unfinished),
        [b'S', b'E', b'Q', _] => Ok(SEQ),
        [b'P', b'R', b'G', _] => Ok(PRG),
        [b'U', b'S', b'R', _] => Ok(USR),
        _ => Err(Error::WrongType),
    }
}
