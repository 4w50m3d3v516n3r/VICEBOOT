//! The KERNAL's clock: 60 ticks per second, on every C64.
//!
//! ```ignore
//! let start = clock::ticks();
//! // ... something that takes a while ...
//! println!("{} seconds", clock::since(start) / 60);
//! ```
//!
//! # What it is good for, and what not
//!
//! It is right for "wait two seconds" and "how long did that take". But it counts in the
//! KERNAL's interrupt, so it stands still
//!
//! - while a program runs without the KERNAL (`mem::prepare!(mem::Config::Io)`),
//! - most of the time while the disk drive works: the KERNAL blocks interrupts then.
//!
//! To measure these, use a CIA timer (`irq::Timer`). For movements on the screen, count
//! pictures: `vic::wait_frames`.
//!
//! # How it works
//!
//! The KERNAL sets timer A of CIA 1 so that it interrupts 60 times per second, on PAL and
//! NTSC alike. Each time, its interrupt adds one to a counter of three bytes at `$A0`–`$A2`
//! (the KERNAL's UDTIM, [`raw::udtim`]). [`ticks`] reads it with the
//! KERNAL's RDTIM, [`raw::settim`] sets it.

use crate::raw;

/// Ticks in 24 hours: then the clock starts at 0 again.
const DAY: u32 = 24 * 60 * 60 * 60;

/// Ticks per second: 60, on PAL and NTSC alike. (Pictures per second differ: 50 and 60.)
///
/// ```ignore
/// println!("The C64 has been on for {} seconds", clock::ticks() / clock::TICKS_PER_SECOND);
/// ```
pub const TICKS_PER_SECOND: u32 = 60;

/// Ticks since the C64 was switched on, 60 per second. After 24 hours it starts at 0 again.
///
/// It reads the KERNAL's counter ([`raw::rdtim`]), so it stands still while
/// the KERNAL is switched off, and most of the time while a disk drive works (see the
/// [module](self)). Use [`since`] for a time between two of them.
///
/// ```ignore
/// let now = clock::ticks();
/// println!("{} minutes since the C64 was switched on", now / (60 * clock::TICKS_PER_SECOND));
/// ```
pub fn ticks() -> u32 {
    raw::rdtim()
}

/// Ticks that have passed since an earlier [`ticks`]. Right also when the clock has started
/// at 0 again in between, after 24 hours.
///
/// ```ignore
/// let start = clock::ticks();
/// keyboard::wait_key();
/// println!("You needed {} ticks", clock::since(start));
/// ```
pub fn since(start: u32) -> u32 {
    let now = ticks();
    if now >= start { now - start } else { now + DAY - start }
}

/// Waits this many ticks: 60 are a second. It does nothing else meanwhile, but interrupts go
/// on. It counts from the tick that runs when you call it, so it can end up to a 60th of a
/// second early.
///
/// Panics if the program runs without the KERNAL: the clock stands still, and this would
/// never end. Use `vic::wait_frames` then. With interrupts blocked (`mem::without_irqs`) it
/// never ends either.
///
/// ```ignore
/// clock::wait(2 * clock::TICKS_PER_SECOND);
/// ```
pub fn wait(ticks: u32) {
    assert!(c64_mem::current().e000() == c64_mem::Area::KernalRom, "clock::wait: without the KERNAL its clock stands still. Use vic::wait_frames");
    let start = self::ticks();
    while since(start) < ticks {}
}
