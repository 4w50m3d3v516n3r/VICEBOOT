//! The picture: text, areas and frames. Columns are 8 dots wide (0 to 39), lines single dots (0 to 199).
//!
//! Text is put together in the strip, a row of 9 lines, and then written as whole bytes. So nothing is read from the picture,
//! which lies under the KERNAL, and the old text disappears at the same time.

use c64_mem::VideoLayout;

include!(concat!(env!("OUT_DIR"), "/font.rs"));

/// The dots under the KERNAL, the colours under the I/O chips: neither takes memory from the program.
pub(crate) const PLACE: VideoLayout = VideoLayout::bitmap(0xD000, 0xE000);

pub(crate) const COLUMNS: u8 = 40;
/// The lines of a letter.
pub(crate) const HEIGHT: u8 = 9;

/// Turns all dots around: light text on a dark bar.
pub(crate) const TURNED: u8 = 0xFF;

unsafe extern "C" {
    fn c64_ui_letter(shift: u8, shape: *const u8, to: *mut u8);
    fn c64_ui_out(from: *const u8, to: *mut u8, n: u8, turn: u8);
    fn c64_ui_fill(to: *mut u8, value: u8, n: u8);
    fn c64_ui_cells(to: *mut u8, even: u8, odd: u8, n: u8);
    fn c64_ui_darken(to: *mut u8, dots: u8, n: u8);
    fn c64_ui_clear();
    /// 9 lines of 40 bytes.
    static mut c64_ui_strip: [u8; HEIGHT as usize * COLUMNS as usize];
}

fn strip() -> *mut u8 {
    &raw mut c64_ui_strip as *mut u8
}

/// Where a byte of the picture is. `column` is below 40 and `y` below 200: `fill` and `show` see to it.
fn place(column: u8, y: u8) -> u16 {
    let row = (y >> 3) as u16;
    0xE000 + ((row * 5) << 6) + ((column as u16) << 3) + (y & 7) as u16
}

/// The same column one line further down: the next byte, or the first one in the next row of fields.
fn next_line(at: u16) -> u16 {
    if at as u8 & 7 == 7 { at + 313 } else { at + 1 }
}

/// An area of whole bytes; `even` for lines with an even number, `odd` for the others. What is outside isn't drawn.
pub(crate) fn fill(column: u8, y: u8, width: u8, height: u8, even: u8, odd: u8) {
    let width = width.min(COLUMNS.saturating_sub(column));
    let end = y.saturating_add(height).min(200);
    if width == 0 {
        return;
    }
    let mut y = y;
    while y < end {
        let at = place(column, y) as *mut u8;
        // SAFETY: inside of the picture.
        unsafe {
            if y & 7 == 0 && end - y >= 8 {
                c64_ui_cells(at, even, odd, width);
                y += 8;
            } else {
                c64_ui_fill(at, if y & 1 == 0 { even } else { odd }, width);
                y += 1;
            }
        }
    }
}

/// In `height` lines of a column, the dots that are 1 in `dots` become dark. The others stay.
pub(crate) fn darken(column: u8, y: u8, height: u8, dots: u8) {
    let height = height.min(200u8.saturating_sub(y));
    if column < COLUMNS && height != 0 {
        // SAFETY: inside of the picture. An NMI meanwhile finds its handler in the RAM, see `Desk::open`.
        unsafe { c64_ui_darken(place(column, y) as *mut u8, dots, height) }
    }
}

/// Which letter of the font this character is, from its first byte on. `None`: it was done with the byte before.
fn letter(text: &[u8], i: usize) -> Option<usize> {
    match text.get(i) {
        Some(c @ 0x20..=0x7E) => Some((c - 0x20) as usize),
        // £
        Some(0xC2) if text.get(i + 1) == Some(&0xA3) => Some(95),
        Some(0x80..=0xBF) | None => None,
        _ => Some((b'?' - 0x20) as usize),
    }
}

/// How many dots wide a text is, with the empty one behind each letter.
pub(crate) fn width(text: &str) -> u16 {
    let text = text.as_bytes();
    let mut n = 0;
    for i in 0..text.len() {
        if let Some(l) = letter(text, i) {
            n += WIDTHS.get(l).copied().unwrap_or(0) as u16 + 1;
        }
    }
    n
}

/// Empties the strip.
pub(crate) fn clear() {
    // SAFETY: only this module uses the strip, one thing after the other.
    unsafe { c64_ui_clear() }
}

/// Puts text into the strip, `x` dots from its left. A letter that would reach `end` (up to 320) is left out, with all behind
/// it. Gives the place behind the text.
pub(crate) fn text(mut x: u16, end: u16, text: &str) -> u16 {
    let text = text.as_bytes();
    for i in 0..text.len() {
        let Some(l) = letter(text, i) else { continue };
        let (Some(width), Some(shape)) = (WIDTHS.get(l), SHAPES.get(l)) else { continue };
        let next = x + *width as u16;
        if next > end.min(320) {
            break;
        }
        // SAFETY: all dots of the letter are in front of `end`, so inside of the 40 bytes of each line.
        unsafe { c64_ui_letter(x as u8 & 7, shape.as_ptr(), strip().add((x >> 3) as usize)) }
        x = next + 1;
    }
    x
}

/// Writes the first `width` bytes of the strip into the picture, with empty lines above and below.
pub(crate) fn show(column: u8, y: u8, width: u8, above: u8, below: u8, turn: u8) {
    fill(column, y, width, above, turn, turn);
    let y = y.saturating_add(above);
    let width = width.min(COLUMNS.saturating_sub(column));
    if width != 0 {
        let (mut from, mut to) = (strip(), place(column, y.min(199)));
        for _ in 0..HEIGHT.min(200u8.saturating_sub(y)) {
            // SAFETY: a line of the strip, and inside of the picture. The last `from` is right behind the strip.
            unsafe {
                c64_ui_out(from, to as *mut u8, width, turn);
                from = from.add(COLUMNS as usize);
            }
            to = next_line(to);
        }
    }
    fill(column, y.saturating_add(HEIGHT), width, below, turn, turn);
}

/// An empty box with a frame, and a shadow to the right and below.
pub(crate) fn frame(column: u8, y: u8, width: u8, height: u8) {
    fill(column, y, width, 1, 0xFF, 0xFF);
    fill(column, y + 1, 1, height - 2, 0x80, 0x80);
    fill(column + 1, y + 1, width - 2, height - 2, 0, 0);
    fill(column + width - 1, y + 1, 1, height - 2, 0x01, 0x01);
    fill(column, y + height - 1, width, 1, 0xFF, 0xFF);
    darken(column + width, y + 2, height, 0xC0);
    darken(column, y + height, 2, 0x3F);
    fill(column + 1, y + height, width - 1, 2, 0xFF, 0xFF);
}
