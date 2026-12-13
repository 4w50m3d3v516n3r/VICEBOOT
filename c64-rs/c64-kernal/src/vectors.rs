//! The KERNAL's vectors: addresses in RAM through which it calls its own routines, so that
//! programs can put theirs in between.
//!
//! This is how fast loaders, printer drivers and BASIC extensions hook into the C64. For
//! interrupts you don't need it: the crate `c64-irq` does that, and saves the registers as
//! Rust needs it.
//!
//! ```ignore
//! use c64::kernal::vectors::{self, Vector};
//! println!("CHROUT goes to ${:04X}", vectors::get(Vector::Chrout));
//! ```

use c64_mem::without_irqs;

/// One of the 16 addresses at `$0314`–`$0333`. The value is where it is.
///
/// ```ignore
/// use c64::kernal::vectors::{self, Vector};
/// const ALL: [(&str, Vector); 16] = [
///     ("IRQ", Vector::Irq),
///     ("BRK", Vector::Brk),
///     ("NMI", Vector::Nmi),
///     ("OPEN", Vector::Open),
///     ("CLOSE", Vector::Close),
///     ("CHKIN", Vector::Chkin),
///     ("CHKOUT", Vector::Chkout),
///     ("CLRCHN", Vector::Clrchn),
///     ("CHRIN", Vector::Chrin),
///     ("CHROUT", Vector::Chrout),
///     ("STOP", Vector::Stop),
///     ("GETIN", Vector::Getin),
///     ("CLALL", Vector::Clall),
///     ("USER", Vector::User),
///     ("LOAD", Vector::Load),
///     ("SAVE", Vector::Save),
/// ];
/// // Has a fast loader or another extension changed one? Then it isn't in the ROM.
/// for (name, v) in ALL {
///     let address = vectors::get(v);
///     if address < 0xE000 {
///         println!("{name} goes to ${address:04X}");
///     }
/// }
/// ```
#[repr(u16)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vector {
    /// Interrupts (timer, raster): after the KERNAL has saved A, X and Y on the stack.
    Irq = 0x0314,
    /// The processor's BRK instruction.
    Brk = 0x0316,
    /// NMI: the RESTORE key and CIA 2. Nothing is saved yet.
    Nmi = 0x0318,
    /// [`raw::open`](crate::raw::open).
    Open = 0x031A,
    /// [`raw::close`](crate::raw::close).
    Close = 0x031C,
    /// [`raw::chkin`](crate::raw::chkin).
    Chkin = 0x031E,
    /// [`raw::chkout`](crate::raw::chkout).
    Chkout = 0x0320,
    /// [`raw::clrchn`](crate::raw::clrchn).
    Clrchn = 0x0322,
    /// [`raw::chrin`](crate::raw::chrin).
    Chrin = 0x0324,
    /// [`raw::chrout`](crate::raw::chrout).
    Chrout = 0x0326,
    /// [`raw::stop`](crate::raw::stop).
    Stop = 0x0328,
    /// [`raw::getin`](crate::raw::getin).
    Getin = 0x032A,
    /// [`raw::clall`](crate::raw::clall).
    Clall = 0x032C,
    /// Not used by the C64.
    User = 0x032E,
    /// [`raw::load`](crate::raw::load).
    Load = 0x0330,
    /// [`raw::save`](crate::raw::save).
    Save = 0x0332,
}

/// The address a vector holds.
///
/// ```ignore
/// use c64::kernal::vectors::{self, Vector};
/// let old = vectors::get(Vector::Load);
/// ```
pub fn get(v: Vector) -> u16 {
    without_irqs(|| crate::read16(v as u16))
}

/// Sets a vector. [`raw::restor`](crate::raw::restor) puts all of them back.
///
/// # Safety
/// `address` must be 6502 code that takes and returns the registers like the KERNAL's
/// routine. It can't be a Rust function, not even an `extern "C"` one: those change
/// zero-page registers that the KERNAL's caller may be using.
///
/// ```ignore
/// use c64::kernal::vectors::{self, Vector};
/// // RUN/STOP does nothing any more: the STOP routine's code without its first
/// // instruction, the look at the key. (An old trick: POKE 808,239.)
/// unsafe { vectors::set(Vector::Stop, 0xF6EF) };
/// ```
pub unsafe fn set(v: Vector, address: u16) {
    without_irqs(|| crate::write16(v as u16, address));
}
