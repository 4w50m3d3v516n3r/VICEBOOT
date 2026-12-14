//! The disk drive: which one to use, what went wrong, deleting and renaming files.
//!
//! A C64 drive (the 1541 and its relatives) is a computer of its own, with the same kind of
//! processor as the C64. It finds the files, and it knows what went wrong: after a problem it
//! blinks and waits until somebody asks. The functions in [`file`](crate::file) and here
//! always ask, and give you an [`Error`] that says it in words.
//!
//! Up to four drives can be connected, with the numbers 8 to 11. Programs usually use the
//! drive they were loaded from, and that is what happens here until you [`select`] another
//! one.
//!
//! ```ignore
//! disk::select(9);
//! disk::delete("old level")?;
//! disk::rename("new level", "old level")?;
//! # Ok::<(), disk::Error>(())
//! ```
//!
//! # File names
//!
//! Up to 16 characters. Small and capital letters are the same here: both become the
//! letters you see when you look at a disk on a C64 that was just switched on. Characters
//! with a meaning for the drive are not allowed: `* ? , : = " $ @ #`. Only for reading,
//! `*` stands for "anything" at the end of a name.

use core::fmt;

use c64_mem::ZeroPage;

use crate::file::File;
use crate::{petscii, raw, read, with_kernal_here, write};

/// Why something with a file or a disk didn't work.
///
/// Print it with `{}` to tell the player, for example `println!("{e}")`.
///
/// ```ignore
/// use c64::disk::Error;
/// match file::save("score", &[1, 2, 3]) {
///     Ok(()) => println!("Saved!"),
///     // What the player can change:
///     Err(Error::NoDrive) => println!("Please switch the disk drive on"),
///     Err(Error::NoDisk) => println!("Please put a disk into the drive"),
///     Err(Error::WriteProtected) => println!("Please take the sticker off the disk"),
///     Err(Error::DiskFull) => println!("Please take another disk"),
///     Err(Error::FileExists) => println!("There is a score already"),
///     // A mistake in the program:
///     Err(Error::BadName | Error::TooManyFiles | Error::WrongType) => println!("That can't work"),
///     // These can happen when you load:
///     Err(Error::NotFound | Error::TooBig | Error::Unfinished) => println!("This isn't our file"),
///     // And the rest:
///     Err(Error::ReadError) => println!("The disk is damaged"),
///     // Only with the module `drive`:
///     Err(Error::RecordSize | Error::NoSuchBlock) => println!("Not our disk"),
///     Err(Error::Drive(number)) => println!("The drive says: error {number}"),
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No drive with this number, or it is switched off.
    NoDrive,
    /// No disk in the drive, or one that isn't formatted.
    NoDisk,
    /// There is no file with this name.
    NotFound,
    /// There is a file with this name already. [`file::replace`](crate::file::replace)
    /// overwrites it.
    FileExists,
    /// The disk is full, or its directory is (144 files). See [`free_blocks`].
    DiskFull,
    /// The file was never finished, because the disk was full or the program stopped in the
    /// middle: the directory shows it with a `*`. Deleting such a file could destroy others!
    /// `disk::command("v")` ("validate") repairs the disk and removes it.
    Unfinished,
    /// The write-protect notch of the disk is covered.
    WriteProtected,
    /// Appending to a file that isn't a text file (SEQ).
    WrongType,
    /// More files are open than the drive can handle: a 1541 has room for three.
    TooManyFiles,
    /// A file name that is empty, too long, or has a character with a special meaning.
    BadName,
    /// The file is bigger than the memory for it.
    TooBig,
    /// The disk is damaged, or the cable.
    ReadError,
    /// A card index whose cards have another size (`drive::Records`).
    RecordSize,
    /// The disk has no such track or sector (`drive::Sectors`).
    NoSuchBlock,
    /// Any other message of the drive: its number, as in the drive's manual.
    Drive(u8),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Error::NoDrive => "no disk drive with this number, or it is switched off",
            Error::NoDisk => "no disk in the drive, or it isn't formatted",
            Error::NotFound => "there is no file with this name on the disk",
            Error::FileExists => "there is already a file with this name",
            Error::DiskFull => "the disk is full",
            Error::Unfinished => "this file was never finished: repair the disk with disk::command(\"v\")",
            Error::WriteProtected => "the disk is write-protected",
            Error::WrongType => "this file has another type",
            Error::TooManyFiles => "too many files are open",
            Error::BadName => "this file name isn't allowed",
            Error::TooBig => "the file is bigger than the memory for it",
            Error::ReadError => "the disk can't be read here",
            Error::RecordSize => "the cards in this file have another size",
            Error::NoSuchBlock => "the disk has no such track or sector",
            Error::Drive(n) => return write!(f, "the drive reports error {n}"),
        })
    }
}

/// The same text: that is what you see when you `unwrap()`. (And 4 KB less code than a
/// `#[derive(Debug)]`, which brings Rust's indented printing into the program.)
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl core::error::Error for Error {}

/// The selected drive; 0: not chosen yet.
static DRIVE: ZeroPage<u8> = ZeroPage::new(0);

/// Chooses the drive for everything that follows: 8 to 11 (hard disks and other devices: up
/// to 30). Files that are open stay with their drive.
///
/// ```ignore
/// disk::select(9);
/// ```
pub fn select(device: u8) {
    assert!(device >= 8 && device <= 30, "disk::select: drives have the numbers 8 to 30");
    DRIVE.set(device);
}

/// The number of the drive that is used now.
///
/// ```ignore
/// println!("Please put the disk into drive {}", disk::selected());
/// ```
pub fn selected() -> u8 {
    if DRIVE.get() == 0 {
        // The KERNAL's number of the last device: the one this program came from.
        let last = read(0xBA);
        DRIVE.set(if last >= 8 && last <= 30 { last } else { 8 });
    }
    DRIVE.get()
}

/// Is there a drive with this number, and is it switched on?
///
/// ```ignore
/// if disk::is_there(9) {
///     println!("You can use a second drive");
/// }
/// ```
pub fn is_there(device: u8) -> bool {
    let before = selected();
    select(device);
    let r = message(&mut [0; 40]).is_ok();
    DRIVE.set(before);
    r
}

/// What the drive has to say about the last operation. The functions of this SDK ask by
/// themselves: you need it after using [`raw`].
///
/// ```ignore
/// if let Err(e) = disk::status() {
///     println!("{e}");
/// }
/// ```
pub fn status() -> Result<(), Error> {
    status_of(selected()).map(|_| ())
}

/// As [`status`], as the drive's own words, such as `00, OK,00,00`: number, text, track and
/// sector. Asking makes the drive forget it.
///
/// ```ignore
/// let mut buffer = [0; 40];
/// println!("{}", disk::message(&mut buffer)?);
/// # Ok::<(), disk::Error>(())
/// ```
pub fn message(buffer: &mut [u8]) -> Result<&str, Error> {
    message_of(selected(), buffer)
}

/// Does this drive answer? (The KERNAL in.)
///
/// The KERNAL itself can't tell when there is more than one drive: all of them
/// acknowledge what it sends with the line ATN, also to others. Then TKSA waits forever for a
/// drive to talk that isn't there. But after "listen", with ATN released again, only the
/// drive that was meant holds the DATA line low: it is ready for a byte. The others have let
/// go of it after less than a millisecond.
#[doc(hidden)]
pub fn answers(device: u8) -> bool {
    write(0x90, 0);
    raw::listen(device);
    raw::second(0x6F);
    for _ in 0..200 {
        // More than 2 milliseconds.
        read(0xDD00);
    }
    // CIA 2, port A, bit 7: DATA in.
    let there = read(0x90) & 0x80 == 0 && read(0xDD00) & 0x80 == 0;
    raw::unlsn();
    there
}

#[doc(hidden)]
#[inline(never)]
pub fn message_of(device: u8, buffer: &mut [u8]) -> Result<&str, Error> {
    let n = with_kernal_here(|| {
        if !answers(device) {
            return Err(Error::NoDrive);
        }
        write(0x90, 0);
        raw::talk(device);
        raw::tksa(0x6F);
        let mut n = 0;
        while read(0x90) & 0xC3 == 0 {
            let c = raw::acptr();
            if c == 0x0D {
                break;
            }
            if let Some(b) = buffer.get_mut(n) {
                // "00, OK,00,00": as small letters it would look odd.
                *b = petscii::to_ascii(c).unwrap_or(b'?').to_ascii_uppercase();
                n += 1;
            }
        }
        let status = read(0x90);
        raw::untlk();
        if status & 0x80 != 0 { Err(Error::NoDrive) } else { Ok(n) }
    })?;
    // to_ascii gives nothing else.
    Ok(core::str::from_utf8(buffer.get(..n).unwrap_or(&[])).unwrap_or(""))
}

/// The drive's answer: its third number, which is how many files a "scratch" deleted.
#[doc(hidden)]
pub fn status_of(device: u8) -> Result<u8, Error> {
    let mut buffer = [0; 40];
    // "62, FILE NOT FOUND,00,00": each number is made new after a comma.
    let (mut code, mut number, mut comma) = (99, 0u8, 0u8);
    for c in message_of(device, &mut buffer)?.bytes() {
        if c == b',' {
            comma += 1;
            if comma == 1 {
                code = number;
            } else if comma == 3 {
                break;
            }
            number = 0;
        } else if c.is_ascii_digit() {
            number = number.wrapping_mul(10).wrapping_add(c - b'0');
        }
    }
    error_of(code).map(|_| number)
}

/// What the drive's error number means.
#[doc(hidden)]
#[inline]
pub fn error_of(code: u8) -> Result<(), Error> {
    Err(match code {
        // 73: who it is, after switching on.
        0..=19 | 73 => return Ok(()),
        20..=25 | 27..=29 => Error::ReadError,
        26 => Error::WriteProtected,
        // Not 30 to 32: those are about commands.
        33 | 34 => Error::BadName,
        62 => Error::NotFound,
        63 => Error::FileExists,
        64 => Error::WrongType,
        70 => Error::TooManyFiles,
        72 => Error::DiskFull,
        74 => Error::NoDisk,
        n => Error::Drive(n),
    })
}

/// A letter for the drive: the same for small and capital ones.
#[doc(hidden)]
pub fn name_byte(c: u8) -> u8 {
    petscii::from_ascii(c.to_ascii_lowercase())
}

/// Is this a name for one file? `*` is fine where a file is only read.
#[doc(hidden)]
pub fn check_name(name: &str, for_reading: bool) -> Result<(), Error> {
    let special = |c: u8| matches!(c, b'?' | b',' | b':' | b'=' | b'"' | b'$' | b'@' | b'#') || (c == b'*' && !for_reading) || !(b' '..=b'z').contains(&c);
    if name.is_empty() || name.len() > 16 || name.bytes().any(special) { Err(Error::BadName) } else { Ok(()) }
}

/// Sends the drive a command in its own language, and says whether it worked. The
/// drive's manual lists them.
///
/// Panics if the command is longer than 40 characters: more doesn't fit into the drive's
/// memory for it.
///
/// ```ignore
/// disk::command("v")?; // "validate": repairs the list of free blocks
/// # Ok::<(), disk::Error>(())
/// ```
pub fn command(text: &str) -> Result<(), Error> {
    send(&[text]).map(|_| ())
}

#[inline(never)]
fn send(parts: &[&str]) -> Result<u8, Error> {
    let device = selected();
    assert!(parts.iter().map(|p| p.len()).sum::<usize>() <= 40, "disk::command: a command can have 40 characters at most");
    // First onto the stack: the text can lie under the KERNAL.
    let mut command = [0u8; 40];
    let mut n = 0;
    for p in parts {
        for c in p.bytes() {
            if let Some(to) = command.get_mut(n) {
                *to = name_byte(c);
                n += 1;
            }
        }
    }
    send_bytes(device, command.get(..n).unwrap_or(&[]));
    status_of(device)
}

/// A command as it is, at most 41 bytes, not from under the KERNAL. Somebody has to ask for the result afterwards.
#[doc(hidden)]
#[inline(never)]
pub fn send_bytes(device: u8, command: &[u8]) {
    let command = core::hint::black_box(command);
    with_kernal_here(|| {
        write(0x90, 0);
        raw::listen(device);
        raw::second(0x6F);
        for c in command {
            raw::ciout(*c);
        }
        raw::unlsn();
    });
}

/// How much room is left on the disk, in blocks of 254 bytes. An empty disk of a 1541 has
/// 664.
///
/// ```ignore
/// println!("{} KB free", disk::free_blocks()? / 4);
/// # Ok::<(), disk::Error>(())
/// ```
pub fn free_blocks() -> Result<u16, Error> {
    Ok(look_up("!")?.free)
}

/// What the directory says about a file.
pub(crate) struct Entry {
    /// Its size in blocks; `None`: there is no such file.
    pub blocks: Option<u16>,
    /// It has a `*`.
    pub unfinished: bool,
    /// Free blocks on the disk.
    pub free: u16,
}

/// Looks for one file in the directory.
pub(crate) fn look_up(name: &str) -> Result<Entry, Error> {
    // The drive sends a directory as a BASIC program: two bytes address; then for each line
    // two bytes that aren't 0, a number, the text, and a 0. The first line is the disk's
    // name, the last one has the free blocks. "$:NAME" leaves out all other files.
    let mut f = File::directory(name)?;
    let mut b = [0; 2];
    f.read(&mut b)?;
    let mut e = Entry { blocks: None, unfinished: false, free: 0 };
    let mut lines = 0u8;
    loop {
        // Two zeros at the end, or nothing.
        if f.read(&mut b)? < 2 || b[1] == 0 {
            break;
        }
        f.read(&mut b)?;
        // Not the last line after all: the one before was the file.
        if lines == 2 {
            e.blocks = Some(e.free);
        }
        e.free = u16::from_le_bytes(b);
        let mut quotes = 0u8;
        while f.read(&mut b[..1])? == 1 && b[0] != 0 {
            quotes += (b[0] == b'"') as u8;
            e.unfinished |= lines == 1 && quotes == 2 && b[0] == b'*';
        }
        lines = lines.saturating_add(1);
    }
    f.close()?;
    // Damaged, or no directory at all.
    if lines < 2 { Err(Error::ReadError) } else { Ok(e) }
}

/// Deletes a file. Close it first if it is open: the drive doesn't delete open files, and you
/// get [`Error::NotFound`].
///
/// ```ignore
/// match disk::delete("high score") {
///     Ok(()) => println!("Gone."),
///     Err(e) => println!("{e}"),
/// }
/// ```
pub fn delete(name: &str) -> Result<(), Error> {
    check_name(name, false)?;
    let e = look_up(name)?;
    if e.unfinished {
        // The drive would follow its blocks, and the last of them was never written: what
        // is in there leads into other files.
        return Err(Error::Unfinished);
    }
    if e.blocks.is_none() {
        return Err(Error::NotFound);
    }
    scratch(name)
}

pub(crate) fn scratch(name: &str) -> Result<(), Error> {
    // The drive says how many files it has deleted.
    if send(&["s:", name])? == 0 { Err(Error::NotFound) } else { Ok(()) }
}

/// Gives a file a new name.
///
/// ```ignore
/// disk::rename("level", "level old")?;
/// # Ok::<(), disk::Error>(())
/// ```
pub fn rename(old: &str, new: &str) -> Result<(), Error> {
    check_name(old, false)?;
    check_name(new, false)?;
    send(&["r:", new, "=", old]).map(|_| ())
}
