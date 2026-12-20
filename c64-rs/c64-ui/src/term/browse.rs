//! Lists in the terminal: a record in each row of the panel, the chosen one reversed. The list itself is that of
//! `browse.rs`, for both looks; here is only how the terminal draws it.

use c64_data::{Database, Error, Id, List, Table};

use super::menu::{self as term_menu, Got, Page};
use super::screen::{self, MOST_COLUMNS, PANEL, TURNED, columns};
use super::{Terminal, panel, theme};
use crate::browse::{self, Look, Row};
use crate::input::Input;
use crate::line::Shared;
use crate::menu::{self, Menu};

/// The rows of the list: the panel without its first row.
const FIRST: u8 = PANEL + 1;

/// A row is put together here first, as screen codes, while the program writes into its [`Row`]: then it goes to the
/// screen in one step.
static STAGE: Shared<[core::cell::Cell<u8>; MOST_COLUMNS as usize]> = Shared([const { core::cell::Cell::new(0x20) }; MOST_COLUMNS as usize]);

unsafe extern "C" {
    /// The screen code of each ASCII character, in `asm/term.s`.
    static c64_term_codes: [u8; 128];
}

pub(crate) struct Rows;

impl Look for Rows {
    const ROWS: u8 = 18;

    fn clear_row() {
        for c in STAGE.iter() {
            c.set(0x20);
        }
    }

    fn put(row: u8, dark: bool) {
        screen::codes(FIRST + row, 0, &STAGE.0, theme().text as u8 | if dark { TURNED } else { 0 });
    }

    fn turn(row: u8) {
        screen::turn(FIRST + row, 0, columns());
    }

    fn scroll_up(rows: u8) {
        screen::shift(FIRST, rows, true);
    }

    fn scroll_down(rows: u8) {
        screen::shift(FIRST, rows + 1, false);
    }

    fn row_at(_column: u8, y: u8) -> Option<u8> {
        let row = y >> 3;
        (row >= FIRST && row < FIRST + Self::ROWS).then(|| row - FIRST)
    }

    fn menu_input(input: Input) -> Option<(u8, u8)> {
        match term_menu::menu_input(input, true) {
            Got::Chosen(chosen) => Some(chosen),
            Got::Page(page) => {
                turn_pages(page);
                None
            }
            Got::Nothing => None,
        }
    }

    /// `x` in dots, as on the desk: a column is 8, or 4 in 80 columns. Column 0 stays empty.
    #[inline(never)]
    fn write(x: u16, text: &[u8]) {
        let columns = columns() as usize;
        let mut column = 1 + (x >> if screen::wide() { 2 } else { 3 }).min(columns as u16) as usize;
        let mut i = 0;
        while i < text.len() && column < columns - 1 {
            let b = text[i];
            i += 1;
            let code = if b < 0x80 {
                // SAFETY: a table of 128 bytes, and `b` is below 128.
                unsafe { c64_term_codes[b as usize] }
            } else if b < 0xC0 {
                // It continues a character: left out.
                continue;
            } else if b == 0xC2 && text.get(i) == Some(&0xA3) {
                i += 1;
                0x1C
            } else {
                b'?'
            };
            if let Some(c) = STAGE.get(column) {
                c.set(code);
            }
            column += 1;
        }
    }
}

/// `UP`, `DOWN`, `TOP` and `BOTTOM` on the command line.
fn turn_pages(page: Page) {
    let rows = Rows::ROWS - 1;
    match page {
        Page::Up => (0..rows).for_each(|_| _ = browse::up::<Rows>()),
        Page::Down => (0..rows).for_each(|_| _ = browse::down::<Rows>()),
        Page::Top => while browse::up::<Rows>() {},
        Page::Bottom => while browse::down::<Rows>() {},
    }
}

impl Terminal {
    /// Shows a list of records in the panel, and waits until somebody chooses something from the menus. Gives what
    /// belongs to the entry, and the [`Id`] of the record in the reversed row (`None`: the list is empty).
    ///
    /// It works as [`Desk::browse`](crate::Desk::browse), with the same `show` and [`Row`]: the panel shows each
    /// record as soon as it is read, 18 rows of them; the cursor keys up and down move the reversed row, and further on
    /// the list moves and one more record is read; a click chooses a row. In a [`Row`], `x` is in dots as on the desk:
    /// a column is 8 of them (4 in 80 columns), and the rows begin in column 1, so `x = 160` is column 21 (41).
    ///
    /// The menus work as with [`choose`](Terminal::choose), and the command line knows four more commands:
    /// `UP` and `DOWN` move the list by a page, `TOP` and `BOTTOM` to its beginning and end.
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
    /// enum Action { Delete, End }
    ///
    /// const MENUS: &[ui::Menu<Action>] = &[ui::Menu::new("Stock", &[
    ///     ui::Entry::new("Delete", Key::F(5), Action::Delete),
    ///     ui::Entry::new("End", Key::F(7), Action::End),
    /// ])];
    ///
    /// fn stock(terminal: &mut ui::Terminal, shop: &mut Database) -> Result<(), data::Error> {
    ///     loop {
    ///         let list = shop.all(Item::name);
    ///         let (action, item) = terminal.browse("Articles", shop, list, MENUS, |item, row| {
    ///             row.text(0, &item.name);
    ///             row.value(220, &item.price);
    ///         })?;
    ///         match (action, item) {
    ///             (Action::Delete, Some(id)) => _ = shop.remove(id)?,
    ///             (Action::End, _) => return Ok(()),
    ///             _ => {}
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// `Err`: the database had a problem while reading; the list stops at once and gives it. Panics if an action of the
    /// menus has more than about 250 bytes; take a number or an `enum`.
    pub fn browse<T: Table, A: Copy, S: FnMut(&T, &mut Row)>(
        &mut self,
        title: &str,
        _database: &mut Database,
        list: List<T>,
        menus: &[Menu<A>],
        mut show: S,
    ) -> Result<(A, Option<Id<T>>), Error> {
        panel(title.as_bytes());
        menu::use_menus(menus);
        term_menu::begin();
        browse::begin(list.untyped(), browse::draw::<T, S, Rows>, &raw mut show as *mut ());
        let chosen = browse::run::<Rows>();
        browse::finish(menus, chosen)
    }

    /// A list of [`Records`](c64_expansion::Records) from an REU or a GeoRAM, as [`browse`](Terminal::browse) shows a
    /// database's: in the panel, with the menus and the commands `UP`, `DOWN`, `TOP` and `BOTTOM`, until somebody
    /// chooses an entry. Gives what belongs to the entry, and the number of the record in the reversed row (`None`:
    /// the list is empty).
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
    /// fn scores(terminal: &mut ui::Terminal, scores: &expansion::Records<Score>) {
    ///     terminal.browse_records("High scores", scores, MENUS, |score, row| {
    ///         row.text(0, core::str::from_utf8(&score.name).unwrap_or("?"));
    ///         row.value(200, &score.points);
    ///     });
    /// }
    /// ```
    pub fn browse_records<T: Copy, A: Copy, S: FnMut(&T, &mut Row)>(&mut self, title: &str, records: &c64_expansion::Records<T>, menus: &[Menu<A>], show: S) -> (A, Option<u32>) {
        panel(title.as_bytes());
        menu::use_menus(menus);
        term_menu::begin();
        let mut shown = browse::Shown { records, show };
        browse::begin_records(records.len(), browse::draw_record::<T, S, Rows>, &raw mut shown as *mut ());
        let chosen = browse::run::<Rows>();
        let number = browse::end_records();
        (menu::action(menus, chosen), number)
    }
}
