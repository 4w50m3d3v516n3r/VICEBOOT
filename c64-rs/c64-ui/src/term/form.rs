//! Forms in the terminal: a label with dots and a field in each row, as `Name . . . . . Disk drive 1541-II____`.

use core::cell::Cell;

use super::screen::{self, KEYS, PANEL, TURNED, code};
use super::{Terminal, keys, panel, say, theme};
use crate::form::{BOOL, CHOICE, Field, TEXT, about, letter};
use crate::input::{self, Input, code as key};
use crate::line::{self, Byte, Shared, byte};

/// The labels begin in column 1, the fields in column 17: the dots end two columns before.
const LABEL: u8 = 1;
const FIELD: u8 = 17;
/// The first field is in the second row of the panel. 16 fit.
const FIRST: u8 = PANEL + 1;
const MOST: usize = 16;

impl Terminal {
    /// A form in the panel: people fill your variables. `true`: they have pressed F1. `false`: F3 or RUN/STOP.
    ///
    /// Each field has a row: its label, dots up to the field, and the field, where each empty place shows a line at
    /// its bottom, as an underscore: `Price . . . . . 349.00______`. A field for a `bool` is one place: `/` for yes, `_` for no.
    ///
    /// RETURN and the cursor keys up and down go from field to field; RETURN in the last field is the same as F1.
    /// Letters replace the old text, or cursor left first to change only a part; the space bar changes a `bool` or a
    /// [`choice`](crate::choice), and so do the cursor keys left and right. With the pointer, people click at a field.
    /// What can't be right gets a message in the row below the panel, and the cursor stays. The key bar says
    /// `F1=OK F3=Cancel`.
    ///
    /// Up to 16 fields fit. The fields, [`field`](crate::field), [`checked`](crate::checked) and
    /// [`choice`](crate::choice), are the same as for [`Desk::form`](crate::Desk::form), and so are the values they
    /// accept and their checks; a label has up to 14 characters here, and a field up to 23 (63 in 80 columns).
    ///
    /// ```ignore
    /// let (mut name, mut price, mut offer) = (Text::<24>::new("Disk drive 1541-II"), Money::new(34900), true);
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// let ok = terminal.form("Change an article", &mut [
    ///     ui::checked("Name", &mut name, |n| !n.is_empty(), "Every article needs a name."),
    ///     ui::field("Price", &mut price),
    ///     ui::field("Special offer", &mut offer),
    /// ]);
    /// ```
    ///
    /// After "Cancel", some of the variables can have new values already. So let people change a copy, and use it only
    /// after `true`. Panics if `fields` is empty or has more than 16.
    pub fn form(&mut self, title: &str, fields: &mut [Field]) -> bool {
        assert!(!fields.is_empty() && fields.len() <= MOST, "ui::Terminal: a form has room for 1 to 16 fields");
        panel(title.as_bytes());
        keys(b"F1=OK  F3=Cancel  RETURN=Next");
        FIELDS.set(fields.as_mut_ptr().cast());
        COUNT.set(fields.len() as u8);
        run()
    }
}

// The form that is shown: only one at a time.
static FIELDS: Shared<Cell<*mut Field<'static>>> = Shared(Cell::new(core::ptr::null_mut()));
static COUNT: Byte = byte();
/// The field with the cursor.
static NOW: Byte = byte();

fn nth(n: u8) -> Option<&'static mut Field<'static>> {
    // SAFETY: `form` has borrowed the fields until `run` ends, and only the functions below use them meanwhile, one
    // after the other.
    (n < COUNT.get()).then(|| unsafe { &mut *FIELDS.get().add(n as usize) })
}

/// How many columns the field has.
fn columns(f: &Field) -> u8 {
    let room = screen::columns() - FIELD;
    match f.kind() {
        BOOL => 1,
        CHOICE => f.names.iter().map(|n| screen::width(n.as_bytes())).max().unwrap_or(1).clamp(1, room),
        TEXT => f.size().clamp(1, room),
        kind => about(kind).0,
    }
}

/// The label, and dots up to the field: the last dot is two columns before it in every row.
#[inline(never)]
fn label(row: u8, text: &[u8]) {
    let color = theme().label as u8;
    let n = screen::put(row, LABEL, text, FIELD - LABEL - 3, color);
    let mut column = FIELD - 2;
    while column > LABEL + n {
        screen::put(row, column, b".", 1, color);
        column -= 2;
    }
}

/// Draws a field. `now`: the cursor is here, and what is edited is in the line. Otherwise the line is used for the value.
#[inline(never)]
fn draw(n: u8, now: bool) {
    let Some(f) = nth(n) else { return };
    let row = FIRST + n;
    let width = columns(f);
    let color = theme().field as u8;
    let turned = if now { TURNED } else { 0 };
    match f.kind() {
        BOOL => {
            screen::put(row, FIELD, if f.byte() != 0 { b"/" } else { b"_" }, 1, color | turned);
        }
        CHOICE => {
            let name = f.names.get(f.byte() as usize).copied().unwrap_or("?");
            screen::line(row, FIELD, name.as_bytes(), width, color | turned);
        }
        _ => {
            if !now {
                f.load();
            }
            let text = line::text().as_bytes();
            let typing = now && !line::fresh();
            // While somebody types: so much of the end that the cursor is in the field. Texts in the line are ASCII.
            let cursor = line::cursor();
            let from = if typing { cursor.saturating_sub(width - 1) } else { 0 };
            let shown = screen::put(row, FIELD, text.get(from as usize..).unwrap_or(&[]), width, color);
            screen::fill(row, FIELD + shown, code::UNDERSCORE, width - shown, color);
            if typing {
                screen::turn(row, FIELD + cursor - from, 1);
            } else if now {
                screen::turn(row, FIELD, shown.max(1));
            }
        }
    }
}

#[inline(never)]
fn run() -> bool {
    let count = COUNT.get();
    for n in 0..count {
        if let Some(f) = nth(n) {
            label(FIRST + n, f.label.as_bytes());
            draw(n, false);
        }
    }
    enter(0);
    loop {
        match input::wait() {
            Input::Click(column, y) => {
                let (column, row) = (super::clicked(column), y >> 3);
                if row == KEYS {
                    // `F1=OK  F3=Cancel`: columns 0 to 4, and 7 to 15.
                    if column < 5 && finish() {
                        return true;
                    }
                    if (7..16).contains(&column) {
                        return false;
                    }
                } else if row >= FIRST && row < FIRST + count && go(row - FIRST) {
                    step(true);
                }
            }
            Input::Key(k) => {
                let now = NOW.get();
                if let Some(field) = nth(now) {
                    let kind = field.kind();
                    if !field.switch() && line::key(k, |c| letter(kind, c)) {
                        draw(now, true);
                        continue;
                    }
                }
                let last = now + 1 == count;
                match k {
                    key::STOP | key::F3 => return false,
                    key::F1 => {
                        if finish() {
                            return true;
                        }
                    }
                    key::SPACE | key::RIGHT | b'/' => step(true),
                    key::LEFT => step(false),
                    key::RETURN if last => {
                        if finish() {
                            return true;
                        }
                    }
                    key::RETURN | key::DOWN => _ = go(if last { 0 } else { now + 1 }),
                    key::UP => _ = go(if now == 0 { count - 1 } else { now - 1 }),
                    _ => {}
                }
            }
        }
    }
}

/// Changes a `bool` or a choice, if the cursor is at one.
fn step(forward: bool) {
    let now = NOW.get();
    if let Some(field) = nth(now) {
        if field.switch() {
            field.step(forward);
            draw(now, true);
        }
    }
}

fn enter(n: u8) {
    NOW.set(n);
    if let Some(field) = nth(n) {
        if !field.switch() {
            field.load();
        }
    }
    draw(n, true);
}

/// Goes to another field. `false`: it stays, because what was typed isn't right.
#[inline(never)]
fn go(n: u8) -> bool {
    if !store() {
        return false;
    }
    draw(NOW.get(), false);
    enter(n);
    true
}

/// Takes over the text of this field, or says what is wrong with it.
#[inline(never)]
fn store() -> bool {
    let wrong = match nth(NOW.get()) {
        Some(field) if !field.switch() => field.store(),
        _ => None,
    };
    say(wrong.unwrap_or("").as_bytes(), true);
    wrong.is_none()
}

/// Is everything right? Otherwise the cursor goes to the first field that isn't.
#[inline(never)]
fn finish() -> bool {
    if !store() {
        return false;
    }
    for n in 0..COUNT.get() {
        if let Some(field) = nth(n) {
            if !field.allowed() {
                let text = field.message;
                go(n);
                say(text.as_bytes(), true);
                return false;
            }
        }
    }
    true
}
