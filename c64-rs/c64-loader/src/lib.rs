//! Loading while the show goes on: files from a 1541 at more than twice the KERNAL's speed, while your interrupts
//! play music, split the screen and move sprites.
//!
//! With the crate `c64` you have it as `c64::loader`.
//!
//! ```ignore
//! # use c64::loader::Loader;
//! let mut loader = Loader::install()?;
//! let picture = mem::claim(10_003).into_slice(0);
//! let length = loader.load("sunset", picture)?;
//! drop(loader); // the drive is the DOS's again
//! # Ok::<(), disk::Error>(())
//! ```
//!
//! # Why another way to load
//!
//! The KERNAL's [`file::load`](c64_kernal::file::load) works with every drive, and that is its strength. But it moves
//! 365 bytes per second, and it needs the C64 to answer the drive in fixed times: a long interrupt in the wrong
//! moment, and the byte is lost. A demo, or a game that loads its next level while the music plays, needs more.
//!
//! The drive is a computer of its own (see [`c64_iec`]). [`Loader::install`] gives it a program: 549 bytes that
//! find a file in the directory, read its blocks, and send them over the cable in a way that waits for the C64, never
//! the other way round. Interrupts on the C64 may come at any time and last as long as they like; the bytes just
//! come a little later.
//!
//! # Good to know
//!
//! - [`Loader::load`] works as [`file::load`](c64_kernal::file::load): the same names, the same errors, PRG files, and
//!   the two bytes of the address are left out.
//! - While the loader is installed, it is the only one on the bus: don't use `file`, `disk` or `drive` meanwhile, not
//!   even with another drive. Drop the [`Loader`] first; the drive then starts again, and is the DOS's after about a
//!   second. Other drives may stay switched on.
//! - Only the drives with the 1541's computer can run it: the 1541 and 1541-II, the 1570 and 1571. With others
//!   [`Loader::install`] says [`Error::WrongDrive`], and `file::load` is the way.
//! - Your interrupts may switch the VIC bank with `vic::set_bank` while the loader works. If they write `$DD00`
//!   themselves, only the values 0 to 3.
//! - After you changed the disk, drop the loader and install it again.
//!
//! # For experts
//!
//! The drive's program (`asm/drive.s`) reads with the DOS's job queue, so the DOS reads and decodes the blocks and
//! retries when a block is hard to read. The C64 (`asm/bus.s`) makes every edge on CLK and the drive puts the next bit on
//! DATA within 13 µs; the C64 reads it 20 cycles after its edge. CLK and DATA are switched with the direction
//! register `$DD02`, so `$DD00` stays free for the VIC bank. ATN isn't used: the other drives on the bus see nothing.
//!
//! Measured in VICE with a true 1541: 790 bytes per second (PAL; NTSC 758), the KERNAL 365. Most of a block's time is
//! the DOS's own reading: 50 to 60 ms from the job to the decoded block. With the transfer's 60 ms, the next block of
//! a file, 10 sectors further on the disk, has just passed the head, and the drive waits for it most of a turn. Why it
//! is so, and what would be faster: ADR 0061 in the repository.

#![no_std]
#![warn(missing_docs)]

use c64_iec as drive;
use c64_kernal::disk::{self, Error};

unsafe extern "C" {
    static c64_loader_drive: u8;
    static c64_loader_drive_end: u8;
    fn c64_loader_hello() -> u8;
    fn c64_loader_send(byte: u8);
    fn c64_loader_wait100();
    fn c64_loader_wait_dos() -> u8;
    fn c64_loader_block(to: *mut u8, room_low: u8, room_high: u8) -> u16;
}

/// Where the drive's program runs, in the drive's memory.
const DRIVE_ADDRESS: u16 = 0x0500;

/// The drive's program, as it is sent.
fn drive_program() -> &'static [u8] {
    // SAFETY: two labels of one section in drive.s, the second behind the first.
    unsafe {
        let start = &raw const c64_loader_drive;
        let end = &raw const c64_loader_drive_end;
        core::slice::from_raw_parts(start, end as usize - start as usize)
    }
}

/// The loader, installed in the selected drive. Dropping it gives the drive back to the DOS.
///
/// While a `Loader` exists, the drive runs our program instead of its DOS, and the serial bus belongs to the loader:
/// use only [`load`](Loader::load), not `file`, `disk` or `drive`, not even with another drive. Drop it first; that
/// takes about a second (measured: 1.0 million cycles), until the DOS answers again.
///
/// The `Loader` itself is one byte, the drive's number: the program lies in the drive's own memory.
///
/// ```ignore
/// # use c64::loader::Loader;
/// let mut loader = Loader::install()?;
/// let mut level = [0u8; 2000];
/// let length = loader.load("level 2", &mut level)?;
/// # Ok::<(), disk::Error>(())
/// ```
pub struct Loader {
    device: u8,
}

impl Loader {
    /// Installs the loader in the [selected](c64_kernal::disk::select) drive: about 3.5 seconds (measured: 3.5 million
    /// cycles on PAL, 3.6 million on NTSC).
    ///
    /// It finds out what the drive is ([`kind`](c64_iec::kind)), has it look at the disk again (`I`), writes the
    /// program into the drive's memory at `$0500` (most of the time goes into this, through the KERNAL), starts it, and
    /// waits until it answers. Install it once, then load as many files as you like.
    ///
    /// [`Error::WrongDrive`] if it isn't a 1541, 1570 or 1571; then [`file::load`](c64_kernal::file::load) is the way.
    /// [`Error::NoDrive`] if there is no drive, or it doesn't answer the program.
    ///
    /// ```ignore
    /// # use c64::loader::Loader;
    /// match Loader::install() {
    ///     Ok(_loader) => println!("fast"),
    ///     Err(disk::Error::WrongDrive) => println!("the KERNAL's way"),
    ///     Err(e) => println!("{e}"),
    /// }
    /// ```
    pub fn install() -> Result<Loader, Error> {
        let device = disk::selected();
        match drive::kind(device)? {
            drive::Kind::C1541 | drive::Kind::C1570 | drive::Kind::C1571 => {}
            _ => return Err(Error::WrongDrive),
        }
        // The disk's ID, which the drive compares with every block it reads, and its directory.
        disk::command("i")?;
        drive::write_memory(DRIVE_ADDRESS, drive_program())?;
        let [low, high] = DRIVE_ADDRESS.to_le_bytes();
        disk::send_bytes(device, &[b'M', b'-', b'E', low, high]);
        // SAFETY: the bus is free: the KERNAL has finished with it.
        if unsafe { c64_loader_hello() } != 0 {
            return Err(Error::NoDrive);
        }
        Ok(Loader { device })
    }

    /// Loads a file into `buffer` and gives the number of bytes, as [`file::load`](c64_kernal::file::load) does: for
    /// files of the type PRG, whose first two bytes, an address, are left out. `*` at the end of the name stands for
    /// the rest.
    ///
    /// [`Error::TooBig`] if it doesn't fit; `buffer` holds its beginning then, and nothing behind it is touched.
    /// [`Error::NotFound`] if there is no such file, and also for a file of another type than PRG (`file::load` reads
    /// those). [`Error::BadName`] for a name that isn't allowed; the other errors of the drive as with `file::load`.
    /// After an error the loader stays installed and can load the next file.
    ///
    /// It moves 790 bytes per second (PAL; 758 on NTSC), measured in VICE with a true 1541, while your interrupts go
    /// on. Most of the time the drive is reading; your program only waits here until the whole file is in `buffer`.
    ///
    /// ```ignore
    /// # use c64::loader::Loader;
    /// # let mut loader = Loader::install()?;
    /// let music = mem::claim(4096).into_slice(0);
    /// let length = loader.load("music*", music)?;
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn load(&mut self, name: &str, buffer: &mut [u8]) -> Result<usize, Error> {
        disk::check_name(name, true)?;
        // SAFETY: the drive runs our program and waits for a command (after `install`, and after every packet of 0
        // or 255).
        unsafe {
            c64_loader_send(name.len() as u8);
            for c in name.bytes() {
                c64_loader_send(disk::name_byte(c));
            }
            c64_loader_wait100();
        }
        let mut got = 0;
        let mut too_big = false;
        loop {
            let room = buffer.len() - got;
            // SAFETY: at most `room` bytes from `got` on: in `buffer`.
            let [low, high] = (room as u16).to_le_bytes();
            let answer = unsafe { c64_loader_block(buffer.as_mut_ptr().add(got), low, high) };
            let [header, code] = answer.to_le_bytes();
            match header {
                0 => break,
                255 => return Err(disk::error_of(code).err().unwrap_or(Error::Drive(code))),
                n if n as usize > room => {
                    got = buffer.len();
                    too_big = true;
                }
                n => got += n as usize,
            }
        }
        if too_big { Err(Error::TooBig) } else { Ok(got) }
    }

    /// The number of the drive the loader is in: the one that was [selected](c64_kernal::disk::select) at
    /// [`install`](Loader::install).
    ///
    /// ```ignore
    /// # use c64::loader::Loader;
    /// let loader = Loader::install()?;
    /// println!("Loading from drive {}", loader.device());
    /// # Ok::<(), disk::Error>(())
    /// ```
    pub fn device(&self) -> u8 {
        self.device
    }
}

/// The drive starts again with the DOS; this waits until the DOS is ready, about a second (measured: 1.0 million
/// cycles). Afterwards `file`, `disk` and `drive` work again.
impl Drop for Loader {
    fn drop(&mut self) {
        // SAFETY: the drive waits for a command; a name of length 0 resets it. The reset pulls DATA within 50 µs, and
        // the DOS releases it when it can answer ATN again (drive.s).
        unsafe {
            c64_loader_send(0);
            c64_loader_wait100();
            c64_loader_wait_dos();
        }
    }
}
