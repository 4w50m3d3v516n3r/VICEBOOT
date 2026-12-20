//! c64::ui::Screen in the terminal with 80 columns: the same steps as `ui_screen`.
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

fn wide() {
    let mut terminal = new_wide_terminal();
    is(terminal.rows() == 19);
    is(steps(&mut terminal) == (7, true, false, true, 7));
    // 4 dots for a column: `x` = 160 is column 41.
    is(shows80(3, 1, "Row zero") && shows80(21, 41, "Last"));
}

c64_test::tests_small!(wide);
