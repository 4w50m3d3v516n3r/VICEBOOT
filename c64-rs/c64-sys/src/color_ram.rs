//! The colour RAM: the colour of each character on the screen.
//!
//! The screen memory says *which* character is where, the colour RAM says in
//! *which colour*. The 40 × 25 **cells** count from the top left corner, row by row:
//! the cell in column `x` and row `y` is number `y * 40 + x`.
//!
//! ```ignore
//! color_ram::fill(Color::White);
//! color_ram::write(3 * 40 + 10, Color::Red); // row 3, column 10
//! ```
//!
//! `println!` and `screen::set_text_color` of the crate `c64` set colours by
//! themselves.
//!
//! 1024 cells of 4 bits at `$D800`–`$DBFF`, always there, whatever the VIC's bank;
//! only visible while the chips are (see `c64-mem`). The upper 4 bits of a byte read
//! from it are not memory: whatever is on the bus. [`read`] drops them.
//!
//! In the multicolour modes a cell holds more: see [`Mode`](crate::vic::Mode).

use crate::vic::Color;

/// The colour RAM's first address, `$D800`: cell 0, the top left corner.
///
/// ```ignore
/// // The colours of rows 1 to 24 move up by one row.
/// mem::copy(color_ram::BASE + 40, color_ram::BASE, 24 * 40);
/// ```
pub const BASE: u16 = 0xD800;

/// The number of cells on the screen (40 × 25): 1,000. The colour RAM has 1,024; the last
/// 24 are not shown.
///
/// ```ignore
/// for cell in 0..color_ram::CELLS {
///     color_ram::write(cell, Color::from_nibble(cell as u8)); // a colourful mess
/// }
/// ```
pub const CELLS: u16 = 1000;

/// The colour of cell `offset` (0–1023; of higher numbers only the lower 10
/// bits count). One read of `$D800 + offset`; the 4 bits that aren't memory are dropped.
///
/// ```ignore
/// let c = color_ram::read(0); // the colour of the top left character
/// ```
#[inline(always)]
pub fn read(offset: u16) -> Color {
    // SAFETY: $D800 + 0..=1023 is colour RAM.
    Color::from_nibble(unsafe { core::ptr::read_volatile((BASE + (offset & 0x3FF)) as *const u8) })
}

/// Sets the colour of cell `offset` (0–1023; of higher numbers only the lower 10
/// bits count). One write to `$D800 + offset`; the character there has the new colour
/// from the next time the beam draws it.
///
/// ```ignore
/// color_ram::write(12 * 40 + 20, Color::Yellow); // the middle of the screen
/// ```
#[inline(always)]
pub fn write(offset: u16, c: Color) {
    // SAFETY: $D800 + 0..=1023 is colour RAM.
    unsafe { core::ptr::write_volatile((BASE + (offset & 0x3FF)) as *mut u8, c as u8) }
}

/// Sets the colour of all 1000 cells: the whole text changes colour.
///
/// It writes 1,000 bytes with the SDK's `memset` (`asm/memset.s`: 9 cycles a byte in whole
/// pages, 11 in the rest), a little over 9,000 cycles: nearly half a PAL picture. Call it
/// after `vic::wait_frames(1)`, and the beam is still in the border when the first rows
/// are done.
///
/// ```ignore
/// color_ram::fill(Color::LightBlue);
/// ```
#[inline(never)]
pub fn fill(c: Color) {
    // SAFETY: the 1000 cells are RAM of the chips' area; nobody has references to them.
    unsafe { (BASE as *mut u8).write_bytes(c as u8, CELLS as usize) }
}
