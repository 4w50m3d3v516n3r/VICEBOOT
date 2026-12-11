//! The 6510's on-chip I/O port: direction at `$00`, data at `$01`.
//!
//! Bits 0–2 of `$01` decide what the CPU sees at $A000–$BFFF, $D000–$DFFF
//! and $E000–$FFFF (BASIC, I/O or character ROM, KERNAL, or RAM). Changing
//! them can take away the memory the program, its interrupt handlers or
//! the KERNAL run from, so writing is `unsafe`. Typed memory
//! configurations with interrupt handling are in `c64-mem`.

use bitflags::bitflags;

bitflags! {
    /// The bits of `$01`.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct CpuPort: u8 {
        /// BASIC ROM at $A000 (with HIRAM).
        const LORAM = 1 << 0;
        /// KERNAL ROM at $E000.
        const HIRAM = 1 << 1;
        /// I/O at $D000 (clear: character ROM, if LORAM or HIRAM is set).
        const CHAREN = 1 << 2;
        /// Cassette write line.
        const CASSETTE_OUT = 1 << 3;
        /// Input: clear while a cassette button is pressed.
        const CASSETTE_SENSE = 1 << 4;
        /// Clear: cassette motor on.
        const CASSETTE_MOTOR_OFF = 1 << 5;
    }
}
crate::flags_value!(CpuPort);

const DDR: *mut u8 = 0x0000 as *mut u8;
const PORT: *mut u8 = 0x0001 as *mut u8;

/// Reads `$01`.
///
/// ```ignore
/// assert_eq!(c64_sys::cpu::port().bits() & 7, 7); // BASIC, I/O, KERNAL
/// ```
#[inline(always)]
pub fn port() -> CpuPort {
    // SAFETY: the CPU port, always readable.
    CpuPort::from_bits_retain(unsafe { core::ptr::read_volatile(PORT) })
}

/// Writes `$01`.
///
/// # Safety
/// The code running, its data, the stack and every interrupt handler that
/// can run must stay visible in the new configuration (e.g. no KERNAL
/// banked out while its IRQ handler can run).
///
/// ```ignore
/// // BASIC ROM off: RAM at $A000-$BFFF.
/// unsafe { c64_sys::cpu::set_port(CpuPort::HIRAM | CpuPort::CHAREN | CpuPort::CASSETTE_MOTOR_OFF) };
/// ```
#[inline(always)]
pub unsafe fn set_port(p: CpuPort) {
    unsafe { core::ptr::write_volatile(PORT, p.bits()) }
}

/// Reads the port's direction register `$00` (1 bits are outputs; the
/// KERNAL sets $2F).
///
/// ```ignore
/// assert_eq!(c64_sys::cpu::ddr(), 0x2F);
/// ```
#[inline(always)]
pub fn ddr() -> u8 {
    // SAFETY: the CPU port's direction register, always readable.
    unsafe { core::ptr::read_volatile(DDR) }
}

/// Writes `$00`.
///
/// # Safety
/// As [`set_port`]: a bit 0–2 switched to input reads as 1 (pull-up), which
/// can change the memory configuration.
///
/// ```ignore
/// unsafe { c64_sys::cpu::set_ddr(0x2F) };
/// ```
#[inline(always)]
pub unsafe fn set_ddr(d: u8) {
    unsafe { core::ptr::write_volatile(DDR, d) }
}
