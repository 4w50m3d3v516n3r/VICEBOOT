//! Lists of records in the window: [`Desk::browse`].
//!
//! The picture itself keeps the rows. In memory there are only their `Id`s and two places in the list, at the top row and at
//! the bottom one: so going further reads one new record, and the rows that are there already move.

use core::cell::Cell;

use c64_data::{Database, Error, Field as Value, Id, List, Table, Untyped};

use crate::Desk;
use crate::desk::{LEFT, TITLE, TOP, WIDE};
use crate::input::{self, Input, code};
use crate::line::{self, Byte, LONGEST, Shared, byte};
use crate::menu::{self, Menu};
use crate::paint::{self, HEIGHT, TURNED};

/// The rows of the window: 14 of 11 lines, as for [`Desk::text`].
const ROWS: u8 = 14;
const ROW: u8 = 11;
const FIRST: u8 = TOP + TITLE;
/// Text in a row may reach this many dots.
const DOTS: u16 = (WIDE - 2) as u16 * 8;

/// A row of [`Desk::browse`]: here your program writes what people see of a record.
///
/// You don't make one: `browse` gives it to your function, once for each record it reads, and draws the row when the
/// function returns. A row has room for 280 dots; put the columns at fixed places with `x`, so that they line up.
///
/// ```ignore
/// # data::table! { struct Item in "items" { #[index] name: Text<24>, price: Money, } }
/// fn row(item: &Item, row: &mut ui::Row) {
///     row.text(0, &item.name);
///     row.value(200, &item.price);
/// }
/// ```
pub struct Row(());

impl Row {
    /// Text, `x` dots from the left of the row (0 to 279). What doesn't fit is left out: a letter that would go beyond
    /// the row, and all behind it. Texts can be written one after the other into the same row.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
    /// fn row(friend: &Friend, row: &mut ui::Row) {
    ///     row.text(0, &friend.name);
    ///     row.text(160, &friend.town);
    /// }
    /// ```
    pub fn text(&mut self, x: u16, text: &str) {
        paint::text(x.saturating_add(4), DOTS, text.as_bytes());
    }

    /// A value, as a form shows it: a number, an amount of money, a day. It is written with the type's
    /// [`show`](c64_data::Field::show) and begins `x` dots from the left, as with [`text`](Row::text); up to 80
    /// characters of it.
    ///
    /// ```ignore
    /// # data::table! { struct Item in "items" { #[index] name: Text<24>, pieces: u16, price: Money, } }
    /// fn row(item: &Item, row: &mut ui::Row) {
    ///     row.text(0, &item.name);
    ///     row.value(180, &item.pieces);
    ///     row.value(220, &item.price);
    /// }
    /// ```
    pub fn value<F: Value>(&mut self, x: u16, value: &F) {
        line::begin(LONGEST as u8);
        let _ = value.show(&mut line::Old);
        self.text(x, line::text());
    }
}

impl Desk {
    /// Shows a list of records in the window, and waits until somebody chooses something from the menus. Gives what belongs
    /// to the entry, and the [`Id`] of the record in the dark row (`None`: the list is empty).
    ///
    /// The window shows each record as soon as it is read: a 1541 needs nearly a second for each. Meanwhile people can already
    /// press keys. The cursor keys up and down move the dark row, and further on, the list moves and one more record is read.
    /// A click chooses a row. The menus work as with [`choose`](Desk::choose), but cursor down is for the list: a menu opens
    /// with RETURN or `←`, or with the entry's key at once.
    ///
    /// `show` writes what people see of a record into its [`Row`]. 14 rows fit.
    ///
    /// **How it works:** the picture itself keeps the rows. In memory there are only their [`Id`]s and two places in
    /// the list, at the top row and at the bottom one: so going further reads one new record, and the rows that are there
    /// move up or down. It ends when people choose an entry of a menu; then you do what it says, and call `browse` again
    /// with a new list, which shows the changes.
    ///
    /// `Err`: the database had a problem while reading; the list stops at once and gives it.
    ///
    /// Panics if an action of the menus has more than about 250 bytes; take a number or an `enum`.
    ///
    /// ```ignore
    /// data::table! {
    ///     struct Item in "items" {
    ///         #[index] name: Text<24>,
    ///         price: Money,
    ///     }
    /// }
    ///
    /// #[derive(Clone, Copy)]
    /// enum Action { Change, Delete, End }
    ///
    /// const MENUS: &[ui::Menu<Action>] = &[ui::Menu::new("Stock", &[
    ///     ui::Entry::new("Change ...", Key::F(1), Action::Change),
    ///     ui::Entry::new("Delete", Key::F(5), Action::Delete),
    ///     ui::Entry::new("End", Key::F(7), Action::End),
    /// ])];
    ///
    /// fn stock(desk: &mut ui::Desk, shop: &mut Database) -> Result<(), data::Error> {
    ///     loop {
    ///         let list = shop.all(Item::name);
    ///         let (action, item) = desk.browse("Articles", shop, list, MENUS, |item, row| {
    ///             row.text(0, &item.name);
    ///             row.value(220, &item.price);
    ///         })?;
    ///         match (action, item) {
    ///             (Action::Delete, Some(id)) => {
    ///                 shop.remove(id)?;
    ///             }
    ///             (Action::End, _) => return Ok(()),
    ///             _ => {}
    ///         }
    ///     }
    /// }
    /// ```
    pub fn browse<T: Table, A: Copy, S: FnMut(&T, &mut Row)>(
        &mut self,
        title: &str,
        _database: &mut Database,
        list: List<T>,
        menus: &[Menu<A>],
        mut show: S,
    ) -> Result<(A, Option<Id<T>>), Error> {
        self.window(title);
        menu::use_menus(menus);
        // The only part for each table: the rest exists once, and keeps what it needs at fixed places.
        start(list.untyped(), draw::<T, S>, &raw mut show as *mut ());
        let chosen = run();
        if let Some(e) = ERROR.get() {
            return Err(e);
        }
        Ok((menu::action(menus, chosen), chosen_id().map(Id::cast::<T>)))
    }
}

/// Loads the record of the last step and lets the program write it into the row.
///
/// SAFETY: `show` points to an `S`, and `browse` hasn't ended yet.
unsafe fn draw<T: Table, S: FnMut(&T, &mut Row)>(show: *mut ()) {
    unsafe { (*(show as *mut S))(&T::load(), &mut Row(())) }
}

// The list that is shown. There is only one at a time, and the 6502 reaches fixed places with short instructions.
static AT_TOP: Shared<Cell<Option<Untyped>>> = Shared(Cell::new(None));
static AT_BOTTOM: Shared<Cell<Option<Untyped>>> = Shared(Cell::new(None));
/// The `Id`s of the rows.
static IDS: Shared<[Cell<Option<Id<()>>>; ROWS as usize]> = Shared([const { Cell::new(None) }; ROWS as usize]);
/// Of the record that was drawn last.
static NEW: Shared<Cell<Option<Id<()>>>> = Shared(Cell::new(None));
/// After an error, nothing happens any more: `run` ends, and `browse` gives it.
static ERROR: Shared<Cell<Option<Error>>> = Shared(Cell::new(None));
static DRAW: Shared<Cell<Option<unsafe fn(*mut ())>>> = Shared(Cell::new(None));
static SHOW: Shared<Cell<*mut ()>> = Shared(Cell::new(core::ptr::null_mut()));
/// The rows that are there, and the dark one.
static COUNT: Byte = byte();
static NOW: Byte = byte();

#[inline(never)]
fn start(list: Untyped, draw: unsafe fn(*mut ()), show: *mut ()) {
    menu::bar();
    AT_TOP.set(Some(list));
    AT_BOTTOM.set(Some(list));
    for id in IDS.iter() {
        id.set(None);
    }
    ERROR.set(None);
    DRAW.set(Some(draw));
    SHOW.set(show);
    COUNT.set(0);
    NOW.set(0);
}

/// The `Id` of the dark row.
#[inline(never)]
fn chosen_id() -> Option<Id<()>> {
    if COUNT.get() == 0 { None } else { IDS.get(NOW.get() as usize).and_then(Cell::get) }
}

/// Moves the bottom or the top one record on or back. `draw`: the record goes into the strip, its `Id` is kept for `keep`.
/// `false`: there is none, and it stays where it was.
#[inline(never)]
fn step(bottom: bool, forward: bool, draw: bool) -> bool {
    if ERROR.get().is_some() {
        return false;
    }
    let place = if bottom { &AT_BOTTOM } else { &AT_TOP };
    // SAFETY: only `start`, `more` and this function use the two places, one after the other, and none keeps a reference.
    let Some(list) = (unsafe { &mut *place.as_ptr() }) else { return false };
    let (found, error) = match list.go(forward) {
        Ok(found) => (found, None),
        Err(e) => (false, Some(e)),
    };
    // Behind the end: back to the record it gave last.
    let error = if found || error.is_some() { error } else { list.go(!forward).err() };
    ERROR.set(error);
    if found && draw {
        NEW.set(Some(Id::last()));
        paint::clear();
        if let Some(draw) = DRAW.get() {
            // SAFETY: `start` got both from `browse`, which is still running.
            unsafe { draw(SHOW.get()) };
        }
    }
    found
}

/// The `Id`s move one row up or down.
fn shift(up: bool) {
    // SAFETY: `Cell` has the layout of what is in it, and nobody else uses the `Id`s meanwhile.
    let ids = unsafe { &mut *(IDS.as_ptr() as *mut [Option<Id<()>>; ROWS as usize]) };
    // By one place, with a copy: `rotate_left`/`right` bring `core`'s rotation for any distance
    // (230 bytes with Rust 1.100).
    let last = ROWS as usize - 1;
    if up {
        let first = ids[0];
        ids.copy_within(1.., 0);
        ids[last] = first;
    } else {
        let end = ids[last];
        ids.copy_within(..last, 1);
        ids[0] = end;
    }
}

/// The `Id` of the record that was drawn last belongs to this row.
fn keep(row: u8) {
    if let Some(slot) = IDS.get(row as usize) {
        slot.set(NEW.get());
    }
}

fn y_of(row: u8) -> u8 {
    // At most 37 + 13 * 11 = 180.
    FIRST.wrapping_add(row.wrapping_mul(ROW))
}

/// The strip into a row.
#[inline(never)]
fn put(row: u8, dark: bool) {
    paint::show(LEFT + 1, y_of(row), WIDE - 2, 1, ROW - HEIGHT - 1, if dark { TURNED } else { 0 });
}

/// A row becomes dark, or light again.
#[inline(never)]
fn turn(row: u8) {
    paint::copy_lines(LEFT + 1, WIDE - 2, y_of(row), y_of(row), ROW, TURNED);
}

/// One more record at the bottom: into an empty row, or all rows move up. `None`: there is none. `Some(true)`: the rows have
/// moved.
#[inline(never)]
fn more() -> Option<bool> {
    if !step(true, true, true) {
        return None;
    }
    // Counts and rows are at most 14, so they need no checks for overflow: each would cost 20 bytes.
    let count = COUNT.get();
    let full = count == ROWS;
    if full {
        step(false, true, false);
        paint::copy_lines(LEFT + 1, WIDE - 2, y_of(1), y_of(0), (ROWS - 1) * ROW, 0);
        shift(true);
    } else {
        if count == 0 {
            AT_TOP.set(AT_BOTTOM.get());
        }
        COUNT.set(count.wrapping_add(1));
    }
    let last = COUNT.get().wrapping_sub(1);
    keep(last);
    put(last, false);
    Some(full)
}

/// The dark row goes to another one.
#[inline(never)]
fn go(row: u8) {
    turn(NOW.get());
    NOW.set(row);
    turn(row);
}

fn down() {
    let (now, count) = (NOW.get(), COUNT.get());
    let next = now.wrapping_add(1);
    if next < count {
        return go(next);
    }
    if let Some(moved) = more() {
        if count == 0 {
            turn(0);
        } else {
            // The dark row has moved up with the others.
            NOW.set(now.wrapping_sub(moved as u8));
            go(COUNT.get().wrapping_sub(1));
        }
    }
}

fn up() {
    let (now, count) = (NOW.get(), COUNT.get());
    if now != 0 {
        return go(now.wrapping_sub(1));
    }
    if count == 0 || !step(false, false, true) {
        return;
    }
    // All rows move down. If there is no room for the last one, it goes, and the bottom goes back with it.
    let moving = count.min(ROWS - 1);
    if count == ROWS {
        step(true, false, false);
    } else {
        COUNT.set(count.wrapping_add(1));
    }
    paint::copy_lines(LEFT + 1, WIDE - 2, y_of(0), y_of(1), moving.wrapping_mul(ROW), 0);
    shift(false);
    keep(0);
    // The dark row is row 1 now: light again, and the new one dark.
    turn(1);
    put(0, true);
}

/// Fills the window, and waits for a menu's entry. Gives it; the dark row stays in `NOW`.
#[inline(never)]
fn run() -> (u8, u8) {
    let mut end = false;
    while ERROR.get().is_none() {
        // Between two records, a key comes first.
        if !end && COUNT.get() < ROWS && !input::waiting() {
            match more() {
                None => end = true,
                Some(_) if COUNT.get() == 1 => turn(0),
                Some(_) => {}
            }
            continue;
        }
        let input = input::wait();
        match input {
            Input::Key(code::DOWN) => down(),
            Input::Key(code::UP) => up(),
            Input::Click(column, y) if y >= FIRST && column > LEFT && column < LEFT + WIDE - 1 => {
                let row = y.wrapping_sub(FIRST) / ROW;
                if row < COUNT.get() && row != NOW.get() {
                    go(row);
                }
            }
            _ => {
                if let Some(chosen) = menu::menu_input(input, false) {
                    return chosen;
                }
            }
        }
    }
    (0, 0)
}
