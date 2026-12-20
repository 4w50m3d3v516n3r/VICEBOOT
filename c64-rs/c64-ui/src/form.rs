use core::cell::Cell;
use core::marker::PhantomData;

use c64_data::Field as Value;

use crate::Desk;
use crate::desk::{LEFT, TITLE, TOP, WIDE};
use crate::dialog::{BUTTON, BUTTON_HIGH, button};
use crate::input::{self, Input, code};
use crate::line::{self, Byte, Shared, byte};
use crate::paint::{self, HEIGHT, TURNED};

/// A field of a [form](Desk::form): a label and one of your variables. Made by [`field`], [`checked`] and [`choice`].
///
/// ```ignore
/// let mut name = Text::<20>::default();
/// let first: ui::Field = ui::field("Name", &mut name);
/// ```
///
/// It borrows the variable until the form is done; the form writes into it directly. The label stands to the left of
/// the field's box, in 12 columns: a longer one is cut off.
pub struct Field<'a> {
    pub(crate) label: &'a str,
    /// The variable, of the type that `how` is for.
    value: *mut (),
    how: &'static How,
    /// Is this value allowed? It gets a pointer to it.
    check: Option<unsafe fn(*const ()) -> bool>,
    /// What to say if not.
    pub(crate) message: &'a str,
    /// For a choice.
    pub(crate) names: &'a [&'a str],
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
pub(crate) unsafe fn show<F: Value>(value: *const ()) {
    let _ = unsafe { &*(value as *const F) }.show(&mut line::Old);
}

/// SAFETY: `value` points to an `F` that nobody else uses meanwhile, and `check` is for an `F`.
unsafe fn parse<F: Value>(value: *mut (), text: &str, check: Option<unsafe fn(*const ()) -> bool>) -> Parsed {
    let Some(new) = F::parse(text) else { return Parsed::Wrong };
    if size_of::<F>() > 255 || core::mem::needs_drop::<F>() {
        if let Some(check) = check {
            if !unsafe { check(&raw const new as *const ()) } {
                return Parsed::Refused;
            }
        }
        unsafe { *(value as *mut F) = new };
        return Parsed::Stored;
    }
    // SAFETY: as above; the bytes of `new` go to `value` (whose old value needs no drop), and `new` is forgotten.
    let parsed = unsafe { take(&raw const new as *const u8, value as *mut u8, size_of::<F>() as u8, check) };
    core::mem::forget(new);
    parsed
}

/// The part of `parse` that exists only once, for all types without `Drop`: is the new value allowed? Then its bytes go to
/// the variable.
///
/// SAFETY: `new` and `value` have `size` bytes, and `check` is for their type.
#[inline(never)]
unsafe fn take(new: *const u8, value: *mut u8, size: u8, check: Option<unsafe fn(*const ()) -> bool>) -> Parsed {
    if let Some(check) = check {
        if !unsafe { check(new as *const ()) } {
            return Parsed::Refused;
        }
    }
    unsafe { core::ptr::copy_nonoverlapping(new, value, size as usize) };
    Parsed::Stored
}

/// The kind of `bool`, and one for `choice` that no type has.
pub(crate) const BOOL: u8 = 7;
pub(crate) const TEXT: u8 = 8;
const DATE: u8 = 9;
pub(crate) const CHOICE: u8 = 255;

/// A field for a variable. Its type decides what people see and what they can type:
///
/// | The variable | The field |
/// |---|---|
/// | `Text<N>` | text with up to N letters, at most 80 |
/// | `u8` to `u32`, `i8` to `i32` | a whole number that fits into the type: digits, and `-` for `i8` to `i32` |
/// | `Money` and other `Fixed` | a number like 12.50 |
/// | `Date` | a day, like 1982-08-01, or nothing |
/// | `bool` | a box to tick, with the space bar or a click |
/// | a type of your own ([`c64_data::Field`]) | digits, `-` and `.`, up to 12; read with its `parse` |
///
/// Keys that the field can't use are ignored: no letters in a number. The form shows the value with the type's
/// [`show`](c64_data::Field::show), and reads what was typed with its [`parse`](c64_data::Field::parse) when people
/// leave the field; if that gives `None`, a message says what is expected ("A number from 0 to 255, please.") and the
/// cursor stays.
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
    made(label, value as *mut F as *mut (), Of::<F>::HOW)
}

/// The part of `field` that exists only once: a program has many fields, and a `Field` built in place costs 80 bytes.
#[inline(never)]
fn made<'a>(label: &'a str, value: *mut (), how: &'static How) -> Field<'a> {
    Field { label, value, how, check: None, message: "", names: &[], of: PhantomData }
}

/// A [`field`] that takes only some values: `allowed` looks at each new one, and if it says `false`, people read `message`
/// and can correct it.
///
/// `allowed` is asked when people leave a field they have typed into, and for every field when they press "OK": so a
/// value that was wrong from the beginning (an empty name) is caught too, and "OK" brings the cursor to it. It is a
/// `fn`, or a closure that uses nothing from around it.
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
    with_check(field(label, value), check, message)
}

#[inline(never)]
fn with_check<'a>(mut f: Field<'a>, check: unsafe fn(*const ()) -> bool, message: &'a str) -> Field<'a> {
    f.check = Some(check);
    f.message = message;
    f
}

/// One of several names. The variable is the number of the name, counted from 0. The space bar and the cursor keys to the left
/// and right go through them, and so does a click. After the last name comes the first one again.
///
/// The box is 14 columns wide; a longer name is cut off. A number without a name shows `?`; stepping on from it
/// goes to the first name.
///
/// Panics if there are more than 256 names: the variable is a `u8`.
///
/// ```ignore
/// let mut state = 0;
/// let fields = [ui::choice("State", &mut state, &["Ordered", "Delivered", "Paid"])];
/// ```
pub fn choice<'a>(label: &'a str, value: &'a mut u8, names: &'a [&'a str]) -> Field<'a> {
    assert!(names.len() <= 256, "ui::choice: at most 256 names, the variable is a u8");
    let mut f = made(label, value as *mut u8 as *mut (), &NAMES);
    f.names = names;
    f
}

/// Can somebody type this character into this kind of field?
pub(crate) fn letter(kind: u8, c: u8) -> bool {
    match c {
        b'0'..=b'9' => true,
        b'-' => kind < 1 || kind > 3,
        b'.' => kind == TEXT || kind < 1 || kind > DATE,
        _ => kind == TEXT,
    }
}

/// How many letters fit, and what to say if it can't be read.
pub(crate) fn about(kind: u8) -> (u8, &'static str) {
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
    /// Its kind (`BOOL`, `TEXT`, `CHOICE`, or that of a number) and the most characters of a text.
    pub(crate) fn kind(&self) -> u8 {
        self.how.kind
    }

    pub(crate) fn size(&self) -> u8 {
        self.how.size
    }

    pub(crate) fn switch(&self) -> bool {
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
    pub(crate) fn byte(&self) -> u8 {
        // SAFETY: only these two kinds ask, and both are one byte.
        unsafe { *(self.value as *const u8) }
    }

    /// The other value, or the next or last name.
    pub(crate) fn step(&mut self, forward: bool) {
        // In u16: a variable can hold 255, and there can be 256 names (`choice` allows no more).
        let n = if self.how.kind == BOOL { 2 } else { self.names.len() as u16 };
        let now = self.byte() as u16;
        let next = if forward {
            if now + 1 < n { now + 1 } else { 0 }
        } else if now == 0 || now >= n {
            n.saturating_sub(1)
        } else {
            now - 1
        };
        // SAFETY: as above; a `bool` gets 0 or 1.
        unsafe { *(self.value as *mut u8) = next as u8 }
    }

    /// Its text into the line, for a field that can be edited.
    pub(crate) fn load(&self) {
        line::begin(if self.how.kind == TEXT { self.how.size } else { about(self.how.kind).0 });
        // SAFETY: `how` is for this value.
        unsafe { (self.how.show)(self.value) };
        line::ready();
    }

    /// Draws the box. `now`: the cursor is here, and what is edited is in the line. Otherwise the line is used for the value.
    #[inline(never)]
    fn show(&self, y: u8, now: bool) {
        let kind = self.how.kind;
        let width = self.width();
        let dots = width as u16 * 8 - 4;
        let mut turn = if now { TURNED } else { 0 };
        paint::clear();
        if kind == BOOL {
            if self.byte() != 0 {
                paint::sign(4, &TICK);
            }
        } else if kind == CHOICE {
            paint::text(4, dots, self.names.get(self.byte() as usize).copied().unwrap_or("?").as_bytes());
        } else {
            if !now {
                self.load();
            }
            // While somebody types: so much that the cursor is in the box.
            let typing = now && !line::fresh();
            if typing {
                turn = 0;
            }
            line::show(dots, typing);
        }
        paint::boxed(COLUMN, y, width, turn);
    }

    /// Takes over what somebody has typed. `None`: well done.
    pub(crate) fn store(&mut self) -> Option<&str> {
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
    pub(crate) fn allowed(&self) -> bool {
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
    /// The form draws the window with this title, a row for each field (label on the left, box on the right), a line
    /// for messages, and the buttons. The cursor begins in the first field. It waits until people are done; meanwhile
    /// only the form runs.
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
    ///
    /// Panics if `fields` is empty or has more than 8. For more, make two forms, one after the other.
    ///
    /// See also [`field`], [`checked`] and [`choice`] for the kinds of fields.
    pub fn form(&mut self, title: &str, fields: &mut [Field]) -> bool {
        assert!(!fields.is_empty() && fields.len() <= MOST, "ui: a form has room for 1 to 8 fields. Make two forms of it, one after the other");
        self.window(title);
        FIELDS.set(fields.as_mut_ptr().cast());
        COUNT.set(fields.len() as u8);
        run()
    }
}

fn line_of(field: u8) -> u8 {
    FIRST + field * ROW
}

// The form that is shown: only one at a time, at fixed places, which the 6502 reaches with short instructions.
static FIELDS: Shared<Cell<*mut Field<'static>>> = Shared(Cell::new(core::ptr::null_mut()));
static COUNT: Byte = byte();
/// The field with the cursor; behind the last one the two buttons, "OK" and "Cancel".
static NOW: Byte = byte();

/// A field of the form, if there is one with this number.
fn nth(n: u8) -> Option<&'static mut Field<'static>> {
    // SAFETY: `Desk::form` has borrowed the fields until `run` ends, and only the functions below use them meanwhile, one
    // after the other.
    (n < COUNT.get()).then(|| unsafe { &mut *FIELDS.get().add(n as usize) })
}

#[inline(never)]
fn run() -> bool {
    let count = COUNT.get();
    for n in 0..count {
        if let Some(f) = nth(n) {
            let y = line_of(n);
            paint::clear();
            paint::text(4, (COLUMN - LABEL) as u16 * 8, f.label.as_bytes());
            paint::show(LABEL, y, COLUMN - LABEL, 2, 2, 0);
            f.show(y, false);
        }
    }
    draw(count, false);
    draw(count + 1, false);
    enter(0);
    loop {
        match input::wait() {
            Input::Click(column, y) => {
                if y >= BUTTONS && y < BUTTONS + BUTTON_HIGH {
                    if column >= CANCEL && column < CANCEL + BUTTON {
                        return false;
                    }
                    if column >= OK && column < OK + BUTTON && finish() {
                        return true;
                    }
                } else if column >= LABEL && y >= FIRST {
                    let n = (y - FIRST) / ROW;
                    if n < count && go(n) {
                        step(true);
                    }
                }
            }
            Input::Key(key) => {
                let now = NOW.get();
                if let Some(field) = nth(now) {
                    let kind = field.how.kind;
                    if !field.switch() && line::key(key, |c| letter(kind, c)) {
                        draw(now, true);
                        continue;
                    }
                }
                let field = now < count;
                match key {
                    code::STOP => return false,
                    code::SPACE | code::RIGHT if field => step(true),
                    code::LEFT if field => step(false),
                    code::RETURN | code::SPACE if now > count => return false,
                    code::RETURN | code::SPACE | code::F1 if !field || key == code::F1 => {
                        if finish() {
                            return true;
                        }
                    }
                    code::RETURN | code::DOWN | code::RIGHT => _ = go(if now > count { 0 } else { now + 1 }),
                    code::UP | code::LEFT => _ = go(if now == 0 { count + 1 } else { now - 1 }),
                    _ => {}
                }
            }
        }
    }
}

/// Draws a field or button.
#[inline(never)]
fn draw(n: u8, now: bool) {
    match nth(n) {
        Some(field) => field.show(line_of(n), now),
        None if n == COUNT.get() => button(OK, BUTTONS, "OK", now),
        None => button(CANCEL, BUTTONS, "Cancel", now),
    }
}

/// Changes a switch, if the cursor is at one.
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

/// Goes to another field or button. `false`: it stays, because what was typed isn't right.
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
    message(wrong.unwrap_or(""));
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
                message(text);
                return false;
            }
        }
    }
    true
}

#[inline(never)]
fn message(text: &str) {
    paint::clear();
    paint::text(4, (WIDE - 2) as u16 * 8, text.as_bytes());
    paint::show(LABEL, MESSAGE, WIDE - 2, 1, 1, 0);
}
