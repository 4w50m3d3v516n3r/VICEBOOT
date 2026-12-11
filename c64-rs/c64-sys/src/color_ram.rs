//! Colour RAM at `$D800`–`$DBFF`: 1024 four-bit cells, the first 1000 are
//! the text screen's colours (40 × 25). It is always at $D800, whatever the
//! VIC bank, and only visible while I/O is switched in.

use crate::vic::Color;

/// Colour RAM's first address.
pub const BASE: u16 = 0xD800;

/// The cells of the text screen (40 × 25).
pub const CELLS: u16 = 1000;

/// Cell `offset` (0–1023; higher bits are ignored).
///
/// ```ignore
/// let c = c64_sys::color_ram::read(0); // top-left character's colour
/// ```
#[inline(always)]
pub fn read(offset: u16) -> Color {
    // SAFETY: $D800 + 0..=1023 is colour RAM.
    Color::from_nibble(unsafe { core::ptr::read_volatile((BASE + (offset & 0x3FF)) as *const u8) })
}

/// Sets cell `offset` (0–1023; higher bits are ignored).
///
/// ```ignore
/// c64_sys::color_ram::write(40 * 12 + 20, Color::Yellow); // the middle of the screen
/// ```
#[inline(always)]
pub fn write(offset: u16, c: Color) {
    // SAFETY: $D800 + 0..=1023 is colour RAM.
    unsafe { core::ptr::write_volatile((BASE + (offset & 0x3FF)) as *mut u8, c as u8) }
}

/// Sets the colour of all 1000 screen cells.
///
/// ```ignore
/// c64_sys::color_ram::fill(Color::LightBlue);
/// ```
#[inline(never)]
pub fn fill(c: Color) {
    for i in 0..CELLS {
        write(i, c);
    }
}
