use core::cell::Cell;

use c64_kernal::keyboard::Key;

use crate::Desk;
use crate::input::{self, Input, code, without_shift};
use crate::line::{Byte, Shared, byte};
use crate::paint::{self, HEIGHT, Layer, TURNED};

/// One line of a [`Menu`]: what it says, the key that does the same, and what [`Desk::choose`] gives you for it.
///
/// The action `A` is any small `Copy` type of yours, mostly an `enum` with one value for each thing your program
/// does. The menu shows the key's name at the right of the line (`F1`, `A`, `RETURN`), so people learn it.
///
/// ```ignore
/// #[derive(Clone, Copy)]
/// enum Action { New, End }
///
/// const NEW: ui::Entry<Action> = ui::Entry::new("New ...", Key::F(1), Action::New);
/// ```
#[repr(C)]
pub struct Entry<A> {
    pub(crate) text: &'static str,
    /// The KERNAL's code of the key.
    pub(crate) key: u8,
    // Last, and always in this order: so the code below works with every kind of action.
    action: A,
}

impl<A> Entry<A> {
    /// The key also works while the menu is closed. The function keys are best for that: people can type letters somewhere else.
    ///
    /// ```ignore
    /// let end = ui::Entry::new("End", Key::F(7), 0);
    /// ```
    ///
    /// It is a `const fn`: in menus that are constants, the key is translated into the KERNAL's code for it while
    /// compiling. A key that has no such code ([`Key::F`] outside 1 to 8, a character that is on no key) never chooses the
    /// entry: then it can only be chosen in its menu. Don't take RETURN, cursor down or `←`: those keys open the menus,
    /// and an entry with one of them would take it away.
    pub const fn new(text: &'static str, key: Key, action: A) -> Entry<A> {
        Entry { text, key: code_of(key), action }
    }
}

/// A menu that drops down from the bar at the top: see [`Desk::choose`].
///
/// Its title stands in the bar, its [`Entry`]s in a box below it that opens with a key or a click. The titles of all
/// menus stand side by side, from the left, in the order of the slice you give to `choose`.
///
/// ```ignore
/// #[derive(Clone, Copy)]
/// enum Sort { Number, Name }
///
/// const SORT: ui::Menu<Sort> = ui::Menu::new("Sort", &[
///     ui::Entry::new("By number", Key::F(3), Sort::Number),
///     ui::Entry::new("By name", Key::F(5), Sort::Name),
/// ]);
/// ```
#[repr(C)]
pub struct Menu<A: 'static> {
    title: &'static str,
    entries: &'static [Entry<A>],
}

impl<A> Menu<A> {
    /// A menu with this title in the bar. Make it a `const`, outside of your functions or inside; with `let` it doesn't
    /// compile ("temporary value dropped while borrowed"), because the entries must stay as long as the program runs.
    ///
    /// ```ignore
    /// const PROGRAM: ui::Menu<u8> = ui::Menu::new("Program", &[ui::Entry::new("End", Key::F(7), 0)]);
    /// ```
    ///
    /// **How many entries:** 16 fit on the screen. While a menu is open, what it covers is kept in 3 KB of memory:
    /// (its columns + 1) × (11 lines for each entry + 4) bytes must stay within 3,072. Six entries always fit, sixteen
    /// in a menu up to 16 columns wide (a column is 8 dots). Otherwise the program panics when the menu opens, saying
    /// which. A menu with more entries works as long as it isn't opened: its entries are chosen by their keys.
    pub const fn new(title: &'static str, entries: &'static [Entry<A>]) -> Menu<A> {
        Menu { title, entries }
    }
}

/// The code the KERNAL has for a key. A compiler does this, if the menus are a `const`.
const fn code_of(key: Key) -> u8 {
    match key {
        Key::Char(c @ 'a'..='z') => c as u8 - 0x20,
        Key::Char(c @ 'A'..='Z') => c as u8 + 0x80,
        Key::Char('£') => 0x5C,
        Key::Char('↑') => 0x5E,
        Key::Char('←') => code::ARROW,
        // Other characters are on no key.
        Key::Char(c) => if c.is_ascii() { c as u8 } else { 0 },
        Key::Return => code::RETURN,
        Key::Delete => code::DELETE,
        Key::Insert => code::INSERT,
        Key::Up => code::UP,
        Key::Down => code::DOWN,
        Key::Left => code::LEFT,
        Key::Right => code::RIGHT,
        Key::Home => code::HOME,
        Key::Clear => code::CLEAR,
        // F1, F3, F5, F7, then F2, F4, F6, F8.
        Key::F(n @ 1..=8) => code::F1 + (n - 1) / 2 + if n % 2 == 0 { 4 } else { 0 },
        Key::F(_) => 0,
        Key::Stop => code::STOP,
        Key::Run => 0x83,
        Key::Other(code) => without_shift(code),
    }
}

/// The menus of `choose`, without their kind of action: so the code below exists only once. `STEP` is the size of an entry.
static MENUS: Shared<Cell<&[Menu<()>]>> = Shared(Cell::new(&[]));
static STEP: Byte = byte();

pub(crate) fn title_of(menu: u8) -> Option<&'static str> {
    MENUS.get().get(menu as usize).map(|m| m.title)
}

/// The text and the key.
#[inline(never)]
pub(crate) fn entry(menu: u8, entry: u8) -> Option<&'static Entry<()>> {
    let entries = MENUS.get().get(menu as usize)?.entries;
    if entry as usize >= entries.len() {
        return None;
    }
    // SAFETY: there are so many entries, and each begins `STEP` bytes after the one before. Text and key are at the same place in
    // each kind of entry.
    unsafe { Some(&*(entries.as_ptr() as *const u8).add(entry as usize * STEP.get() as usize).cast()) }
}

impl Desk {
    /// Waits until somebody chooses something from the menus, and gives what belongs to it.
    ///
    /// A menu opens with RETURN, cursor down or the key `←`. Then the cursor keys go through it and to the other menus,
    /// RETURN chooses, and RUN/STOP closes it. Or somebody presses the key of an entry at once.
    ///
    /// The pointer does it too, with a joystick in port 2 or a 1351 mouse in port 1: it appears as soon as somebody moves
    /// it, and fire or the left button clicks. (It is made of the sprites 0 and 1.) A click at a title opens its menu, a
    /// click at an entry chooses it, a click anywhere else closes the menu.
    ///
    /// Only the menus run meanwhile: your program goes on when something is chosen. The open menu is drawn over the
    /// window, and the window looks as before when it closes.
    ///
    /// ```ignore
    /// #[derive(Clone, Copy)]
    /// enum Action { New, Delete, End }
    ///
    /// const MENUS: &[ui::Menu<Action>] = &[ui::Menu::new("Stock", &[
    ///     ui::Entry::new("New ...", Key::F(1), Action::New),
    ///     ui::Entry::new("Delete", Key::F(5), Action::Delete),
    ///     ui::Entry::new("End", Key::F(7), Action::End),
    /// ])];
    ///
    /// let mut desk = ui::Desk::open("Inventory");
    /// loop {
    ///     match desk.choose(MENUS) {
    ///         Action::New => { /* ... */ }
    ///         Action::Delete => { /* ... */ }
    ///         Action::End => break,
    ///     }
    /// }
    /// ```
    ///
    /// With no entry at all, nothing can be chosen, and it waits forever. Panics if an action has more than about 250
    /// bytes; take a number or an `enum`. See [`Menu::new`] for how many entries a menu can have.
    pub fn choose<A: Copy>(&mut self, menus: &[Menu<A>]) -> A {
        use_menus(menus);
        bar();
        loop {
            if let Some(chosen) = menu_input(input::wait(), true) {
                return action(menus, chosen);
            }
        }
    }
}

/// These menus are the ones of the bar from now on.
pub(crate) fn use_menus<A>(menus: &[Menu<A>]) {
    assert!(size_of::<Entry<A>>() < 256, "ui: an action with so many bytes doesn't fit into a menu. Take a number or an enum");
    STEP.set(size_of::<Entry<A>>() as u8);
    // SAFETY: both are text and a slice, `#[repr(C)]`. `entry` knows that the slice is one of `Entry<A>`. The program gave them for
    // this call of `choose` or `browse`, and only that uses them.
    MENUS.set(unsafe { core::slice::from_raw_parts(menus.as_ptr().cast(), menus.len()) });
}

/// What belongs to this entry.
pub(crate) fn action<A: Copy>(menus: &[Menu<A>], (menu, entry): (u8, u8)) -> A {
    // Not `expect`: its text goes through Rust's formatting, 1.6 KB more in each program.
    let Some(entry) = menus.get(menu as usize).and_then(|m| m.entries.get(entry as usize)) else { panic!("ui: these menus have no entry") };
    entry.action
}

/// Which entry has this key.
pub(crate) fn with_key(key: u8) -> Option<(u8, u8)> {
    let mut menu = 0;
    while title_of(menu).is_some() {
        let mut n = 0;
        while let Some(e) = entry(menu, n) {
            if e.key == key {
                return Some((menu, n));
            }
            n += 1;
        }
        menu += 1;
    }
    None
}

/// How many menus there are, and the one that was open last.
static COUNT: Byte = byte();
static OPEN: Byte = byte();
/// Where each title ends in the bar: up to 20 of them fit.
static ENDS: Shared<[Cell<u8>; 20]> = Shared([const { Cell::new(0) }; 20]);

/// The titles of the menus into the bar.
pub(crate) fn bar() {
    let (mut column, mut menu) = (0, 0);
    while let Some(title) = title_of(menu) {
        column += show_title(column, title, 0);
        if let Some(end) = ENDS.get(menu as usize) {
            end.set(column);
        }
        menu += 1;
    }
    COUNT.set(menu);
    OPEN.set(0);
}

/// What a key or click does with the menus: perhaps it opens one and waits there. `Some`: this entry was chosen. `down`: the
/// cursor key down opens a menu, as RETURN and `←` do.
#[inline(never)]
pub(crate) fn menu_input(input: Input, down: bool) -> Option<(u8, u8)> {
    let count = COUNT.get();
    let mut open = OPEN.get();
    match input {
        Input::Key(key) => {
            if let Some(found) = with_key(key) {
                return Some(found);
            }
            if !(matches!(key, code::RETURN | code::ARROW) || key == code::DOWN && down) || count == 0 {
                return None;
            }
        }
        Input::Click(column, y) => open = title_at(column, y)?,
    }
    let chosen = loop {
        match pull_down(open) {
            Answer::Chosen(entry) => break Some((open, entry)),
            Answer::Closed => break None,
            Answer::Left => open = if open == 0 { count - 1 } else { open - 1 },
            Answer::Right => open = if open + 1 == count { 0 } else { open + 1 },
            Answer::Other(menu) => open = menu,
        }
    };
    OPEN.set(open);
    chosen
}

/// Whose title is at this place?
fn title_at(column: u8, y: u8) -> Option<u8> {
    if y >= TOP {
        return None;
    }
    let mut menu = 0;
    while menu < COUNT.get() {
        if column < end_of(menu) {
            return Some(menu);
        }
        menu += 1;
    }
    None
}

/// The column behind a title in the bar.
fn end_of(menu: u8) -> u8 {
    ENDS.get(menu as usize).map_or(0, Cell::get)
}

/// Writes the title into the bar. Gives its width in columns.
fn show_title(column: u8, title: &str, turn: u8) -> u8 {
    let columns = title_columns(title);
    paint::clear();
    paint::text(8, columns as u16 * 8, title.as_bytes());
    paint::show(column, 0, columns, 3, 2, turn);
    columns
}

/// With 8 dots to the left and at least 7 to the right.
fn title_columns(title: &str) -> u8 {
    (paint::width(title.as_bytes()).min(296) + 22 >> 3) as u8
}

enum Answer {
    Chosen(u8),
    Closed,
    Left,
    Right,
    /// Somebody has clicked at this title.
    Other(u8),
}

// The open menu: which one, and where it is.
static MENU: Byte = byte();
static COLUMN: Byte = byte();
static WIDTH: Byte = byte();

/// The line where the menus begin: that of the bar.
const TOP: u8 = 14;
/// An entry with an empty line above and below.
const ROW: u8 = HEIGHT + 2;

/// An entry of the open menu.
#[inline(never)]
fn show_entry(n: u8, turn: u8) {
    let (column, width) = (COLUMN.get(), WIDTH.get());
    let Some(e) = entry(MENU.get(), n) else { return };
    let dots = width as u16 * 8 - 8;
    let y = TOP + 1 + n * ROW;
    paint::clear();
    paint::text(10, dots, e.text.as_bytes());
    let mut name = [0; 2];
    let name = key_name(e.key, &mut name);
    paint::text(dots - 2 - paint::width(name.as_bytes()), dots, name.as_bytes());
    paint::show(column, y, width, 1, 1, turn);
    // The sides of the frame. The dark entry has them already.
    paint::darken(column, y, ROW, 0x80);
    paint::darken(column + width - 1, y, ROW, 0x01);
}

fn pull_down(menu: u8) -> Answer {
    let Some(title) = title_of(menu) else { return Answer::Closed };
    let column = if menu == 0 { 0 } else { end_of(menu - 1) };
    let (mut count, mut dots) = (0, 0);
    while let Some(e) = entry(menu, count) {
        let mut name = [0; 2];
        dots = dots.max(paint::width(e.text.as_bytes()) + paint::width(key_name(e.key, &mut name).as_bytes()));
        count += 1;
    }
    // 2 dots at both sides, at least 12 between the text and the key; and the frame.
    let width = ((dots.min(280) + 16 + 7 >> 3) as u8 + 2).max(title_columns(title));
    let at = column.min(39u8.saturating_sub(width));
    MENU.set(menu);
    COLUMN.set(at);
    WIDTH.set(width);
    show_title(column, title, TURNED);
    // Asked here, where the menu opens: a menu whose entries are only chosen by their keys may have more.
    assert!(count <= 16, "ui::Menu: at most 16 entries fit below the bar");
    assert!(
        Layer::fits_alone(at, TOP, width, count * ROW + 2),
        "ui::Menu: too wide for its entries: what it covers must fit into 3,072 bytes, (columns + 1) x (11 x entries + 4). Fewer entries or shorter texts"
    );
    let layer = Layer::open(at, TOP, width, count * ROW + 2);
    for entry in 0..count {
        show_entry(entry, if entry == 0 { TURNED } else { 0 });
    }
    let mut now = 0;
    let answer = loop {
        let before = now;
        let key = match input::wait() {
            Input::Key(key) => key,
            Input::Click(column, y) => {
                // An entry, another title, or anything else, which closes the menu. So does its own title.
                if column >= at && column < at + width && y > TOP && y <= TOP + count * ROW {
                    break Answer::Chosen((y - TOP - 1) / ROW);
                }
                match title_at(column, y) {
                    Some(m) if m != menu => break Answer::Other(m),
                    _ => break Answer::Closed,
                }
            }
        };
        match key {
            code::RETURN if count != 0 => break Answer::Chosen(now),
            code::STOP | code::ARROW => break Answer::Closed,
            code::LEFT => break Answer::Left,
            code::RIGHT => break Answer::Right,
            code::DOWN => now = if now + 1 >= count { 0 } else { now + 1 },
            code::UP => now = if now == 0 { count.saturating_sub(1) } else { now - 1 },
            key => {
                if let Some((m, entry)) = with_key(key) {
                    if m == menu {
                        break Answer::Chosen(entry);
                    }
                }
            }
        }
        if now != before {
            show_entry(before, 0);
            show_entry(now, TURNED);
        }
    };
    layer.close();
    show_title(column, title, 0);
    answer
}

/// What is printed on the key.
pub(crate) fn key_name(key: u8, to: &mut [u8; 2]) -> &str {
    *to = match key {
        code::SPACE => return "SPACE",
        code::RETURN => return "RETURN",
        code::DELETE => return "DEL",
        code::INSERT => return "INST",
        code::HOME => return "HOME",
        code::CLEAR => return "CLR",
        code::STOP => return "STOP",
        0x85..=0x88 => [b'F', b'1' + (key - 0x85) * 2],
        0x89..=0x8C => [b'F', b'2' + (key - 0x89) * 2],
        0xC1..=0xDA => [key - 0x80, 0],
        0x5C | 0x5E | 0x5F => return "",
        0x21..=0x5F => [key, 0],
        _ => return "",
    };
    // SAFETY: ASCII.
    unsafe { core::str::from_utf8_unchecked(to.get(..if to[1] == 0 { 1 } else { 2 }).unwrap_or(&[])) }
}
