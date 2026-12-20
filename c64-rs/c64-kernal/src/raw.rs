//! The KERNAL's own routines, one function each: for everything the friendlier modules
//! ([`keyboard`](crate::keyboard), [`file`](crate::file), [`disk`](crate::disk),
//! [`clock`](crate::clock)) don't do, and for those who know the KERNAL from assembly or from
//! a book.
//!
//! The 39 routines are called through a table at the end of the ROM (`$FF81`–`$FFF3`): three
//! bytes each, a `JMP` to the real code (some of them through a [vector](crate::vectors),
//! so that programs can hook in). Commodore kept these addresses the same from the
//! VIC-20 to the C128, while the code behind them changed. Each function here loads the
//! registers, calls the address and gives back the result, through [`call`]:
//! [`readst`], one of the shortest, takes 151 cycles in all (measured, ADR 0043).
//!
//! ```ignore
//! // The classic: print with the KERNAL. It has its own cursor and colour, and it
//! // speaks PETSCII (see petscii).
//! for c in b"HELLO" {
//!     raw::chrout(*c);
//! }
//! ```
//!
//! # Logical files
//!
//! Input and output go through numbered files. The order is always the same:
//! [`setlfs`], [`setnam`], [`open`], then [`chkin`] or [`chkout`] to choose the file, then
//! [`chrin`] or [`chrout`] for every byte, [`clrchn`], [`close`].
//!
//! ```ignore
//! raw::setlfs(2, 8, 2);        // file number 2, device 8 (the drive), channel 2
//! raw::setnam(b"SCORES,S,R");  // PETSCII; S: a sequential file, R: read
//! raw::open().unwrap();
//! raw::chkin(2).unwrap();
//! let first = raw::chrin().unwrap();
//! raw::clrchn();
//! raw::close(2).unwrap();
//! ```
//!
//! | Device | |
//! |---|---|
//! | 0 | keyboard |
//! | 1 | tape |
//! | 2 | RS-232. Opening it takes 512 bytes below [`memtop`] for its buffers: set that first with [`set_memtop`] to memory you own |
//! | 3 | screen |
//! | 4, 5 | printers |
//! | 8 to 11 | disk drives |
//!
//! The KERNAL doesn't tell when a file is missing on a disk: [`open`] only says whether
//! there is a drive. The drive itself knows, see [`disk::status`](crate::disk::status).
//!
//! # The serial bus
//!
//! [`listen`], [`second`], [`ciout`], [`unlsn`] send to a device; [`talk`], [`tksa`],
//! [`acptr`], [`untlk`] receive from it, without any file. Errors are in [`readst`].
//!
//! Every function works with the KERNAL switched off, too. Interrupts are blocked or allowed
//! afterwards as they were before, although many KERNAL routines allow them while they run.

use core::fmt;

use c64_mem::{current, without_irqs};

use crate::{Registers, call};

unsafe extern "C" {
    fn c64_kernal_ramtas();
}

/// Why a KERNAL routine failed: the number from its accumulator. 0 means that
/// somebody pressed RUN/STOP.
///
/// Print it with `{}` for a sentence; `.0` is the number, as in the KERNAL's manual. These
/// errors are the KERNAL's own; what went wrong in a disk drive, the drive tells
/// ([`disk::status`](crate::disk::status)).
///
/// ```ignore
/// if let Err(e) = raw::chkin(5) {
///     println!("KERNAL error {}: {e}", e.0);
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Error(
    /// The KERNAL's number for it, 0 to 9.
    pub u8,
);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self.0 {
            0 => "stopped with RUN/STOP",
            1 => "too many files are open",
            2 => "this file number is open already",
            3 => "this file is not open",
            4 => "file not found",
            5 => "no such device, or it is switched off",
            6 => "this file is not for reading",
            7 => "this file is not for writing",
            8 => "the file name is missing",
            9 => "this device can't do that",
            _ => "unknown KERNAL error",
        })
    }
}

/// The same text, for `unwrap()`.
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A routine of the table, all registers by name.
#[inline]
fn jump(address: u16, a: u8, x: u8, y: u8, carry: bool) -> Registers {
    // SAFETY: only called with addresses of the KERNAL's table below, which keep to its
    // own memory ($90-$FF, $0200-$03FF); the functions that don't are unsafe themselves.
    unsafe { call(address, Registers { a, x, y, status: carry as u8 }) }
}

fn result(r: Registers) -> Result<Registers, Error> {
    // $F0 isn't an error: RS-232 has moved the top of the memory.
    if r.carry() && r.a != 0xF0 { Err(Error(r.a)) } else { Ok(r) }
}

const fn word(low: u8, high: u8) -> u16 {
    low as u16 | (high as u16) << 8
}

/// CINT, `$FF81`: sets up the screen as after switching on (capitals, light blue on blue,
/// screen at `$0400`) and empties it. Also finds out whether this is a PAL or an NTSC C64
/// (for [`is_pal`](crate::is_pal)).
///
/// All 47 registers of the VIC are written anew: sprites, raster interrupts or another
/// screen your program had set up are gone. Input and output are the keyboard and the
/// screen again.
///
/// ```ignore
/// raw::cint();
/// ```
pub fn cint() {
    jump(0xFF81, 0, 0, 0, false);
}

/// IOINIT, `$FF84`: sets up the two CIAs as after switching on: all timers off except the
/// KERNAL's own, whose interrupts begin. The sound is off, and the VIC looks for its data in
/// the first 16 KB (bank 0).
///
/// The memory configuration stays as it is (the routine itself would switch BASIC on).
///
/// ```ignore
/// raw::ioinit();
/// ```
pub fn ioinit() {
    // IOINIT writes $E7 to $01, which puts BASIC's ROM over $A000-$BFFF, where this
    // program can be. So it is called from a few bytes in BASIC's input buffer, free
    // while BASIC isn't running, which switch back.
    const CODE: u16 = 0x0250;
    without_irqs(|| {
        crate::with_kernal(|| {
            let port = c64_sys::cpu::port().bits();
            // JSR $FF84; LDA #port; STA $01; RTS
            for (i, b) in [0x20, 0x84, 0xFF, 0xA9, port, 0x85, 0x01, 0x60].into_iter().enumerate() {
                crate::write(CODE + i as u16, b);
            }
            // SAFETY: the code above.
            unsafe { call(CODE, Registers::default()) };
        })
    })
}

/// RAMTAS, `$FF87`: what the KERNAL does with the memory when the C64 is switched on.
/// Clears `$0200`–`$03FF` and most of the zero page, tests the rest (its contents stay) and
/// notes the result for [`membot`] and [`memtop`]. Takes more than two seconds.
///
/// The zero page of your program (`$02`–`$8F`) is kept.
///
/// # Safety
/// The KERNAL's variables and interrupt vectors are gone afterwards. Block interrupts, and
/// call [`restor`] and [`cint`] before you allow them again. No NMI may come meanwhile.
/// `memtop` is nonsense when BASIC is switched off: the test only stops in the VIC's
/// registers.
///
/// ```ignore
/// mem::without_irqs(|| {
///     unsafe { raw::ramtas() };
///     raw::restor();
///     raw::cint();
/// });
/// ```
pub unsafe fn ramtas() {
    // SAFETY: assembly; the caller's promise.
    crate::with_kernal(|| unsafe { c64_kernal_ramtas() });
}

/// RESTOR, `$FF8A`: puts the KERNAL's own addresses back into all 16
/// [vectors](crate::vectors) at `$0314`–`$0333`, as after switching on. Whatever a fast
/// loader or your own code had hooked in there is gone.
///
/// It also writes its table into the RAM under the KERNAL, at `$FD30`–`$FD4F` (the same
/// bytes as in the ROM): a program that keeps something there with `mem::under_kernal!`
/// loses those 32 bytes.
///
/// ```ignore
/// raw::restor();
/// ```
pub fn restor() {
    jump(0xFF8A, 0, 0, 0, false);
}

/// VECTOR, `$FF8D`, with the carry set: copies the 16 [vectors](crate::vectors) out, in the
/// order of [`Vector`](crate::vectors::Vector). Keep them to put them back later with
/// [`set_vector`]; [`vectors::get`](crate::vectors::get) reads a single one.
///
/// ```ignore
/// let before = raw::vector();
/// println!("CHROUT goes to ${:04X}", before[9]);
/// ```
pub fn vector() -> [u16; 16] {
    let mut t = [0u16; 16];
    let at = t.as_mut_ptr() as usize as u16;
    jump(0xFF8D, 0, at as u8, (at >> 8) as u8, true);
    // SAFETY: the KERNAL has written it, which the compiler can't see.
    unsafe { core::ptr::read_volatile(&t) }
}

/// VECTOR, `$FF8D`, with the carry clear: sets all 16 [vectors](crate::vectors), in the
/// order of [`Vector`](crate::vectors::Vector), with interrupts blocked meanwhile.
///
/// # Safety
/// Each address must be code that does what the KERNAL expects there.
///
/// ```ignore
/// let before = raw::vector();
/// // ...
/// unsafe { raw::set_vector(&before) };
/// ```
pub unsafe fn set_vector(table: &[u16; 16]) {
    // On the stack: visible also if the table is under the KERNAL.
    let t = core::hint::black_box(*table);
    let at = t.as_ptr() as usize as u16;
    without_irqs(|| jump(0xFF8D, 0, at as u8, (at >> 8) as u8, false));
}

/// SETMSG, `$FF90`: which messages the KERNAL prints by itself. Bit 7: `SEARCHING`,
/// `LOADING` and the like; bit 6: `I/O ERROR` with a number. 0: none, as when your program
/// starts.
///
/// ```ignore
/// raw::setmsg(0x80);
/// ```
pub fn setmsg(which: u8) {
    jump(0xFF90, which, 0, 0, false);
}

/// SECOND, `$FF93`: sends a secondary address after [`listen`]. `$60` + channel: data for
/// an open channel; `$E0` + channel: close it; `$F0` + channel: open it, the name follows.
///
/// ```ignore
/// raw::listen(8);
/// raw::second(0x6F); // channel 15: commands for the drive
/// raw::ciout(b'I');  // I: look at the disk again
/// raw::unlsn();
/// ```
pub fn second(address: u8) {
    jump(0xFF93, address, 0, 0, false);
}

/// TKSA, `$FF96`: sends a secondary address after [`talk`]: `$60` + the channel the device
/// should send from. Then [`acptr`] receives the bytes.
///
/// With several drives on the bus it waits forever for one that isn't there:
/// [`disk::is_there`](crate::disk::is_there) asks safely.
///
/// ```ignore
/// raw::talk(8);
/// raw::tksa(0x6F);
/// let first_digit = raw::acptr();
/// raw::untlk();
/// ```
pub fn tksa(address: u8) {
    jump(0xFF96, address, 0, 0, false);
}

/// MEMTOP, `$FF99`: where the memory for BASIC programs ends (RS-232 buffers come below
/// it). It means nothing for your program: ask [`c64_mem::free_low`].
///
/// ```ignore
/// assert_eq!(raw::memtop(), 0xA000);
/// ```
pub fn memtop() -> u16 {
    let r = jump(0xFF99, 0, 0, 0, true);
    word(r.x, r.y)
}

/// MEMTOP, `$FF99`, with the carry clear: sets that address. Needed before opening RS-232
/// (device 2), which puts its two buffers of 256 bytes below it.
///
/// ```ignore
/// // 512 bytes for RS-232:
/// let block = mem::claim(512).region();
/// raw::set_memtop(block.start + 512);
/// ```
pub fn set_memtop(address: u16) {
    jump(0xFF99, 0, address as u8, (address >> 8) as u8, false);
}

/// MEMBOT, `$FF9C`: where the memory for BASIC programs begins: `$0800` after switching on.
/// Like [`memtop`], it means nothing for your program.
///
/// ```ignore
/// assert_eq!(raw::membot(), 0x0800);
/// ```
pub fn membot() -> u16 {
    let r = jump(0xFF9C, 0, 0, 0, true);
    word(r.x, r.y)
}

/// MEMBOT, `$FF9C`, with the carry clear: sets that address. Only BASIC uses it.
///
/// ```ignore
/// raw::set_membot(0x0800);
/// ```
pub fn set_membot(address: u16) {
    jump(0xFF9C, 0, address as u8, (address >> 8) as u8, false);
}

/// SCNKEY, `$FF9F`: looks at the keyboard and puts a newly pressed key into the keyboard
/// buffer, for [`getin`]. The KERNAL's interrupt does it 60 times per second; call it
/// yourself only while that interrupt doesn't run (without the KERNAL, or with interrupts
/// blocked). [`keyboard::key`](crate::keyboard::key) does that by itself. Interrupts wait
/// while it runs.
///
/// ```ignore
/// raw::scnkey();
/// ```
pub fn scnkey() {
    without_irqs(|| jump(0xFF9F, 0, 0, 0, false));
}

/// SETTMO, `$FFA2`: a time limit for the IEEE-488 cartridge. Does nothing without it.
///
/// ```ignore
/// raw::settmo(0);
/// ```
pub fn settmo(value: u8) {
    jump(0xFFA2, value, 0, 0, false);
}

/// ACPTR, `$FFA5`: receives one byte from the serial bus, after [`talk`] and [`tksa`]. Was it
/// the last one? Ask [`readst`] (bit 6). Interrupts wait while the byte comes; the drive
/// decides how long that takes.
///
/// ```ignore
/// let byte = raw::acptr();
/// ```
pub fn acptr() -> u8 {
    jump(0xFFA5, 0, 0, 0, false).a
}

/// CIOUT, `$FFA8`: sends one byte on the serial bus, after [`listen`] and [`second`].
///
/// It is really sent with the next call: the KERNAL holds back one byte, to mark the last
/// one for the receiver.
///
/// ```ignore
/// raw::ciout(65);
/// ```
pub fn ciout(byte: u8) {
    jump(0xFFA8, byte, 0, 0, false);
}

/// UNTLK, `$FFAB`: ends [`talk`]: all devices on the serial bus stop sending, and the bus
/// is free.
///
/// ```ignore
/// raw::untlk();
/// ```
pub fn untlk() {
    jump(0xFFAB, 0, 0, 0, false);
}

/// UNLSN, `$FFAE`: ends [`listen`], after sending the byte [`ciout`] still holds back:
/// all devices on the serial bus stop listening, and the bus is free.
///
/// ```ignore
/// raw::unlsn();
/// ```
pub fn unlsn() {
    jump(0xFFAE, 0, 0, 0, false);
}

/// LISTEN, `$FFB1`: tells the device (4 to 30) on the serial bus that data for it
/// follows. Then [`second`] says for which channel, [`ciout`] sends the bytes, and
/// [`unlsn`] ends it. Errors show in [`readst`].
///
/// ```ignore
/// raw::listen(4); // a printer
/// raw::ciout(b'A');
/// raw::unlsn();
/// ```
pub fn listen(device: u8) {
    jump(0xFFB1, device, 0, 0, false);
}

/// TALK, `$FFB4`: tells the device (4 to 30) on the serial bus to send. Then [`tksa`] says
/// from which channel, [`acptr`] receives the bytes, and [`untlk`] ends it.
///
/// ```ignore
/// // The drive's message, such as "00, OK,00,00", up to its RETURN.
/// raw::talk(8);
/// raw::tksa(0x6F); // channel 15
/// for _ in 0..40 {
///     let c = raw::acptr();
///     if c == 0x0D {
///         break;
///     }
///     raw::chrout(c);
/// }
/// raw::untlk();
/// ```
pub fn talk(device: u8) {
    jump(0xFFB4, device, 0, 0, false);
}

/// READST, `$FFB7`: how the last input or output went. 0: fine.
///
/// The KERNAL only adds bits: they stay until the next [`open`], [`load`] or [`save`].
///
/// | Bit | Serial bus | Tape |
/// |---|---|---|
/// | 0 | nobody took the byte in time | |
/// | 1 | nobody sent a byte in time | |
/// | 2, 3 | | block too short, too long |
/// | 4 | verify: the file is different | a reading error, or the same |
/// | 5 | | wrong checksum |
/// | 6 | that was the last byte | end of the file |
/// | 7 | no such device | end of the tape |
///
/// ```ignore
/// let byte = raw::acptr();
/// let last = raw::readst() & 0x40 != 0;
/// ```
pub fn readst() -> u8 {
    jump(0xFFB7, 0, 0, 0, false).a
}

/// SETLFS, `$FFBA`: which file [`open`], [`load`] or [`save`] is about. `file`: a number you
/// choose, 1 to 127; `device`: see [above](self); `secondary`: for a drive, the channel: 0
/// for loading, 1 for saving, 2 to 14 for other files, 15 for commands.
///
/// ```ignore
/// raw::setlfs(2, 8, 2);
/// ```
pub fn setlfs(file: u8, device: u8, secondary: u8) {
    jump(0xFFBA, file, device, secondary, false);
}

/// SETNAM, `$FFBD`: the name for [`open`], [`load`] or [`save`], in PETSCII. The KERNAL only
/// notes where it is: it must still be there when you call them, and not under a ROM.
///
/// Panics if the name is longer than 255 characters.
///
/// ```ignore
/// raw::setnam(b"LEVEL1");
/// ```
pub fn setnam(name: &[u8]) {
    assert!(name.len() < 256, "raw::setnam: a name can have 255 characters at most");
    let at = name.as_ptr() as usize as u16;
    jump(0xFFBD, name.len() as u8, at as u8, (at >> 8) as u8, false);
}

/// OPEN, `$FFC0`: opens the file chosen with [`setlfs`] and [`setnam`]. The KERNAL has room
/// for 10 open files.
///
/// Errors: 1 if 10 are open already, 2 if this file number is, 5 if the device doesn't
/// answer, 6 for file number 0. Whether a file on a disk exists, it doesn't know: ask
/// [`disk::status`](crate::disk::status) afterwards.
///
/// ```ignore
/// raw::setlfs(4, 4, 0);
/// raw::setnam(b"");
/// raw::open().unwrap(); // file 4: the printer
/// ```
pub fn open() -> Result<(), Error> {
    result(jump(0xFFC0, 0, 0, 0, false)).map(|_| ())
}

/// CLOSE, `$FFC3`: closes a file, and tells the device. Fine, too, if it isn't open. A file
/// on a disk is complete only after this.
///
/// ```ignore
/// raw::close(4).unwrap();
/// ```
pub fn close(file: u8) -> Result<(), Error> {
    result(jump(0xFFC3, file, 0, 0, false)).map(|_| ())
}

/// CHKIN, `$FFC6`: from now on [`chrin`] and [`getin`] read from this open file, until
/// [`clrchn`]. Errors: 3 if the file isn't open, 5 if its device doesn't answer, 6 if it
/// isn't for reading.
///
/// ```ignore
/// raw::chkin(2).unwrap();
/// ```
pub fn chkin(file: u8) -> Result<(), Error> {
    result(jump(0xFFC6, 0, file, 0, false)).map(|_| ())
}

/// CHKOUT, `$FFC9`: from now on [`chrout`] writes to this open file, until [`clrchn`].
/// Errors: 3 if the file isn't open, 5 if its device doesn't answer, 7 if it isn't for
/// writing (the keyboard, for example).
///
/// ```ignore
/// raw::chkout(4).unwrap();
/// ```
pub fn chkout(file: u8) -> Result<(), Error> {
    result(jump(0xFFC9, 0, file, 0, false)).map(|_| ())
}

/// CLRCHN, `$FFCC`: input is the keyboard again, output the screen, after [`chkin`] or
/// [`chkout`]. Open files stay open; a device on the serial bus is told to stop talking or
/// listening.
///
/// ```ignore
/// raw::clrchn();
/// ```
pub fn clrchn() {
    jump(0xFFCC, 0, 0, 0, false);
}

/// CHRIN, `$FFCF`: the next byte of the input.
///
/// With the keyboard as input, the KERNAL lets the user edit a whole line with its own
/// cursor, until RETURN; then each call gives one character of the line, and at last
/// `$0D`. (`screen::read_line` in the crate `c64` is easier.) After the end of a file it
/// gives `$0D` for ever: look at [`readst`].
///
/// ```ignore
/// let byte = raw::chrin().unwrap();
/// ```
pub fn chrin() -> Result<u8, Error> {
    result(jump(0xFFCF, 0, 0, 0, false)).map(|r| r.a)
}

/// CHROUT, `$FFD2`: writes one byte: to the screen, at the KERNAL's cursor, or to the file
/// of [`chkout`]. On the screen, some codes are commands: `$93` clears it, `$0D` starts a
/// new line, `$12` switches to inverted characters.
///
/// Problems with a file show in [`readst`].
///
/// ```ignore
/// raw::chrout(0x93); // clear the screen
/// raw::chrout(b'A');
/// ```
pub fn chrout(byte: u8) {
    jump(0xFFD2, byte, 0, 0, false);
}

/// LOAD, `$FFD5`: loads the file chosen with [`setlfs`] and [`setnam`] into memory, and
/// gives the address behind its last byte.
///
/// With secondary address 0 it goes to `address`, with 1 to the address the file was saved
/// from (its first two bytes). Call [`setlfs`] again before every `load`: the KERNAL changes the
/// secondary address, and the next file would go to its own address. With `verify` nothing is written: bit 4 of [`readst`] says
/// whether file and memory are different.
///
/// ```ignore
/// raw::setlfs(1, 8, 0);
/// raw::setnam(b"MUSIC");
/// // SAFETY: there is nothing else from $9000 on, and the file is shorter than 4 KB.
/// let end = unsafe { raw::load(false, 0x9000) }.unwrap();
/// ```
///
/// A file that isn't there can make it wait forever, now and then (once in 48 runs of a test): the drive answers with a
/// short pulse, and the KERNAL doesn't see it if the VIC holds the processor just then (docs/c64-notes.md). With the
/// screen switched off since the last picture (`vic::Control1::DISPLAY_ON`, then `vic::wait_frames(1)`) that can't
/// happen. [`file::load`](crate::file::load) asks the drive first and never waits that way.
///
/// # Safety
/// The KERNAL writes whatever is in the file, however long it is, over anything in its way.
/// [`file::load`](crate::file::load) is the safe way.
pub unsafe fn load(verify: bool, address: u16) -> Result<u16, Error> {
    result(jump(0xFFD5, verify as u8, address as u8, (address >> 8) as u8, false)).map(|r| word(r.x, r.y))
}

/// SAVE, `$FFD8`: saves memory from `start` up to the byte before `end` into the file chosen
/// with [`setlfs`] and [`setnam`]. The file begins with `start`, two bytes, as every PRG file
/// does. Where a ROM is switched in, the ROM's bytes are saved, not the RAM under it.
///
/// It uses the zero-page bytes `$FB`–`$FC` for a moment and puts them back. An error of the
/// drive, such as "disk full", comes from [`disk::status`](crate::disk::status), not from
/// here. [`file::save`](crate::file::save) is the safe way: it looks for room first.
///
/// ```ignore
/// raw::setlfs(1, 8, 1);
/// raw::setnam(b"SCREEN");
/// raw::save(0x0400, 0x07E8).unwrap();
/// ```
pub fn save(start: u16, end: u16) -> Result<(), Error> {
    // The KERNAL wants the zero-page address of the start address. $FB-$FE are free for
    // programs, and the linker doesn't put anything there.
    const POINTER: u16 = 0xFB;
    let before = crate::read16(POINTER);
    crate::write16(POINTER, start);
    let r = jump(0xFFD8, POINTER as u8, end as u8, (end >> 8) as u8, false);
    crate::write16(POINTER, before);
    result(r).map(|_| ())
}

/// SETTIM, `$FFDB`: sets the KERNAL's clock, in 60ths of a second (the lowest 24 bits of
/// `ticks`). [`clock::ticks`](crate::clock::ticks) reads it.
///
/// ```ignore
/// raw::settim(0);
/// ```
pub fn settim(ticks: u32) {
    jump(0xFFDB, ticks as u8, (ticks >> 8) as u8, (ticks >> 16) as u8, false);
}

/// RDTIM, `$FFDE`: the KERNAL's clock, in 60ths of a second since the C64 was switched on.
/// Starts at 0 again after 24 hours. [`clock`](crate::clock) has the friendlier functions.
///
/// ```ignore
/// let seconds = raw::rdtim() / 60;
/// ```
pub fn rdtim() -> u32 {
    let r = jump(0xFFDE, 0, 0, 0, false);
    r.a as u32 | (r.x as u32) << 8 | (r.y as u32) << 16
}

/// STOP, `$FFE1`: is RUN/STOP pressed? If so, the KERNAL also does [`clrchn`] and forgets the
/// keys typed so far. It looks at what the KERNAL's interrupt saw last ([`udtim`]).
/// [`keyboard::stop_pressed`](crate::keyboard::stop_pressed) asks without these side effects.
///
/// ```ignore
/// if raw::stop() {
///     return;
/// }
/// ```
pub fn stop() -> bool {
    jump(0xFFE1, 0, 0, 0, false).zero()
}

/// GETIN, `$FFE4`: the next byte of the input, without waiting. From the keyboard: the next
/// key typed (PETSCII), or 0. After [`chkin`] of a file: its next byte, as [`chrin`].
/// [`keyboard::key`](crate::keyboard::key) gives keys with names.
///
/// ```ignore
/// let key = raw::getin();
/// ```
pub fn getin() -> u8 {
    jump(0xFFE4, 0, 0, 0, false).a
}

/// CLALL, `$FFE7`: forgets all open files, and does [`clrchn`]. The drive isn't told: use
/// [`close`] for files you have written to, or they are broken.
///
/// ```ignore
/// raw::clall();
/// ```
pub fn clall() {
    jump(0xFFE7, 0, 0, 0, false);
}

/// UDTIM, `$FFEA`: moves the KERNAL's clock on by a 60th of a second and looks at the
/// RUN/STOP key. The KERNAL's interrupt does it 60 times per second; call it yourself only
/// while that interrupt doesn't run. Interrupts wait while it runs.
///
/// ```ignore
/// raw::udtim();
/// ```
pub fn udtim() {
    without_irqs(|| jump(0xFFEA, 0, 0, 0, false));
}

/// SCREEN, `$FFED`: columns and rows of the screen. On every C64: (40, 25).
///
/// ```ignore
/// let (columns, rows) = raw::screen();
/// ```
pub fn screen() -> (u8, u8) {
    let r = jump(0xFFED, 0, 0, 0, false);
    (r.x, r.y)
}

/// PLOT, `$FFF0`, with the carry set: column (0 to 39) and row (0 to 24) of the KERNAL's
/// cursor, where [`chrout`] writes next (not the one of `println!`).
///
/// ```ignore
/// let (column, row) = raw::plot();
/// ```
pub fn plot() -> (u8, u8) {
    let r = jump(0xFFF0, 0, 0, 0, true);
    (r.y, r.x)
}

/// PLOT, `$FFF0`, with the carry clear: moves the KERNAL's cursor to a column (0 to 39)
/// and row (0 to 24).
///
/// Panics if that is outside the screen: the KERNAL would write somewhere else in memory.
///
/// ```ignore
/// raw::set_plot(10, 12);
/// raw::chrout(b'*');
/// ```
pub fn set_plot(column: u8, row: u8) {
    assert!(column < 40 && row < 25, "raw::set_plot: the column must be 0 to 39, the row 0 to 24");
    jump(0xFFF0, 0, row, column, false);
}

/// IOBASE, `$FFF3`: the address of CIA 1. On every C64: `$DC00`.
///
/// ```ignore
/// assert_eq!(raw::iobase(), 0xDC00);
/// ```
pub fn iobase() -> u16 {
    let r = jump(0xFFF3, 0, 0, 0, false);
    word(r.x, r.y)
}

/// The KERNAL's version: 3 in nearly every C64 (0 in the second, `$AA` in the very first).
/// It is the byte at `$FF80` in the ROM; the KERNAL is switched in to read it if needed.
///
/// ```ignore
/// println!("KERNAL version {}", raw::revision());
/// ```
pub fn revision() -> u8 {
    if current().e000() == c64_mem::Area::KernalRom { crate::read(0xFF80) } else { crate::with_kernal(|| crate::read(0xFF80)) }
}
