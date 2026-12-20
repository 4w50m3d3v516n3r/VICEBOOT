//! c64::ui::Screen: one function for both looks, run on the desk and in the terminal (80 columns: `ui_screen80`).
#![no_std]
#![no_main]

use c64::prelude::*;
use c64::ui::Screen;

#[path = "../ui_hands.rs"]
mod hands;
use hands::*;

#[path = "../ui_steps.rs"]
mod both;
use both::steps;

fn terminal() {
    let mut terminal = new_terminal();
    is(terminal.rows() == 19);
    is(steps(&mut terminal) == (7, true, false, true, 7));
    // Row 0 of the panel is row 3 of the screen; `x` = 160 is column 1 + 160 / 8.
    is(shows(2, 18, "Both") && shows(3, 1, "Row zero") && shows(21, 21, "Last"));
    // Beyond the row: left out, and the row is empty.
    Screen::text(&mut terminal, 0, 1000, "Nothing");
    is(shows(3, 1, "        "));
}

fn desk() {
    let mut desk = new_desk();
    is(desk.rows() == 14);
    is(steps(&mut desk) == (7, true, false, true, 7));
    // Beyond 255 dots: left out, and the row is empty.
    Screen::text(&mut desk, 0, 0, "");
    let empty = picture();
    Screen::text(&mut desk, 0, 1000, "Nothing");
    is(picture() == empty);
    // The check sees a text.
    Screen::text(&mut desk, 0, 250, "N");
    is(picture() != empty);
}

/// A sum of the desk's picture (bitmap at $E000, under the KERNAL).
fn picture() -> u16 {
    let mut sum = 0x1541u16;
    let mut bytes = [0; 200];
    for at in (0xE000u16..0xE000 + 8000).step_by(200) {
        mem::ram_copy_out(at, &mut bytes);
        for b in bytes {
            sum = (sum ^ b as u16).wrapping_mul(0x6255).rotate_left(3);
        }
    }
    sum
}

/// The memory for a database: once in each look.
fn memory() {
    let mut terminal = new_terminal();
    let first = terminal.memory().map(|m| m as *const _ as u16);
    is(first.is_some() && terminal.memory().is_none());
    // In the program's memory, not in the text screen the terminal shows ($0400 to $07FF).
    is(first.is_some_and(|at| !(0x0400..0x0800).contains(&at)));
    let mut desk = new_desk();
    let given = desk.memory().map(|m| m as *const _ as u16);
    is(given == Some(0x0400) && desk.memory().is_none());
}

c64_test::tests_small!(terminal, desk, memory);
