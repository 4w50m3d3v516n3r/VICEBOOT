//! The terminal's screen: characters and their colours at a row and column, boxes, and what a box covers.
//!
//! In 40 columns the usual text screen at `$0400`, with the C64's lower-case font from its ROM; in 80 columns a bitmap
//! with letters of our own (`wide.rs`). Both use the same screen codes. Rows 0 to 24, columns 0 to 39 or 79; what lies
//! outside isn't written.
//!
//! The width is a flag that only `Terminal::open_wide` sets to `true`: in a program that never calls it, the
//! optimiser sees that it is always `false` and leaves the code for 80 columns out. It sees that late, though: rustc
//! optimises c64-ui on its own first, where `open_wide` exists, and decides there what to inline. So the code that
//! gets inlined into the 40 columns' functions has no `if wide()`: the columns are a byte that is read, and a box
//! keeps its size (c64-notes).
//!
//! Sums of rows and columns here and in the other parts of the terminal are `wrapping_add` and `wrapping_sub`: they
//! are small, and what would wrap lands outside the screen, where nothing is written. A check for overflow costs about
//! 10 bytes each, and the release profile makes one for every `+`.

use core::cell::Cell;

use super::wide;
use crate::line::Shared;

/// The columns of the text screen, and the most there can be.
const COLUMNS: u8 = 40;
pub(crate) const MOST_COLUMNS: u8 = 80;
pub(crate) const ROWS: u8 = 25;

static WIDE: Shared<Cell<bool>> = Shared(Cell::new(false));
static COLUMN_COUNT: Shared<Cell<u8>> = Shared(Cell::new(COLUMNS));

/// 80 columns?
pub(crate) fn wide() -> bool {
    WIDE.get()
}

pub(crate) fn set_wide(wide: bool) {
    WIDE.set(wide);
    COLUMN_COUNT.set(if wide { MOST_COLUMNS } else { COLUMNS });
}

/// 40 or 80.
pub(crate) fn columns() -> u8 {
    COLUMN_COUNT.get()
}
const SCREEN: u16 = 0x0400;
const COLORS: u16 = 0xD800;

/// The rows of the frame: the action bar, the dashed line, the panel's title, the panel's 19 rows, the message, the
/// command line and the keys.
pub(crate) const BAR: u8 = 0;
pub(crate) const LINE: u8 = 1;
pub(crate) const TITLE: u8 = 2;
pub(crate) const PANEL: u8 = 3;
pub(crate) const PANEL_ROWS: u8 = 19;
pub(crate) const MESSAGE: u8 = 22;
pub(crate) const COMMAND: u8 = 23;
pub(crate) const KEYS: u8 = 24;

/// Together with a colour: reversed, dark on light.
pub(crate) const TURNED: u8 = 0x80;

/// Screen codes of the lower-case font.
pub(crate) mod code {
    pub const SPACE: u8 = 0x20;
    /// A line at the bottom of the field: where people can type.
    pub const UNDERSCORE: u8 = 100;
    pub const DASH: u8 = 0x2D;
    pub const ACROSS: u8 = 64;
    pub const DOWN: u8 = 93;
    pub const TOP_LEFT: u8 = 112;
    pub const TOP_RIGHT: u8 = 110;
    pub const BOTTOM_LEFT: u8 = 109;
    pub const BOTTOM_RIGHT: u8 = 125;
}

unsafe extern "C" {
    fn c64_term_put(to: *mut u8, text: *const u8, len: u8, room: u8, color: u8) -> u8;
    fn c64_term_fill(to: *mut u8, code: u8, n: u8, color: u8);
    fn c64_term_turn(to: *mut u8, n: u8);
}

fn offset(row: u8, column: u8) -> u16 {
    row as u16 * COLUMNS as u16 + column as u16
}

/// How many columns are left from this place to the end of its row, at most `room`. 0 outside of the screen.
fn clip(row: u8, column: u8, room: u8) -> u8 {
    let columns = columns();
    if row >= ROWS || column >= columns { 0 } else { room.min(columns - column) }
}

/// Writes a text, in at most `room` columns. `color` is a `Color`, perhaps with [`TURNED`]. Gives how many columns it
/// took: one for each character.
#[inline(never)]
pub(crate) fn put(row: u8, column: u8, text: &[u8], room: u8, color: u8) -> u8 {
    let room = clip(row, column, room);
    if room == 0 {
        return 0;
    }
    if wide() {
        return wide::draw(wide::TEXT, row, column, text.as_ptr(), text.len().min(255) as u8, room, color);
    }
    // SAFETY: `room` columns from there are on the screen; the text has at least `len` bytes.
    unsafe { c64_term_put((SCREEN + offset(row, column)) as *mut u8, text.as_ptr(), text.len().min(255) as u8, room, color) }
}

/// `n` times the same screen code.
#[inline(never)]
pub(crate) fn fill(row: u8, column: u8, code: u8, n: u8, color: u8) {
    let n = clip(row, column, n);
    if n != 0 && wide() {
        wide::draw(wide::FILL, row, column, core::ptr::null(), code, n, color);
    } else if n != 0 {
        // SAFETY: as above.
        unsafe { c64_term_fill((SCREEN + offset(row, column)) as *mut u8, code | (color & TURNED), n, color) }
    }
}

/// A text, and spaces behind it up to `room` columns.
#[inline(never)]
pub(crate) fn line(row: u8, column: u8, text: &[u8], room: u8, color: u8) {
    let n = put(row, column, text, room, color);
    fill(row, column.wrapping_add(n), code::SPACE, room.saturating_sub(n), color);
}

/// Reverses `n` characters: light on dark becomes dark on light, and back.
pub(crate) fn turn(row: u8, column: u8, n: u8) {
    let n = clip(row, column, n);
    if n != 0 && wide() {
        wide::draw(wide::TURN, row, column, core::ptr::null(), 0, n, 0);
    } else if n != 0 {
        // SAFETY: as above.
        unsafe { c64_term_turn((SCREEN + offset(row, column)) as *mut u8, n) }
    }
}

/// `n` screen codes (below 128) from `codes`, in `color`, perhaps with [`TURNED`]. For the rows of lists.
#[inline(never)]
pub(crate) fn codes(row: u8, column: u8, codes: &[Cell<u8>], color: u8) {
    let n = clip(row, column, codes.len().min(255) as u8);
    if n != 0 && wide() {
        wide::draw(wide::CODES, row, column, codes.as_ptr().cast(), 0, n, color);
    } else if n != 0 {
        let at = SCREEN + offset(row, column);
        for (i, c) in codes.iter().take(n as usize).enumerate() {
            // SAFETY: a row of the screen, inside of it.
            unsafe { core::ptr::write_volatile((at + i as u16) as *mut u8, c.get() | (color & TURNED)) };
        }
        // SAFETY: the same places of the colour RAM.
        unsafe { core::ptr::write_bytes((at + (COLORS - SCREEN)) as *mut u8, color & 0x0F, n as usize) };
    }
}

/// Other colours for `n` characters; in 80 columns, for the cells they are in.
pub(crate) fn paint(row: u8, column: u8, n: u8, color: u8) {
    let n = clip(row, column, n);
    if n != 0 && wide() {
        wide::draw(wide::PAINT, row, column, core::ptr::null(), 0, n, color);
    } else if n != 0 {
        // SAFETY: places of the colour RAM, in this row.
        unsafe { core::ptr::write_bytes((COLORS + offset(row, column)) as *mut u8, color & 0x0F, n as usize) };
    }
}

/// How many characters a text has: the bytes of UTF-8 that begin one.
pub(crate) fn width(text: &[u8]) -> u8 {
    text.iter().filter(|b| **b & 0xC0 != 0x80).count().min(255) as u8
}

/// Rows move up (`up`) or down by one, with their colours: `rows` of them, from `first` (the one that disappears is
/// overwritten). For lists.
pub(crate) fn shift(first: u8, rows: u8, up: bool) {
    if rows == 0 {
        return;
    }
    if wide() {
        wide::shift(first, rows, up);
        return;
    }
    let (top, len) = (offset(first, 0), offset(rows - 1, 0));
    shift_part(SCREEN.wrapping_add(top), len, up);
    shift_part(COLORS.wrapping_add(top), len, up);
}

/// `len` bytes from `at` move up by a row, or down.
#[inline(never)]
fn shift_part(at: u16, len: u16, up: bool) {
    let below = at.wrapping_add(COLUMNS as u16);
    let (from, to) = if up { (below, at) } else { (at, below) };
    // SAFETY: rows of the screen or of the colour RAM (`shift`'s callers keep them on the screen).
    unsafe { core::ptr::copy(from as *const u8, to as *mut u8, len as usize) };
}

/// A frame of lines with a title in its top line; inside it is emptied.
#[inline(never)]
pub(crate) fn frame(row: u8, column: u8, width: u8, height: u8, title: &[u8], color: u8) {
    let inside = width.saturating_sub(2);
    let last = row.wrapping_add(height.saturating_sub(1));
    let right = column.wrapping_add(inside).wrapping_add(1);
    let mut r = row;
    while r <= last && r < ROWS {
        let (left, middle, end) = match r {
            _ if r == row => (code::TOP_LEFT, code::ACROSS, code::TOP_RIGHT),
            _ if r == last => (code::BOTTOM_LEFT, code::ACROSS, code::BOTTOM_RIGHT),
            _ => (code::DOWN, code::SPACE, code::DOWN),
        };
        fill(r, column, left, 1, color);
        fill(r, column.wrapping_add(1), middle, inside, color);
        fill(r, right, end, 1, color);
        r += 1;
    }
    if !title.is_empty() {
        // ` Title ` at the left of the top line.
        let at = column.wrapping_add(2);
        let n = put(row, at.wrapping_add(1), title, inside.saturating_sub(4), color);
        fill(row, at, code::SPACE, 1, color);
        fill(row, at.wrapping_add(1).wrapping_add(n), code::SPACE, 1, color);
    }
}

unsafe extern "C" {
    fn c64_term_copy(from: *const u8, to: *mut u8, n: u16, read: u8, write: u8);
}

/// For [`copy`]: all of the memory RAM (`$01` = `$34`).
pub(crate) const RAM: u8 = 0x34;
/// For [`copy`]: the memory as it is, with the I/O chips.
const AS_NOW: u8 = 0;

/// `n` bytes from `from` to `to`, read with `read` in `$01`, written with `write` ([`RAM`] or `AS_NOW`; with one of
/// each, `n` is below 256). Interrupts wait meanwhile: 16 cycles for each byte, 33 with one of each.
pub(crate) fn copy(from: u16, to: u16, n: u16, read: u8, write: u8) {
    // SAFETY: the callers give places of the screen and what `Covered::open` has found free, and the NMI vector under
    // the KERNAL is there (`term::begin`).
    unsafe { c64_term_copy(from as *const u8, to as *mut u8, n, read, write) }
}

/// `n` bytes of the screen at `place`, read and written with `how` in `$01`, to `at` in the RAM under the I/O chips
/// (`keep`), or back. With an expansion, `at` is the offset in it ([`keep::mover`](crate::keep::mover)).
pub(crate) fn keep_bytes(place: u16, at: u16, n: u16, how: u8, keep: bool) {
    if let Some(go) = crate::keep::mover() {
        let back = if keep { 0 } else { crate::keep::BACK };
        // The colour RAM is reached as the processor sees it; the rest is RAM.
        go(at as u32, place, n, back | if how == AS_NOW { crate::keep::SEEN } else { 0 });
        return;
    }
    if keep {
        copy(place, at, n, how, RAM);
    } else {
        copy(at, place, n, RAM, how);
    }
}

/// The whole screen, for [`Terminal::keep`](crate::Terminal::keep): the characters and the colour RAM in 40 columns,
/// the desk's picture in 80.
#[inline(never)]
pub(crate) fn whole() -> [(u16, u16, u8); 2] {
    if wide() { crate::desk::DESK_SCREEN } else { [(SCREEN, 1000, 0), (COLORS, 1000, crate::keep::SEEN)] }
}

/// Where what boxes cover is kept: the RAM under the I/O chips, behind where the desk keeps its colours. 3 KB, the
/// same as for the desk: there is never a desk and a terminal at the same time. With an expansion
/// ([`Terminal::use_expansion`](crate::Terminal::use_expansion)): the offset in it, from 0 to
/// [`keep::LAYERS`](crate::keep::LAYERS).
const KEEP: u16 = 0xD400;
const KEEP_END: u16 = 0xE000;
static KEPT: Shared<Cell<u16>> = Shared(Cell::new(KEEP));

/// A part of the screen that a box covers for a while. `close` puts back what was there. The one opened last is
/// closed first. In 80 columns it keeps whole cells: from that of the first character to that of the last one.
pub(crate) struct Covered {
    row: u8,
    column: u8,
    width: u8,
    height: u8,
}

impl Covered {
    /// Keeps what is there now: the characters and their colours.
    #[inline(never)]
    pub(crate) fn open(row: u8, column: u8, width: u8, height: u8) -> Covered {
        let width = clip(row, column, width);
        let height = height.min(ROWS.saturating_sub(row));
        let c = Covered { row, column, width, height };
        let at = KEPT.get();
        // At most 25 * 40 * 9 = 9000 bytes, so no sum here can overflow.
        let end = at.wrapping_add(c.size());
        if end > if crate::keep::mover().is_some() { crate::keep::LAYERS } else { KEEP_END } {
            too_many();
        }
        c.copy(at, true);
        KEPT.set(end);
        c
    }

    pub(crate) fn close(self) {
        let at = KEPT.get().wrapping_sub(self.size());
        self.copy(at, false);
        KEPT.set(at);
    }

    /// The characters and the colours: two bytes for each place; in 80 columns 9 for each cell.
    #[inline(never)]
    fn size(&self) -> u16 {
        if wide() {
            let (_, cells) = self.cells();
            let places = cells as u16 * self.height as u16;
            return (places << 3).wrapping_add(places);
        }
        (self.width as u16 * self.height as u16) << 1
    }

    /// In 80 columns: the cells from that of the first character to that of the last one, the first one and how many.
    fn cells(&self) -> (u8, u8) {
        let first = self.column >> 1;
        (first, (self.column.wrapping_add(self.width).wrapping_add(1) >> 1).wrapping_sub(first))
    }

    /// Row by row: its characters, then its colours. The RAM under the I/O chips is reached with them switched off,
    /// and then the colour RAM is gone too: so the colours go through a buffer.
    #[inline(never)]
    fn copy(&self, mut at: u16, keep: bool) {
        let (first, cells) = self.cells();
        let n = self.width as u16;
        for row in self.row..self.row.wrapping_add(self.height) {
            if wide() {
                wide::keep_row(row, first, cells, at, keep);
                at = at.wrapping_add(((cells as u16) << 3).wrapping_add(cells as u16));
            } else {
                let place = offset(row, self.column);
                keep_bytes(SCREEN + place, at, n, RAM, keep);
                // The colour RAM with the I/O chips, the place under it without.
                keep_bytes(COLORS + place, at.wrapping_add(n), n, AS_NOW, keep);
                at = at.wrapping_add(n << 1);
            }
        }
    }
}

#[cold]
fn too_many() -> ! {
    panic!("ui::Terminal: too many boxes on each other, there is no room to keep what they cover")
}

/// Nothing is covered: for a new terminal.
pub(crate) fn forget_covered() {
    KEPT.set(if crate::keep::mover().is_some() { 0 } else { KEEP });
}
