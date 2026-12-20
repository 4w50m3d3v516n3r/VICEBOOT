//! What `ui_screen` and `ui_screen80` both do: the same steps in each look.

use c64::prelude::*;
use c64::ui::{self, Screen};

use crate::hands::*;

const F1: u8 = 0x85;
const F7: u8 = 0x88;

const MENUS: &[ui::Menu<u8>] = &[ui::Menu::new("Test", &[ui::Entry::new("Go on", Key::F(1), 1), ui::Entry::new("End", Key::F(7), 7)])];

/// The same steps in either look: a window with text, a form, a box, two questions, the menus. Gives what came back.
pub fn steps(ui: &mut impl Screen) -> (u8, bool, bool, bool, u8) {
    ui.window("Both");
    ui.text(0, 0, "Row zero");
    let last = ui.rows() - 1;
    ui.text(last, 160, "Last");
    let mut n = 5u8;
    play(&[Type("7"), Press(&[F1])]);
    let ok = ui.form("Numbers", &mut [ui::field("Number", &mut n)]);
    played();
    play(&[Press(&[RETURN])]);
    ui.message("Box", "Both looks have it.");
    played();
    play(&[Press(&[RETURN])]);
    let no = ui.confirm("Sure", "Really?", "Yes");
    played();
    play(&[Press(&[RIGHT, RETURN])]);
    let yes = ui.confirm("Sure", "Really?", "Yes");
    played();
    play(&[Press(&[F7])]);
    let chosen = ui.choose(MENUS);
    played();
    // Without an expansion there is nowhere to keep a screen.
    is(!ui.keep(0) && !ui.show(0));
    // What `window` and `text` left, after the boxes: the form drew its own window.
    ui.window("Both");
    ui.text(0, 0, "Row zero");
    ui.text(last, 160, "Last");
    (n, ok, no, yes, chosen)
}
