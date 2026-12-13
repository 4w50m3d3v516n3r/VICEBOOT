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

use crate::raw;

/// Ticks in 24 hours: then the clock starts at 0 again.
const DAY: u32 = 24 * 60 * 60 * 60;

/// Ticks per second.
///
/// ```ignore
/// println!("The C64 has been on for {} seconds", clock::ticks() / clock::TICKS_PER_SECOND);
/// ```
pub const TICKS_PER_SECOND: u32 = 60;

/// Ticks since the C64 was switched on, 60 per second. After 24 hours it starts at 0 again.
///
/// ```ignore
/// let now = clock::ticks();
/// ```
pub fn ticks() -> u32 {
    raw::rdtim()
}

/// Ticks that have passed since an earlier [`ticks`]. Right over midnight, too.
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

/// Waits. 60 ticks are a second.
///
/// Panics if the program runs without the KERNAL: the clock stands still, and this would
/// never end.
///
/// ```ignore
/// clock::wait(2 * clock::TICKS_PER_SECOND);
/// ```
pub fn wait(ticks: u32) {
    assert!(c64_mem::current().e000() == c64_mem::Area::KernalRom, "clock::wait: without the KERNAL its clock stands still. Use vic::wait_frames");
    let start = self::ticks();
    while since(start) < ticks {}
}
