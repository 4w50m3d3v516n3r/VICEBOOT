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
//! | You want to | Use |
//! |---|---|
//! | use another drive | [`select`], [`selected`], [`is_there`] |
//! | delete or rename a file | [`delete`], [`rename`] |
//! | know how much room is left | [`free_blocks`] |
//! | send the drive a command of its own | [`command`] |
//! | read the drive's message after using [`raw`] | [`status`], [`message`] |
//!
//! Each of them talks to the drive over the serial bus, and that takes time, most of all a
//! look into the directory ([`free_blocks`], [`delete`]). Interrupts stop again and again
//! meanwhile, as for files: see "Good to know" in [`file`](crate::file).
//!
//! A drive inside the C64 works the same way: a RAM drive that has hooked the KERNAL's
//! routines, such as the one `c64::expansion::RamDisk::install_drive` makes. Nothing on the
//! bus answers for its number, so the functions here talk to it through the KERNAL instead,
//! as BASIC's `OPEN 15,12,15` does.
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

unsafe extern "C" {
    fn c64_kernal_out(device: u8, second: u8, from: *const u8, count: u8);
    fn c64_kernal_in(device: u8, second: u8, to: *mut u8, most: u8, until: u8) -> u16;
    fn c64_kernal_answers(device: u8) -> bool;
}

/// Why something with a file or a disk didn't work: the error of everything in
/// [`file`](crate::file) and here, of the crate `c64-iec` (`c64::drive`) and of
/// `c64::loader`.
///
/// Print it with `{}` to tell the player, for example `println!("{e}")`: each has a short
/// sentence. `{:?}` and `unwrap()` show the same sentence.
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
///     // Only with `c64::loader`:
///     Err(Error::WrongDrive) => println!("This drive can't load fast"),
///     Err(Error::Drive(number)) => println!("The drive says: error {number}"),
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No drive with this number, or it is switched off. Also when the drive stopped
    /// answering in the middle (a cable pulled out).
    NoDrive,
    /// No disk in the drive, or one that isn't formatted (the drive's error 74).
    NoDisk,
    /// There is no file with this name (the drive's error 62). Also from
    /// [`delete`] for a file that is open.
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
    /// The write-protect notch of the disk is covered (the drive's error 26).
    WriteProtected,
    /// The file has another type than this needs: appending to a file that isn't a text file
    /// (SEQ), or a card index (`drive::Records`) with the name of another file.
    WrongType,
    /// More files are open than the drive can handle: a 1541 has room for three. Or more
    /// than the KERNAL's 10 are open in all drives together.
    TooManyFiles,
    /// A file name that is empty, longer than 16 characters, or has a character with a
    /// special meaning (see "File names" in the [module](self)).
    BadName,
    /// The file is bigger than the memory for it, from [`file::load`](crate::file::load).
    TooBig,
    /// The drive couldn't read a block (the drive's errors 20 to 29, except 26), or the bytes
    /// didn't come over the cable. The disk can be damaged, or the cable.
    ReadError,
    /// A card index whose cards have another size (`drive::Records`).
    RecordSize,
    /// The disk has no such track or sector (`drive::Sectors`).
    NoSuchBlock,
    /// The drive is of another kind than this needs: `c64::loader` runs its own program in a 1541, 1570 or 1571.
    WrongDrive,
    /// Any other message of the drive: its number, as in the drive's manual. 31, for example,
    /// is a [`command`] the drive doesn't know.
    Drive(u8),
}

static TEXTS: [&str; 16] = [
    "no disk drive with this number, or it is switched off",
    "no disk in the drive, or it isn't formatted",
    "there is no file with this name on the disk",
    "there is already a file with this name",
    "the disk is full",
    "this file was never finished: repair the disk with disk::command(\"v\")",
    "the disk is write-protected",
    "this file has another type",
    "too many files are open",
    "this file name isn't allowed",
    "the file is bigger than the memory for it",
    "the disk can't be read here",
    "the cards in this file have another size",
    "the disk has no such track or sector",
    "this needs a 1541, 1570 or 1571",
    "the drive reports error ",
];

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // A table: with the texts here, this function had 900 bytes.
        let (text, number) = match *self {
            Error::NoDrive => (0, 0),
            Error::NoDisk => (1, 0),
            Error::NotFound => (2, 0),
            Error::FileExists => (3, 0),
            Error::DiskFull => (4, 0),
            Error::Unfinished => (5, 0),
            Error::WriteProtected => (6, 0),
            Error::WrongType => (7, 0),
            Error::TooManyFiles => (8, 0),
            Error::BadName => (9, 0),
            Error::TooBig => (10, 0),
            Error::ReadError => (11, 0),
            Error::RecordSize => (12, 0),
            Error::NoSuchBlock => (13, 0),
            Error::WrongDrive => (14, 0),
            Error::Drive(n) => (15, n),
        };
        f.write_str(TEXTS[text])?;
        if number != 0 { fmt::Display::fmt(&number, f) } else { Ok(()) }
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
/// It only notes the number: whether the drive is there, you learn from the next thing you do
/// with it ([`Error::NoDrive`]), or ask [`is_there`] first. Until the first `select`, the
/// drive is the one your program was loaded from ([`selected`]).
///
/// Panics if `device` is below 8 or above 30.
///
/// ```ignore
/// disk::select(9);
/// println!("Saving on drive {}", disk::selected());
/// ```
pub fn select(device: u8) {
    assert!(device >= 8 && device <= 30, "disk::select: drives have the numbers 8 to 30");
    DRIVE.set(device);
}

/// The number of the drive that is used now: the one of the last [`select`], or else the one
/// your program was loaded from (the KERNAL notes it at `$BA`), or else 8.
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

/// Is there a drive with this number, and is it switched on? It doesn't change the
/// selected drive ([`selected`]).
///
/// The KERNAL alone can't tell when there are several drives on the bus. This sends the drive
/// a "listen" and looks whether the drive holds the DATA line of the bus 2 milliseconds later:
/// only the drive meant does. Then it reads the drive's message, so a message that was waiting
/// is gone afterwards ([`status`]).
///
/// Panics if `device` is below 8 or above 30, as [`select`].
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
/// It asks the selected drive for its message on channel 15, as [`message`] does, and turns
/// its number into an [`Error`]: `Ok` for 0 to 19 and 73 (the message after switching on).
/// Asking makes the drive forget it, and its light stops blinking.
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
/// The text goes into `buffer`, in capitals, without the RETURN at its end; what has no room
/// is left out (40 bytes are enough for every message of a 1541). [`Error::NoDrive`] if the
/// drive isn't there.
///
/// ```ignore
/// let mut buffer = [0; 40];
/// println!("{}", disk::message(&mut buffer)?);
/// # Ok::<(), disk::Error>(())
/// ```
pub fn message(buffer: &mut [u8]) -> Result<&str, Error> {
    message_of(selected(), buffer)
}

/// Does this drive answer on the serial bus? (`c64_kernal_answers` in `asm/serial.s` tells how it finds out.)
#[doc(hidden)]
#[inline(never)]
pub fn answers(device: u8) -> bool {
    // SAFETY: assembly that talks to the bus and changes only the KERNAL's status.
    with_kernal_here(|| unsafe { c64_kernal_answers(device) })
}

#[doc(hidden)]
#[inline(never)]
pub fn message_of(device: u8, buffer: &mut [u8]) -> Result<&str, Error> {
    let n = buffer.len().min(255);
    // Nobody on the bus: maybe a drive in the KERNAL's routines (`c64_kernal_15` in `asm/serial.s`), else `NoDrive`.
    let (n, status) = bytes_in(device, 0x6F, buffer.get_mut(..n).unwrap_or(&mut []), Until::Message);
    if status & 0x80 != 0 {
        return Err(Error::NoDrive);
    }
    for b in buffer.iter_mut().take(n as usize) {
        // A drive's letters are PETSCII's $41-$5A, which are ASCII's capitals ("00, OK,00,00": as small letters it
        // would look odd); other drives send $C1-$DA or $61-$7A for them. Cheaper than `petscii::to_ascii` (by 90
        // bytes), and the same for every message.
        let c = *b & 0x7F;
        let c = if (0x61..0x7B).contains(&c) { c - 0x20 } else { c };
        *b = if (0x20..0x60).contains(&c) { c } else { b'?' };
    }
    // SAFETY: nothing but ASCII, $20 to $5F. (Checking it would cost 1 KB.)
    Ok(unsafe { core::str::from_utf8_unchecked(buffer.get(..n as usize).unwrap_or(&[])) })
}

/// The drive's answer: its third number, which is how many files a "scratch" deleted.
#[doc(hidden)]
pub fn status_of(device: u8) -> Result<u8, Error> {
    let [code, number, _] = numbers(device)?;
    error_of(code).map(|_| number)
}

/// The numbers in the drive's message: the error's, and the two at the end (mostly track and sector).
#[doc(hidden)]
#[inline(never)]
pub fn numbers(device: u8) -> Result<[u8; 3], Error> {
    let mut buffer = [0; 40];
    // "62, FILE NOT FOUND,00,00": each part gets its number, also the text. (The text has digits only in "CBM DOS V2.6".)
    let (mut parts, mut part) = ([99, 0, 0, 0], 0);
    let mut number = 0u8;
    // The bytes, not the `&str`: 12 bytes smaller.
    let n = message_of(device, &mut buffer)?.len();
    for &c in buffer.iter().take(n) {
        if c == b',' {
            part += 1;
            number = 0;
        } else if c.is_ascii_digit() {
            number = number.wrapping_mul(10).wrapping_add(c - b'0');
            parts[part as usize % 4] = number;
        }
    }
    Ok([parts[0], parts[2], parts[3]])
}

/// What the drive's error number means.
#[doc(hidden)]
#[inline(never)]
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

/// Sends the drive a command in its own language, and says whether it worked: the drive's
/// answer as an [`Error`]. The drive's manual lists them; a few that are useful:
///
/// | Command | What the drive does |
/// |---|---|
/// | `"i"` | initialize: looks at the disk again (its ID and list of free blocks), after a disk was changed |
/// | `"v"` | validate: makes the list of free blocks anew, removes unfinished files |
/// | `"n:name,id"` | formats the disk: everything on it is lost |
///
/// Letters can be small or capital: both become what the drive expects. The command goes over
/// channel 15 without opening it, so open files stay open.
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
    // `$0F`: channel 15 of the drive on the bus if it answers, else the command channel of a drive in the KERNAL's
    // routines, as a RAM drive is (c64-expansion's `RamDisk::install_drive`, Commodore's RAMDOS), through OPEN
    // (`c64_kernal_out` and `c64_kernal_15` in `asm/serial.s`; nothing while OPEN's vector points into the ROM).
    bytes_out(device, 0x0F, command.get(..n).unwrap_or(&[]));
    status_of(device)
}

/// A command as it is. Somebody has to ask for the result afterwards.
#[doc(hidden)]
pub fn send_bytes(device: u8, command: &[u8]) {
    bytes_out(device, 0x6F, command);
}

/// How long to receive: until the buffer is full, until a RETURN (it isn't stored), or until the drive marks its last
/// byte. With the last two, what has no room goes lost.
#[doc(hidden)]
pub enum Until {
    Full = 0,
    Return = 1,
    End = 2,
    /// `Return`, from the drive on the bus if it answers ([`answers`]), else from a drive in the KERNAL's routines (a
    /// RAM drive): through OPEN with secondary address 15, CHKIN and CHRIN, the file then taken out of the KERNAL's
    /// table without CLOSE, which would close all of the drive's files. (`second` `0x0F` in [`bytes_out`] likewise.)
    Message = 0x81,
}

/// Up to 256 bytes to a channel of the drive: `second` is `0x60` + its number. They can lie under the KERNAL.
#[doc(hidden)]
#[inline(never)]
pub fn bytes_out(device: u8, second: u8, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    // SAFETY: assembly that reads this many bytes; 256 is 0.
    with_kernal_here(|| unsafe { c64_kernal_out(device, second, bytes.as_ptr(), bytes.len() as u8) });
}

/// Up to 256 bytes from a channel of the drive: their number (256: 0) and the KERNAL's status. They can go under the
/// KERNAL.
#[doc(hidden)]
#[inline(never)]
pub fn bytes_in(device: u8, second: u8, to: &mut [u8], until: Until) -> (u8, u8) {
    // SAFETY: assembly that writes no more than this many bytes; 0 is 256 only in `Until::Full`.
    let [n, status] = with_kernal_here(|| unsafe { c64_kernal_in(device, second, to.as_mut_ptr(), to.len() as u8, until as u8) }).to_le_bytes();
    (n, status)
}

/// How much room is left on the disk, in blocks of 254 bytes. An empty disk of a 1541 has
/// 664.
///
/// It reads the last line of the disk's directory, "BLOCKS FREE.", and has the drive leave out
/// the files. [`Error::ReadError`] if the directory can't be read.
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

/// Deletes a file, and gives its blocks back. Close it first if it is open: the drive doesn't
/// delete open files, and you get [`Error::NotFound`].
///
/// It looks into the directory first: a file that was never finished (a `*` in the directory)
/// gives [`Error::Unfinished`] and stays, because deleting it could damage other files. A
/// name with `*` or `?` is [`Error::BadName`]: this deletes one file, never many.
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

/// Gives a file a new name. Its contents and its place on the disk stay.
///
/// [`Error::NotFound`] if there is no file `old`, [`Error::FileExists`] if there is one called
/// `new` already, [`Error::BadName`] for a name that isn't allowed (see "File names" in the
/// [module](self)).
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
