//! Lists of records in the window: [`Desk::browse`], and in the terminal's panel: [`Terminal::browse`](crate::Terminal::browse).
//!
//! How a list is drawn is a [`Look`]; the rest exists once for both, and in a program only for the look it uses. The
//! screen itself keeps the rows. In memory there are only their `Id`s and two places in the list, at the top row and at
//! the bottom one: so going further reads one new record, and the rows that are there already move.

use core::cell::Cell;

use c64_data::{Database, Error, Field as Value, Id, List, Table, Untyped};
use c64_expansion::Records;

use crate::Desk;
use crate::desk::{LEFT, TITLE, TOP, WIDE};
use crate::input::{self, Input, code};
use crate::menu::action;
use crate::line::{self, Byte, Shared, byte};
use crate::menu::{self, Menu};
use crate::paint::{self, HEIGHT, TURNED};

/// The rows of the window: 14 of 11 lines, as for [`Desk::text`].
const ROW: u8 = 11;
/// The most rows of any look: the terminal's.
const MOST_ROWS: usize = 18;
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
pub struct Row(fn(u16, &[u8]));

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
        (self.0)(x, text.as_bytes());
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
        value_at(self.0, x, value as *const F as *const (), crate::form::show::<F>);
    }
}

/// [`Row::value`], once for all types: written behind the line's text, which stays. In the terminal that is what
/// somebody types on the command line.
#[inline(never)]
fn value_at(to: fn(u16, &[u8]), x: u16, value: *const (), show: unsafe fn(*const ())) {
    line::behind_text();
    // SAFETY: `show` is that of the value's type.
    unsafe { show(value) };
    line::put_back(x, to);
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
        start(list.untyped(), draw::<T, S, DeskRows>, &raw mut show as *mut ());
        let chosen = run::<DeskRows>();
        if let Some(e) = ERROR.get() {
            return Err(e);
        }
        Ok((menu::action(menus, chosen), chosen_id().map(Id::cast::<T>)))
    }

    /// A list of [`Records`] from an REU or a GeoRAM, as [`browse`](Desk::browse) shows a database's: in the window,
    /// with the menus, until somebody chooses an entry. Gives what belongs to the entry, and the number of the record
    /// in the dark row (`None`: the list is empty).
    ///
    /// ```ignore
    /// #[derive(Clone, Copy)]
    /// struct Score {
    ///     name: [u8; 8],
    ///     points: u32,
    /// }
    ///
    /// const MENUS: &[ui::Menu<()>] = &[ui::Menu::new("Scores", &[ui::Entry::new("End", Key::F(7), ())])];
    ///
    /// fn scores(desk: &mut ui::Desk, scores: &expansion::Records<Score>) {
    ///     desk.browse_records("High scores", scores, MENUS, |score, row| {
    ///         row.text(0, core::str::from_utf8(&score.name).unwrap_or("?"));
    ///         row.value(200, &score.points);
    ///     });
    /// }
    /// ```
    ///
    /// The list can be long: thousands of rows cost the C64's memory nothing, and each new row is one copy from the
    /// expansion, not a read from a disk. Cursor keys, clicks and menus work as in [`browse`](Desk::browse).
    pub fn browse_records<T: Copy, A: Copy, S: FnMut(&T, &mut Row)>(&mut self, title: &str, records: &Records<T>, menus: &[Menu<A>], show: S) -> (A, Option<u32>) {
        self.window(title);
        menu::use_menus(menus);
        let mut shown = Shown { records, show };
        begin_records(records.len(), draw_record::<T, S, DeskRows>, &raw mut shown as *mut ());
        menu::bar();
        let chosen = run::<DeskRows>();
        let number = end_records();
        (menu::action(menus, chosen), number)
    }
}

/// How a look draws a list. Rows are counted from 0, the top one.
pub(crate) trait Look {
    /// How many rows the list has.
    const ROWS: u8;
    /// Empties the row that a record is written into.
    fn clear_row();
    /// That row onto the screen, as row `row`; `dark`: it is the chosen one.
    fn put(row: u8, dark: bool);
    /// A row becomes dark, or light again.
    fn turn(row: u8);
    /// The rows 1 to `rows - 1` move up by one.
    fn scroll_up(rows: u8);
    /// The rows 0 to `rows - 1` move down by one.
    fn scroll_down(rows: u8);
    /// The row at this place of a click.
    fn row_at(column: u8, y: u8) -> Option<u8>;
    /// What the menus make of it: `Some` is an entry.
    fn menu_input(input: Input) -> Option<(u8, u8)>;
    /// Text into the row of [`clear_row`](Look::clear_row), `x` dots from its left: [`Row::text`].
    fn write(x: u16, text: &[u8]);
}

/// The desk's window.
pub(crate) struct DeskRows;

impl Look for DeskRows {
    const ROWS: u8 = 14;

    fn clear_row() {
        paint::clear();
    }

    #[inline(never)]
    fn put(row: u8, dark: bool) {
        paint::show(LEFT + 1, y_of(row), WIDE - 2, 1, ROW - HEIGHT - 1, if dark { TURNED } else { 0 });
    }

    #[inline(never)]
    fn turn(row: u8) {
        paint::copy_lines(LEFT + 1, WIDE - 2, y_of(row), y_of(row), ROW, TURNED);
    }

    fn scroll_up(rows: u8) {
        paint::copy_lines(LEFT + 1, WIDE - 2, y_of(1), y_of(0), (rows - 1) * ROW, 0);
    }

    fn scroll_down(rows: u8) {
        paint::copy_lines(LEFT + 1, WIDE - 2, y_of(0), y_of(1), rows.wrapping_mul(ROW), 0);
    }

    fn row_at(column: u8, y: u8) -> Option<u8> {
        (y >= FIRST && column > LEFT && column < LEFT + WIDE - 1).then(|| y.wrapping_sub(FIRST) / ROW)
    }

    fn menu_input(input: Input) -> Option<(u8, u8)> {
        menu::menu_input(input, false)
    }

    fn write(x: u16, text: &[u8]) {
        paint::text(x.saturating_add(4), DOTS, text);
    }
}

/// What `browse` gives at its end.
pub(crate) fn finish<T, A: Copy>(menus: &[Menu<A>], chosen: (u8, u8)) -> Result<(A, Option<Id<T>>), Error> {
    if let Some(e) = ERROR.get() {
        return Err(e);
    }
    Ok((action(menus, chosen), chosen_id().map(Id::cast::<T>)))
}

/// Loads the record of the last step and lets the program write it into the row.
///
/// SAFETY: `show` points to an `S`, and `browse` hasn't ended yet.
pub(crate) unsafe fn draw<T: Table, S: FnMut(&T, &mut Row), L: Look>(show: *mut ()) {
    unsafe { (*(show as *mut S))(&T::load(), &mut Row(L::write)) }
}

// The list that is shown. There is only one at a time, and the 6502 reaches fixed places with short instructions.
static AT_TOP: Shared<Cell<Option<Untyped>>> = Shared(Cell::new(None));
static AT_BOTTOM: Shared<Cell<Option<Untyped>>> = Shared(Cell::new(None));
/// The `Id`s of the rows.
static IDS: Shared<[Cell<Option<Id<()>>>; MOST_ROWS]> = Shared([const { Cell::new(None) }; MOST_ROWS]);
/// Of the record that was drawn last.
static NEW: Shared<Cell<Option<Id<()>>>> = Shared(Cell::new(None));
/// After an error, nothing happens any more: `run` ends, and `browse` gives it.
static ERROR: Shared<Cell<Option<Error>>> = Shared(Cell::new(None));
static DRAW: Shared<Cell<Option<unsafe fn(*mut ())>>> = Shared(Cell::new(None));
static SHOW: Shared<Cell<*mut ()>> = Shared(Cell::new(core::ptr::null_mut()));
/// The rows that are there, and the dark one.
static COUNT: Byte = byte();
static NOW: Byte = byte();

// A list of `Records` (`browse_records`): the numbers of the records at the top and the bottom row, `u32::MAX` before
// the first one, as a list of a database stands before its first step; and how many there are.
static TOP_N: Shared<Cell<u32>> = Shared(Cell::new(u32::MAX));
static BOTTOM_N: Shared<Cell<u32>> = Shared(Cell::new(u32::MAX));
static LEN: Shared<Cell<u32>> = Shared(Cell::new(0));
/// Set by `browse_records` only, while its list runs: a program that never calls it has the database's way alone.
static GO: Shared<Cell<Option<fn(bool, bool) -> bool>>> = Shared(Cell::new(None));

/// One step of a list of `Records`, as `Untyped::go` is for a database's: the bottom or the top row's place moves on or
/// back. `false`: there is none, and it stays.
fn records_go(bottom: bool, forward: bool) -> bool {
    let place = if bottom { &BOTTOM_N } else { &TOP_N };
    let n = place.get();
    let next = if forward {
        n.wrapping_add(1)
    } else if n == 0 || n == u32::MAX {
        return false;
    } else {
        n - 1
    };
    if next >= LEN.get() {
        return false;
    }
    place.set(next);
    true
}

/// [`step`] for a list of `Records`: the same, with numbers instead of a database's list. Apart, so that the database's
/// way stays as it was in programs without `Records` (with it inside `step`, `step` was 11 bytes longer there).
#[inline(never)]
fn records_step<L: Look>(go: fn(bool, bool) -> bool, bottom: bool, forward: bool, draw: bool) -> bool {
    let found = go(bottom, forward);
    if found && draw {
        NEW.set(Some(Id::of_number(if bottom { BOTTOM_N.get() } else { TOP_N.get() })));
        L::clear_row();
        if let Some(draw) = DRAW.get() {
            // SAFETY: `begin_records` got both from `browse_records`, which is still running.
            unsafe { draw(SHOW.get()) };
        }
    }
    found
}

/// What `browse_records` hands to [`draw_record`]: the records, and the program's function for a row.
pub(crate) struct Shown<'a, T: Copy, S> {
    pub(crate) records: &'a Records<T>,
    pub(crate) show: S,
}

/// Reads the record of the last step and lets the program write it into the row.
///
/// SAFETY: `shown` points to a `Shown<T, S>`, and `browse_records` hasn't ended yet.
pub(crate) unsafe fn draw_record<T: Copy, S: FnMut(&T, &mut Row), L: Look>(shown: *mut ()) {
    let shown = unsafe { &mut *(shown as *mut Shown<T, S>) };
    if let Some(value) = NEW.get().and_then(|id| shown.records.get(id.as_number())) {
        (shown.show)(&value, &mut Row(L::write));
    }
}

/// A list of `len` records begins.
#[inline(never)]
pub(crate) fn begin_records(len: u32, draw: unsafe fn(*mut ()), show: *mut ()) {
    TOP_N.set(u32::MAX);
    BOTTOM_N.set(u32::MAX);
    LEN.set(len);
    GO.set(Some(records_go));
    for id in IDS.iter() {
        id.set(None);
    }
    ERROR.set(None);
    DRAW.set(Some(draw));
    SHOW.set(show);
    COUNT.set(0);
    NOW.set(0);
}

/// The list of `Records` has ended: the record in the dark row, and the database's way again for the next list.
pub(crate) fn end_records() -> Option<u32> {
    GO.set(None);
    chosen_id().map(Id::as_number)
}

/// The desk's list begins, and its menu bar. In this order: the arguments are used up before `bar`, so they need no
/// saving (Rust 1.100: 67 instructions fewer).
#[inline(never)]
fn start(list: Untyped, draw: unsafe fn(*mut ()), show: *mut ()) {
    begin(list, draw, show);
    menu::bar();
}

/// A list begins.
#[inline(never)]
pub(crate) fn begin(list: Untyped, draw: unsafe fn(*mut ()), show: *mut ()) {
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
fn step<L: Look>(bottom: bool, forward: bool, draw: bool) -> bool {
    if ERROR.get().is_some() {
        return false;
    }
    if let Some(go) = GO.get() {
        return records_step::<L>(go, bottom, forward, draw);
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
        L::clear_row();
        if let Some(draw) = DRAW.get() {
            // SAFETY: `start` got both from `browse`, which is still running.
            unsafe { draw(SHOW.get()) };
        }
    }
    found
}

/// The `Id`s of the first `rows` rows (2 to 18) move one row up or down; the one that falls out comes in at the other end.
fn shift(up: bool, rows: u8) {
    // By one place, with a copy: `rotate_left`/`right` bring `core`'s rotation for any distance (230 bytes with
    // Rust 1.100), a loop over the cells 310 bytes, and indexing that could panic Rust's formatting.
    let ids = IDS.as_ptr() as *mut Option<Id<()>>;
    let last = (rows as usize).clamp(1, MOST_ROWS) - 1;
    // SAFETY: `Cell` has the layout of what is in it, the first `last + 1` of them exist, and nobody else uses the `Id`s
    // meanwhile.
    unsafe {
        if up {
            let first = *ids;
            core::ptr::copy(ids.add(1), ids, last);
            *ids.add(last) = first;
        } else {
            let end = *ids.add(last);
            core::ptr::copy(ids, ids.add(1), last);
            *ids = end;
        }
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

/// One more record at the bottom: into an empty row, or all rows move up. `None`: there is none. `Some(true)`: the rows have
/// moved.
#[inline(never)]
fn more<L: Look>() -> Option<bool> {
    if !step::<L>(true, true, true) {
        return None;
    }
    // Counts and rows are at most 18, so they need no checks for overflow: each would cost 20 bytes.
    let count = COUNT.get();
    let full = count == L::ROWS;
    if full {
        step::<L>(false, true, false);
        L::scroll_up(L::ROWS);
        shift(true, L::ROWS);
    } else {
        if count == 0 {
            AT_TOP.set(AT_BOTTOM.get());
            TOP_N.set(BOTTOM_N.get());
        }
        COUNT.set(count.wrapping_add(1));
    }
    let last = COUNT.get().wrapping_sub(1);
    keep(last);
    L::put(last, false);
    Some(full)
}

/// The dark row goes to another one.
#[inline(never)]
fn go<L: Look>(row: u8) {
    L::turn(NOW.get());
    NOW.set(row);
    L::turn(row);
}

/// The dark row one further down. `false`: it is at the end of the list.
pub(crate) fn down<L: Look>() -> bool {
    let (now, count) = (NOW.get(), COUNT.get());
    let next = now.wrapping_add(1);
    if next < count {
        go::<L>(next);
        return true;
    }
    let Some(moved) = more::<L>() else { return false };
    if count == 0 {
        L::turn(0);
    } else {
        // The dark row has moved up with the others.
        NOW.set(now.wrapping_sub(moved as u8));
        go::<L>(COUNT.get().wrapping_sub(1));
    }
    true
}

/// The dark row one further up. `false`: it is at the beginning of the list.
pub(crate) fn up<L: Look>() -> bool {
    let (now, count) = (NOW.get(), COUNT.get());
    if now != 0 {
        go::<L>(now.wrapping_sub(1));
        return true;
    }
    if count == 0 || !step::<L>(false, false, true) {
        return false;
    }
    // All rows move down. If there is no room for the last one, it goes, and the bottom goes back with it.
    let moving = count.min(L::ROWS - 1);
    if count == L::ROWS {
        step::<L>(true, false, false);
    } else {
        COUNT.set(count.wrapping_add(1));
    }
    L::scroll_down(moving);
    shift(false, L::ROWS);
    keep(0);
    // The dark row is row 1 now: light again, and the new one dark.
    L::turn(1);
    L::put(0, true);
    true
}

/// Fills the list's rows, and waits for a menu's entry. Gives it; the dark row stays in `NOW`.
#[inline(never)]
pub(crate) fn run<L: Look>() -> (u8, u8) {
    let mut end = false;
    while ERROR.get().is_none() {
        // Between two records, a key comes first.
        if !end && COUNT.get() < L::ROWS && !input::waiting() {
            match more::<L>() {
                None => end = true,
                Some(_) if COUNT.get() == 1 => L::turn(0),
                Some(_) => {}
            }
            continue;
        }
        let input = input::wait();
        let clicked = match input {
            Input::Click(column, y) => L::row_at(column, y),
            _ => None,
        };
        if let Some(row) = clicked {
            if row < COUNT.get() && row != NOW.get() {
                go::<L>(row);
            }
            continue;
        }
        match input {
            Input::Key(code::DOWN) => _ = down::<L>(),
            Input::Key(code::UP) => _ = up::<L>(),
            _ => {
                if let Some(chosen) = L::menu_input(input) {
                    return chosen;
                }
            }
        }
    }
    (0, 0)
}
