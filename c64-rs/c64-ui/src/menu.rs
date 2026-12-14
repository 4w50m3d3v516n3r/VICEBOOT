use c64_kernal::keyboard::Key;

use crate::Desk;
use crate::input::{self, Input};
use crate::paint::{self, HEIGHT, Layer, TURNED};

/// One line of a [`Menu`]: what it says, the key that does the same, and what [`Desk::choose`] gives you for it.
///
/// ```ignore
/// #[derive(Clone, Copy)]
/// enum Action { New, End }
///
/// const NEW: ui::Entry<Action> = ui::Entry::new("New ...", Key::F(1), Action::New);
/// ```
pub struct Entry<A> {
    text: &'static str,
    key: Key,
    action: A,
}

impl<A> Entry<A> {
    /// The key also works while the menu is closed. The function keys are best for that: people can type letters somewhere else.
    ///
    /// ```ignore
    /// let end = ui::Entry::new("End", Key::F(7), 0);
    /// ```
    pub const fn new(text: &'static str, key: Key, action: A) -> Entry<A> {
        Entry { text, key, action }
    }
}

/// A menu that drops down from the bar at the top: see [`Desk::choose`].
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
    pub const fn new(title: &'static str, entries: &'static [Entry<A>]) -> Menu<A> {
        Menu { title, entries }
    }
}

/// The same for menus with any kind of action: so the code below exists only once.
pub(crate) trait Menus {
    fn title(&self, menu: u8) -> Option<&'static str>;
    fn entry(&self, menu: u8, entry: u8) -> Option<(&'static str, Key)>;
}

impl<A> Menus for &[Menu<A>] {
    fn title(&self, menu: u8) -> Option<&'static str> {
        self.get(menu as usize).map(|m| m.title)
    }

    fn entry(&self, menu: u8, entry: u8) -> Option<(&'static str, Key)> {
        self.get(menu as usize)?.entries.get(entry as usize).map(|e| (e.text, e.key))
    }
}

impl Desk {
    /// Waits until somebody chooses something from the menus, and gives what belongs to it.
    ///
    /// A menu opens with RETURN, cursor down or the key `←`. Then the cursor keys go through it and to the other menus,
    /// RETURN chooses, and RUN/STOP closes it. Or somebody presses the key of an entry at once.
    ///
    /// The pointer does it too, with a joystick in port 2 or a 1351 mouse in port 1: it appears as soon as somebody moves
    /// it, and fire or the left button clicks. (It is made of the sprites 0 and 1.)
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
    /// Panics if there is no entry at all.
    pub fn choose<A: Copy>(&mut self, menus: &[Menu<A>]) -> A {
        let (menu, entry) = choose(&menus);
        let entry = menus.get(menu as usize).and_then(|m| m.entries.get(entry as usize));
        entry.expect("ui: these menus have no entry").action
    }
}

/// Which entry has this key.
fn with_key(menus: &dyn Menus, key: Key) -> Option<(u8, u8)> {
    let mut menu = 0;
    while menus.title(menu).is_some() {
        let mut entry = 0;
        while let Some((_, k)) = menus.entry(menu, entry) {
            if k == key {
                return Some((menu, entry));
            }
            entry += 1;
        }
        menu += 1;
    }
    None
}

fn choose(menus: &dyn Menus) -> (u8, u8) {
    let mut column = 0;
    let mut menu = 0;
    while let Some(title) = menus.title(menu) {
        column += show_title(column, title, 0);
        menu += 1;
    }
    let mut open = 0;
    loop {
        match input::wait() {
            Input::Key(key) => {
                if let Some(found) = with_key(menus, key) {
                    return found;
                }
                if !matches!(key, Key::Return | Key::Down | Key::Char('←')) || menu == 0 {
                    continue;
                }
            }
            Input::Click(column, y) => match title_at(menus, column, y) {
                Some(menu) => open = menu,
                None => continue,
            },
        }
        loop {
            match pull_down(menus, open) {
                Answer::Chosen(entry) => return (open, entry),
                Answer::Closed => break,
                Answer::Left => open = if open == 0 { menu - 1 } else { open - 1 },
                Answer::Right => open = if open + 1 == menu { 0 } else { open + 1 },
                Answer::Other(menu) => open = menu,
            }
        }
    }
}

/// Whose title is at this place?
fn title_at(menus: &dyn Menus, column: u8, y: u8) -> Option<u8> {
    let (mut menu, mut end) = (0, 0);
    while let Some(title) = menus.title(menu) {
        end += title_columns(title);
        if column < end && y < TOP {
            return Some(menu);
        }
        menu += 1;
    }
    None
}

/// Writes the title into the bar. Gives its width in columns.
fn show_title(column: u8, title: &str, turn: u8) -> u8 {
    let columns = title_columns(title);
    paint::clear();
    paint::text(8, columns as u16 * 8, title);
    paint::show(column, 0, columns, 3, 2, turn);
    columns
}

/// With 8 dots to the left and at least 7 to the right.
fn title_columns(title: &str) -> u8 {
    (paint::width(title).min(296) + 22 >> 3) as u8
}

enum Answer {
    Chosen(u8),
    Closed,
    Left,
    Right,
    /// Somebody has clicked at this title.
    Other(u8),
}

/// An open menu: where it is.
struct Open<'a> {
    menus: &'a dyn Menus,
    menu: u8,
    column: u8,
    width: u8,
}

/// The line where the menus begin: that of the bar.
const TOP: u8 = 14;
/// An entry with an empty line above and below.
const ROW: u8 = HEIGHT + 2;

impl Open<'_> {
    fn show(&self, entry: u8, turn: u8) {
        let Some((text, key)) = self.menus.entry(self.menu, entry) else { return };
        let dots = self.width as u16 * 8 - 8;
        let y = TOP + 1 + entry * ROW;
        paint::clear();
        paint::text(10, dots, text);
        let mut name = [0; 8];
        let name = key_name(key, &mut name);
        paint::text(dots - 2 - paint::width(name), dots, name);
        paint::show(self.column, y, self.width, 1, 1, turn);
        // The sides of the frame. The dark entry has them already.
        paint::darken(self.column, y, ROW, 0x80);
        paint::darken(self.column + self.width - 1, y, ROW, 0x01);
    }
}

fn pull_down(menus: &dyn Menus, menu: u8) -> Answer {
    let Some(title) = menus.title(menu) else { return Answer::Closed };
    let mut column = 0;
    for m in 0..menu {
        column += menus.title(m).map_or(0, title_columns);
    }
    let (mut count, mut dots) = (0, 0);
    while let Some((text, key)) = menus.entry(menu, count) {
        let mut name = [0; 8];
        dots = dots.max(paint::width(text) + paint::width(key_name(key, &mut name)));
        count += 1;
    }
    // 2 dots at both sides, at least 12 between the text and the key; and the frame.
    let width = ((dots.min(280) + 16 + 7 >> 3) as u8 + 2).max(title_columns(title));
    let at = column.min(39u8.saturating_sub(width));
    let open = Open { menus, menu, column: at, width };
    show_title(column, title, TURNED);
    let layer = Layer::open(at, TOP, width, count * ROW + 2);
    for entry in 0..count {
        open.show(entry, if entry == 0 { TURNED } else { 0 });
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
                match title_at(menus, column, y) {
                    Some(m) if m != menu => break Answer::Other(m),
                    _ => break Answer::Closed,
                }
            }
        };
        match key {
            Key::Return if count != 0 => break Answer::Chosen(now),
            Key::Stop | Key::Char('←') => break Answer::Closed,
            Key::Left => break Answer::Left,
            Key::Right => break Answer::Right,
            Key::Down => now = if now + 1 >= count { 0 } else { now + 1 },
            Key::Up => now = if now == 0 { count.saturating_sub(1) } else { now - 1 },
            key => {
                if let Some((m, entry)) = with_key(menus, key) {
                    if m == menu {
                        break Answer::Chosen(entry);
                    }
                }
            }
        }
        if now != before {
            open.show(before, 0);
            open.show(now, TURNED);
        }
    };
    layer.close();
    show_title(column, title, 0);
    answer
}

/// What is printed on the key.
fn key_name(key: Key, to: &mut [u8; 8]) -> &str {
    match key {
        Key::F(n) => {
            to[0] = b'F';
            to[1] = b'0' + n % 10;
        }
        Key::Char(' ') => return "SPACE",
        Key::Char(c) if c.is_ascii() => to[0] = (c as u8).to_ascii_uppercase(),
        Key::Return => return "RETURN",
        Key::Delete => return "DEL",
        Key::Insert => return "INST",
        Key::Home => return "HOME",
        Key::Clear => return "CLR",
        Key::Stop => return "STOP",
        _ => {}
    }
    // SAFETY: ASCII.
    unsafe { core::str::from_utf8_unchecked(to.get(..if to[0] == 0 { 0 } else if to[1] == 0 { 1 } else { 2 }).unwrap_or(&[])) }
}
