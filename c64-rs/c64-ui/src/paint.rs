//! The picture: text, areas and frames. Columns are 8 dots wide (0 to 39), lines single dots (0 to 199).
//!
//! Text is put together in the strip, a row of 9 lines, and then written as whole bytes. So nothing is read from the picture,
//! which lies under the KERNAL, and the old text disappears at the same time.

use c64_mem::{self as mem, Config, VideoLayout};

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
    fn c64_ui_in(from: *const u8, to: *mut u8, n: u8);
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
        n += letter_width(text, i) as u16;
    }
    n
}

/// With the empty dot behind it. 0: no letter begins at this byte.
fn letter_width(text: &[u8], i: usize) -> u8 {
    match letter(text, i) {
        Some(l) => WIDTHS.get(l).copied().unwrap_or(0) + 1,
        None => 0,
    }
}

/// Where a text must begin, so that its letters up to number `end` fit into this many dots. (ASCII only.)
pub(crate) fn last_part(text: &str, end: usize, dots: u16) -> usize {
    let text = text.as_bytes();
    let (mut from, mut x) = (end, 0);
    while from != 0 {
        x += letter_width(text, from - 1) as u16;
        if x > dots {
            break;
        }
        from -= 1;
    }
    from
}

/// The cursor in the strip: a line from top to bottom.
pub(crate) fn cursor(x: u16) {
    if x < 320 {
        for line in 0..HEIGHT as usize {
            // SAFETY: inside of the strip.
            unsafe {
                let at = strip().add(line * COLUMNS as usize + (x >> 3) as usize);
                *at |= 0x80 >> (x & 7);
            }
        }
    }
}

/// A sign of 8 x 9 dots into the strip, for example a tick.
pub(crate) fn sign(x: u16, shape: &[u8; 9]) {
    if x <= 312 {
        // SAFETY: inside of the strip, see above.
        unsafe { c64_ui_letter(x as u8 & 7, shape.as_ptr(), strip().add((x >> 3) as usize)) }
    }
}

/// A box around a row of text, 13 lines high, with the strip in it.
pub(crate) fn boxed(column: u8, y: u8, width: u8, turn: u8) {
    fill(column, y, width, 1, 0xFF, 0xFF);
    show(column, y + 1, width, 1, 1, turn);
    fill(column, y + HEIGHT + 3, width, 1, 0xFF, 0xFF);
    darken(column, y + 1, HEIGHT + 2, 0x80);
    darken(column + width - 1, y + 1, HEIGHT + 2, 0x01);
}

/// Cuts a text in two: what fits into a line of this many dots, and the rest. It is cut at a space (which disappears), or,
/// if the first word alone is too long, inside of that.
pub(crate) fn cut(text: &str, dots: u16) -> (&str, &str) {
    let bytes = text.as_bytes();
    let (mut x, mut space, mut end) = (0, 0, bytes.len());
    for (i, c) in bytes.iter().enumerate() {
        if *c == b' ' {
            space = i;
        }
        x += letter_width(bytes, i) as u16;
        // The empty dot behind the last letter may be outside. A space there is a good end.
        if x > dots + 1 && *c != b' ' {
            end = i;
            break;
        }
    }
    let next = if end == bytes.len() {
        end
    } else if space != 0 {
        end = space;
        end + 1
    } else {
        end = end.max(1);
        end
    };
    let part = |from: usize, to: usize| {
        // SAFETY: cut where a character begins: at a space, or where `letter_width` has found one (it gives 0 inside of them, and
        // then the line can't become too long there).
        unsafe { core::str::from_utf8_unchecked(bytes.get(from..to).unwrap_or(&[])) }
    };
    (part(0, end), part(next, bytes.len()))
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

/// Where the next layer is kept: the RAM under the I/O chips behind the colours, 3 KB.
const KEEP: u16 = 0xD400;
const KEEP_END: u16 = 0xE000;
static mut KEPT: u16 = KEEP;

/// A part of the picture with what was there before. `close` puts that back. Layers lie on each other: the one opened last
/// is closed first.
pub(crate) struct Layer {
    column: u8,
    y: u8,
    width: u8,
    height: u8,
}

impl Layer {
    /// For a [`frame`] of this size: it keeps what the shadow covers, too.
    pub fn open(column: u8, y: u8, width: u8, height: u8) -> Layer {
        let layer = Layer { column, y: y.min(200), width: (width + 1).min(COLUMNS.saturating_sub(column)), height: (height + 2).min(200u8.saturating_sub(y)) };
        // SAFETY: only this and `close` use it, one after the other.
        let at = unsafe { KEPT };
        assert!(at + layer.size() <= KEEP_END, "ui: too many boxes on each other, there is no room to keep what they cover");
        layer.copy(at, true);
        unsafe { KEPT = at + layer.size() };
        frame(column, y, width, height);
        layer
    }

    pub fn close(self) {
        // SAFETY: as above.
        let at = unsafe { KEPT } - self.size();
        self.copy(at, false);
        unsafe { KEPT = at };
    }

    fn size(&self) -> u16 {
        self.width as u16 * self.height as u16
    }

    /// Some lines at once, up to 200 bytes: switching the memory takes as long as copying 30. Interrupts wait meanwhile, for
    /// 7,500 cycles at most (200 x 34, and 80 for each line): a third of a picture.
    fn copy(&self, mut at: u16, keep: bool) {
        let mut dots = place(self.column, self.y.min(199));
        let some = if self.width > 25 { 4 } else { 8 };
        let mut left = self.height;
        while left != 0 {
            let lines = left.min(some);
            left -= lines;
            mem::with(Config::AllRam, || {
                for _ in 0..lines {
                    // SAFETY: from the picture to the RAM behind the colours, or back; both inside of their areas.
                    unsafe {
                        if keep { c64_ui_in(dots as *const u8, at as *mut u8, self.width) } else { c64_ui_out(at as *const u8, dots as *mut u8, self.width, 0) }
                    }
                    at += self.width as u16;
                    dots = next_line(dots);
                }
            });
        }
    }
}

/// Nothing is covered: for a new desk.
pub(crate) fn forget_layers() {
    // SAFETY: see `Layer::open`.
    unsafe { KEPT = KEEP };
}
