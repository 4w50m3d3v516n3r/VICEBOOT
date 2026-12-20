// A program's main panel in the terminal look: menus in the action bar, a panel, the command line and the keys.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{self, Terminal};

c64::main!(start);

#[derive(Clone, Copy)]
enum Action {
    Help,
    End,
    New,
    Change,
    Print,
}

const MENUS: &[ui::Menu<Action>] = &[
    ui::Menu::new("Stock", &[
        ui::Entry::new("New article", Key::F(5), Action::New),
        ui::Entry::new("Change ...", Key::F(7), Action::Change),
        ui::Entry::new("End", Key::F(3), Action::End),
    ]),
    ui::Menu::new("Print", &[ui::Entry::new("Print the list", Key::F(6), Action::Print)]),
    ui::Menu::new("Help", &[ui::Entry::new("Help", Key::F(1), Action::Help)]),
];

/// A label with its dots, and a value behind it.
fn line(terminal: &mut Terminal, row: u8, label: &str, value: &str) {
    terminal.write(row, 1, label, Color::Cyan);
    terminal.write(row, 22, value, Color::White);
}

fn start() {
    let mut terminal = Terminal::open("STOCK 1.0");
    terminal.window("Inventory - Main Panel");
    line(&mut terminal, 1, "Shop . . . . . . . .", "Commodore Corner");
    line(&mut terminal, 2, "Articles . . . . . .", "1,284");
    line(&mut terminal, 3, "Value  . . . . . . .", "38,410.50");
    line(&mut terminal, 4, "Ordered  . . . . . .", "12, due Friday");
    terminal.note(6, 1, "Choose with a function key, from the");
    terminal.note(7, 1, "menus (RETURN), or type a command:");
    terminal.write(9, 3, "NEW     a new article", Color::Yellow);
    terminal.write(10, 3, "CHANGE  change one", Color::Yellow);
    terminal.write(11, 3, "PRINT   the whole list", Color::Yellow);
    terminal.write(12, 3, "END     leave the program", Color::Yellow);
    loop {
        match terminal.choose(MENUS) {
            Action::Help => terminal.message("Help", "Each panel says what you can do. F3 or END always goes back."),
            Action::End => break,
            Action::New | Action::Change | Action::Print => terminal.say("Not in this example."),
        }
    }
}
