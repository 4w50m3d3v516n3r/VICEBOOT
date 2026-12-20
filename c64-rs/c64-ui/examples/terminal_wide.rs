// The terminal in 80 columns: the same panel as in `terminal`, with room for two columns of values.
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
    Find,
    Print,
}

const MENUS: &[ui::Menu<Action>] = &[
    ui::Menu::new("Stock", &[
        ui::Entry::new("New article", Key::F(5), Action::New),
        ui::Entry::new("Change ...", Key::F(7), Action::Change),
        ui::Entry::new("Find ...", Key::F(2), Action::Find),
        ui::Entry::new("End", Key::F(3), Action::End),
    ]),
    ui::Menu::new("Print", &[ui::Entry::new("Print the list", Key::F(6), Action::Print)]),
    ui::Menu::new("Help", &[ui::Entry::new("Help", Key::F(1), Action::Help)]),
];

/// A label with its dots, and a value behind it, from `column` on.
fn line(terminal: &mut Terminal, row: u8, column: u8, label: &str, value: &str) {
    terminal.write(row, column, label, Color::Cyan);
    terminal.write(row, column + 22, value, Color::White);
}

fn start() {
    let mut terminal = Terminal::open_wide("STOCK 1.0");
    terminal.window("Inventory - Main Panel");
    line(&mut terminal, 1, 2, "Shop . . . . . . . .", "Commodore Corner");
    line(&mut terminal, 2, 2, "Articles . . . . . .", "1,284");
    line(&mut terminal, 3, 2, "Value  . . . . . . .", "38,410.50");
    line(&mut terminal, 4, 2, "Ordered  . . . . . .", "12, due Friday");
    line(&mut terminal, 1, 42, "Drive  . . . . . . .", "8, 1541-II");
    line(&mut terminal, 2, 42, "Saved  . . . . . . .", "1985-06-14");
    line(&mut terminal, 3, 42, "Sold today . . . . .", "17");
    line(&mut terminal, 4, 42, "Below stock  . . . .", "3 articles");
    terminal.note(6, 2, "Choose with a function key, from the menus (RETURN), or type a command:");
    terminal.write(8, 4, "NEW     a new article", Color::Yellow);
    terminal.write(9, 4, "CHANGE  change one", Color::Yellow);
    terminal.write(10, 4, "FIND    look for one by its name", Color::Yellow);
    terminal.write(8, 42, "PRINT   the whole list", Color::Yellow);
    terminal.write(9, 42, "END     leave the program", Color::Yellow);
    terminal.write(12, 2, "Small letters, CAPITALS, the digits 0123456789", Color::LightGray);
    terminal.write(13, 2, "and the signs ! \" # $ % & ' ( ) * + , - . / : ; < = > ? @ [ ] ^ _ | £", Color::LightGray);
    loop {
        match terminal.choose(MENUS) {
            Action::Help => terminal.message("Help", "Each panel says what you can do. F3 or END always goes back."),
            Action::End => break,
            Action::New | Action::Change | Action::Find | Action::Print => terminal.say("Not in this example."),
        }
    }
}
