// The pointer above a menu that it has opened with a click. (The program plays the mouse itself.)
#![no_std]
#![no_main]

use c64::mem::ZeroPage;
use c64::prelude::*;
use c64::ui::{Desk, Entry, Lines, Menu, play_lines};

c64::main!(start);

const MENUS: &[Menu<u8>] = &[
    Menu::new("Stock", &[Entry::new("New ...", Key::F(1), 1), Entry::new("Change ...", Key::F(3), 2), Entry::new("Delete ...", Key::Delete, 3)]),
    Menu::new("Program", &[Entry::new("End", Key::F(7), 4)]),
];

static LOOKS: ZeroPage<u8> = ZeroPage::new(0);

/// To the title in 12 steps, a click, and then down to the entries.
fn mouse() -> Lines {
    let n = LOOKS.get();
    LOOKS.set((n + 1).min(30));
    let x = n.min(12) * 12;
    let y = n.min(12) * 8;
    let down = n.saturating_sub(14).min(10) * 3;
    Lines { stick: 0, button: n == 13, mouse_x: 0u8.wrapping_sub(x.wrapping_mul(2)) & 0x7F, mouse_y: (2 * y).wrapping_sub(2 * down) & 0x7F }
}

fn start() {
    play_lines(Some(mouse));
    let mut desk = Desk::open("Picture test");
    desk.window("Articles");
    desk.choose(MENUS);
}
