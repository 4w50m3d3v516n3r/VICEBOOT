//! The REU's registers, for experts: the rest of this crate uses them for you.
//!
//! An REU (RAM Expansion Unit: Commodore's 1700, 1764 and 1750, and their clones) has a DMA controller, a chip that
//! copies on its own: the processor writes where from, where to and how much, then the command, and stops while
//! the REU moves one byte in every cycle. The registers lie at `$DF00`–`$DF0A`, and appear again every 32 bytes up
//! to `$DFFF`.
//!
//! ```ignore
//! use c64::expansion::reu;
//! // Copy 40 bytes from the C64's $0400 to the REU's address $000000, at once.
//! reu::C64_LOW.write(0x00);
//! reu::C64_HIGH.write(0x04);
//! reu::REU_LOW.write(0);
//! reu::REU_HIGH.write(0);
//! reu::BANK.write(0);
//! reu::LENGTH_LOW.write(40);
//! reu::LENGTH_HIGH.write(0);
//! reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::TO_REU);
//! ```
//!
//! The DMA reads and writes the C64's memory as the processor sees it at that moment: to reach the RAM under the
//! KERNAL or the chips, they must be switched off, and then these registers are gone too. So the command is written
//! *without* [`NOW`]: then the REU waits for a write to `$FF00`, which the processor can do with the chips switched
//! off.
//! [`Region::stash`](crate::Region::stash) does all of that.

use c64_sys::reg::{RO, RW};

/// `$DF00`, read only: what happened. Bits 7–5 go back to 0 when it is read. Bit 4 is set on an REU with 256 K
/// chips (1764, 1750 and larger), clear on a 1700; it doesn't tell the size (see [`crate::find`]).
///
/// ```ignore
/// let s = c64::expansion::reu::STATUS.read();
/// let same = s & c64::expansion::reu::FAULT == 0; // after a VERIFY
/// ```
pub const STATUS: RO<u8> = unsafe { RO::at(0xDF00) };
/// `$DF01`: what to do, and go. See [`EXECUTE`], [`NOW`], [`TO_REU`], [`FROM_REU`], [`SWAP`], [`VERIFY`].
///
/// ```ignore
/// use c64::expansion::reu;
/// reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::FROM_REU);
/// ```
pub const COMMAND: RW<u8> = unsafe { RW::at(0xDF01) };
/// `$DF02`: the C64 address, low byte.
///
/// ```ignore
/// c64::expansion::reu::C64_LOW.write(0x00);
/// ```
pub const C64_LOW: RW<u8> = unsafe { RW::at(0xDF02) };
/// `$DF03`: the C64 address, high byte.
///
/// ```ignore
/// c64::expansion::reu::C64_HIGH.write(0x04); // $0400, the text screen
/// ```
pub const C64_HIGH: RW<u8> = unsafe { RW::at(0xDF03) };
/// `$DF04`: the address in the REU, low byte.
///
/// ```ignore
/// c64::expansion::reu::REU_LOW.write(0);
/// ```
pub const REU_LOW: RW<u8> = unsafe { RW::at(0xDF04) };
/// `$DF05`: the address in the REU, high byte.
///
/// ```ignore
/// c64::expansion::reu::REU_HIGH.write(0x10);
/// ```
pub const REU_HIGH: RW<u8> = unsafe { RW::at(0xDF05) };
/// `$DF06`: the bank, the address in the REU divided by 65,536. A 1750 has banks 0 to 7, a 16 MB REU 0 to 255.
///
/// ```ignore
/// c64::expansion::reu::BANK.write(1); // from 64 KB on
/// ```
pub const BANK: RW<u8> = unsafe { RW::at(0xDF06) };
/// `$DF07`: how many bytes, low byte. 0 in both bytes means 65,536.
///
/// ```ignore
/// c64::expansion::reu::LENGTH_LOW.write(0xE8);
/// ```
pub const LENGTH_LOW: RW<u8> = unsafe { RW::at(0xDF07) };
/// `$DF08`: how many bytes, high byte.
///
/// ```ignore
/// c64::expansion::reu::LENGTH_HIGH.write(0x03); // $03E8: 1,000 bytes
/// ```
pub const LENGTH_HIGH: RW<u8> = unsafe { RW::at(0xDF08) };
/// `$DF09`: whether the REU asks for an interrupt when it is done. Not needed: the processor waits anyway, so
/// the copy is always finished at the next instruction. Keep it 0.
///
/// ```ignore
/// c64::expansion::reu::INTERRUPTS.write(0);
/// ```
pub const INTERRUPTS: RW<u8> = unsafe { RW::at(0xDF09) };
/// `$DF0A`: bit 7 keeps the C64 address fixed, bit 6 the REU address. With a fixed C64 address one byte fills a
/// whole area of the REU (a stash), or a table from the REU pours into one register of the VIC, one value a cycle (a
/// fetch); with a fixed REU address one byte of the REU fills an area of the C64.
///
/// ```ignore
/// c64::expansion::reu::ADDRESS_CONTROL.write(0x80); // the C64 address stays
/// ```
pub const ADDRESS_CONTROL: RW<u8> = unsafe { RW::at(0xDF0A) };

/// Bit 7 of [`COMMAND`]: do it.
///
/// ```ignore
/// use c64::expansion::reu;
/// reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::TO_REU);
/// ```
pub const EXECUTE: u8 = 0x80;
/// Bit 4 of [`COMMAND`]: start at once. Without it the REU waits for a write to `$FF00`.
///
/// ```ignore
/// use c64::expansion::reu;
/// reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::FROM_REU);
/// ```
pub const NOW: u8 = 0x10;
/// Bits 1–0 of [`COMMAND`]: from the C64 into the REU (Commodore's BASIC 7 called it STASH).
///
/// ```ignore
/// use c64::expansion::reu;
/// reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::TO_REU);
/// ```
pub const TO_REU: u8 = 0;
/// From the REU into the C64 (FETCH).
///
/// ```ignore
/// use c64::expansion::reu;
/// reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::FROM_REU);
/// ```
pub const FROM_REU: u8 = 1;
/// Exchange the two (SWAP), half as fast.
///
/// ```ignore
/// use c64::expansion::reu;
/// reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::SWAP);
/// ```
pub const SWAP: u8 = 2;
/// Compare the two (VERIFY): [`FAULT`] in [`STATUS`] if they differ.
///
/// ```ignore
/// use c64::expansion::reu;
/// reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::VERIFY);
/// let same = reu::STATUS.read() & reu::FAULT == 0;
/// ```
pub const VERIFY: u8 = 3;
/// Bit 5 of [`STATUS`]: a [`VERIFY`] found a difference.
///
/// ```ignore
/// let same = c64::expansion::reu::STATUS.read() & c64::expansion::reu::FAULT == 0;
/// ```
pub const FAULT: u8 = 0x20;
/// Bit 6 of [`STATUS`]: a copy is finished.
///
/// ```ignore
/// let finished = c64::expansion::reu::STATUS.read() & c64::expansion::reu::DONE != 0;
/// ```
pub const DONE: u8 = 0x40;

/// Moves `len` bytes (at least 1) between REU address `at` and C64 address `c64`. `op`: see `region::STASH` and the
/// others. `true` unless a VERIFY found a difference.
#[inline(never)]
pub(crate) fn moved(at: u32, c64: u16, len: u16, op: u8) -> bool {
    let low = at as u16;
    let bank = (at >> 16) as u8;
    // The counter has 19 bits: it doesn't carry from bank 7 into bank 8 (on REUs above 512 KB). Split there.
    if bank & 7 == 7 && low != 0 && len > 0u16.wrapping_sub(low) {
        return split(at, c64, len, op);
    }
    C64_LOW.write(c64 as u8);
    C64_HIGH.write((c64 >> 8) as u8);
    REU_LOW.write(low as u8);
    REU_HIGH.write((low >> 8) as u8);
    BANK.write(bank);
    LENGTH_LOW.write(len as u8);
    LENGTH_HIGH.write((len >> 8) as u8);
    let _ = STATUS.read();
    // SAFETY: the registers are set; the assembly switches the memory and back.
    unsafe { c64_xp_reu_go(op & 3, (op & 0x80 == 0) as u8) };
    STATUS.read() & FAULT == 0
}

/// The rare case of `moved`, in a function of its own: as part of `moved` it made the compiler keep ten registers
/// on every call (about 400 cycles, docs/c64-notes.md).
#[cold]
#[inline(never)]
fn split(at: u32, c64: u16, len: u16, op: u8) -> bool {
    let room = 0u16.wrapping_sub(at as u16);
    let first = moved(at, c64, room, op);
    moved(at + room as u32, c64.wrapping_add(room), len - room, op) & first
}

/// Fills `len` bytes from REU address `at` with `value`: the C64 address stays on one byte that holds it.
pub(crate) fn fill(at: u32, len: u16, value: u8) {
    let one = core::hint::black_box([value]);
    C64_LOW.write(one.as_ptr() as u16 as u8);
    C64_HIGH.write((one.as_ptr() as u16 >> 8) as u8);
    REU_LOW.write(at as u8);
    REU_HIGH.write((at >> 8) as u8);
    BANK.write((at >> 16) as u8);
    LENGTH_LOW.write(len as u8);
    LENGTH_HIGH.write((len >> 8) as u8);
    ADDRESS_CONTROL.write(0x80);
    // SAFETY: as in `transfer`; `one` lives until after the copy.
    unsafe { c64_xp_reu_go(TO_REU, 1) };
    ADDRESS_CONTROL.write(0);
    let _ = core::hint::black_box(one);
}

unsafe extern "C" {
    fn c64_xp_reu_go(kind: u8, ram: u8);
}
