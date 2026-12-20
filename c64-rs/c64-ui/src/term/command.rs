//! The command line: `Command ===>`, and what people type behind it. Its text is the line of `line.rs`, which a form
//! uses for its fields: so `begin` empties it again after a form.

use super::screen::{self, COMMAND, code};
use super::theme;
use crate::line;

const LABEL: &[u8] = b"Command ===>";
/// Where the typing begins, and how many characters fit: one column stays for the cursor behind them. 26, or 66 in
/// 80 columns.
const AT: u8 = 13;
fn most() -> u8 {
    screen::columns() - AT - 1
}

/// An empty command line, without the cursor.
pub(crate) fn begin() {
    line::begin(most());
    line::ready();
    draw(false);
}

/// Draws it; `cursor`: with the cursor, a reversed character.
#[inline(never)]
pub(crate) fn draw(cursor: bool) {
    let t = theme();
    screen::line(COMMAND, 0, LABEL, AT, t.label as u8);
    let most = most();
    let n = screen::put(COMMAND, AT, line::text().as_bytes(), most, t.field as u8);
    screen::fill(COMMAND, AT + n, code::UNDERSCORE, most + 1 - n, t.field as u8);
    if cursor {
        screen::turn(COMMAND, AT + line::cursor(), 1);
    }
}

/// A key for the command line: `false` if it isn't one for typing.
pub(crate) fn key(key: u8) -> bool {
    if !line::key(key, |_| true) {
        return false;
    }
    draw(true);
    true
}

/// What has been typed.
pub(crate) fn text() -> &'static str {
    line::text()
}

/// Is it this word, without regard to capitals? `word` ends at a space or `.`; what is typed may not be longer.
pub(crate) fn is(typed: &[u8], word: &[u8]) -> bool {
    let end = word.iter().position(|b| *b == b' ' || *b == b'.').unwrap_or(word.len());
    !typed.is_empty() && typed.len() == end && typed.iter().zip(word).all(|(a, b)| a.eq_ignore_ascii_case(b))
}
