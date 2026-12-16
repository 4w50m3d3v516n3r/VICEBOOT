//! The C64's built-in routines: the keyboard, files on disk, the clock, and numbers
//! with decimals.
//!
//! The C64 has an operating system in ROM, 8 KB of it: the **KERNAL** (spelled that way
//! since a typo in 1980). It blinks the cursor, reads the keyboard and talks to the disk
//! drive. Beside it sits BASIC, with a complete set of mathematics. All of it was
//! written by hand in assembly, fits into 16 KB, and is still there for your program.
//!
//! # What you want to do
//!
//! | You want to | Look at |
//! |---|---|
//! | know which key was pressed | [`keyboard::key`], [`keyboard::wait_key`] |
//! | let somebody type a name or a number | `screen::read_line` in the crate `c64` |
//! | keep a high score, load a level or a picture | [`file::save`], [`file::load`] |
//! | read or write a long file piece by piece | [`file::File`] |
//! | delete a file, use a second drive | [`disk`] |
//! | measure time | [`clock`] |
//! | calculate with decimals, sine and cosine | [`Float`] |
//! | call one of the KERNAL's own routines | [`raw`] |
//!
//! # The keyboard
//!
//! ```ignore
//! println!("Another game? (y/n)");
//! loop {
//!     match keyboard::wait_key() {
//!         Key::Char('y') => break,
//!         Key::Char('n') => return,
//!         _ => {}
//!     }
//! }
//! ```
//!
//! # Files
//!
//! This program counts how often it was started, on the disk in the drive:
//!
//! ```ignore
#![doc = include_str!("../examples/start_counter.rs")]
//! ```
//!
//! # Without the KERNAL
//!
//! A program can switch the KERNAL off to get 8 KB more memory
//! (`mem::prepare!(mem::Config::Io)`). Everything here works then, too: the KERNAL is
//! switched in for the moment it is needed, and your interrupt handlers go on
//! meanwhile. Only the clock stands still, because nobody calls the KERNAL's interrupt.
//! Experts find more at [`with_kernal`].
//!
//! Don't call anything in this crate from an interrupt handler: the main program could be
//! in the middle of the same routine.

#![no_std]
#![warn(missing_docs)]

pub mod clock;
pub mod disk;
pub mod file;
mod float;
pub mod keyboard;
pub mod petscii;
pub mod raw;
pub mod vectors;

pub use float::Float;

use c64_mem::{Area, Config, current, without_irqs};
use c64_sys::cpu::{NTSC_HZ, PAL_HZ};

unsafe extern "C" {
    fn c64_kernal_call(address: u16, a: u8, x: u8, y: u8, status: u8) -> u32;
    fn c64_kernal_irq();
    fn c64_kernal_nmi();
    static mut c64_kernal_config: u8;
}

/// The processor's registers before and after a ROM routine, for [`call`].
///
/// ```ignore
/// use c64::kernal::Registers;
/// // The KERNAL's PLOT at $FFF0: with the carry flag (bit 0 of status) set it tells where its
/// // cursor is, the row in X and the column in Y. (The module raw has it ready to use.)
/// let before = Registers { status: 1, ..Default::default() };
/// // SAFETY: PLOT only reads two variables.
/// let after = unsafe { kernal::call(0xFFF0, before) };
/// println!("row {}, column {}", after.x, after.y);
/// println!("the other registers: {} {}", after.a, after.status);
/// ```
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Registers {
    /// The accumulator.
    pub a: u8,
    /// The X register.
    pub x: u8,
    /// The Y register.
    pub y: u8,
    /// The status register. Before the call only the carry (bit 0) counts.
    pub status: u8,
}

impl Registers {
    /// The carry flag. Most KERNAL routines that can fail set it then, with the number
    /// of the error in `a`.
    ///
    /// ```ignore
    /// let r = kernal::Registers { status: 1, ..Default::default() };
    /// assert!(r.carry());
    /// ```
    pub const fn carry(self) -> bool {
        self.status & 1 != 0
    }

    /// The zero flag.
    ///
    /// ```ignore
    /// let r = kernal::Registers { status: 2, ..Default::default() };
    /// assert!(r.zero());
    /// ```
    pub const fn zero(self) -> bool {
        self.status & 2 != 0
    }
}

/// Calls a ROM routine by its address. For all KERNAL routines that Commodore
/// documented there are functions in [`raw`]; this one is for the others.
///
/// The interrupt flag is afterwards as it was before.
///
/// # Safety
/// The routine must come back, leave the zero page from `$02` to `$8F` alone (BASIC's
/// routines don't: use [`Float`]) and not write into the program's memory.
///
/// ```ignore
/// use c64::kernal::Registers;
/// // $E544: the KERNAL's "clear the screen".
/// unsafe { kernal::call(0xE544, Registers::default()) };
/// ```
#[inline]
pub unsafe fn call(address: u16, r: Registers) -> Registers {
    let [a, x, y, status] = go(address, r.a, r.x, r.y, r.status).to_le_bytes();
    Registers { a, x, y, status }
}

// All four registers as one number: the compiler keeps that in registers, a struct goes
// through the memory. The two functions are separate so that the usual case, the KERNAL is
// there, has no variables to save. (Only for `call`.)
#[inline(never)]
fn go(address: u16, a: u8, x: u8, y: u8, status: u8) -> u32 {
    if kernal_is_in() {
        // SAFETY: assembly; the promise of `call`'s caller.
        unsafe { c64_kernal_call(address, a, x, y, status) }
    } else {
        switch_and_go(address, a, x, y, status)
    }
}

#[inline(never)]
fn switch_and_go(address: u16, a: u8, x: u8, y: u8, status: u8) -> u32 {
    let before = enter();
    // SAFETY: as in `go`.
    let r = unsafe { c64_kernal_call(address, a, x, y, status) };
    leave(&before);
    r
}

/// KERNAL and I/O: bits 1 and 2 of $01.
#[inline]
fn kernal_is_in() -> bool {
    c64_sys::cpu::port().bits() & 6 == 6
}

fn read(a: u16) -> u8 {
    // SAFETY: a read of plain memory (the KERNAL's variables, the zero page).
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn write(a: u16, v: u8) {
    // SAFETY: the KERNAL's variables, not the program's.
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

fn read16(a: u16) -> u16 {
    read(a) as u16 | (read(a + 1) as u16) << 8
}

fn write16(a: u16, v: u16) {
    write(a, v as u8);
    write(a + 1, (v >> 8) as u8);
}

const IRQ: u16 = 0x0314;
const NMI: u16 = 0x0318;

/// Runs `f` with the KERNAL switched in. Everything in this crate does that by itself:
/// you need it for many calls in a row, because switching in and out takes about 600 clock
/// cycles, or for calls in
/// assembly code of your own.
///
/// If the KERNAL is there already, this just calls `f`. Otherwise `f` reads ROM from
/// `$E000` on, not your memory there (writing still reaches your memory). Interrupts go on:
/// your handlers run with the memory configuration your program chose, only 64
/// clock cycles later than usual.
///
/// ```ignore
/// kernal::with_kernal(|| {
///     for c in b"FAST" {
///         raw::chrout(*c);
///     }
/// });
/// ```
///
/// `f` must not use what you put into `mem::under_kernal!`.
// Not inlined: in a function of `under_kernal!` the KERNAL would cover the call itself.
#[inline(never)]
pub fn with_kernal<R>(f: impl FnOnce() -> R) -> R {
    with_kernal_here(f)
}

/// [`with_kernal`] without a function of its own: only in functions with
/// `#[inline(never)]`, which are then always in the memory below the KERNAL. Saves 2 KB in a
/// program that uses files.
#[doc(hidden)]
#[inline(always)]
pub fn with_kernal_here<R>(f: impl FnOnce() -> R) -> R {
    // `f` stands here only once: it can be big.
    let before = if kernal_is_in() { None } else { Some(enter()) };
    let r = f();
    if let Some(b) = before {
        leave(&b);
    }
    r
}

/// What [`with_kernal`] puts back.
struct Before {
    config: Config,
    irq: u16,
    nmi: u16,
}

#[inline(never)]
fn enter() -> Before {
    let config = current();
    without_irqs(|| {
        let before = Before { config, irq: read16(IRQ), nmi: read16(NMI) };
        // SAFETY: one byte that only the two handlers read, which aren't active yet.
        unsafe { core::ptr::addr_of_mut!(c64_kernal_config).write_volatile(config.bits()) };
        // With the KERNAL in but the chips out, its own handlers stay: nobody has set any
        // in the RAM.
        if config.e000() == Area::Ram {
            write16(IRQ, c64_kernal_irq as *const () as usize as u16);
            write16(NMI, c64_kernal_nmi as *const () as usize as u16);
        }
        // SAFETY: the program is below $D000; IRQs are blocked, and the NMI vector is
        // valid on both sides.
        unsafe { c64_mem::switch(Config::IoKernal) };
        before
    })
}

#[inline(never)]
fn leave(before: &Before) {
    without_irqs(|| {
        // SAFETY: back to what the program had.
        unsafe { c64_mem::switch(before.config) };
        // Unless `f` has changed them (raw::restor, vectors::set).
        if read16(IRQ) == c64_kernal_irq as *const () as usize as u16 {
            write16(IRQ, before.irq);
        }
        if read16(NMI) == c64_kernal_nmi as *const () as usize as u16 {
            write16(NMI, before.nmi);
        }
    });
}

/// Is this a PAL C64 (Europe, 50 pictures per second) or an NTSC one (America, 60)?
/// The KERNAL finds out when the C64 is switched on.
///
/// ```ignore
/// let frames_per_second = if kernal::is_pal() { 50 } else { 60 };
/// ```
pub fn is_pal() -> bool {
    read(0x02A6) != 0
}

/// Clock cycles per second of this C64: [`PAL_HZ`] or [`NTSC_HZ`]. For timers and tones
/// that are right on both.
///
/// ```ignore
/// let tone = sid::frequency(440, kernal::clock_hz()); // an A everywhere
/// ```
pub fn clock_hz() -> u32 {
    if is_pal() { PAL_HZ } else { NTSC_HZ }
}
