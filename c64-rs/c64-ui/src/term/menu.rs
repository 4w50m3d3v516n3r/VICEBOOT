//! The action bar with its menus, the key bar, and the commands typed on the command line.

use core::cell::Cell;

use c64_kernal::petscii;

use super::screen::{self, BAR, Covered, KEYS, TURNED, columns};
use super::{NAME_AT, Terminal, command, keys, say, theme};
use crate::input::{self, Input, code};
use crate::line::{Byte, Shared, byte};
use crate::menu::{self, Menu};

impl Terminal {
    /// Waits until somebody chooses something from the menus, and gives what belongs to it.
    ///
    /// The titles of the menus stand in the action bar at the top. There are three ways to choose:
    /// - **a function key**: the key bar at the bottom shows the entries that have one, `F1=New F7=End`;
    /// - **the menus**: `←`, cursor up, or RETURN on an empty command line opens the first one (or the one opened
    ///   last while this `choose` waits); the cursor keys go through it and to the others, RETURN or the entry's number chooses, RUN/STOP closes;
    /// - **a command**: people type the first word of an entry on the command line, `new` or `END`, and press RETURN.
    ///   A word that no entry has gives a message, and nothing happens.
    ///
    /// The pointer works too, with a joystick in port 2 or a 1351 mouse in port 1: a click at a title opens its menu, at
    /// an entry chooses it, at `F1=New` in the key bar does what F1 does.
    ///
    /// The letters and the cursor keys left and right belong to the command line here. So an entry whose key is a letter
    /// can only be chosen in its menu or by its command; give your entries function keys.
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
    /// let mut terminal = ui::Terminal::open("Inventory");
    /// loop {
    ///     match terminal.choose(MENUS) {
    ///         Action::New => { /* ... */ }
    ///         Action::Delete => { /* ... */ }
    ///         Action::End => break,
    ///     }
    /// }
    /// ```
    ///
    /// Only the menus run meanwhile: your program goes on when something is chosen. Panics if an action has more than
    /// about 250 bytes (take a number or an `enum`), or if a menu that opens has more than 22 entries.
    pub fn choose<A: Copy>(&mut self, menus: &[Menu<A>]) -> A {
        menu::use_menus(menus);
        begin();
        loop {
            if let Got::Chosen(chosen) = menu_input(input::wait(), false) {
                return menu::action(menus, chosen);
            }
        }
    }
}

/// What a key or a click has done.
pub(crate) enum Got {
    Chosen((u8, u8)),
    /// A command of a list: `UP`, `DOWN`, `TOP` or `BOTTOM`.
    Page(Page),
    Nothing,
}

#[derive(Clone, Copy)]
pub(crate) enum Page {
    Up,
    Down,
    Top,
    Bottom,
}

/// How many menus there are, and the one that was open last.
static COUNT: Byte = byte();
static OPEN: Byte = byte();
/// Where each title begins and ends in the bar: up to 20 of them fit.
static STARTS: Shared<[Cell<u8>; 20]> = Shared([const { Cell::new(0) }; 20]);
static ENDS: Shared<[Cell<u8>; 20]> = Shared([const { Cell::new(0) }; 20]);
/// The function keys in the key bar: the KERNAL's code of each, and the column where its part ends.
static BAR_KEYS: Shared<[Cell<u8>; 8]> = Shared([const { Cell::new(0) }; 8]);
static BAR_ENDS: Shared<[Cell<u8>; 8]> = Shared([const { Cell::new(0) }; 8]);

/// The menus of `menu::use_menus` into the bar, their function keys into the key bar, and an empty command line.
#[inline(never)]
pub(crate) fn begin() {
    bar();
    key_bar();
    command::begin();
    command::draw(true);
}

fn bar() {
    let t = theme();
    let end = NAME_AT.get().saturating_sub(1);
    screen::line(BAR, 0, b"", end, t.bar as u8);
    let (mut column, mut m) = (1u8, 0u8);
    while let Some(title) = menu::title_of(m) {
        let n = screen::put(BAR, column, title.as_bytes(), end.saturating_sub(column), t.bar as u8);
        let (Some(start), Some(stop)) = (STARTS.get(m as usize), ENDS.get(m as usize)) else { break };
        start.set(column);
        stop.set(column.wrapping_add(n));
        column = column.saturating_add(n).saturating_add(2);
        m += 1;
    }
    COUNT.set(m);
    OPEN.set(0);
}

/// The KERNAL's code of F1 to F8: F1, F3, F5, F7 are $85 to $88, F2, F4, F6, F8 are $89 to $8C.
fn function_key(n: u8) -> u8 {
    code::F1.wrapping_add(n.wrapping_sub(1) >> 1).wrapping_add(if n & 1 == 0 { 4 } else { 0 })
}

/// The first word of an entry's text: up to a space or `.`.
fn first_word(text: &str) -> &[u8] {
    let t = text.as_bytes();
    t.get(..t.iter().position(|b| *b == b' ' || *b == b'.').unwrap_or(t.len())).unwrap_or(t)
}

/// `F1=New F7=End`: the entries with function keys, F1 to F8, as many as fit whole. Straight onto the screen, piece by
/// piece: indexing a buffer could panic, and that would bring Rust's formatting into every program, 3 KB.
#[inline(never)]
fn key_bar() {
    keys(b"");
    let color = theme().keys as u8;
    let (mut end, mut slot) = (0u8, 0usize);
    for f in 1..=8u8 {
        let key = function_key(f);
        let Some(entry) = menu::with_key(key).and_then(|(m, e)| menu::entry(m, e)) else { continue };
        let word = first_word(entry.text);
        // A space between two, then `Fn=` and the word.
        let at = if end == 0 { 0 } else { end.wrapping_add(1) };
        let width = screen::width(word);
        if at as u16 + 3 + width as u16 > columns() as u16 {
            break;
        }
        screen::put(KEYS, at, &[b'F', b'0'.wrapping_add(f), b'='], 3, color);
        end = at.wrapping_add(3).wrapping_add(screen::put(KEYS, at.wrapping_add(3), word, width, color));
        if let (Some(k), Some(e)) = (BAR_KEYS.get(slot), BAR_ENDS.get(slot)) {
            k.set(key);
            e.set(end);
        }
        slot += 1;
    }
    for rest in BAR_KEYS.get(slot..).unwrap_or(&[]) {
        rest.set(0);
    }
}

/// What a key or a click does: an entry's key, the menus, the command line. `list`: the commands of a list are known
/// too, and the cursor keys up and down are the list's.
#[inline(never)]
pub(crate) fn menu_input(input: Input, list: bool) -> Got {
    let mut open = OPEN.get();
    match input {
        Input::Key(key) => {
            if !typing(key) {
                if let Some(found) = menu::with_key(key) {
                    return Got::Chosen(found);
                }
            }
            match key {
                code::ARROW => {}
                code::UP if !list => {}
                code::RETURN if !command::text().is_empty() => return run_command(list),
                code::RETURN => {}
                _ => {
                    command::key(key);
                    return Got::Nothing;
                }
            }
        }
        Input::Click(column, y) => {
            let (column, row) = (super::clicked(column), y >> 3);
            if row == KEYS {
                return clicked_key(column);
            }
            match title_at(column, row) {
                Some(m) => open = m,
                None => return Got::Nothing,
            }
        }
    }
    let count = COUNT.get();
    if count == 0 {
        return Got::Nothing;
    }
    let chosen = loop {
        match pull_down(open) {
            Answer::Chosen(entry) => break Got::Chosen((open, entry)),
            Answer::Closed => break Got::Nothing,
            Answer::Left => open = if open == 0 { count.wrapping_sub(1) } else { open.wrapping_sub(1) },
            Answer::Right => open = if open.wrapping_add(1) == count { 0 } else { open.wrapping_add(1) },
            Answer::Other(m) => open = m,
        }
    };
    OPEN.set(open);
    command::draw(true);
    chosen
}

/// Does this key go to the command line?
fn typing(key: u8) -> bool {
    matches!(key, code::DELETE | code::LEFT | code::RIGHT | code::HOME | code::CLEAR | code::INSERT) || petscii::to_ascii(key).is_some()
}

/// A click into the key bar: the function key whose part is there.
fn clicked_key(column: u8) -> Got {
    let mut start = 0;
    for (key, end) in BAR_KEYS.iter().zip(BAR_ENDS.iter()) {
        let key = key.get();
        if key == 0 {
            break;
        }
        if column >= start && column < end.get() {
            if let Some(found) = menu::with_key(key) {
                return Got::Chosen(found);
            }
        }
        start = end.get();
    }
    Got::Nothing
}

/// What was typed on the command line: an entry's first word, or one of a list's commands.
#[inline(never)]
fn run_command(list: bool) -> Got {
    let typed = command::text().as_bytes();
    let mut found = Got::Nothing;
    let mut m = 0;
    'menus: while menu::title_of(m).is_some() {
        let mut n = 0;
        while let Some(entry) = menu::entry(m, n) {
            if command::is(typed, entry.text.as_bytes()) {
                found = Got::Chosen((m, n));
                break 'menus;
            }
            n += 1;
        }
        m += 1;
    }
    if list && matches!(found, Got::Nothing) {
        // A table in memory: an array here would be put together on the stack each time.
        static PAGES: [(&[u8], Page); 4] = [(b"UP", Page::Up), (b"DOWN", Page::Down), (b"TOP", Page::Top), (b"BOTTOM", Page::Bottom)];
        for (word, page) in PAGES.iter() {
            if command::is(typed, word) {
                found = Got::Page(*page);
            }
        }
    }
    if matches!(found, Got::Nothing) {
        // The word behind the text, straight onto the screen (see `key_bar`).
        const UNKNOWN: &[u8] = b"Unknown command: ";
        say(UNKNOWN, true);
        let at = 1 + UNKNOWN.len() as u8;
        screen::put(screen::MESSAGE, at, typed, columns() - at, theme().error as u8);
    } else {
        say(b"", false);
        command::begin();
        command::draw(true);
    }
    found
}

/// Whose title is at this place?
fn title_at(column: u8, row: u8) -> Option<u8> {
    if row != BAR {
        return None;
    }
    (0..COUNT.get()).find(|m| column >= start_of(*m) && column < end_of(*m))
}

fn start_of(menu: u8) -> u8 {
    STARTS.get(menu as usize).map_or(0, Cell::get)
}

fn end_of(menu: u8) -> u8 {
    ENDS.get(menu as usize).map_or(0, Cell::get)
}

enum Answer {
    Chosen(u8),
    Closed,
    Left,
    Right,
    /// Somebody has clicked at this title.
    Other(u8),
}

// The open menu: which one, where it is, and how wide its parts are.
static MENU: Byte = byte();
static LEFT: Byte = byte();
static INSIDE: Byte = byte();
static TEXT: Byte = byte();
/// The box begins in the row of the dashed line, its entries one row lower.
const TOP: u8 = 1;
const MOST: u8 = 22;

/// The title in the bar, reversed or not.
fn mark(menu: u8) {
    let start = start_of(menu);
    screen::turn(BAR, start.saturating_sub(1), end_of(menu).saturating_sub(start).wrapping_add(2));
}

/// An entry of the open menu: ` 1. New ...    F1 `.
#[inline(never)]
fn show_entry(n: u8, chosen: bool) {
    let Some(e) = menu::entry(MENU.get(), n) else { return };
    let color = theme().bar as u8 | if chosen { TURNED } else { 0 };
    // At most 22 entries, 80 columns: no sum here can overflow.
    let (row, left, inside) = ((TOP + 1).wrapping_add(n), LEFT.get().wrapping_add(1), INSIDE.get());
    screen::line(row, left, b"", inside, color);
    if n < 9 {
        screen::put(row, left.wrapping_add(1), &[b'1'.wrapping_add(n), b'.'], 2, color);
    }
    screen::put(row, left.wrapping_add(4), e.text.as_bytes(), TEXT.get(), color);
    let mut name = [0; 2];
    let name = menu::key_name(e.key, &mut name).as_bytes();
    let width = screen::width(name);
    screen::put(row, left.wrapping_add(inside).wrapping_sub(1).wrapping_sub(width), name, width, color);
}

fn pull_down(m: u8) -> Answer {
    let (mut count, mut text, mut key) = (0u8, 0u8, 0u8);
    while let Some(e) = menu::entry(m, count) {
        let mut name = [0; 2];
        text = text.max(screen::width(e.text.as_bytes()));
        key = key.max(screen::width(menu::key_name(e.key, &mut name).as_bytes()));
        count += 1;
    }
    if count > MOST {
        too_long();
    }
    // ` 1. ` before the text, two spaces and the key behind it, one more space: and the frame. Texts and keys have at
    // most 255 characters: in 16 bits no sum overflows.
    let gap = if key == 0 { 0 } else { 2 };
    let inside = (5 + text as u16 + gap + key as u16).min(columns() as u16 - 2) as u8;
    let text = inside.saturating_sub(5 + gap as u8).saturating_sub(key);
    let width = inside + 2;
    let left = start_of(m).saturating_sub(2).min(columns() - width);
    MENU.set(m);
    LEFT.set(left);
    INSIDE.set(inside);
    TEXT.set(text);
    mark(m);
    let covered = Covered::open(TOP, left, width, count + 2);
    screen::frame(TOP, left, width, count + 2, b"", theme().line as u8);
    for entry in 0..count {
        show_entry(entry, entry == 0);
    }
    let mut now = 0;
    let answer = loop {
        let before = now;
        let key = match input::wait() {
            Input::Key(key) => key,
            Input::Click(column, y) => {
                let (column, row) = (super::clicked(column), y >> 3);
                if column > left && column < left + width - 1 && row > TOP && row <= TOP + count {
                    break Answer::Chosen(row.wrapping_sub(TOP + 1));
                }
                match title_at(column, row) {
                    Some(other) if other != m => break Answer::Other(other),
                    _ => break Answer::Closed,
                }
            }
        };
        match key {
            code::RETURN if count != 0 => break Answer::Chosen(now),
            code::STOP | code::ARROW => break Answer::Closed,
            code::LEFT => break Answer::Left,
            code::RIGHT => break Answer::Right,
            code::DOWN => now = if now.wrapping_add(1) >= count { 0 } else { now.wrapping_add(1) },
            code::UP => now = if now == 0 { count.saturating_sub(1) } else { now.wrapping_sub(1) },
            b'1'..=b'9' if key.wrapping_sub(b'1') < count => break Answer::Chosen(key.wrapping_sub(b'1')),
            key => {
                if let Some((other, entry)) = menu::with_key(key) {
                    if other == m {
                        break Answer::Chosen(entry);
                    }
                }
            }
        }
        if now != before {
            show_entry(before, false);
            show_entry(now, true);
        }
    };
    covered.close();
    mark(m);
    answer
}

#[cold]
fn too_long() -> ! {
    panic!("ui::Terminal: at most 22 entries fit into a menu")
}
