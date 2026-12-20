//! What the `ui_reu_records_*` programs do: a list of `expansion::Records` in each look.

use c64::expansion::{self, Records};
use c64::prelude::*;
use c64::ui::{self, Screen};

use crate::hands::*;

const F7: u8 = 0x88;

const MENUS: &[ui::Menu<u8>] = &[ui::Menu::new("List", &[ui::Entry::new("End", Key::F(7), 7)])];

/// 1,000 numbers: record `n` is `n * 3`.
pub fn numbers() -> Records<u16> {
    let mut found = expansion::find().expect("an expansion");
    found.release("numbers");
    let mut records = Records::new(found.claim("numbers", 2000).ok().expect("room for 1,000"));
    for n in 0..1000u16 {
        is(records.push(&(n * 3)) == Some(n as u32));
    }
    records
}

/// The list after these steps: the number of the record in the dark row.
pub fn chosen(ui: &mut impl Screen, records: &Records<u16>, steps: &'static [Do]) -> Option<u32> {
    play(steps);
    let (action, n) = ui.browse_records("Numbers", records, MENUS, |n, row| row.value(0, n));
    played();
    is(action == 7);
    n
}

/// Down beyond the window and back, the first and the last row; an empty list.
pub fn lists(ui: &mut impl Screen) {
    let records = numbers();
    is(chosen(ui, &records, &[Press(&[F7])]) == Some(0));
    is(chosen(ui, &records, &[Press(&[DOWN; 20]), Press(&[F7])]) == Some(20));
    // Down 20, up 20 again over the top of the window, and one more up stays at the first.
    is(chosen(ui, &records, &[Press(&[DOWN; 20]), Press(&[UP; 21]), Press(&[F7])]) == Some(0));
    let mut found = expansion::find().expect("an expansion");
    found.release("empty");
    let empty: Records<u16> = Records::new(found.claim("empty", 256).ok().expect("room"));
    is(chosen(ui, &empty, &[Press(&[F7])]).is_none());
}

/// In the terminal the rows can be read: after 20 steps down, the 18 rows show the records 3 to 20.
pub fn rows_in_terminal(terminal: &mut ui::Terminal) {
    let records = numbers();
    is(chosen(terminal, &records, &[Press(&[DOWN; 20]), Press(&[F7])]) == Some(20));
    is(shows(4, 1, "9 ") && shows(5, 1, "12 ") && shows(21, 1, "60 "));
    // Up again beyond the top: record 2 ("6") is drawn right after record 20 ("60"); the row is emptied first.
    is(chosen(terminal, &records, &[Press(&[DOWN; 20]), Press(&[UP; 18]), Press(&[F7])]) == Some(2));
    is(shows(4, 1, "6 ") && shows(5, 1, "9 "));
}
