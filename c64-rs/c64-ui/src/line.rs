//! The text of the field that is being changed. There is only one, at a fixed place: the code for that is much smaller than
//! with a structure that is handed from function to function.

use core::cell::Cell;
use core::fmt::{self, Write};
use core::ops::Deref;

use c64_kernal::petscii;

use crate::input::code;
use crate::paint;

/// A fixed place in memory.
pub(crate) struct Shared<T>(pub(crate) T);

// SAFETY: a C64 has one thread, and interrupt handlers have no `Desk`.
unsafe impl<T> Sync for Shared<T> {}

impl<T> Deref for Shared<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}

pub(crate) type Byte = Shared<Cell<u8>>;
pub(crate) const fn byte() -> Byte {
    Shared(Cell::new(0))
}

/// The longest text one can type.
pub(crate) const LONGEST: usize = 80;

static TEXT: Shared<[Cell<u8>; LONGEST]> = Shared([const { Cell::new(0) }; LONGEST]);
static LEN: Byte = byte();
/// Before which character the next one goes: 0 to `LEN`.
static CURSOR: Byte = byte();
/// Not more characters than this.
static MOST: Byte = byte();
/// Nothing was typed yet: the first character replaces the old text.
static FRESH: Shared<Cell<bool>> = Shared(Cell::new(false));
/// Somebody has changed it.
static CHANGED: Shared<Cell<bool>> = Shared(Cell::new(false));

/// An empty line with room for `most` characters. Write the old text into it ([`Old`]), and then call `ready`.
pub(crate) fn begin(most: u8) {
    MOST.set(most.min(LONGEST as u8));
    LEN.set(0);
    CURSOR.set(0);
}

/// The text that was written into it is the old one.
pub(crate) fn ready() {
    FRESH.set(LEN.get() != 0);
    CHANGED.set(false);
}

/// The text. Don't keep it: the next key changes it.
pub(crate) fn text() -> &'static str {
    // SAFETY: only ASCII gets in, see `add`, and `LEN` is at most `LONGEST`. Nobody keeps it while the line changes.
    unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(&raw const TEXT as *const u8, LEN.get() as usize)) }
}

/// The text into the strip, from 4 dots on, in `dots` dots. With `cursor`, so much of its end that the cursor fits, and the cursor.
#[inline(never)]
pub(crate) fn show(dots: u16, cursor: bool) {
    let text = text().as_bytes();
    // At most `LONGEST`, all of them ASCII: each byte is a letter.
    let mut from = 0;
    if cursor {
        let before = text.get(..CURSOR.get() as usize).unwrap_or(text);
        from = paint::last_part(before, dots - 6);
        paint::cursor(3 + paint::width(before.get(from..).unwrap_or(&[])));
    }
    paint::text(4, dots, text.get(from..).unwrap_or(&[]));
}

/// Where the cursor is: before which character.
pub(crate) fn cursor() -> u8 {
    CURSOR.get()
}

/// The whole text is chosen: the next character replaces it.
pub(crate) fn fresh() -> bool {
    FRESH.get()
}

pub(crate) fn changed() -> bool {
    CHANGED.get()
}

fn get(i: u8) -> u8 {
    TEXT.get(i as usize).map_or(0, Cell::get)
}

fn set(i: u8, c: u8) {
    if let Some(cell) = TEXT.get(i as usize) {
        cell.set(c);
    }
}

/// Puts a character in at the cursor, if there is room and it is one for text.
#[inline(never)]
fn add(c: u8) {
    let mut i = LEN.get();
    if i >= MOST.get() || !(0x20..0x7F).contains(&c) {
        return;
    }
    LEN.set(i + 1);
    let cursor = CURSOR.get();
    while i > cursor {
        set(i, get(i - 1));
        i -= 1;
    }
    set(cursor, c);
    CURSOR.set(cursor + 1);
    CHANGED.set(true);
}

/// Takes away the character before the cursor.
fn delete() {
    let mut i = CURSOR.get();
    if i == 0 {
        return;
    }
    CURSOR.set(i - 1);
    let len = LEN.get();
    while i < len {
        set(i - 1, get(i));
        i += 1;
    }
    LEN.set(len - 1);
    CHANGED.set(true);
}

fn empty() {
    LEN.set(0);
    CURSOR.set(0);
    CHANGED.set(true);
}

/// `false`: this key is not for the text. `allowed` says which characters somebody can type.
pub(crate) fn key(key: u8, allowed: impl Fn(u8) -> bool) -> bool {
    let fresh = FRESH.get();
    let cursor = CURSOR.get();
    match key {
        // All of it, as in other programs with a mouse.
        code::DELETE if fresh => empty(),
        code::DELETE => delete(),
        code::LEFT => CURSOR.set(cursor.saturating_sub(1)),
        code::RIGHT => CURSOR.set((cursor + 1).min(LEN.get())),
        code::HOME => CURSOR.set(0),
        code::CLEAR => empty(),
        // £ and the two arrows aren't ASCII, and so not in the records' texts.
        code::RETURN | 0x5C | 0x5E | 0x5F => return false,
        _ => {
            let Some(c) = petscii::to_ascii(key) else { return false };
            if !allowed(c) {
                return true;
            }
            if fresh {
                empty();
            }
            add(c);
        }
    }
    FRESH.set(false);
    true
}

/// The line before a value of a list's row is written behind its text ([`behind_text`]): the terminal's command line
/// is in it, and somebody may be typing there while a list moves. Its length, cursor and room.
static KEPT: Shared<[Cell<u8>; 3]> = Shared([const { Cell::new(0) }; 3]);

/// Room behind the text for a value of a list's row: write it with [`Old`], and hand it on with [`put_back`].
pub(crate) fn behind_text() {
    let len = LEN.get();
    KEPT[0].set(len);
    KEPT[1].set(CURSOR.get());
    KEPT[2].set(MOST.get());
    CURSOR.set(len);
    MOST.set(LONGEST as u8);
}

/// Hands what was written behind the text to `to`, and puts the line back as it was before [`behind_text`]. Whether
/// it was changed stays: only a form asks, and lists have none.
pub(crate) fn put_back(x: u16, to: fn(u16, &[u8])) {
    let start = KEPT[0].get();
    // SAFETY: `LEN` bytes of `TEXT` are written, and `start` is at most `LEN`: `Old` only adds.
    to(x, unsafe { core::slice::from_raw_parts((&raw const TEXT as *const u8).add(start as usize), LEN.get().wrapping_sub(start) as usize) });
    LEN.set(start);
    CURSOR.set(KEPT[1].get());
    MOST.set(KEPT[2].get());
}

/// Writes the old value into the line, from its `Field::show`.
pub(crate) struct Old;

impl Write for Old {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.bytes().for_each(add);
        Ok(())
    }

    fn write_char(&mut self, c: char) -> fmt::Result {
        // What isn't ASCII is left out, as by `add`.
        add(if c.is_ascii() { c as u8 } else { 0 });
        Ok(())
    }
}
