//! c64::ui::Terminal: the action bar, menus, function keys, commands, boxes, text and colours.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{self, Theme};

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

const F3: u8 = 0x86;
const F5: u8 = 0x87;
const ARROW: u8 = 0x5F;

const MENUS: &[ui::Menu<u8>] = &[
    ui::Menu::new("File", &[ui::Entry::new("New article", Key::F(5), 10), ui::Entry::new("Change ...", Key::F(7), 11), ui::Entry::new("End", Key::F(3), 12)]),
    ui::Menu::new("Help", &[ui::Entry::new("Help", Key::F(1), 20), ui::Entry::new("About", Key::Char('a'), 21)]),
];

/// What `choose` gives after these steps.
#[track_caller]
fn chosen(terminal: &mut ui::Terminal, steps: &'static [Do]) -> u8 {
    play(steps);
    let got = terminal.choose(MENUS);
    played();
    got
}

fn menus() {
    let mut terminal = new_terminal();
    // The bar and the keys.
    is(chosen(&mut terminal, &[Press(&[F3])]) == 12);
    is(shows(0, 0, " File  Help"));
    is(shows(0, 35, "Test"));
    is(shows(24, 0, "F1=Help F3=End F5=New F7=Change "));
    is(shows(23, 0, "Command ===> ________"));
    // Commands: the first word of an entry, big or small.
    is(chosen(&mut terminal, &[Type("end"), Press(&[RETURN])]) == 12);
    is(chosen(&mut terminal, &[Type("NEW"), Press(&[RETURN])]) == 10);
    is(chosen(&mut terminal, &[Type("about"), Press(&[RETURN])]) == 21);
    // A letter is for the command line, not for the entry with that key.
    is(chosen(&mut terminal, &[Type("a"), Press(&[DEL, F1])]) == 20);
    // An unknown command: a message, which stays until a command works.
    is(chosen(&mut terminal, &[Type("ends"), Press(&[RETURN, F3])]) == 12);
    is(shows(22, 1, "Unknown command: ends"));
    is(color_at(22, 1) == Theme::TERMINAL.error as u8);
    // The menus: RETURN on an empty line opens the first one, the cursor keys go through it.
    is(chosen(&mut terminal, &[Press(&[RETURN, DOWN, RETURN])]) == 11);
    // `←` opens the one opened last; to the right is the other one; a number chooses.
    is(chosen(&mut terminal, &[Press(&[ARROW, RIGHT, b'2'])]) == 21);
    // Each `choose` begins again at the first menu. RUN/STOP closes it; cursor up opens it again, and up wraps round to
    // its last entry.
    is(chosen(&mut terminal, &[Press(&[ARROW, STOP, UP, UP, RETURN])]) == 12);
    // The function key of an entry in another menu, while one is open.
    is(chosen(&mut terminal, &[Press(&[ARROW, F5])]) == 10);
    // The pointer: a title, then an entry; and `F3=End` in the key bar.
    static TITLE_THEN_ENTRY: [Do; 2] = [at(2, 0), at(3, 4)];
    static KEY_BAR: [Do; 1] = [at(10, 24)];
    is(chosen(&mut terminal, &TITLE_THEN_ENTRY) == 12);
    is(chosen(&mut terminal, &KEY_BAR) == 12);
}

/// The screen before and after: the characters and their colours.
fn sum() -> u32 {
    (0x0400u16..0x07E8).map(|a| unsafe { core::ptr::read_volatile(a as *const u8) } as u32 * ((a as u32 & 7) + 1)).sum::<u32>()
        + (0xD800u16..0xDBE8).map(|a| (unsafe { core::ptr::read_volatile(a as *const u8) } & 15) as u32).sum::<u32>()
}

fn boxes() {
    let mut terminal = new_terminal();
    terminal.window("Boxes");
    terminal.text(0, 2, "Behind the box");
    let before = sum();
    play(&[Press(&[RETURN])]);
    terminal.message("Note", "A text long enough to be broken into more than one line of the box.");
    played();
    is(sum() == before);
    // "Cancel" first; to the other one with a cursor key.
    play(&[Press(&[RETURN])]);
    is(!terminal.confirm("Delete", "Really?", "Delete"));
    played();
    play(&[Press(&[RIGHT, RETURN])]);
    is(terminal.confirm("Delete", "Really?", "Delete"));
    played();
    play(&[Press(&[STOP])]);
    is(!terminal.confirm("Delete", "Really?", "Delete"));
    played();
    is(sum() == before);
}

fn text() {
    let mut terminal = new_terminal();
    terminal.window("A title");
    is(shows(2, 16, "A title"));
    is(color_at(2, 16) == Theme::TERMINAL.title as u8);
    terminal.text(0, 3, "Hello, World");
    is(shows(3, 3, "Hello, World") && color_at(3, 3) == Theme::TERMINAL.text as u8);
    terminal.write(0, 18, "@ 5", Color::Yellow);
    is(shows(3, 3, "Hello, World   @ 5") && color_at(3, 18) == Color::Yellow as u8);
    terminal.note(1, 0, "a_b");
    is(shows(4, 0, "a_b") && color_at(4, 0) == Theme::TERMINAL.note as u8);
    // A new text empties its row.
    terminal.text(0, 0, "x");
    is(shows(3, 0, "x                   "));
    // What doesn't fit is left out: rows beyond 18, columns beyond 39.
    terminal.text(19, 0, "never");
    is(shows(22, 0, "     "));
    terminal.text(18, 36, "abcdef");
    is(shows(21, 36, "abcd") && shows(22, 0, " "));
    terminal.say("Saved.");
    is(shows(22, 1, "Saved.") && color_at(22, 1) == Theme::TERMINAL.message as u8);
    // Characters that the font lacks.
    terminal.text(5, 0, "£{é}");
    is(screen(8, 0) == 0x1C && screen(8, 1) == b'?' && screen(8, 2) == b'?' && screen(8, 3) == b'?');
    // Another theme: everything again in its colours.
    terminal.set_theme(Theme::GREEN);
    is(vic::BORDER.read() == Color::Black);
    is(color_at(1, 0) == Theme::GREEN.line as u8 && color_at(23, 0) == Theme::GREEN.label as u8 && color_at(0, 35) == Theme::GREEN.bar as u8);
    is(shows(0, 35, "Test") && shows(3, 0, "                "));
    terminal.set_theme(Theme::AMBER);
    is(color_at(1, 0) == Theme::AMBER.line as u8);
    terminal.set_theme(Theme::TERMINAL);
}

c64_test::tests_small!(menus, boxes, text);
