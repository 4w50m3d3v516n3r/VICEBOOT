//! The text of the field that is being changed.

use core::fmt::{self, Write};

use c64_kernal::keyboard::Key;

/// The longest text one can type.
pub(crate) const LONGEST: usize = 80;

pub(crate) struct Line {
    text: [u8; LONGEST],
    len: u8,
    /// Before which character the next one goes: 0 to `len`.
    cursor: u8,
    /// Not more characters than this.
    most: u8,
    /// Nothing was typed yet: the first character replaces the old text.
    fresh: bool,
    /// Somebody has changed it.
    changed: bool,
}

impl Line {
    pub(crate) fn new(most: u8) -> Line {
        Line { text: [0; LONGEST], len: 0, cursor: 0, most: most.min(LONGEST as u8), fresh: true, changed: false }
    }

    /// The text that was written into it is the old one.
    pub(crate) fn ready(&mut self) {
        self.cursor = self.len;
        self.fresh = self.len != 0;
        self.changed = false;
    }

    pub(crate) fn text(&self) -> &str {
        // SAFETY: only ASCII gets in, see `add`.
        unsafe { core::str::from_utf8_unchecked(self.text.get(..self.len as usize).unwrap_or(&[])) }
    }

    pub(crate) fn cursor(&self) -> usize {
        self.cursor as usize
    }

    /// The whole text is chosen: the next character replaces it.
    pub(crate) fn fresh(&self) -> bool {
        self.fresh
    }

    pub(crate) fn changed(&self) -> bool {
        self.changed
    }

    /// Puts a character in at the cursor, if there is room and it is one for text.
    fn add(&mut self, c: u8) {
        if self.len >= self.most || !(0x20..0x7F).contains(&c) {
            return;
        }
        let mut i = self.len as usize;
        while i > self.cursor as usize {
            self.text[i % LONGEST] = self.text[(i - 1) % LONGEST];
            i -= 1;
        }
        self.text[i % LONGEST] = c;
        self.len += 1;
        self.cursor += 1;
        self.changed = true;
    }

    /// Takes away the character before the cursor.
    fn delete(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.cursor -= 1;
        self.len -= 1;
        self.changed = true;
        for i in self.cursor as usize..self.len as usize {
            self.text[i % LONGEST] = self.text[(i + 1) % LONGEST];
        }
    }

    fn empty(&mut self) {
        self.len = 0;
        self.cursor = 0;
        self.changed = true;
    }

    /// `false`: this key is not for the text.
    pub(crate) fn key(&mut self, key: Key, allowed: fn(u8) -> bool) -> bool {
        let fresh = core::mem::replace(&mut self.fresh, false);
        match key {
            Key::Char(c) => {
                // Other characters than ASCII (£, arrows) are not in the records' texts.
                let c = if c.is_ascii() { c as u8 } else { 0 };
                if !allowed(c) {
                    self.fresh = fresh;
                    return true;
                }
                if fresh {
                    self.empty();
                }
                self.add(c);
            }
            // All of it, as in other programs with a mouse.
            Key::Delete if fresh => self.empty(),
            Key::Delete => self.delete(),
            Key::Left => self.cursor = self.cursor.saturating_sub(1),
            Key::Right => self.cursor = (self.cursor + 1).min(self.len),
            Key::Home => self.cursor = 0,
            Key::Clear => self.empty(),
            _ => {
                self.fresh = fresh;
                return false;
            }
        }
        true
    }
}

/// The value as text, from its `Field::show`.
impl Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for c in text.bytes() {
            self.cursor = self.len;
            self.add(c);
        }
        Ok(())
    }
}
