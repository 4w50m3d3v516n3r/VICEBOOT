use core::marker::PhantomData;

use c64_data::Field as Value;

use crate::Desk;
use crate::desk::{LEFT, TITLE, TOP, WIDE};
use crate::dialog::{BUTTON, BUTTON_HIGH, button};
use crate::input::{self, Input, code};
use crate::line;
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
    how: &'static How,
    /// Is this value allowed? It gets a pointer to it.
    check: Option<unsafe fn(*const ()) -> bool>,
    /// What to say if not.
    message: &'a str,
    /// For a choice.
    names: &'a [&'a str],
    of: PhantomData<&'a mut ()>,
}

/// What a form has to know about a type. So the code for editing exists only once, for all types.
struct How {
    /// `c64_data::Field::KIND` and `SIZE`.
    kind: u8,
    size: u8,
    show: unsafe fn(*const ()),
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

/// One for each type, in the program and not on the stack: a field only has its address.
struct Of<F>(F);

impl<F: Value> Of<F> {
    const HOW: &'static How = &How { kind: F::KIND, size: F::SIZE as u8, show: show::<F>, parse: parse::<F> };
}

static NAMES: How = How { kind: CHOICE, size: 1, show: show::<u8>, parse: parse::<u8> };

/// SAFETY: `value` points to an `F`.
unsafe fn show<F: Value>(value: *const ()) {
    let _ = unsafe { &*(value as *const F) }.show(&mut line::Old);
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
    Field { label, value: value as *mut F as *mut (), how: Of::<F>::HOW, check: None, message: "", names: &[], of: PhantomData }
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
    let mut f = field(label, value);
    f.check = Some(check);
    f.message = message;
    f
}

/// One of several names. The variable is the number of the name, counted from 0. The space bar and the cursor keys to the left
/// and right go through them, and so does a click.
///
/// ```ignore
/// let mut state = 0;
/// let fields = [ui::choice("State", &mut state, &["Ordered", "Delivered", "Paid"])];
/// ```
pub fn choice<'a>(label: &'a str, value: &'a mut u8, names: &'a [&'a str]) -> Field<'a> {
    let mut f = field(label, value);
    f.how = &NAMES;
    f.names = names;
    f
}

/// Can somebody type this character into this kind of field?
fn letter(kind: u8, c: u8) -> bool {
    match c {
        b'0'..=b'9' => true,
        b'-' => kind < 1 || kind > 3,
        b'.' => kind == TEXT || kind < 1 || kind > DATE,
        _ => kind == TEXT,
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

    /// Its text into the line, for a field that can be edited.
    fn load(&self) {
        line::begin(if self.how.kind == TEXT { self.how.size } else { about(self.how.kind).0 });
        // SAFETY: `how` is for this value.
        unsafe { (self.how.show)(self.value) };
        line::ready();
    }

    /// Draws the box. `now`: the cursor is here, and what is edited is in the line. Otherwise the line is used for the value.
    #[inline(never)]
    fn show(&self, y: u8, now: bool) {
        let width = self.width();
        let dots = width as u16 * 8 - 4;
        let mut turn = if now { TURNED } else { 0 };
        paint::clear();
        if self.how.kind == BOOL {
            if self.byte() != 0 {
                paint::sign(4, &TICK);
            }
        } else {
            let mut text = if self.how.kind == CHOICE {
                self.names.get(self.byte() as usize).copied().unwrap_or("?").as_bytes()
            } else {
                if !now {
                    self.load();
                }
                line::text().as_bytes()
            };
            if now && !self.switch() && !line::fresh() {
                // So much that the cursor is in the box. The line has ASCII only, so bytes are letters.
                turn = 0;
                let before = text.get(..line::cursor() as usize).unwrap_or(text);
                let from = paint::last_part(before, dots - 6);
                paint::cursor(3 + paint::width(before.get(from..).unwrap_or(&[])));
                text = text.get(from..).unwrap_or(&[]);
            }
            paint::text(4, dots, text);
        }
        paint::boxed(COLUMN, y, width, turn);
    }

    /// Takes over what somebody has typed. `None`: well done.
    fn store(&mut self) -> Option<&str> {
        if !line::changed() {
            return None;
        }
        // SAFETY: `how` and `check` are for this value, and the field has borrowed it.
        match unsafe { (self.how.parse)(self.value, line::text(), self.check) } {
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
            let y = line_of(n);
            paint::clear();
            paint::text(4, (COLUMN - LABEL) as u16 * 8, f.label.as_bytes());
            paint::show(LABEL, y, COLUMN - LABEL, 2, 2, 0);
            f.show(y, false);
        }
        let count = fields.len() as u8;
        let mut form = Form { fields, count, now: 0 };
        for n in [count, count + 1] {
            form.show(n, false);
        }
        form.enter(0);
        form.run()
    }
}

fn line_of(field: u8) -> u8 {
    FIRST + field * ROW
}

struct Form<'a, 'b> {
    fields: &'a mut [Field<'b>],
    count: u8,
    /// The field with the cursor; behind the last one the two buttons, "OK" and "Cancel".
    now: u8,
}

impl Form<'_, '_> {
    fn run(&mut self) -> bool {
        let count = self.count;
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
                        let n = (y - FIRST) / ROW;
                        if n < count && self.go(n) {
                            self.step(true);
                        }
                    }
                }
                Input::Key(key) => {
                    if let Some(field) = self.fields.get(self.now as usize) {
                        let kind = field.how.kind;
                        if !field.switch() && line::key(key, |c| letter(kind, c)) {
                            self.show(self.now, true);
                            continue;
                        }
                    }
                    let (now, field) = (self.now, self.now < count);
                    match key {
                        code::STOP => return false,
                        code::SPACE | code::RIGHT if field => self.step(true),
                        code::LEFT if field => self.step(false),
                        code::RETURN | code::SPACE if now > count => return false,
                        code::RETURN | code::SPACE | code::F1 if !field || key == code::F1 => {
                            if self.finish() {
                                return true;
                            }
                        }
                        code::RETURN | code::DOWN | code::RIGHT => _ = self.go(if now > count { 0 } else { now + 1 }),
                        code::UP | code::LEFT => _ = self.go(if now == 0 { count + 1 } else { now - 1 }),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Draws a field or button.
    #[inline(never)]
    fn show(&self, n: u8, now: bool) {
        match self.fields.get(n as usize) {
            Some(field) => field.show(line_of(n), now),
            None if n == self.count => button(OK, BUTTONS, "OK", now),
            None => button(CANCEL, BUTTONS, "Cancel", now),
        }
    }

    /// Changes a switch, if the cursor is at one.
    fn step(&mut self, forward: bool) {
        if let Some(field) = self.fields.get_mut(self.now as usize) {
            if field.switch() {
                field.step(forward);
                self.show(self.now, true);
            }
        }
    }

    fn enter(&mut self, n: u8) {
        self.now = n;
        if let Some(field) = self.fields.get(n as usize) {
            if !field.switch() {
                field.load();
            }
        }
        self.show(n, true);
    }

    /// Goes to another field or button. `false`: it stays, because what was typed isn't right.
    #[inline(never)]
    fn go(&mut self, n: u8) -> bool {
        if !self.store() {
            return false;
        }
        self.show(self.now, false);
        self.enter(n);
        true
    }

    /// Takes over the text of this field, or says what is wrong with it.
    #[inline(never)]
    fn store(&mut self) -> bool {
        let wrong = match self.fields.get_mut(self.now as usize) {
            Some(field) if !field.switch() => field.store(),
            _ => None,
        };
        message(wrong.unwrap_or(""));
        wrong.is_none()
    }

    /// Is everything right? Otherwise the cursor goes to the first field that isn't.
    #[inline(never)]
    fn finish(&mut self) -> bool {
        if !self.store() {
            return false;
        }
        for n in 0..self.count {
            if let Some(field) = self.fields.get(n as usize) {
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

#[inline(never)]
fn message(text: &str) {
    paint::clear();
    paint::text(4, (WIDE - 2) as u16 * 8, text.as_bytes());
    paint::show(LABEL, MESSAGE, WIDE - 2, 1, 1, 0);
}
