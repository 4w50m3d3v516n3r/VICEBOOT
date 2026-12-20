//! The terminal: panels of text, in the style of the terminals of the big computers. See [`Terminal`].

mod browse;
mod command;
mod form;
mod menu;
pub(crate) mod screen;
mod wide;

use core::cell::Cell;

use c64_mem::{self as mem, VideoLayout};
use c64_sys::vic::{self, Color, Control1, Mode};

use crate::input::{self, Input, code};
use crate::line::{Byte, Shared, byte};
pub(crate) use screen::PANEL_ROWS;
use screen::{BAR, KEYS, LINE, MESSAGE, PANEL, TITLE, TURNED, code as screen_code, columns};

/// The colours of a [`Terminal`]: one for each kind of thing on the screen.
///
/// Take one of the three ready-made ones, or make your own from them:
///
/// ```ignore
/// let mut terminal = ui::Terminal::open("Inventory");
/// terminal.set_theme(ui::Theme { field: Color::Yellow, ..ui::Theme::TERMINAL });
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Theme {
    /// The screen and its border.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// // Dark blue behind everything.
    /// terminal.set_theme(ui::Theme { background: Color::Blue, ..ui::Theme::TERMINAL });
    /// ```
    pub background: Color,
    /// The menus' titles in the action bar at the top, the menus, and the program's name.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { bar: Color::Yellow, ..ui::Theme::TERMINAL });
    /// ```
    pub bar: Color,
    /// The dashed line below the bar, and the frames of menus and boxes.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { line: Color::DarkGray, ..ui::Theme::TERMINAL });
    /// ```
    pub line: Color,
    /// The panel's title.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { title: Color::White, ..ui::Theme::TERMINAL });
    /// terminal.window("Inventory - Main Panel");
    /// ```
    pub title: Color,
    /// What [`Terminal::text`] writes, and the text in boxes.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { text: Color::LightGray, ..ui::Theme::TERMINAL });
    /// terminal.text(0, 1, "Articles . . . 1,284");
    /// ```
    pub text: Color,
    /// What [`Terminal::note`] writes: hints for the people at the keyboard.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { note: Color::LightGreen, ..ui::Theme::TERMINAL });
    /// terminal.note(3, 1, "Press F1 for help.");
    /// ```
    pub note: Color,
    /// The labels of fields, with their dots, and `Command ===>`.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { label: Color::White, ..ui::Theme::TERMINAL });
    /// ```
    pub label: Color,
    /// Where people type: fields and the command line.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { field: Color::Yellow, ..ui::Theme::TERMINAL });
    /// ```
    pub field: Color,
    /// The function keys at the bottom.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { keys: Color::Cyan, ..ui::Theme::TERMINAL });
    /// ```
    pub keys: Color,
    /// What [`Terminal::say`] says.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { message: Color::LightGreen, ..ui::Theme::TERMINAL });
    /// terminal.say("Saved.");
    /// ```
    pub message: Color,
    /// What is wrong: a value that can't be taken, a command that doesn't exist.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme { error: Color::Red, ..ui::Theme::TERMINAL });
    /// ```
    pub error: Color,
}

impl Theme {
    /// The usual one: white, cyan and light red on black, with blue lines.
    ///
    /// ```ignore
    /// # let mut terminal = ui::Terminal::open("Inventory");
    /// // Back to it after another one.
    /// terminal.set_theme(ui::Theme::TERMINAL);
    /// ```
    pub const TERMINAL: Theme = Theme {
        background: Color::Black,
        bar: Color::White,
        line: Color::Blue,
        title: Color::LightBlue,
        text: Color::White,
        note: Color::Green,
        label: Color::Cyan,
        field: Color::LightRed,
        keys: Color::LightBlue,
        message: Color::Yellow,
        error: Color::Orange,
    };

    /// A green screen: everything green on black, what matters in light green.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme::GREEN);
    /// ```
    pub const GREEN: Theme = Theme {
        background: Color::Black,
        bar: Color::LightGreen,
        line: Color::Green,
        title: Color::LightGreen,
        text: Color::Green,
        note: Color::Green,
        label: Color::Green,
        field: Color::LightGreen,
        keys: Color::Green,
        message: Color::LightGreen,
        error: Color::LightGreen,
    };

    /// Amber on black, as on the monitors of the early eighties: orange, and yellow for what matters.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme::AMBER);
    /// ```
    pub const AMBER: Theme = Theme {
        background: Color::Black,
        bar: Color::Yellow,
        line: Color::Brown,
        title: Color::Yellow,
        text: Color::Orange,
        note: Color::Orange,
        label: Color::Orange,
        field: Color::Yellow,
        keys: Color::Orange,
        message: Color::Yellow,
        error: Color::Yellow,
    };
}

static THEME: Shared<Cell<Theme>> = Shared(Cell::new(Theme::TERMINAL));
/// Where the program's name begins in the bar: the menus' titles end before it.
static NAME_AT: Byte = byte();

pub(crate) fn theme() -> Theme {
    THEME.get()
}

/// The terminal: the screen of a program in the style of the terminals of the big computers, in 40 or 80 columns.
///
/// ```ignore
/// let mut terminal = ui::Terminal::open("Inventory");
/// terminal.window("Articles");
/// terminal.text(1, 2, "Floppy disks, box of ten");
/// terminal.note(3, 2, "Press any key.");
/// keyboard::wait_key();
/// ```
///
/// The screen has the same parts all the time, from the top:
/// - the **action bar** with the titles of the menus ([`choose`](Terminal::choose)), and the program's name at the
///   right;
/// - a dashed line;
/// - the **panel's title** ([`window`](Terminal::window));
/// - the **panel**: 19 rows for your text ([`text`](Terminal::text)), a form ([`form`](Terminal::form)) or a list
///   ([`browse`](Terminal::browse));
/// - a row for **messages** ([`say`](Terminal::say));
/// - the **command line**, `Command ===>`, where people type the name of a menu's entry instead of choosing it;
/// - the **function keys** that work now: `F1=New F3=Change F7=End`.
///
/// In 40 columns ([`open`](Terminal::open)) it is the C64's own text screen at `$0400`, with the letters of its ROM,
/// so it costs your program no memory: the RAM under the KERNAL stays free for pictures, music and code. Each
/// character has its own colour, from the [`Theme`]. In 80 columns ([`open_wide`](Terminal::open_wide)) it is a
/// picture of dots, with letters 4 dots wide, as on the big terminals.
/// The menus, forms and lists are the same as on the [`Desk`](crate::Desk): [`Menu`](crate::Menu),
/// [`field`](crate::field), [`Row`](crate::Row). A program can use either look, but only one at a time.
pub struct Terminal(());

impl Terminal {
    /// Switches to the terminal, with the program's name at the right of the action bar, and an empty panel.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// keyboard::wait_key();
    /// ```
    ///
    /// **What it does:** it waits until the raster beam is below the screen and switches the screen off, so nobody
    /// sees it being drawn. It switches the VIC to text with the lower-case letters (`$0400`, and the ROM's
    /// lower-case set, which the VIC sees at `$1800`), and the KERNAL's SHIFT + C= no longer switches the font. It
    /// draws the bar, the line, the command line and the empty key bar, in the colours of the [`Theme`] ([`Theme::TERMINAL`] at first), prepares the two sprites
    /// of the pointer in the tape buffer at `$0380` and `$03C0` (hidden until somebody moves the joystick or the
    /// mouse), and switches the screen on again.
    ///
    /// Don't print with `println!` while the terminal is open: it writes into the same screen.
    pub fn open(name: &str) -> Terminal {
        begin(false);
        c64_irq::set_mode(Mode::Text);
        VideoLayout::START.apply();
        frame(name.as_bytes());
        input::start_at(VideoLayout::START, input::TAPE_EDGE, input::TAPE_INSIDE);
        c64_irq::modify_control1(|c| c | Control1::DISPLAY_ON);
        Terminal(())
    }

    /// The same in 80 columns: twice as much in each row, with letters 4 dots wide, as on the big terminals. Everything
    /// else works as in 40 columns; only the columns go up to 79.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open_wide("Inventory");
    /// terminal.window("Articles - 80 columns");
    /// terminal.text(1, 2, "Floppy disks, box of ten . . . . . . . . . . . . . . 12.90");
    /// keyboard::wait_key();
    /// ```
    ///
    /// **What it does:** the screen is a picture of 320 × 200 dots in the VIC's bitmap mode, in the places of the
    /// [`Desk`](crate::Desk): its dots at `$E000`–`$FF3F`, in the RAM under the KERNAL, and the colours at
    /// `$D000`–`$D3E7`, under the I/O chips. The letters, 4 × 8 dots, drawn for this crate, are unpacked from 512
    /// bytes of the program into the text screen at `$0400`, which the VIC doesn't show now. What menus and boxes
    /// cover is kept at `$D400`–`$DFFF`, 9 bytes for each two characters.
    ///
    /// **Speed:** a character takes about 330 cycles, a whole row of 80 about 26,000, more than a frame. Drawing switches
    /// the KERNAL out, but after every two characters it lets interrupts in, so music and the KERNAL's clock go on.
    ///
    /// **Colours:** two neighbouring characters share a cell of 8 × 8 dots, and so its colour: a character in another
    /// colour colours its neighbour too. So begin words in other colours in an even column, as the terminal itself
    /// does, and leave a space in front of them.
    ///
    /// Panics as [`Desk::open`](crate::Desk::open) does: if a SID tune of `c64-sound` plays from `$E000` or above,
    /// if part of your program lies under the KERNAL, or if your program has claimed that memory. Don't print with
    /// `println!` while it is open: that would write into the letters.
    pub fn open_wide(name: &str) -> Terminal {
        assert!(!mem::is_kept(0xD000, 0x2000), "ui::Terminal: a SidTune lies where the 80 columns belong. Let the music program write the tune for another address");
        assert!(!mem::is_kernal_ram_claimed(), "ui::Terminal: the memory under the KERNAL is claimed (mem::claim_under_kernal), and the 80 columns lie there");
        mem::check_target(0xE000, 0x1FC0);
        begin(true);
        wide::unpack_font();
        frame(name.as_bytes());
        vic::wait_line(vic::LAST_LINE + 1);
        c64_irq::set_mode(Mode::Bitmap);
        crate::paint::PLACE.apply();
        input::start();
        c64_irq::modify_control1(|c| c | Control1::DISPLAY_ON);
        Terminal(())
    }

    /// How many columns there are: 40, or 80 after [`open_wide`](Terminal::open_wide). For texts that are placed from
    /// the right, or in the middle.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open_wide("Inventory");
    /// let right = terminal.columns() - 10;
    /// terminal.text(0, right, "Page 1");
    /// ```
    pub fn columns(&self) -> u8 {
        columns()
    }

    /// Other colours, for all that is drawn from now on. It draws the bar, the line, the command line and the key bar
    /// again, and empties the panel: so call it right after [`open`](Terminal::open).
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.set_theme(ui::Theme::GREEN);
    /// ```
    pub fn set_theme(&mut self, theme: Theme) {
        THEME.set(theme);
        recolor();
    }

    /// From now on, what menus and boxes cover is kept in an REU or a GeoRAM instead of the 3 KB under the I/O chips:
    /// 52 KB of it, so boxes may lie on each other many times deep. And `panels` whole screens (at most 16) can be
    /// kept there with [`keep`](Terminal::keep) and brought back with [`show`](Terminal::show).
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// if let Some(mut found) = expansion::find() {
    ///     terminal.use_expansion(&mut found, 4)?;
    /// }
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// The same as [`Desk::use_expansion`](crate::Desk::use_expansion): the part `"c64-ui"` of the expansion, 52 KB and
    /// 9 KB for each panel. Call it while no box is open, best right after [`open`](Terminal::open) or
    /// [`open_wide`](Terminal::open_wide). Only a program that calls it has the code for it.
    pub fn use_expansion(&mut self, expansion: &mut c64_expansion::Expansion, panels: u8) -> Result<(), c64_expansion::Error> {
        crate::keep::claim(expansion, panels)?;
        screen::forget_covered();
        Ok(())
    }

    /// Keeps the whole screen, characters and colours, as panel `panel` in the expansion, to show it again later
    /// with [`show`](Terminal::show). `false` without [`use_expansion`](Terminal::use_expansion), or if there is no
    /// such panel.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// let mut found = expansion::find().expect("an expansion");
    /// terminal.use_expansion(&mut found, 2)?;
    /// terminal.window("Articles");
    /// terminal.keep(0);
    /// terminal.window("Customers");
    /// terminal.keep(1);
    /// terminal.show(0); // the articles again, at once
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// 2,000 bytes in 40 columns: with an REU it took 6,500 cycles, and [`show`](Terminal::show) 7,700; with a GeoRAM
    /// 40,000 each. In 80 columns 9,000 bytes: 14,500 and 14,900 cycles with an REU (tests `ui_reu_term`,
    /// `ui_reu_term80`, `ui_georam_term`).
    pub fn keep(&mut self, panel: u8) -> bool {
        crate::keep::panel(panel, screen::whole(), false)
    }

    /// Shows panel `panel` again, as [`keep`](Terminal::keep) kept it: also its bars, its message and its command
    /// line. `false` if it wasn't kept.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// let mut found = expansion::find().expect("an expansion");
    /// terminal.use_expansion(&mut found, 1)?;
    /// terminal.window("Help");
    /// terminal.text(0, 2, "F1 shows this page.");
    /// terminal.keep(0);
    /// // ... later, as fast as the expansion copies:
    /// terminal.show(0);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Only the screen comes back. The next [`choose`](Terminal::choose) draws the action bar, the keys and the command
    /// line as they are now.
    pub fn show(&mut self, panel: u8) -> bool {
        crate::keep::panel(panel, screen::whole(), true)
    }

    /// An empty panel with this title, in the middle of its row. What was in the panel before disappears, and so
    /// does the message.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.window("Articles");
    /// ```
    ///
    /// [`form`](Terminal::form) and [`browse`](Terminal::browse) draw the panel themselves, with their title.
    pub fn window(&mut self, title: &str) {
        panel(title.as_bytes());
    }

    /// Text in the panel, in the colour for text: its row (0 to 18) and column (0 to 39, or 79). What else was in this row
    /// disappears, so `text(row, 0, "")` empties a row. What doesn't fit into the row is left out, and so is a row
    /// beyond 18.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.window("Articles");
    /// terminal.text(0, 2, "Floppy disks");
    /// terminal.text(1, 2, "Joysticks");
    /// ```
    pub fn text(&mut self, row: u8, column: u8, text: &str) {
        if row < PANEL_ROWS {
            let color = theme().text as u8;
            screen::line(PANEL + row, 0, b"", columns(), color);
            screen::put(PANEL + row, column, text.as_bytes(), columns(), color);
        }
    }

    /// Text in the panel in a colour of your choice, written over what is there: the rest of the row stays. For a
    /// word in another colour behind a [`text`](Terminal::text).
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.window("Articles");
    /// terminal.text(0, 2, "Floppy disks:");
    /// terminal.write(0, 16, "sold out", Color::Red);
    /// ```
    pub fn write(&mut self, row: u8, column: u8, text: &str, color: Color) {
        if row < PANEL_ROWS {
            screen::put(PANEL + row, column, text.as_bytes(), columns(), color as u8);
        }
    }

    /// A note in the panel, in the colour for notes: as [`write`](Terminal::write), for hints to the people at the
    /// keyboard.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.window("Articles");
    /// terminal.note(17, 2, "Type END on the command line to stop.");
    /// ```
    pub fn note(&mut self, row: u8, column: u8, text: &str) {
        self.write(row, column, text, theme().note);
    }

    /// A message in the row below the panel, at once, without waiting. It stays until the next one, or until the
    /// panel changes. `say("")` empties the row.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.say("12 articles read.");
    /// ```
    pub fn say(&mut self, text: &str) {
        say(text.as_bytes(), false);
    }

    /// Shows a box with a text until somebody presses RETURN (or RUN/STOP, the space bar, `←`), or clicks at "OK".
    ///
    /// The box is 32 columns wide (48 in 80 columns), in the middle of the screen, with the title in its frame, and as high as the text
    /// needs: up to 6 lines, about 170 characters; the rest isn't shown. Lines are broken between words. Afterwards
    /// everything looks as before.
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// terminal.message("Drive 8", "There is no disk in the drive. Please put one in and try again.");
    /// ```
    pub fn message(&mut self, title: &str, text: &str) {
        ask(title.as_bytes(), text.as_bytes(), b"OK", 0);
    }

    /// Asks a question with two choices: `yes`, for which you give the text, and "Cancel". `true`: somebody has chosen
    /// `yes`.
    ///
    /// At first "Cancel" is chosen, so nobody deletes something by pressing RETURN once too often. The cursor keys go
    /// to the other one, RETURN or the space bar takes the chosen one, and RUN/STOP or `←` mean "Cancel". Or somebody
    /// clicks at one. The box looks like that of [`message`](Terminal::message).
    ///
    /// ```ignore
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// if terminal.confirm("Delete", "Really delete \"Disk drive 1541-II\"?", "Delete") {
    ///     // ... delete it ...
    /// }
    /// ```
    pub fn confirm(&mut self, title: &str, text: &str, yes: &str) -> bool {
        ask(title.as_bytes(), text.as_bytes(), yes.as_bytes(), 1) == 0
    }
}

/// What both widths do first: the screen off, below its last line, and SHIFT + C= no longer switches the font.
/// The column of `x` dots, as in a [`Row`](crate::Row): from column 1, 8 dots for a column (4 in 80 columns). Not
/// inlined, as [`clicked`].
#[inline(never)]
pub(crate) fn column_at(x: u16) -> u8 {
    (x >> if screen::wide() { 2 } else { 3 }).min(254) as u8 + 1
}

/// 1 KB of the program's memory for the blocks of a database, the first time: [`Screen::memory`](crate::Screen::memory).
/// The text screen is the terminal's.
pub(crate) fn memory() -> Option<&'static mut c64_data::Memory<4>> {
    static mut MEMORY: c64_data::Memory<4> = c64_data::Memory::new();
    static GIVEN: Shared<Cell<bool>> = Shared(Cell::new(false));
    if GIVEN.replace(true) {
        return None;
    }
    // SAFETY: given out only once.
    Some(unsafe { &mut *(&raw mut MEMORY) })
}

fn begin(wide: bool) {
    vic::wait_line(vic::LAST_LINE + 1);
    c64_irq::modify_control1(|c| c - Control1::DISPLAY_ON);
    // SAFETY: the KERNAL's switch for SHIFT + C=: with bit 7 the keys don't change the font.
    unsafe { core::ptr::write_volatile(0x0291 as *mut u8, 0x80) };
    screen::set_wide(wide);
    screen::forget_covered();
    // The NMI vector in the RAM under the KERNAL, which `mem::with` puts there: `asm/term.s` and `asm/term80.s`
    // switch the KERNAL out themselves, for what boxes cover and for drawing in 80 columns.
    mem::with(mem::Config::AllRam, || ());
}

/// Everything, empty, with the name at the right of the bar.
fn frame(name: &[u8]) {
    let t = theme();
    vic::BORDER.write(t.background);
    vic::BACKGROUND0.write(t.background);
    for row in 0..screen::ROWS {
        screen::line(row, 0, b"", columns(), t.text as u8);
    }
    let width = screen::width(name).min(20);
    let at = columns() - 1 - width;
    NAME_AT.set(at);
    screen::put(BAR, at, name, width, t.bar as u8);
    lines();
}

/// The parts that are always there: the dashed line, the command line, the key bar; and an empty panel.
fn lines() {
    let t = theme();
    screen::fill(LINE, 0, screen_code::DASH, columns(), t.line as u8);
    screen::line(KEYS, 0, b"", columns(), t.keys as u8);
    command::begin();
    panel(b"");
}

/// The same in other colours: the name stays where it is.
fn recolor() {
    let t = theme();
    vic::BORDER.write(t.background);
    vic::BACKGROUND0.write(t.background);
    let at = NAME_AT.get();
    screen::line(BAR, 0, b"", at, t.bar as u8);
    screen::paint(BAR, at, columns() - at, t.bar as u8);
    lines();
}

/// An empty panel with this title, and no message.
fn panel(title: &[u8]) {
    let t = theme();
    let mut row = TITLE;
    while row <= MESSAGE {
        screen::line(row, 0, b"", columns(), t.text as u8);
        row += 1;
    }
    let width = screen::width(title).min(columns());
    screen::put(TITLE, (columns() - width) / 2, title, width, t.title as u8);
}

/// Into the message row; `wrong`: in the colour for errors.
pub(crate) fn say(text: &[u8], wrong: bool) {
    let t = theme();
    screen::line(MESSAGE, 1, text, columns() - 1, if wrong { t.error } else { t.message } as u8);
}

/// The text of the key bar.
pub(crate) fn keys(text: &[u8]) {
    screen::line(KEYS, 0, text, columns(), theme().keys as u8);
}

/// The column of a click (`Input::Click`): that of the character under the pointer, which is 4 dots wide in 80
/// columns. Not inlined: so the 40 columns have only a call where they use a click.
#[inline(never)]
pub(crate) fn clicked(column: u8) -> u8 {
    if screen::wide() { (input::pointer_x() >> 2) as u8 } else { column }
}

/// The box of `message` and `confirm`: its columns, 32 or 48, and where the first one is, so that it is in the middle.
fn box_width() -> u8 {
    if screen::wide() { 48 } else { 32 }
}
fn box_left() -> u8 {
    (columns() - box_width()) / 2
}
/// The text inside, with a space at both sides.
fn box_text() -> u8 {
    box_width() - 4
}
const BOX_LINES: u8 = 6;
const CANCEL: &[u8] = b"Cancel";

/// Shows the box and gives the number of the choice: 0 for `first`, and `last` is 0 or 1. "Cancel" has the number 1. The
/// last one is chosen at first, and is the answer to RUN/STOP.
#[inline(never)]
fn ask(title: &[u8], text: &[u8], first: &[u8], last: u8) -> u8 {
    let lines = wrap(text, None);
    let height = lines + 4;
    let top = (screen::ROWS - height) / 2;
    let (left, width) = (box_left(), box_width());
    let covered = screen::Covered::open(top, left, width, height);
    let t = theme();
    screen::frame(top, left, width, height, title, t.line as u8);
    screen::put(top, left + 2 + 1, title, box_text(), t.title as u8);
    wrap(text, Some(top + 1));
    let row = top + height - 2;
    // One choice in the middle, or two at the left and right.
    let first_at = if last == 0 { left + (width - screen::width(first) - 2) / 2 } else { left + 3 };
    let second_at = left + width - 3 - CANCEL.len() as u8 - 2;
    let mut now = last;
    let answer = 'answer: loop {
        choice(row, first_at, first, now == 0);
        if last != 0 {
            choice(row, second_at, CANCEL, now != 0);
        }
        let before = now;
        while now == before {
            match input::wait() {
                Input::Key(code::RETURN | code::SPACE) => break 'answer now,
                Input::Key(code::STOP | code::ARROW) => break 'answer last,
                Input::Key(code::LEFT | code::RIGHT | code::UP | code::DOWN) => now = last - now,
                Input::Key(_) => {}
                Input::Click(column, y) => {
                    let column = clicked(column);
                    if y >> 3 == row {
                        if column >= first_at && column < first_at + screen::width(first) + 2 {
                            break 'answer 0;
                        }
                        if last != 0 && column >= second_at && column < second_at + CANCEL.len() as u8 + 2 {
                            break 'answer 1;
                        }
                    }
                }
            }
        }
    };
    covered.close();
    answer
}

/// A choice of a box: its text with a space at both sides, reversed while it is chosen.
fn choice(row: u8, column: u8, text: &[u8], chosen: bool) {
    let color = theme().bar as u8 | if chosen { TURNED } else { 0 };
    screen::fill(row, column, screen_code::SPACE, 1, color);
    let n = screen::put(row, column + 1, text, box_text() / 2, color);
    screen::fill(row, column + 1 + n, screen_code::SPACE, 1, color);
}

/// Cuts the text of a box into lines, up to `BOX_LINES`, and gives how many there are. With a row, they are written too,
/// the first one there.
#[inline(never)]
fn wrap(text: &[u8], row: Option<u8>) -> u8 {
    let mut rest = text;
    let mut lines = 0;
    let room = box_text();
    while !rest.is_empty() && lines < BOX_LINES {
        let (end, next) = cut(rest, room);
        if let Some(row) = row {
            screen::put(row + lines, box_left() + 2, rest.get(..end).unwrap_or(rest), room, theme().text as u8);
        }
        rest = rest.get(next..).unwrap_or(&[]);
        lines += 1;
    }
    lines
}

/// Where to cut a text for a line of `room` characters: how many bytes go into the line, and where the rest begins
/// (behind the space that disappears). At the last space that fits, or inside of a word that is longer than the line.
pub(crate) fn cut(text: &[u8], room: u8) -> (usize, usize) {
    let (mut chars, mut space, mut i) = (0u8, None, 0);
    while i < text.len() {
        let b = text[i];
        if b & 0xC0 != 0x80 {
            if chars == room {
                // The line is full just before a space: that one disappears.
                if b == b' ' {
                    return (i, i + 1);
                }
                return match space {
                    Some(s) => (s, s + 1),
                    None => (i, i),
                };
            }
            chars += 1;
            if b == b' ' {
                space = Some(i);
            }
        }
        i += 1;
    }
    (text.len(), text.len())
}
