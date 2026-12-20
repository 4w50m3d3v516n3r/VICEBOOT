//! What both looks can do: [`Screen`].

use c64_data::{Database, Error, Id, List, Memory, Table};
use c64_expansion::Expansion;

use crate::{Desk, Field, Menu, Row, Terminal};

/// What the [`Desk`] and the [`Terminal`] both can do. A program written for `&mut impl Screen` runs in either look:
/// its `start` opens one of them and hands it on.
///
/// ```ignore
/// /// The same panel on the desk and in the terminal.
/// fn hello(ui: &mut impl ui::Screen) {
///     ui.window("Hello");
///     ui.text(0, 8, "Which look do you like?");
///     ui.message("Hello", "Both looks have boxes like this one.");
/// }
///
/// let mut desk = ui::Desk::open("Hello");
/// hello(&mut desk);
/// ```
///
/// The methods are those of the looks, with the same names, and they work in the same way. Only
/// [`text`](Screen::text) counts in dots in both, as a [`Row`] does, and [`memory`](Screen::memory) gives memory for a
/// database wherever the look has some. What only the terminal has (notes, colours, the message row) stays a method of
/// [`Terminal`].
///
/// A program uses one look, so the compiler makes the code for that one only: `impl Screen` costs nothing.
pub trait Screen {
    /// An empty window, or panel, with this title: [`Desk::window`], [`Terminal::window`].
    ///
    /// ```ignore
    /// fn articles(ui: &mut impl ui::Screen) {
    ///     ui.window("Articles");
    /// }
    /// ```
    fn window(&mut self, title: &str);

    /// Text in the window: its row (0 to [`rows`](Screen::rows) - 1), and `x` dots from the left, as in a [`Row`]. What
    /// else was in the row disappears. On the desk as [`Desk::text`], with room for 280 dots; a text that would begin
    /// beyond 255 is left out. In the terminal a column is 8 dots (4 in 80 columns) and the text begins in column 1, so
    /// `x = 160` is column 21 (41); the row has room for 312 dots.
    ///
    /// ```ignore
    /// fn articles(ui: &mut impl ui::Screen) {
    ///     ui.window("Articles");
    ///     ui.text(0, 0, "Floppy disks");
    ///     ui.text(0, 200, "12.90");
    /// }
    /// ```
    fn text(&mut self, row: u8, x: u16, text: &str);

    /// How many rows of text the window has: 14 on the desk, 19 in the terminal.
    ///
    /// ```ignore
    /// fn last_row(ui: &mut impl ui::Screen) {
    ///     let row = ui.rows() - 1;
    ///     ui.text(row, 0, "The end.");
    /// }
    /// ```
    fn rows(&self) -> u8;

    /// The menus, until somebody chooses an entry: [`Desk::choose`], [`Terminal::choose`].
    ///
    /// ```ignore
    /// fn ask(ui: &mut impl ui::Screen) -> bool {
    ///     const MENUS: &[ui::Menu<bool>] = &[ui::Menu::new("Program", &[ui::Entry::new("Go on", Key::F(1), true), ui::Entry::new("End", Key::F(7), false)])];
    ///     ui.choose(MENUS)
    /// }
    /// ```
    fn choose<A: Copy>(&mut self, menus: &[Menu<A>]) -> A;

    /// A form: people fill in your variables. `true`: OK. [`Desk::form`], [`Terminal::form`].
    ///
    /// ```ignore
    /// fn price(ui: &mut impl ui::Screen, price: &mut Money) -> bool {
    ///     ui.form("The price", &mut [ui::field("Price", price)])
    /// }
    /// ```
    fn form(&mut self, title: &str, fields: &mut [Field]) -> bool;

    /// A box with a text, until somebody presses RETURN: [`Desk::message`], [`Terminal::message`].
    ///
    /// ```ignore
    /// fn sold_out(ui: &mut impl ui::Screen) {
    ///     ui.message("Sold out", "There is none left of it.");
    /// }
    /// ```
    fn message(&mut self, title: &str, text: &str);

    /// A question before something gets lost; `true`: `yes`. [`Desk::confirm`], [`Terminal::confirm`].
    ///
    /// ```ignore
    /// fn remove(ui: &mut impl ui::Screen) -> bool {
    ///     ui.confirm("Remove", "Away with this article?", "Remove")
    /// }
    /// ```
    fn confirm(&mut self, title: &str, text: &str, yes: &str) -> bool;

    /// A list of records, with menus: [`Desk::browse`], [`Terminal::browse`]. `x` of a [`Row`] counts dots in both.
    ///
    /// ```ignore
    /// data::table! { struct Item in "items" { #[index] name: Text<20>, price: Money, } }
    /// fn items(ui: &mut impl ui::Screen, shop: &mut Database) -> Result<(), data::Error> {
    ///     const MENUS: &[ui::Menu<()>] = &[ui::Menu::new("Items", &[ui::Entry::new("End", Key::F(7), ())])];
    ///     let list = shop.all(Item::name);
    ///     ui.browse("Items", shop, list, MENUS, |item, row| {
    ///         row.text(0, &item.name);
    ///         row.value(200, &item.price);
    ///     })?;
    ///     Ok(())
    /// }
    /// ```
    fn browse<T: Table, A: Copy, S: FnMut(&T, &mut Row)>(
        &mut self,
        title: &str,
        database: &mut Database,
        list: List<T>,
        menus: &[Menu<A>],
        show: S,
    ) -> Result<(A, Option<Id<T>>), Error>;

    /// 1 KB for the blocks of a [`Database`]: the first time, `None` after. On the desk it is the text screen
    /// ([`Desk::text_memory`]), which costs nothing; the terminal shows the text screen (or keeps its letters there), so
    /// it is 1 KB of your program's memory, which only a program that calls this has.
    ///
    /// ```ignore
    /// fn open_shop(ui: &mut impl ui::Screen) -> Result<Database, data::Error> {
    ///     let memory = ui.memory().expect("the first time");
    ///     Database::open("shop", memory)
    /// }
    /// ```
    fn memory(&mut self) -> Option<&'static mut Memory<4>>;

    /// A list of [`Records`](c64_expansion::Records) from an expansion, with menus: [`Desk::browse_records`],
    /// [`Terminal::browse_records`].
    ///
    /// ```ignore
    /// fn numbers(ui: &mut impl ui::Screen, numbers: &expansion::Records<u16>) -> Option<u32> {
    ///     const MENUS: &[ui::Menu<()>] = &[ui::Menu::new("Numbers", &[ui::Entry::new("End", Key::F(7), ())])];
    ///     let (_, chosen) = ui.browse_records("Numbers", numbers, MENUS, |n, row| row.value(0, n));
    ///     chosen
    /// }
    /// ```
    fn browse_records<T: Copy, A: Copy, S: FnMut(&T, &mut Row)>(&mut self, title: &str, records: &c64_expansion::Records<T>, menus: &[Menu<A>], show: S) -> (A, Option<u32>);

    /// What boxes cover, and `panels` whole screens, kept in an REU or a GeoRAM: [`Desk::use_expansion`],
    /// [`Terminal::use_expansion`].
    ///
    /// ```ignore
    /// fn faster(ui: &mut impl ui::Screen) {
    ///     if let Some(mut found) = expansion::find() {
    ///         let _ = ui.use_expansion(&mut found, 2);
    ///     }
    /// }
    /// ```
    fn use_expansion(&mut self, expansion: &mut Expansion, panels: u8) -> Result<(), c64_expansion::Error>;

    /// The whole screen into panel `panel` of the expansion: [`Desk::keep`], [`Terminal::keep`].
    ///
    /// ```ignore
    /// fn prepare(ui: &mut impl ui::Screen) {
    ///     ui.window("Help");
    ///     ui.text(0, 0, "F1 shows this page.");
    ///     ui.keep(0);
    /// }
    /// ```
    fn keep(&mut self, panel: u8) -> bool;

    /// The screen of panel `panel` again: [`Desk::show`], [`Terminal::show`].
    ///
    /// ```ignore
    /// fn help(ui: &mut impl ui::Screen) {
    ///     if !ui.show(0) {
    ///         ui.message("Help", "F1 shows the help.");
    ///     }
    /// }
    /// ```
    fn show(&mut self, panel: u8) -> bool;
}

impl Screen for Desk {
    fn window(&mut self, title: &str) {
        Desk::window(self, title);
    }
    fn text(&mut self, row: u8, x: u16, text: &str) {
        Desk::text(self, row, x.min(255) as u8, if x > 255 { "" } else { text });
    }
    fn rows(&self) -> u8 {
        crate::desk::ROWS
    }
    fn choose<A: Copy>(&mut self, menus: &[Menu<A>]) -> A {
        Desk::choose(self, menus)
    }
    fn form(&mut self, title: &str, fields: &mut [Field]) -> bool {
        Desk::form(self, title, fields)
    }
    fn message(&mut self, title: &str, text: &str) {
        Desk::message(self, title, text);
    }
    fn confirm(&mut self, title: &str, text: &str, yes: &str) -> bool {
        Desk::confirm(self, title, text, yes)
    }
    fn browse<T: Table, A: Copy, S: FnMut(&T, &mut Row)>(
        &mut self,
        title: &str,
        database: &mut Database,
        list: List<T>,
        menus: &[Menu<A>],
        show: S,
    ) -> Result<(A, Option<Id<T>>), Error> {
        Desk::browse(self, title, database, list, menus, show)
    }
    fn memory(&mut self) -> Option<&'static mut Memory<4>> {
        self.text_memory()
    }
    fn use_expansion(&mut self, expansion: &mut Expansion, panels: u8) -> Result<(), c64_expansion::Error> {
        Desk::use_expansion(self, expansion, panels)
    }
    fn browse_records<T: Copy, A: Copy, S: FnMut(&T, &mut Row)>(&mut self, title: &str, records: &c64_expansion::Records<T>, menus: &[Menu<A>], show: S) -> (A, Option<u32>) {
        Desk::browse_records(self, title, records, menus, show)
    }
    fn keep(&mut self, panel: u8) -> bool {
        Desk::keep(self, panel)
    }
    fn show(&mut self, panel: u8) -> bool {
        Desk::show(self, panel)
    }
}

impl Screen for Terminal {
    fn window(&mut self, title: &str) {
        Terminal::window(self, title);
    }
    fn text(&mut self, row: u8, x: u16, text: &str) {
        Terminal::text(self, row, crate::term::column_at(x), text);
    }
    fn rows(&self) -> u8 {
        crate::term::PANEL_ROWS
    }
    fn choose<A: Copy>(&mut self, menus: &[Menu<A>]) -> A {
        Terminal::choose(self, menus)
    }
    fn form(&mut self, title: &str, fields: &mut [Field]) -> bool {
        Terminal::form(self, title, fields)
    }
    fn message(&mut self, title: &str, text: &str) {
        Terminal::message(self, title, text);
    }
    fn confirm(&mut self, title: &str, text: &str, yes: &str) -> bool {
        Terminal::confirm(self, title, text, yes)
    }
    fn browse<T: Table, A: Copy, S: FnMut(&T, &mut Row)>(
        &mut self,
        title: &str,
        database: &mut Database,
        list: List<T>,
        menus: &[Menu<A>],
        show: S,
    ) -> Result<(A, Option<Id<T>>), Error> {
        Terminal::browse(self, title, database, list, menus, show)
    }
    fn memory(&mut self) -> Option<&'static mut Memory<4>> {
        crate::term::memory()
    }
    fn use_expansion(&mut self, expansion: &mut Expansion, panels: u8) -> Result<(), c64_expansion::Error> {
        Terminal::use_expansion(self, expansion, panels)
    }
    fn browse_records<T: Copy, A: Copy, S: FnMut(&T, &mut Row)>(&mut self, title: &str, records: &c64_expansion::Records<T>, menus: &[Menu<A>], show: S) -> (A, Option<u32>) {
        Terminal::browse_records(self, title, records, menus, show)
    }
    fn keep(&mut self, panel: u8) -> bool {
        Terminal::keep(self, panel)
    }
    fn show(&mut self, panel: u8) -> bool {
        Terminal::show(self, panel)
    }
}
