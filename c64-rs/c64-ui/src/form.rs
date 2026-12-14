use core::marker::PhantomData;

use c64_data::Field as Value;
use c64_kernal::keyboard::Key;

use crate::Desk;
use crate::desk::{LEFT, TITLE, TOP, WIDE};
use crate::dialog::{BUTTON, BUTTON_HIGH, button};
use crate::input::{self, Input};
use crate::line::Line;
use crate::paint::{self, HEIGHT, TURNED};

/// A field of a [form](Desk::form): a label and one of your variables. Made by [`field`], [`checked`] and [`choice`].
///
/// ```ignore
/// let mut name = Text::<20>::default();
/// let first: ui::Field = ui::field("Name", &mut name);
/// ```
pub struct Field<'a> {
    label: &'a str,
    /// The variable, of the type that `how` is for.
    value: *mut (),
    how: How,
    /// Is this value allowed? It gets a pointer to it.
    check: Option<unsafe fn(*const ()) -> bool>,
    /// What to say if not.
    message: &'a str,
    /// For a choice.
    names: &'a [&'a str],
    of: PhantomData<&'a mut ()>,
}

/// What a form has to know about a type. So the code for editing exists only once, for all types.
#[derive(Clone, Copy)]
struct How {
    /// `c64_data::Field::KIND` and `SIZE`.
    kind: u8,
    size: u8,
    show: unsafe fn(*const (), &mut Line),
    /// Reads the text and stores the value, if it can be read and is allowed.
    parse: unsafe fn(*mut (), &str, Option<unsafe fn(*const ()) -> bool>) -> Parsed,
}

enum Parsed {
    Stored,
    /// It isn't such a value.
    Wrong,
    /// It is one, but the program doesn't want it.
    Refused,
}

/// SAFETY: `value` points to an `F`.
unsafe fn show<F: Value>(value: *const (), to: &mut Line) {
    let _ = unsafe { &*(value as *const F) }.show(to);
}

/// SAFETY: `value` points to an `F` that nobody else uses meanwhile, and `check` is for an `F`.
unsafe fn parse<F: Value>(value: *mut (), text: &str, check: Option<unsafe fn(*const ()) -> bool>) -> Parsed {
    let Some(new) = F::parse(text) else { return Parsed::Wrong };
    if let Some(check) = check {
        if !unsafe { check(&raw const new as *const ()) } {
            return Parsed::Refused;
        }
    }
    unsafe { *(value as *mut F) = new };
    Parsed::Stored
}

/// The kind of `bool`, and one for `choice` that no type has.
const BOOL: u8 = 7;
const TEXT: u8 = 8;
const DATE: u8 = 9;
const CHOICE: u8 = 255;

/// A field for a variable. Its type decides what people see and what they can type:
///
/// | The variable | The field |
/// |---|---|
/// | `Text<N>` | text with up to N letters |
/// | `u8` to `u32`, `i8` to `i32` | a whole number that fits into the type |
/// | `Money` and other `Fixed` | a number like 12.50 |
/// | `Date` | a day, like 1982-08-01, or nothing |
/// | `bool` | a box to tick |
///
/// ```ignore
/// let (mut name, mut price, mut sold) = (Text::<20>::default(), Money::new(0), false);
/// let fields = [
///     ui::field("Name", &mut name),
///     ui::field("Price", &mut price),
///     ui::field("Sold", &mut sold),
/// ];
/// ```
pub fn field<'a, F: Value>(label: &'a str, value: &'a mut F) -> Field<'a> {
    Field { label, value: value as *mut F as *mut (), how: How { kind: F::KIND, size: F::SIZE as u8, show: show::<F>, parse: parse::<F> }, check: None, message: "", names: &[], of: PhantomData }
}

/// A [`field`] that takes only some values: `allowed` looks at each new one, and if it says `false`, people read `message`
/// and can correct it.
///
/// ```ignore
/// let (mut name, mut pieces) = (Text::<20>::default(), 0u16);
/// let fields = [
///     ui::checked("Name", &mut name, |n| !n.is_empty(), "Every article needs a name."),
///     ui::checked("In stock", &mut pieces, |n| *n <= 999, "The shelf has room for 999."),
/// ];
/// ```
pub fn checked<'a, F: Value>(label: &'a str, value: &'a mut F, allowed: fn(&F) -> bool, message: &'a str) -> Field<'a> {
    // SAFETY: a function that gets the address of an `F`, either way.
    let check = unsafe { core::mem::transmute::<fn(&F) -> bool, unsafe fn(*const ()) -> bool>(allowed) };
    Field { check: Some(check), message, ..field(label, value) }
}

/// One of several names. The variable is the number of the name, counted from 0. The space bar and the cursor keys to the left
/// and right go through them, and so does a click.
///
/// ```ignore
/// let mut state = 0;
/// let fields = [ui::choice("State", &mut state, &["Ordered", "Delivered", "Paid"])];
/// ```
pub fn choice<'a>(label: &'a str, value: &'a mut u8, names: &'a [&'a str]) -> Field<'a> {
    let f = field(label, value);
    Field { how: How { kind: CHOICE, ..f.how }, names, ..f }
}

/// What somebody can type into this kind of field.
fn letters(kind: u8) -> fn(u8) -> bool {
    match kind {
        TEXT => |c| c != 0,
        1..=3 => |c| c.is_ascii_digit(),
        4..=6 | DATE => |c| c.is_ascii_digit() || c == b'-',
        _ => |c| c.is_ascii_digit() || c == b'-' || c == b'.',
    }
}

/// How many letters fit, and what to say if it can't be read.
fn about(kind: u8) -> (u8, &'static str) {
    match kind {
        1 => (3, "A number from 0 to 255, please."),
        2 => (5, "A number from 0 to 65535, please."),
        3 => (10, "A number from 0 to 4294967295, please."),
        4 => (4, "A number from -128 to 127, please."),
        5 => (6, "A number from -32768 to 32767, please."),
        6 => (11, "A number up to 2147483647, please."),
        DATE => (10, "A day like 1982-08-01, please."),
        _ => (12, "A number like 12.50, please."),
    }
}

/// The places: a field has 15 lines, with the empty ones between two. The labels are to the left of column 14.
const LABEL: u8 = LEFT + 1;
const COLUMN: u8 = 14;
const FIRST: u8 = TOP + TITLE + 3;
const ROW: u8 = 15;
/// So many fields fit, with the message and the buttons below them.
const MOST: usize = 8;
const MESSAGE: u8 = FIRST + MOST as u8 * ROW;
const BUTTONS: u8 = MESSAGE + HEIGHT + 4;
const OK: u8 = 9;
const CANCEL: u8 = 22;

static TICK: [u8; 9] = [0x01, 0x02, 0x02, 0x04, 0x84, 0x48, 0x50, 0x20, 0];

impl Field<'_> {
    fn switch(&self) -> bool {
        self.how.kind == BOOL || self.how.kind == CHOICE
    }

    /// The columns of its box.
    fn width(&self) -> u8 {
        match self.how.kind {
            BOOL => 2,
            CHOICE => 14,
            // 5 dots for a letter, on the average.
            TEXT => (self.how.size.min(34) * 5 / 8 + 2).min(LEFT + WIDE - 1 - COLUMN),
            kind => about(kind).0 * 5 / 8 + 2,
        }
    }

    /// The byte of a `bool` or a choice.
    fn byte(&self) -> u8 {
        // SAFETY: only these two kinds ask, and both are one byte.
        unsafe { *(self.value as *const u8) }
    }

    /// The other value, or the next or last name.
    fn step(&mut self, forward: bool) {
        let n = if self.how.kind == BOOL { 2 } else { self.names.len() as u8 };
        let now = self.byte();
        let next = if forward {
            if now + 1 < n { now + 1 } else { 0 }
        } else if now == 0 || now >= n {
            n.saturating_sub(1)
        } else {
            now - 1
        };
        // SAFETY: as above; a `bool` gets 0 or 1.
        unsafe { *(self.value as *mut u8) = next }
    }

    /// Its text, for a field that can be edited.
    fn line(&self) -> Line {
        let mut line = Line::new(if self.how.kind == TEXT { self.how.size } else { about(self.how.kind).0 });
        // SAFETY: `how` is for this value.
        unsafe { (self.how.show)(self.value, &mut line) };
        line.ready();
        line
    }

    /// Draws the box. `line`: the text while it is edited.
    fn show(&self, y: u8, line: Option<&Line>, chosen: bool) {
        let width = self.width();
        let dots = width as u16 * 8 - 4;
        paint::clear();
        let mut turn = if chosen { TURNED } else { 0 };
        if self.how.kind == BOOL {
            if self.byte() != 0 {
                paint::sign(4, &TICK);
            }
        } else if self.how.kind == CHOICE {
            paint::text(4, dots, self.names.get(self.byte() as usize).copied().unwrap_or("?"));
        } else if let Some(line) = line {
            let text = line.text();
            let from = paint::last_part(text, line.cursor(), dots - 6);
            // SAFETY: the text of a line is ASCII.
            let part = |a: usize, b: usize| unsafe { core::str::from_utf8_unchecked(text.as_bytes().get(a..b).unwrap_or(&[])) };
            paint::text(4, dots, part(from, text.len()));
            turn = if line.fresh() { TURNED } else { 0 };
            if !line.fresh() {
                paint::cursor(3 + paint::width(part(from, line.cursor())));
            }
        } else {
            let line = self.line();
            paint::text(4, dots, line.text());
        }
        paint::boxed(COLUMN, y, width, turn);
    }

    /// Takes over what somebody has typed. `None`: well done.
    fn store(&mut self, line: &Line) -> Option<&str> {
        if !line.changed() {
            return None;
        }
        // SAFETY: `how` and `check` are for this value, and the field has borrowed it.
        match unsafe { (self.how.parse)(self.value, line.text(), self.check) } {
            Parsed::Stored => None,
            Parsed::Wrong => Some(about(self.how.kind).1),
            Parsed::Refused => Some(self.message),
        }
    }

    /// The value as it is now, perhaps since the beginning: is it allowed?
    fn allowed(&self) -> bool {
        // SAFETY: as above.
        self.check.is_none_or(|check| unsafe { check(self.value) })
    }
}

impl Desk {
    /// A form in the window: people fill your variables. `true`: they have pressed "OK". `false`: "Cancel" or RUN/STOP.
    ///
    /// RETURN and the cursor keys up and down go from field to field, letters replace the old text, or cursor left first
    /// to change only a part. F1 is the same as "OK". With the pointer, people click at fields and buttons. What can't be
    /// right gets a message, and the cursor stays there.
    ///
    /// Up to 8 fields fit. The form needs the whole window, so draw what you want to see in it afterwards.
    ///
    /// ```ignore
    /// data::table! {
    ///     struct Item in "items" {
    ///         #[unique] number: u16,
    ///         name: Text<24>,
    ///         price: Money,
    ///     }
    /// }
    ///
    /// fn new_item(desk: &mut ui::Desk, shop: &mut Database) -> Result<(), data::Error> {
    ///     let mut item = Item::default();
    ///     let ok = desk.form("New article", &mut [
    ///         ui::field("Number", &mut item.number),
    ///         ui::checked("Name", &mut item.name, |n| !n.is_empty(), "Every article needs a name."),
    ///         ui::field("Price", &mut item.price),
    ///     ]);
    ///     if ok {
    ///         shop.add(&item)?;
    ///     }
    ///     Ok(())
    /// }
    /// ```
    ///
    /// After "Cancel", some of the variables can have new values already. So let people change a copy, as here, and use it
    /// only after `true`.
    pub fn form(&mut self, title: &str, fields: &mut [Field]) -> bool {
        assert!(!fields.is_empty() && fields.len() <= MOST, "ui: a form has room for 1 to 8 fields. Make two forms of it, one after the other");
        self.window(title);
        for (n, f) in (0..).zip(fields.iter()) {
            let y = FIRST + n * ROW;
            paint::clear();
            paint::text(4, (COLUMN - LABEL) as u16 * 8, f.label);
            paint::show(LABEL, y, COLUMN - LABEL, 2, 2, 0);
            f.show(y, None, false);
        }
        let mut form = Form { fields, now: 0, line: None };
        button(OK, BUTTONS, "OK", false);
        button(CANCEL, BUTTONS, "Cancel", false);
        form.enter(0);
        form.run()
    }
}

struct Form<'a, 'b> {
    fields: &'a mut [Field<'b>],
    /// The field with the cursor; behind the last one the two buttons.
    now: usize,
    /// Its text, if it has one.
    line: Option<Line>,
}

impl Form<'_, '_> {
    fn run(&mut self) -> bool {
        let count = self.fields.len();
        loop {
            match input::wait() {
                Input::Click(column, y) => {
                    if y >= BUTTONS && y < BUTTONS + BUTTON_HIGH {
                        if column >= CANCEL && column < CANCEL + BUTTON {
                            return false;
                        }
                        if column >= OK && column < OK + BUTTON && self.finish() {
                            return true;
                        }
                    } else if column >= LABEL && y >= FIRST {
                        let n = ((y - FIRST) / ROW) as usize;
                        if n < count && self.go(n) {
                            self.step(true);
                        }
                    }
                }
                Input::Key(key) => {
                    if let (Some(line), Some(field)) = (&mut self.line, self.fields.get(self.now)) {
                        if line.key(key, letters(field.how.kind)) {
                            self.show();
                            continue;
                        }
                    }
                    match key {
                        Key::Stop => return false,
                        Key::F(1) => {
                            if self.finish() {
                                return true;
                            }
                        }
                        Key::Return | Key::Char(' ') if self.now == count => {
                            if self.finish() {
                                return true;
                            }
                        }
                        Key::Return | Key::Char(' ') if self.now > count => return false,
                        Key::Char(' ') | Key::Right if self.now < count => self.step(true),
                        Key::Left if self.now < count => self.step(false),
                        Key::Return | Key::Down | Key::Right => _ = self.go(if self.now > count { 0 } else { self.now + 1 }),
                        Key::Up | Key::Left => _ = self.go(if self.now == 0 { count + 1 } else { self.now - 1 }),
                        _ => {}
                    }
                }
            }
        }
    }

    fn show(&self) {
        match self.fields.get(self.now) {
            Some(field) => field.show(FIRST + self.now as u8 * ROW, self.line.as_ref(), true),
            None if self.now == self.fields.len() => button(OK, BUTTONS, "OK", true),
            None => button(CANCEL, BUTTONS, "Cancel", true),
        }
    }

    /// Changes a switch, if the cursor is at one.
    fn step(&mut self, forward: bool) {
        if let Some(field) = self.fields.get_mut(self.now) {
            if field.switch() {
                field.step(forward);
                self.show();
            }
        }
    }

    fn enter(&mut self, n: usize) {
        self.now = n;
        self.line = match self.fields.get(n) {
            Some(field) if !field.switch() => Some(field.line()),
            _ => None,
        };
        self.show();
    }

    /// Goes to another field or button. `false`: it stays, because what was typed isn't right.
    fn go(&mut self, n: usize) -> bool {
        if !self.store() {
            return false;
        }
        match self.fields.get(self.now) {
            Some(field) => field.show(FIRST + self.now as u8 * ROW, None, false),
            None if self.now == self.fields.len() => button(OK, BUTTONS, "OK", false),
            None => button(CANCEL, BUTTONS, "Cancel", false),
        }
        self.enter(n);
        true
    }

    /// Takes over the text of this field, or says what is wrong with it.
    fn store(&mut self) -> bool {
        let wrong = match (&self.line, self.fields.get_mut(self.now)) {
            (Some(line), Some(field)) => field.store(line),
            _ => None,
        };
        message(wrong.unwrap_or(""));
        wrong.is_none()
    }

    /// Is everything right? Otherwise the cursor goes to the first field that isn't.
    fn finish(&mut self) -> bool {
        if !self.store() {
            return false;
        }
        for n in 0..self.fields.len() {
            if let Some(field) = self.fields.get(n) {
                if !field.allowed() {
                    let text = field.message;
                    self.go(n);
                    message(text);
                    return false;
                }
            }
        }
        true
    }
}

fn message(text: &str) {
    paint::clear();
    paint::text(4, (WIDE - 2) as u16 * 8, text);
    paint::show(LABEL, MESSAGE, WIDE - 2, 1, 1, 0);
}
