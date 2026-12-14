// A question above a window, and the shadows of both.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    let mut desk = ui::Desk::open("Picture test");
    desk.window("A window with text");
    for row in 0..14 {
        desk.text(row, 4, "The quick brown fox jumps over the lazy dog: 0123456789");
    }
    desk.confirm("Delete", "Really delete \"Disk drive 1541-II\"? There are 4 left, and nobody makes them any more.", "Delete");
}
