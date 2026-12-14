// A desk with menus and a window, and a question before something gets lost.
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::{Desk, Entry, Menu};

c64::main!(start);

/// What somebody can choose from the menus.
#[derive(Clone, Copy)]
enum Action {
    Fill,
    Delete,
    About,
    End,
}

const MENUS: &[Menu<Action>] = &[
    Menu::new("Stock", &[Entry::new("Delete the last ...", Key::F(1), Action::Delete), Entry::new("Fill it up again", Key::F(3), Action::Fill)]),
    Menu::new("Program", &[Entry::new("About ...", Key::F(5), Action::About), Entry::new("End", Key::F(7), Action::End)]),
];

const ARTICLES: [&str; 6] = ["Floppy disks, box of ten", "Joystick, two buttons", "Datasette 1530", "Printer ribbon MPS 801", "Disk drive 1541-II", "Colour monitor 1702"];

fn start() {
    let mut count = ARTICLES.len();
    let mut desk = Desk::open("Inventory");
    desk.window("Articles");
    loop {
        // An empty text for the rows behind the last article.
        for (i, article) in ARTICLES.into_iter().enumerate() {
            desk.text(i as u8 + 1, 8, if i < count { article } else { "" });
        }
        match desk.choose(MENUS) {
            Action::Delete if count == 0 => desk.message("Delete", "There is nothing left."),
            Action::Delete => {
                if desk.confirm("Delete", "Really delete the last article? Your customers may miss it.", "Delete") {
                    count -= 1;
                }
            }
            Action::Fill => count = ARTICLES.len(),
            Action::About => desk.message("About", "A desk for the C64, written in Rust."),
            Action::End => return,
        }
    }
}
