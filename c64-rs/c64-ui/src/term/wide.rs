//! The terminal in 80 columns: characters 4 dots wide in the VIC's bitmap mode, drawn by `asm/term80.s`.
//!
//! The picture lies where the desk's lies (`paint::PLACE`): its dots at `$E000`, under the KERNAL, and the colours of
//! its cells at `$D000`, under the I/O chips. Two characters share a cell of 8 × 8 dots, and so its colour. The letters
//! of `font/term80.txt` are unpacked at `$0400`, the text screen, which the VIC doesn't show meanwhile.
//!
//! Drawing reads the dots, so the KERNAL is switched out for it, and the I/O chips for the colours: interrupts wait
//! meanwhile, but only for a cell of two characters: then `asm/term80.s` lets them in (c64-notes). About 330 cycles
//! for each character and 470 for the call, 26,000 for a whole row of 80. The assembly does all of a call, switching
//! included: in Rust, with `mem::with` and a closure, the work around it took 2,000 cycles more (c64-notes).

use super::screen::{self, RAM, ROWS};

const DOTS: u16 = 0xE000;
const CELLS: u16 = 0xD000;
const FONT: u16 = 0x0400;
/// The bytes of a row of characters: 40 cells of 8.
const ROW_DOTS: u16 = 320;
const ROW_CELLS: u16 = 40;

unsafe extern "C" {
    /// 4 bytes for each screen code, two lines in each, the upper one in bits 4 to 7.
    static c64_t80_font: [u8; 512];
    /// What `c64_t80_draw` does: see [`Args`].
    static mut c64_t80_args: Args;
    fn c64_t80_draw() -> u8;
}

/// The arguments of `c64_t80_draw`, at a fixed place, which the 6502 reaches with short instructions.
#[repr(C)]
struct Args {
    op: u8,
    row: u8,
    column: u8,
    from: *const u8,
    len: u8,
    room: u8,
    color: u8,
    background: u8,
}

/// What `draw` does.
pub(crate) const TEXT: u8 = 0;
pub(crate) const FILL: u8 = 1;
pub(crate) const CODES: u8 = 2;
pub(crate) const TURN: u8 = 3;
/// Only the colours.
pub(crate) const PAINT: u8 = 4;

/// The letters at `$0400`, as `asm/term80.s` wants them: line k of the screen code c at `$0400 + k * 128 + c`, its 4
/// dots in both halves of the byte.
pub(crate) fn unpack_font() {
    let font = (&raw const c64_t80_font).cast::<u8>();
    for i in 0..512u16 {
        // SAFETY: the 512 bytes of the font, and the 1 KB from `$0400`, the text screen, which nobody sees now.
        unsafe {
            let b = *font.add(i as usize);
            // Lines 2p and 2p + 1 of the code c, for byte 4c + p.
            let at = (FONT + ((i & 3) << 8) + (i >> 2)) as *mut u8;
            *at = (b & 0xF0) | (b >> 4);
            *at.add(128) = (b & 0x0F) | (b << 4);
        }
    }
}

fn row_dots(row: u8) -> u16 {
    DOTS.wrapping_add((row as u16).wrapping_mul(ROW_DOTS))
}

fn row_cells(row: u8) -> u16 {
    CELLS.wrapping_add((row as u16).wrapping_mul(ROW_CELLS))
}

/// Draws `room` characters from `column` (or fewer, for a text that ends before), and gives how many. `room` is clipped
/// already (`screen::clip`), and is not 0. `op`: `TEXT` writes the UTF-8 text of `len` bytes at `from`; `FILL` the
/// screen code `len`; `CODES` the screen codes at `from`; `TURN` reverses the characters; `PAINT` only colours them.
/// All but `TURN` give the cells `color` (bits 0 to 3) on the theme's background; `color` with [`TURNED`] reverses
/// what is written.
#[inline(never)]
pub(crate) fn draw(op: u8, row: u8, column: u8, from: *const u8, len: u8, room: u8, color: u8) -> u8 {
    let background = super::theme().background as u8 & 0x0F;
    // SAFETY: only this function uses the arguments, and the routine reads `room` characters of the row, which are on
    // the screen (`screen::clip`), and what `from` points to.
    unsafe {
        c64_t80_args = Args { op, row, column, from, len, room, color, background };
        c64_t80_draw()
    }
}


/// A row with its colours into another one.
fn copy_row(from: u8, to: u8) {
    screen::copy(row_dots(from), row_dots(to), ROW_DOTS, RAM, RAM);
    screen::copy(row_cells(from), row_cells(to), ROW_CELLS, RAM, RAM);
}

/// As `screen::shift`: row by row, so that interrupts never wait long, 6,000 cycles at most.
pub(crate) fn shift(first: u8, rows: u8, up: bool) {
    let mut i = 1;
    while i < rows {
        let (from, to) = if up { (first.wrapping_add(i), first.wrapping_add(i - 1)) } else { (first.wrapping_add(rows - i - 1), first.wrapping_add(rows - i)) };
        if from < ROWS && to < ROWS {
            copy_row(from, to);
        }
        i += 1;
    }
}

/// `cells` cells of a row from the cell `first` to `at`, or back: their dots, then their colours, 9 bytes for each.
pub(crate) fn keep_row(row: u8, first: u8, cells: u8, at: u16, keep: bool) {
    let dots = (cells as u16) << 3;
    screen::keep_bytes(row_dots(row).wrapping_add((first as u16) << 3), at, dots, RAM, keep);
    screen::keep_bytes(row_cells(row).wrapping_add(first as u16), at.wrapping_add(dots), cells as u16, RAM, keep);
}
