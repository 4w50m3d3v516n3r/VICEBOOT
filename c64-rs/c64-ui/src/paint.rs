//! The picture: text, areas and frames. Columns are 8 dots wide (0 to 39), lines single dots (0 to 199).
//!
//! Text is put together in the strip, a row of 9 lines, and then written as whole bytes. So nothing is read from the picture,
//! which lies under the KERNAL, and the old text disappears at the same time.

use c64_mem::{self as mem, Config, VideoLayout};

use crate::keep;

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
    fn c64_ui_width(text: *const u8, len: u16) -> u16;
    fn c64_ui_text(text: *const u8, len: u16);
    fn c64_ui_cut(text: *const u8, len: u16) -> u16;
    fn c64_ui_last_part(text: *const u8, len: u16) -> u16;
    /// For `c64_ui_text`: where the next letter goes, and where none may reach. Other uses: see `asm/text.s`.
    static mut c64_ui_x: u16;
    static mut c64_ui_end: u16;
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

/// How many dots wide a text is, with the empty one behind each letter. The bytes of UTF-8: `&str::as_bytes`.
pub(crate) fn width(text: &[u8]) -> u16 {
    // SAFETY: the text and its length.
    unsafe { c64_ui_width(text.as_ptr(), text.len() as u16) }
}

/// Where a text must begin, so that its end fits into this many dots. (ASCII only.)
pub(crate) fn last_part(text: &[u8], dots: u16) -> usize {
    // SAFETY: as above; only `text.s` uses the two variables, one thing after the other.
    unsafe {
        c64_ui_end = dots;
        c64_ui_last_part(text.as_ptr(), text.len() as u16) as usize
    }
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
#[inline(never)]
pub(crate) fn boxed(column: u8, y: u8, width: u8, turn: u8) {
    fill(column, y, width, 1, 0xFF, 0xFF);
    show(column, y + 1, width, 1, 1, turn);
    fill(column, y + HEIGHT + 3, width, 1, 0xFF, 0xFF);
    darken(column, y + 1, HEIGHT + 2, 0x80);
    darken(column + width - 1, y + 1, HEIGHT + 2, 0x01);
}

/// Where to cut a text for a line of this many dots: how many bytes are in the line, and where the rest begins (behind the
/// space that disappears). It is cut at a space, or, if the first word alone is too long, inside of that, where a character
/// begins.
pub(crate) fn cut(text: &[u8], dots: u16) -> (u16, u16) {
    // SAFETY: as above.
    unsafe {
        c64_ui_end = dots;
        (c64_ui_cut(text.as_ptr(), text.len() as u16), c64_ui_x)
    }
}

/// Empties the strip.
pub(crate) fn clear() {
    // SAFETY: only this module uses the strip, one thing after the other.
    unsafe { c64_ui_clear() }
}

/// Puts text into the strip, `x` dots from its left. A letter that would reach `end` (up to 320) is left out, with all behind
/// it.
pub(crate) fn text(x: u16, end: u16, text: &[u8]) {
    // SAFETY: as above. The letters go into the strip, inside of its 40 bytes in each line.
    unsafe {
        c64_ui_x = x;
        c64_ui_end = end.min(320);
        c64_ui_text(text.as_ptr(), text.len() as u16);
    }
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

/// Copies `lines` lines of the picture, `width` bytes from `column` on, from line `from` to line `to`. With `turn` $FF all their
/// dots are turned around: from the line to itself, that is how a row becomes dark. Overlapping lines are copied in the right
/// order. Interrupts wait for 1,100 cycles in each line, while it is read from under the KERNAL.
#[inline(never)]
pub(crate) fn copy_lines(column: u8, width: u8, from: u8, to: u8, lines: u8, turn: u8) {
    let width = width.min(COLUMNS.saturating_sub(column));
    if width == 0 || from.max(to).saturating_add(lines) > 200 {
        return;
    }
    for i in 0..lines {
        // All below 200: checked above.
        let n = if to <= from { i } else { lines.wrapping_sub(1).wrapping_sub(i) };
        let (a, b) = (place(column, from.wrapping_add(n)), place(column, to.wrapping_add(n)));
        // SAFETY: lines of the picture, and the strip; reading them needs all of the memory as RAM.
        mem::with(Config::AllRam, || unsafe { c64_ui_in(a as *const u8, strip(), width) });
        unsafe { c64_ui_out(strip(), b as *mut u8, width, turn) };
    }
}

/// Where the next layer is kept: the RAM under the I/O chips behind the colours, 3 KB. With an expansion
/// ([`Desk::use_expansion`](crate::Desk::use_expansion)) the offset in it instead, from 0 to [`keep::LAYERS`].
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
        let layer = Layer::of(column, y, width, height);
        // SAFETY: only this and `close` use it, one after the other.
        let at = unsafe { KEPT };
        let end = if keep::mover().is_some() { keep::LAYERS } else { KEEP_END };
        assert!(at + layer.size() <= end, "ui: too many boxes on each other, there is no room to keep what they cover");
        layer.copy(at, true);
        unsafe { KEPT = at + layer.size() };
        frame(column, y, width, height);
        layer
    }

    /// What it covers: the frame, and its shadow one column to the right and two lines down.
    fn of(column: u8, y: u8, width: u8, height: u8) -> Layer {
        let y = y.min(200);
        let width = (width + 1).min(COLUMNS.saturating_sub(column));
        Layer { column, y, width, height: (height + 2).min(200 - y) }
    }

    /// Whether a box of this size can keep what it covers when no other box is open (3 KB at `$D400`).
    pub(crate) fn fits_alone(column: u8, y: u8, width: u8, height: u8) -> bool {
        Layer::of(column, y, width, height).lines_size() <= KEEP_END - KEEP
    }

    pub fn close(self) {
        // SAFETY: as above.
        let at = unsafe { KEPT } - self.size();
        self.copy(at, false);
        unsafe { KEPT = at };
    }

    /// What it keeps: its lines in RAM; whole rows of cells in an expansion, one copy for each.
    fn size(&self) -> u16 {
        if keep::mover().is_some() {
            let (_, rows) = self.cell_rows();
            return rows as u16 * ((self.width as u16) << 3);
        }
        self.lines_size()
    }

    fn lines_size(&self) -> u16 {
        self.width as u16 * self.height as u16
    }

    /// The rows of cells it touches: the first one and how many.
    fn cell_rows(&self) -> (u8, u8) {
        if self.height == 0 {
            return (0, 0);
        }
        let first = self.y >> 3;
        // `y + height` is at most 200.
        (first, ((self.y + self.height - 1) >> 3) + 1 - first)
    }

    /// Some lines at once, up to 200 bytes: switching the memory takes as long as copying 30. Interrupts wait meanwhile, for
    /// 7,500 cycles at most (200 x 34, and 80 for each line): a third of a picture.
    fn copy(&self, mut at: u16, into: bool) {
        if let Some(go) = keep::mover() {
            // A row of cells is one piece of the picture: `width` × 8 bytes.
            let (first, rows) = self.cell_rows();
            let len = (self.width as u16) << 3;
            for row in first..first + rows {
                go(at as u32, place(self.column, row << 3), len, if into { 0 } else { keep::BACK });
                at += len;
            }
            return;
        }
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
                        if into { c64_ui_in(dots as *const u8, at as *mut u8, self.width) } else { c64_ui_out(at as *const u8, dots as *mut u8, self.width, 0) }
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
    unsafe { KEPT = if keep::mover().is_some() { 0 } else { KEEP } };
}
