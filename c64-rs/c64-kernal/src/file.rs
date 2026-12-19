//! Files on disk: high scores, levels, pictures, texts.
//!
//! # All at once
//!
//! Most programs need only these three: [`save`] writes a piece of memory into a file,
//! [`load`] brings it back, [`replace`] writes over an older one.
//!
//! ```ignore
//! let scores = [10, 25, 99];
//! if let Err(e) = file::replace("scores", &scores) {
//!     println!("Not saved: {e}");
//! }
//!
//! let mut again = [0; 3];
//! file::load("scores", &mut again)?;
//! # Ok::<(), file::Error>(())
//! ```
//!
//! # Piece by piece
//!
//! A text of 20 KB doesn't have to fit into the memory: [`File`] reads and writes a
//! part at a time.
//!
//! ```ignore
//! use core::fmt::Write;
//!
//! let mut diary = File::create("diary")?;
//! writeln!(diary, "Dear diary, today I wrote {} bytes", 42).unwrap();
//! diary.close()?;
//!
//! let mut diary = File::open("diary")?;
//! let mut buffer = [0; 80];
//! while let Some(line) = diary.read_line(&mut buffer)? {
//!     println!("{line}");
//! }
//! # Ok::<(), file::Error>(())
//! ```
//!
//! # Good to know
//!
//! - **It takes time.** A C64 with a 1541 reads about 400 bytes per second, and opening a
//!   file takes a second or two. Print "Loading" first. Measured in VICE with a true 1541:
//!   [`load`] 365 bytes per second (PAL; NTSC 351), 1,000 bytes saved in 6.1 seconds.
//!   `c64::loader` (the crate `c64-loader`) loads 790 bytes per second from a 1541, and lets
//!   interrupts go on.
//! - **Interrupts stop** while the KERNAL waits for the drive, for up to one and a half seconds
//!   at a time, and about half of them don't happen at all. Music stumbles, lines of colour
//!   disappear, and [`clock`](crate::clock) loses time. Load while nothing else has to happen,
//!   and switch raster effects off before.
//! - **No NMIs!** Stop your timers for [NMI handlers](crate::vectors::Vector::Nmi) first
//!   (`irq::Timer::A2.stop()`). The drive sends its bits at its own speed, and the KERNAL
//!   can't block an NMI: while your handler runs, bits get lost, and the KERNAL waits for them
//!   forever.
//! - **Timer B of CIA 1 belongs to the KERNAL** meanwhile (`irq::Timer::B1`): it stops.
//!   Start it again afterwards, or use another one.
//! - **At least two bytes.** A 1541 writes a RETURN into a file you leave empty, and gives a
//!   file with a single byte back as four (a mistake in its ROM). [`save`] always writes two
//!   bytes more, so it isn't affected.
//! - Names, drives and errors: see [`disk`]. Every function here uses the
//!   [selected](crate::disk::select) drive, at first the one your program came from.

use core::fmt;

use c64_mem::{Area, current};

pub use crate::disk::Error;
use crate::disk::{self, check_name, name_byte, status_of};
use crate::{petscii, raw, read, with_kernal_here};

/// An open file, to read or write a piece at a time. [`File::open`] reads,
/// [`File::create`] writes a new one, [`File::append`] writes on at the end. For a whole
/// file at once, [`load`] and [`save`] are shorter.
///
/// Close a file you have written to with [`close`](File::close): only then do you know
/// that everything is on the disk. Otherwise it is closed when the variable goes away, and
/// you don't hear about problems.
///
/// Up to three files can be open on a 1541 at the same time; a fourth gives
/// [`Error::TooManyFiles`]. The drive keeps the file's data in its own memory, not yours.
///
/// ```ignore
/// // Write two lines, then read them again.
/// use core::fmt::Write;
/// let mut f = File::create("notes")?;
/// let _ = writeln!(f, "buy milk");
/// let _ = writeln!(f, "call grandma");
/// f.close()?; // also tells whether the lines were written
///
/// let mut f = File::open("notes")?;
/// let mut line = [0; 80];
/// while let Some(text) = f.read_line(&mut line)? {
///     println!("{text}");
/// }
/// # Ok::<(), file::Error>(())
/// ```
#[derive(Debug)]
pub struct File {
    /// KERNAL file number.
    number: u8,
    device: u8,
    at_end: bool,
    failed: Option<Error>,
}

/// A number from 2 to 14 that no open file has.
fn free_number() -> Option<u8> {
    // The KERNAL's table of open files.
    let open = read(0x98).min(10) as u16;
    (2..=14).find(|n| (0..open).all(|i| read(0x0259 + i) != *n))
}

/// For `c64-iec`: how many files are open in this drive.
#[doc(hidden)]
pub fn open_in(device: u8) -> usize {
    // The KERNAL's table again: the devices.
    (0..read(0x98).min(10) as u16).filter(|i| read(0x0263 + i) == device).count()
}

/// One more byte, if there is room.
#[inline(never)]
fn add(to: &mut [u8; 20], n: &mut usize, c: u8) {
    if let Some(b) = to.get_mut(*n) {
        *b = c;
        *n += 1;
    }
}

impl File {
    fn start(name: &str, mode: &[u8]) -> Result<File, Error> {
        let number = free_number().ok_or(Error::TooManyFiles)?;
        Self::begin(number, number, b"", name, mode)
    }

    /// For `c64-iec`: `before`, the name as the drive wants it, and `mode`; together up to 20 characters.
    #[doc(hidden)]
    pub fn special(before: &[u8], name: &str, mode: &[u8]) -> Result<File, Error> {
        let number = free_number().ok_or(Error::TooManyFiles)?;
        Self::begin(number, number, before, name, mode)
    }

    /// For `c64-iec`: the drive, and the file's channel in it.
    #[doc(hidden)]
    pub fn place(&self) -> (u8, u8) {
        (self.device, self.number)
    }

    /// The directory, with only this file. Channel 0: in the form for LOAD.
    #[doc(hidden)]
    pub fn directory(name: &str) -> Result<File, Error> {
        let number = free_number().ok_or(Error::TooManyFiles)?;
        Self::begin(number, 0, b"$:", name, b"")
    }

    #[inline(never)]
    fn begin(number: u8, channel: u8, before: &[u8], name: &str, mode: &[u8]) -> Result<File, Error> {
        let device = disk::selected();
        // On the stack: visible also while the KERNAL is in.
        let mut full = [0u8; 20];
        let mut n = 0;
        for c in before {
            add(&mut full, &mut n, *c);
        }
        for c in name.bytes() {
            add(&mut full, &mut n, name_byte(c));
        }
        for c in mode {
            add(&mut full, &mut n, *c);
        }
        let opened = with_kernal_here(|| {
            raw::setlfs(number, device, channel);
            raw::setnam(core::hint::black_box(full.get(..n).unwrap_or(&[])));
            raw::open()
        });
        // From here on it is closed whatever happens (drop).
        let file = File { number, device, at_end: false, failed: None };
        match opened {
            Ok(()) => {}
            Err(raw::Error(1)) => return Err(Error::TooManyFiles),
            Err(_) => return Err(Error::NoDrive),
        }
        status_of(device)?;
        Ok(file)
    }

    /// Opens a file for reading, of the type PRG or SEQ. Read it with
    /// [`read`](File::read) or [`read_line`](File::read_line). A PRG file begins with two bytes
    /// for its address; `read` gives you those, too ([`load`] leaves them out).
    ///
    /// `*` at the end of the name stands for the rest: `"level*"` opens the first file whose
    /// name begins with "level".
    ///
    /// The drive looks for the file now, and says whether it is there: [`Error::NotFound`].
    /// Other errors: [`Error::BadName`], [`Error::TooManyFiles`], [`Error::NoDrive`],
    /// [`Error::NoDisk`].
    ///
    /// ```ignore
    /// let mut f = File::open("story")?;
    /// let mut first = [0; 16];
    /// let n = f.read(&mut first)?;
    /// # Ok::<(), file::Error>(())
    /// ```
    pub fn open(name: &str) -> Result<File, Error> {
        check_name(name, true)?;
        Self::start(name, b"")
    }

    /// Makes a new file for writing (type SEQ, the C64's type for texts and data). If there
    /// is one with this name: [`Error::FileExists`]; [`disk::delete`] it first.
    ///
    /// Write with [`write`](File::write) or `write!`, and end with [`close`](File::close).
    /// Until then the directory shows the file with a `*`: unfinished. Other errors:
    /// [`Error::BadName`] (no `*` here), [`Error::WriteProtected`], [`Error::TooManyFiles`],
    /// [`Error::NoDrive`].
    ///
    /// ```ignore
    /// let mut f = File::create("story")?;
    /// f.write(&[1, 2, 3])?;
    /// f.close()?;
    /// # Ok::<(), file::Error>(())
    /// ```
    pub fn create(name: &str) -> Result<File, Error> {
        check_name(name, false)?;
        Self::start(name, b",S,W")
    }

    /// Opens a file made with [`create`](File::create) to write more at its end. What was
    /// there stays.
    ///
    /// [`Error::NotFound`] if there is no such file, [`Error::WrongType`] if it isn't a SEQ
    /// file (one from [`save`], for example).
    ///
    /// ```ignore
    /// let mut f = File::append("story")?;
    /// f.write(&[4])?;
    /// f.close()?;
    /// # Ok::<(), file::Error>(())
    /// ```
    pub fn append(name: &str) -> Result<File, Error> {
        check_name(name, false)?;
        Self::start(name, b",S,A")
    }

    /// Reads the next bytes into `buffer` and gives their number: as many as fit, fewer at
    /// the end of the file, 0 after it. The bytes come as they are on the disk, without
    /// translation ([`read_line`](File::read_line) translates).
    ///
    /// Each byte comes from the drive over the serial bus, about 400 per second; interrupts
    /// stop again and again meanwhile (see the [module](self)). [`Error::ReadError`] if the
    /// disk can't be read, [`Error::NoDrive`] if the drive stops answering.
    ///
    /// ```ignore
    /// let mut f = File::open("story")?;
    /// let mut buffer = [0; 64];
    /// let mut sum = 0u32;
    /// loop {
    ///     let n = f.read(&mut buffer)?;
    ///     if n == 0 {
    ///         break;
    ///     }
    ///     for b in &buffer[..n] {
    ///         sum += *b as u32;
    ///     }
    /// }
    /// # Ok::<(), file::Error>(())
    /// ```
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        self.read_until(buffer, false)
    }

    /// `line`: stop after a RETURN.
    #[inline(never)]
    fn read_until(&mut self, buffer: &mut [u8], line: bool) -> Result<usize, Error> {
        if self.at_end || buffer.is_empty() {
            return Ok(0);
        }
        let r = with_kernal_here(|| {
            if raw::chkin(self.number).is_err() {
                return Err(Error::NoDrive);
            }
            let mut n = 0;
            for b in buffer.iter_mut() {
                let Ok(c) = raw::chrin() else { break };
                let status = read(0x90);
                if status & 0x83 != 0 {
                    raw::clrchn();
                    return Err(if status & 0x80 != 0 { Error::NoDrive } else { Error::ReadError });
                }
                *b = c;
                n += 1;
                if status & 0x40 != 0 {
                    self.at_end = true;
                    break;
                }
                if line && c == 0x0D {
                    break;
                }
            }
            raw::clrchn();
            Ok(n)
        });
        if r == Err(Error::ReadError) {
            // The drive knows better what happened.
            status_of(self.device)?;
        }
        r
    }

    /// Reads the next line of a text, without the RETURN at its end. `None` after the last
    /// one.
    ///
    /// It is translated from the C64's character codes ([`petscii::to_ascii`]); characters
    /// that Rust's ASCII doesn't have (colours, graphics) become `?`. A line longer than
    /// `buffer` comes in pieces. An empty line is `Some("")`.
    ///
    /// The text is in `buffer`: the `&str` lives as long as it. Errors as for
    /// [`read`](File::read).
    ///
    /// ```ignore
    /// let mut f = File::open("story")?;
    /// let mut buffer = [0; 80];
    /// while let Some(line) = f.read_line(&mut buffer)? {
    ///     println!("{line}");
    /// }
    /// # Ok::<(), file::Error>(())
    /// ```
    pub fn read_line<'a>(&mut self, buffer: &'a mut [u8]) -> Result<Option<&'a str>, Error> {
        let mut n = self.read_until(buffer, true)?;
        if n == 0 {
            return Ok(None);
        }
        for b in buffer.iter_mut().take(n) {
            *b = petscii::to_ascii(*b).unwrap_or(b'?');
        }
        if buffer.get(n - 1) == Some(&b'\n') {
            n -= 1;
        }
        // SAFETY: `to_ascii` gives nothing but ASCII.
        Ok(Some(unsafe { core::str::from_utf8_unchecked(buffer.get(..n).unwrap_or(&[])) }))
    }

    /// Writes bytes as they are, without translation. For texts use `write!(file, ...)`, which
    /// translates them into the C64's character codes. `data` can lie anywhere, also in memory
    /// under the KERNAL.
    ///
    /// After [`Error::DiskFull`] the rest is missing and the file can't be finished
    /// ([`Error::Unfinished`]). If it could be too big, look at
    /// [`disk::free_blocks`] first, as [`save`] does. After an error every further `write`
    /// gives the same error, and so does [`close`](File::close).
    ///
    /// ```ignore
    /// let mut f = File::create("numbers")?;
    /// f.write(&[1, 2, 3])?;
    /// f.close()?;
    /// # Ok::<(), file::Error>(())
    /// ```
    pub fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        // Data under the KERNAL: in pieces over the stack, where the KERNAL sees it.
        let end = data.as_ptr() as usize + data.len();
        if end > 0xE000 && current().e000() == Area::Ram {
            for part in data.chunks(64) {
                let mut copy = [0u8; 64];
                for (to, from) in copy.iter_mut().zip(part) {
                    *to = *from;
                }
                self.put(core::hint::black_box(&copy).get(..part.len()).unwrap_or(&[]))?;
            }
            return Ok(());
        }
        self.put(data)
    }

    #[inline(never)]
    fn put(&mut self, data: &[u8]) -> Result<(), Error> {
        // After an error the drive has given up the file.
        if let Some(e) = self.failed {
            return Err(e);
        }
        if data.is_empty() {
            return Ok(());
        }
        let r = with_kernal_here(|| {
            if raw::chkout(self.number).is_err() {
                return Err(Error::NoDrive);
            }
            for b in data {
                raw::chrout(*b);
                if read(0x90) & 0x83 != 0 {
                    break;
                }
            }
            raw::clrchn();
            if read(0x90) & 0x83 != 0 { Err(Error::ReadError) } else { Ok(()) }
        });
        // It stopped listening: why?
        let r = if r.is_err() { status_of(self.device).and(r) } else { r };
        self.failed = r.err();
        r
    }

    /// Closes the file and says whether everything went well since it was opened: an error
    /// of an earlier [`write`](File::write), or what the drive says after closing. Only now
    /// is a written file complete on the disk.
    ///
    /// Without `close`, the file is closed when the variable goes away, and an error is lost.
    ///
    /// ```ignore
    /// let mut f = File::create("story")?;
    /// f.write(b"THE END")?;
    /// f.close()?;
    /// # Ok::<(), file::Error>(())
    /// ```
    pub fn close(self) -> Result<(), Error> {
        let (number, device, failed) = (self.number, self.device, self.failed);
        core::mem::forget(self);
        let _ = raw::close(number);
        let r = status_of(device).map(|_| ());
        failed.map_or(r, Err)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = raw::close(self.number);
    }
}

/// `write!` and `writeln!`: text, translated into the C64's character codes
/// ([`petscii::from_ascii`]): `\n` becomes RETURN, a character that isn't ASCII one `?`.
/// An error of the drive shows as `fmt::Error`; [`close`](File::close) tells which.
impl fmt::Write for File {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for part in s.as_bytes().chunks(32) {
            let mut codes = [0u8; 32];
            let mut n = 0;
            // A character that isn't ASCII has several bytes: one `?` for all of them.
            for c in part.iter().filter(|c| !(0x80..=0xBF).contains(*c)) {
                if let Some(to) = codes.get_mut(n) {
                    *to = petscii::from_ascii(*c);
                    n += 1;
                }
            }
            self.put(core::hint::black_box(&codes).get(..n).unwrap_or(&[])).map_err(|_| fmt::Error)?;
        }
        Ok(())
    }
}

/// Saves `data` into a new file. If there is one with this name already, nothing happens to
/// it and you get [`Error::FileExists`]: [`replace`] overwrites.
///
/// The file has the type PRG, like programs and nearly all data files on C64 disks: it begins
/// with two bytes for the address the data was at. [`load`] leaves them out again.
///
/// It looks into the directory first, then writes: 1,000 bytes took 6.1 seconds in VICE with
/// a true 1541. Each block of the disk holds 254 bytes.
///
/// ```ignore
/// let level = [1, 2, 3, 4];
/// file::save("level 1", &level)?;
/// # Ok::<(), file::Error>(())
/// ```
///
/// If there isn't enough room, you get [`Error::DiskFull`] before anything is written. Other
/// errors: [`Error::BadName`] (no `*` here), [`Error::WriteProtected`], [`Error::NoDisk`],
/// [`Error::NoDrive`].
pub fn save(name: &str, data: &[u8]) -> Result<(), Error> {
    check_name(name, false)?;
    let e = disk::look_up(name)?;
    if e.blocks.is_some() {
        return Err(Error::FileExists);
    }
    if e.free < blocks_for(data) {
        return Err(Error::DiskFull);
    }
    write_new(name, data)
}

/// A block holds 254 bytes; two more for the address. The drive takes the next block as soon
/// as one is full, even if nothing follows: so one more when it fits exactly.
fn blocks_for(data: &[u8]) -> u16 {
    ((data.len() as u16).saturating_add(2)) / 254 + 1
}

fn write_new(name: &str, data: &[u8]) -> Result<(), Error> {
    let mut f = File::start(name, b",P,W")?;
    let address = data.as_ptr() as usize as u16;
    let written = f.write(&address.to_le_bytes()).and_then(|()| f.write(data));
    let closed = f.close();
    written.and(closed)
}

/// Saves `data` into a file. An older file with this name is deleted first, if the new one
/// fits: otherwise you get [`Error::DiskFull`] and the old one stays. The file is of the type
/// PRG, as with [`save`].
///
/// If the old file was never finished (a `*` in the directory), you get
/// [`Error::Unfinished`] and nothing changes: deleting it could damage other files.
///
/// ```ignore
/// file::replace("high score", &[99])?;
/// # Ok::<(), file::Error>(())
/// ```
///
/// (The drive's own "save and replace", `@:`, isn't used: it is famous for destroying
/// other files in some versions of the 1541.)
pub fn replace(name: &str, data: &[u8]) -> Result<(), Error> {
    check_name(name, false)?;
    let e = disk::look_up(name)?;
    if e.unfinished {
        return Err(Error::Unfinished);
    }
    if e.free.saturating_add(e.blocks.unwrap_or(0)) < blocks_for(data) {
        return Err(Error::DiskFull);
    }
    if e.blocks.is_some() {
        disk::scratch(name)?;
    }
    write_new(name, data)
}

/// Loads a file into `buffer` and gives the number of bytes. For files made by [`save`] and
/// all others of the type PRG: the first two bytes, an address, are left out. The file goes
/// into `buffer` wherever that is, not to its address.
///
/// [`Error::TooBig`] if it doesn't fit; `buffer` holds its beginning then.
/// [`Error::NotFound`] if there is no such file; `*` at the end of the name stands for the
/// rest.
///
/// It reads 365 bytes per second (measured in VICE with a true 1541, PAL; NTSC 351), and
/// interrupts stop again and again meanwhile. `c64::loader` is more than twice as fast, and
/// lets them go on.
///
/// ```ignore
/// let level = mem::claim(2000).into_slice(0);
/// let length = file::load("level 1", level)?;
/// # Ok::<(), file::Error>(())
/// ```
pub fn load(name: &str, buffer: &mut [u8]) -> Result<usize, Error> {
    let mut f = File::open(name)?;
    let mut address = [0; 2];
    f.read(&mut address)?;
    let n = f.read(buffer)?;
    if f.at_end { Ok(n) } else { Err(Error::TooBig) }
}
