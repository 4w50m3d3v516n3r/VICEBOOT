// A desk with a window on it.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const ARTICLES: [&str; 6] = ["Floppy disks, box of ten", "Joystick, two buttons", "Datasette 1530", "Printer ribbon MPS 801", "Disk drive 1541-II", "Colour monitor 1702"];

fn start() {
    let mut desk = ui::Desk::open("Inventory");
    desk.window("Articles");
    for (row, article) in ARTICLES.into_iter().enumerate() {
        desk.text(row as u8 + 1, 8, article);
    }
    desk.text(9, 8, "Press a key.");
    keyboard::wait_key();
}
