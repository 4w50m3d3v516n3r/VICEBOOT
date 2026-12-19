//! The processor (a 6510, a 6502 with a small extra port): its clock, and the
//! switch for the memory it sees.
//!
//! The C64 has 64 KB of RAM, but also ROM (BASIC, the KERNAL, the character set)
//! and the chips' registers, and the 6510 can only address 64 KB. So some
//! addresses exist twice, and address `$01` decides which one the processor sees.
//! Switching the wrong one away crashes the program, therefore writing is
//! `unsafe` here. **The crate `c64-mem` does it safely**; this module is what it
//! is built on.
//!
//! Direction register at `$00`, data at `$01`. Bits 0–2 decide about $A000–$BFFF,
//! $D000–$DFFF and $E000–$FFFF ([`CpuPort`] has the table). The VIC doesn't care:
//! it always sees RAM there, except for the character ROM in two of its banks.

use bitflags::bitflags;

bitflags! {
    /// The bits of `$01`. Bits 0–2 choose what the processor sees in three places
    /// (without a cartridge):
    ///
    /// | Bits 2–0 | `$01` | $A000–$BFFF | $D000–$DFFF | $E000–$FFFF |
    /// |---|---|---|---|---|
    /// | `111` | $37, at power-on | BASIC ROM | I/O | KERNAL ROM |
    /// | `110` | $36, a program of this SDK at its start | RAM | I/O | KERNAL ROM |
    /// | `101` | $35 | RAM | I/O | RAM |
    /// | `100` | $34 | RAM | RAM | RAM |
    /// | `011` | $33 | BASIC ROM | character ROM | KERNAL ROM |
    /// | `010` | $32 | RAM | character ROM | KERNAL ROM |
    /// | `001` | $31 | RAM | character ROM | RAM |
    /// | `000` | $30 | RAM | RAM | RAM |
    ///
    /// Writing always reaches the RAM below a ROM. `Config` in the crate `c64-mem` names
    /// these configurations and switches between them safely.
    ///
    /// ```ignore
    /// use c64::sys::cpu::{self, CpuPort};
    /// let now = cpu::port();
    /// if now.contains(CpuPort::LORAM | CpuPort::HIRAM) {
    ///     println!("BASIC is there");
    /// }
    /// if now.contains(CpuPort::HIRAM) {
    ///     println!("the KERNAL is there");
    /// }
    /// if now.contains(CpuPort::CHAREN) {
    ///     println!("the chips are there");
    /// }
    ///
    /// // The tape recorder is connected here, too.
    /// if !now.contains(CpuPort::CASSETTE_SENSE) {
    ///     println!("Somebody has pressed PLAY");
    /// }
    /// let motor_is_on = !now.contains(CpuPort::CASSETTE_MOTOR_OFF);
    /// let written_signal = now.contains(CpuPort::CASSETTE_OUT);
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct CpuPort: u8 {
        /// Bit 0: BASIC ROM at $A000 (with HIRAM).
        const LORAM = 1 << 0;
        /// Bit 1: KERNAL ROM at $E000 (and BASIC ROM at $A000 with LORAM).
        const HIRAM = 1 << 1;
        /// Bit 2: I/O at $D000 (clear: the character ROM). Only if LORAM or HIRAM is set;
        /// with both clear, the processor sees RAM there either way.
        const CHAREN = 1 << 2;
        /// Bit 3: the cassette's write line.
        const CASSETTE_OUT = 1 << 3;
        /// Bit 4, an input: clear while a button of the cassette recorder is pressed.
        const CASSETTE_SENSE = 1 << 4;
        /// Bit 5: set, the cassette motor is off; clear, it runs.
        const CASSETTE_MOTOR_OFF = 1 << 5;
    }
}
crate::flags_value!(CpuPort);

/// Clock cycles per second of a PAL C64 (Europe): 985,248. A picture takes 312 lines of
/// 63 cycles, 19,656 cycles: 50.12 pictures per second.
///
/// ```ignore
/// irq::Timer::B1.start(PAL_HZ / 100, true); // 100 times per second
/// const A: u16 = sid::frequency(440, PAL_HZ);
/// ```
pub const PAL_HZ: u32 = 985_248;
/// Clock cycles per second of an NTSC C64 (America): 1,022,727, about 4 % more than PAL. A
/// picture takes 263 lines of 65 cycles, 17,095 cycles: 59.83 pictures per second.
///
/// ```ignore
/// // The same tone for both kinds of C64.
/// const A_PAL: u16 = sid::frequency(440, PAL_HZ);
/// const A_NTSC: u16 = sid::frequency(440, NTSC_HZ);
/// ```
pub const NTSC_HZ: u32 = 1_022_727;

const DDR: *mut u8 = 0x0000 as *mut u8;
const PORT: *mut u8 = 0x0001 as *mut u8;

/// Reads `$01`: what the processor sees now ([`CpuPort`]). A program of this SDK starts
/// with `$36`: RAM at $A000–$BFFF, I/O, KERNAL.
///
/// ```ignore
/// use c64::sys::cpu::{self, CpuPort};
/// let kernal_is_there = cpu::port().contains(CpuPort::HIRAM);
/// ```
#[inline(always)]
pub fn port() -> CpuPort {
    // SAFETY: the CPU port, always readable.
    CpuPort::from_bits_retain(unsafe { core::ptr::read_volatile(PORT) })
}

/// Writes `$01`: from the next instruction on, the processor sees memory as the
/// [`CpuPort`] table says. One store; nothing is checked. `mem::with` in the crate `c64-mem`
/// switches for the time of a function, and back.
///
/// # Safety
/// The code running, its data, the stack and every interrupt handler that
/// can run must stay visible in the new configuration (e.g. no KERNAL
/// banked out while its IRQ handler can run).
///
/// ```ignore
/// use c64::sys::cpu::{self, CpuPort};
/// // BASIC ROM off: RAM at $A000-$BFFF.
/// unsafe { cpu::set_port(CpuPort::HIRAM | CpuPort::CHAREN | CpuPort::CASSETTE_MOTOR_OFF) };
/// ```
#[inline(always)]
pub unsafe fn set_port(p: CpuPort) {
    unsafe { core::ptr::write_volatile(PORT, p.bits()) }
}

/// Reads the port's direction register `$00`: each 1 bit makes that bit of `$01` an
/// output. The KERNAL sets `$2F`: bits 0–3 and 5 are outputs, bit 4 (the cassette's
/// buttons) an input.
///
/// ```ignore
/// assert_eq!(c64::sys::cpu::ddr(), 0x2F);
/// ```
#[inline(always)]
pub fn ddr() -> u8 {
    // SAFETY: the CPU port's direction register, always readable.
    unsafe { core::ptr::read_volatile(DDR) }
}

/// Writes `$00`, the port's direction register (see [`ddr`]). Programs don't need to:
/// the KERNAL's `$2F` is right for [`set_port`].
///
/// # Safety
/// As [`set_port`]: a bit 0–2 switched to input reads as 1 (pull-up), which
/// can change the memory configuration.
///
/// ```ignore
/// unsafe { c64::sys::cpu::set_ddr(0x2F) };
/// ```
#[inline(always)]
pub unsafe fn set_ddr(d: u8) {
    unsafe { core::ptr::write_volatile(DDR, d) }
}
