//! The KERNAL's vectors: addresses in RAM through which it calls its own routines, so that
//! programs can put theirs in between.
//!
//! When a program calls CHROUT at `$FFD2`, the ROM doesn't run CHROUT directly: it jumps to
//! the address stored at `$0326`–`$0327`. At switch-on, every such vector points to the
//! KERNAL's own routine. Write another address there, and every call goes to your code
//! first. This is how fast loaders, printer drivers and BASIC extensions hook into the C64.
//!
//! For interrupts you don't need it: the crate `c64-irq` does that, and saves the registers
//! as Rust needs it.
//!
//! A program made with `c64::main!` looks at the vectors before anything else: one that points
//! into the memory the program is about to fill (from `$0800` up to its stack's top) is left
//! over from a program before it, such as a RAM drive at `$CE00` under a program whose stack
//! begins at `$D000`. Then all of them get the ROM's routines back ([`rom`] tells which), so
//! that the next KERNAL call doesn't jump into the new program's bytes.
//!
//! ```ignore
//! use c64::kernal::vectors::{self, Vector};
//! println!("CHROUT goes to ${:04X}", vectors::get(Vector::Chrout));
//! ```

use c64_mem::without_irqs;

/// One of the 16 vectors at `$0314`–`$0333`, two bytes each, for [`get`] and [`set`]. The
/// value of each variant is the vector's address (`Vector::Chrout as u16` is `$0326`).
///
/// [`raw::vector`](crate::raw::vector) and [`raw::set_vector`](crate::raw::set_vector) read
/// and write all 16 at once, in this order.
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

/// The address a vector holds now: where the KERNAL goes for this routine. Below `$E000` it
/// isn't the ROM's own routine any more, but some program's.
///
/// Interrupts wait for the moment it reads the two bytes, so an interrupt handler that
/// changes the vector can't leave you half of the old address and half of the new one.
///
/// ```ignore
/// use c64::kernal::vectors::{self, Vector};
/// let old = vectors::get(Vector::Load);
/// ```
pub fn get(v: Vector) -> u16 {
    without_irqs(|| crate::read16(v as u16))
}

/// Sets a vector: from now on the KERNAL goes to `address` for this routine, also when
/// BASIC or another program calls it. Interrupts wait while the two bytes are written, so
/// no interrupt sees half of the new address. [`raw::restor`](crate::raw::restor) puts all of
/// them back to the ROM's own routines; keep the old address ([`get`]) if your code should
/// call it.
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

/// The address of the ROM's own routine for a vector: what the vector held when the C64 was
/// switched on, and what [`raw::restor`](crate::raw::restor) puts back. It is read from the
/// ROM, from the table RESTOR copies (at `$FD30` in Commodore's KERNAL; another KERNAL may
/// keep it elsewhere, and RESTOR's own code says where).
///
/// ```ignore
/// use c64::kernal::vectors::{self, Vector};
/// if vectors::get(Vector::Open) != vectors::rom(Vector::Open) {
///     println!("Something has hooked OPEN: a fast loader, a RAM drive, a printer driver?");
/// }
/// ```
#[inline(never)]
pub fn rom(v: Vector) -> u16 {
    crate::with_kernal_here(|| crate::read16(table() + (v as u16 - Vector::Irq as u16)))
}

/// RESTOR's table: RESTOR, where `$FF8A` jumps, begins with `LDX #<table` and `LDY #>table`
/// (`init.s`).
fn table() -> u16 {
    let restor = crate::read16(0xFF8B);
    if crate::read(restor) == 0xA2 && crate::read(restor + 2) == 0xA0 {
        u16::from_le_bytes([crate::read(restor + 1), crate::read(restor + 3)])
    } else {
        0xFD30
    }
}

/// For a program's start (`c64::main!`): if a vector points into `$0800` up to `to` (the start of a page), the
/// memory the program is about to fill with its code, data and stack, all of them get the ROM's routines back
/// ([`rom`]), with interrupts waiting. Such a vector is left over from a program before (a RAM drive at `$CE00`, an interrupt
/// handler), and the next KERNAL call, the next interrupt would jump into the new program's bytes. Not through
/// [`raw::restor`](crate::raw::restor), which writes into the RAM under the KERNAL too. Gives whether it did.
/// Hand-written 6502 (`asm/vectors.s`): every program carries it.
#[doc(hidden)]
pub fn release(to: u16) -> bool {
    unsafe extern "C" {
        fn c64_kernal_release(top: u8) -> u8;
    }
    // SAFETY: assembly that writes only the vectors, with interrupts waiting.
    unsafe { c64_kernal_release((to >> 8) as u8) != 0 }
}
