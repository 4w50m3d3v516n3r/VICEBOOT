//! Lists of records in the window: [`Desk::browse`].
//!
//! The picture itself keeps the rows. In memory there are only their `Id`s and two places in the list, at the top row and at
//! the bottom one: so going further reads one new record, and the rows that are there already move.

use c64_data::{Database, Error, Field as Value, Id, List, Table};

use crate::Desk;
use crate::desk::{LEFT, TITLE, TOP, WIDE};
use crate::input::{self, Input, code};
use crate::line::{self, LONGEST};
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
/// ```ignore
/// # data::table! { struct Item in "items" { #[index] name: Text<24>, price: Money, } }
/// fn row(item: &Item, row: &mut ui::Row) {
///     row.text(0, &item.name);
///     row.value(200, &item.price);
/// }
/// ```
pub struct Row(());

impl Row {
    /// Text, `x` dots from the left of the row (0 to 279). What doesn't fit is left out.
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

    /// A value, as a form shows it: a number, an amount of money, a day.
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
    /// to the entry, and the record of the dark row (`None`: the list is empty).
    ///
    /// The window shows each record as soon as it is read: a 1541 needs nearly a second for each. Meanwhile people can already
    /// press keys. The cursor keys up and down move the dark row, and further on, the list moves and one more record is read.
    /// A click chooses a row. The menus work as with [`choose`](Desk::choose), but cursor down is for the list: a menu opens
    /// with RETURN or `←`, or with the entry's key at once.
    ///
    /// `show` writes what people see of a record into its [`Row`]. 14 rows fit.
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
    pub fn browse<T: Table, A: Copy>(
        &mut self,
        title: &str,
        database: &mut Database,
        list: List<T>,
        menus: &[Menu<A>],
        show: impl FnMut(&T, &mut Row),
    ) -> Result<(A, Option<Id<T>>), Error> {
        self.window(title);
        menu::use_menus(menus);
        menu::bar();
        let mut records = Records { database, top: list.clone(), bottom: list, ids: [const { None }; ROWS as usize], new: None, error: None, show };
        let (chosen, row) = run(&mut records);
        if let Some(e) = records.error {
            return Err(e);
        }
        let id = records.ids.get(row as usize).copied().flatten();
        Ok((menu::action(menus, chosen), id))
    }
}

/// The records of a list, for the code below that exists only once for all tables. After an error, nothing happens any more:
/// `run` ends, and `browse` gives the error.
trait Source {
    /// Moves the bottom or the top one record on or back. `draw`: the record goes into the strip, its `Id` is kept for `keep`.
    /// `false`: there is none, and it stays where it was.
    fn step(&mut self, bottom: bool, forward: bool, draw: bool) -> bool;
    /// The top is where the bottom is: after the first record.
    fn top_is_bottom(&mut self);
    /// The `Id`s move one row up or down.
    fn shift(&mut self, up: bool);
    /// The `Id` of the record that was drawn last belongs to this row.
    fn keep(&mut self, row: u8);
    fn failed(&self) -> bool;
}

struct Records<'a, 'm, T, S> {
    database: &'a mut Database<'m>,
    top: List<T>,
    bottom: List<T>,
    ids: [Option<Id<T>>; ROWS as usize],
    new: Option<Id<T>>,
    error: Option<Error>,
    show: S,
}

impl<T: Table, S: FnMut(&T, &mut Row)> Source for Records<'_, '_, T, S> {
    fn step(&mut self, bottom: bool, forward: bool, draw: bool) -> bool {
        if self.error.is_some() {
            return false;
        }
        let list = if bottom { &mut self.bottom } else { &mut self.top };
        let (got, error) = match go(list, self.database, forward) {
            Ok(Some(got)) => (Some(got), None),
            // Behind the end: back to the record it gave last.
            Ok(None) => (None, go(list, self.database, !forward).err()),
            Err(e) => (None, Some(e)),
        };
        self.error = error;
        let Some((id, record)) = got else { return false };
        if draw {
            self.new = Some(id);
            paint::clear();
            (self.show)(&record, &mut Row(()));
        }
        true
    }

    fn top_is_bottom(&mut self) {
        self.top = self.bottom.clone();
    }

    fn shift(&mut self, up: bool) {
        if up {
            self.ids.rotate_left(1);
        } else {
            self.ids.rotate_right(1);
        }
    }

    fn keep(&mut self, row: u8) {
        if let Some(slot) = self.ids.get_mut(row as usize) {
            *slot = self.new;
        }
    }

    fn failed(&self) -> bool {
        self.error.is_some()
    }
}

/// The next or the previous record of a list.
fn go<T: Table>(list: &mut List<T>, database: &mut Database, forward: bool) -> Result<Option<(Id<T>, T)>, Error> {
    if forward { list.next(database) } else { list.previous(database) }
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

/// The rows that are there, and the dark one.
struct Rows {
    count: u8,
    now: u8,
}

impl Rows {
    /// One more record at the bottom: into an empty row, or all rows move up. `None`: there is none. `Some(true)`: the rows
    /// have moved.
    #[inline(never)]
    fn more(&mut self, from: &mut dyn Source) -> Option<bool> {
        if !from.step(true, true, true) {
            return None;
        }
        // Counts and rows are at most 14, so they need no checks for overflow: each would cost 20 bytes.
        let full = self.count == ROWS;
        if full {
            from.step(false, true, false);
            paint::copy_lines(LEFT + 1, WIDE - 2, y_of(1), y_of(0), (ROWS - 1) * ROW, 0);
            from.shift(true);
        } else {
            if self.count == 0 {
                from.top_is_bottom();
            }
            self.count = self.count.wrapping_add(1);
        }
        let last = self.count.wrapping_sub(1);
        from.keep(last);
        put(last, false);
        Some(full)
    }

    /// The dark row goes to another one.
    #[inline(never)]
    fn go(&mut self, row: u8) {
        turn(self.now);
        self.now = row;
        turn(row);
    }

    fn down(&mut self, from: &mut dyn Source) {
        let next = self.now.wrapping_add(1);
        if next < self.count {
            return self.go(next);
        }
        let empty = self.count == 0;
        if let Some(moved) = self.more(from) {
            if empty {
                turn(0);
            } else {
                // The dark row has moved up with the others.
                self.now = self.now.wrapping_sub(moved as u8);
                self.go(self.count.wrapping_sub(1));
            }
        }
    }

    fn up(&mut self, from: &mut dyn Source) {
        if self.now != 0 {
            return self.go(self.now.wrapping_sub(1));
        }
        if self.count == 0 || !from.step(false, false, true) {
            return;
        }
        // All rows move down. If there is no room for the last one, it goes, and the bottom goes back with it.
        let moving = self.count.min(ROWS - 1);
        if self.count == ROWS {
            from.step(true, false, false);
        } else {
            self.count = self.count.wrapping_add(1);
        }
        paint::copy_lines(LEFT + 1, WIDE - 2, y_of(0), y_of(1), moving.wrapping_mul(ROW), 0);
        from.shift(false);
        from.keep(0);
        // The dark row is row 1 now: light again, and the new one dark.
        turn(1);
        put(0, true);
    }
}

/// Fills the window, and waits for a menu's entry. Gives it, and the dark row (`ROWS`: none).
#[inline(never)]
fn run(from: &mut dyn Source) -> ((u8, u8), u8) {
    let mut rows = Rows { count: 0, now: 0 };
    let mut end = false;
    while !from.failed() {
        // Between two records, a key comes first.
        if !end && rows.count < ROWS && !input::waiting() {
            match rows.more(from) {
                None => end = true,
                Some(_) if rows.count == 1 => turn(0),
                Some(_) => {}
            }
            continue;
        }
        let input = input::wait();
        match input {
            Input::Key(code::DOWN) => rows.down(from),
            Input::Key(code::UP) => rows.up(from),
            Input::Click(column, y) if y >= FIRST && column > LEFT && column < LEFT + WIDE - 1 => {
                let row = y.wrapping_sub(FIRST) / ROW;
                if row < rows.count && row != rows.now {
                    rows.go(row);
                }
            }
            _ => {
                if let Some(chosen) = menu::menu_input(input, false) {
                    return (chosen, if rows.count == 0 { ROWS } else { rows.now });
                }
            }
        }
    }
    ((0, 0), ROWS)
}
