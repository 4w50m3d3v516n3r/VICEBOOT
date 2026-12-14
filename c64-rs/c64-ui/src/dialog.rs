use c64_kernal::keyboard::Key;

use crate::Desk;
use crate::desk::{TITLE, title_bar};
use crate::input::{self, Input};
use crate::paint::{self, HEIGHT, Layer, TURNED};

/// The box: columns, and where the first one is.
const WIDTH: u8 = 26;
const LEFT: u8 = 7;
/// The text in it begins behind this column, and is so wide.
const TEXT: u8 = LEFT + 1;
const TEXT_COLUMNS: u8 = WIDTH - 2;
const ROW: u8 = HEIGHT + 2;
/// With more lines of text, there is no room to keep what the box covers: 3 KB, see `Layer`.
const MOST: u8 = 5;
/// The columns and lines of a button.
pub(crate) const BUTTON: u8 = 9;
pub(crate) const BUTTON_HIGH: u8 = 15;

impl Desk {
    /// Shows a box with a text until somebody presses RETURN (or RUN/STOP, or the space bar).
    ///
    /// Long texts get up to 5 lines, about 190 letters; the rest isn't shown. Afterwards everything looks as before.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// desk.message("Drive 8", "There is no disk in the drive. Please put one in and try again.");
    /// ```
    pub fn message(&mut self, title: &str, text: &str) {
        ask(title, text, &["OK"]);
    }

    /// Asks a question with two buttons: `yes`, for which you give the text, and "Cancel". `true`: somebody has chosen `yes`.
    ///
    /// At first "Cancel" is chosen, so nobody deletes something by pressing RETURN once too often. The cursor keys go to
    /// the other button, RETURN presses it, and RUN/STOP means "Cancel". Or somebody clicks at a button.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// if desk.confirm("Delete", "Really delete \"Disk drive 1541-II\"?", "Delete") {
    ///     // ... delete it ...
    /// }
    /// ```
    pub fn confirm(&mut self, title: &str, text: &str, yes: &str) -> bool {
        ask(title, text, &[yes, "Cancel"]) == 0
    }
}

/// Shows the box and gives the number of the button. The last one is chosen at first, and is the answer to RUN/STOP.
fn ask(title: &str, text: &str, buttons: &[&str]) -> u8 {
    let dots = TEXT_COLUMNS as u16 * 8 - 4;
    let (mut lines, mut rest) = (0, text);
    while !rest.is_empty() && lines < MOST {
        rest = paint::cut(rest, dots).1;
        lines += 1;
    }
    // Between title and text 6 empty lines, and 6 above and below the buttons.
    let height = TITLE + 6 + lines * ROW + 6 + BUTTON_HIGH + 7;
    let top = (200 - height) / 2;
    let layer = Layer::open(LEFT, top, WIDTH, height);
    title_bar(LEFT, top, WIDTH, title);
    rest = text;
    for line in 0..lines {
        let (now, next) = paint::cut(rest, dots);
        paint::clear();
        paint::text(2, TEXT_COLUMNS as u16 * 8, now);
        paint::show(TEXT, top + TITLE + 6 + line * ROW, TEXT_COLUMNS, 0, 0, 0);
        rest = next;
    }

    let last = (buttons.len() as u8).saturating_sub(1);
    let y = top + height - 7 - BUTTON_HIGH;
    // One button is in the middle, two are at the left and right.
    let place = |n: u8| if last == 0 { LEFT + (WIDTH - BUTTON) / 2 } else { LEFT + 2 + n * (WIDTH - 4 - BUTTON) };
    let show = |n: u8, chosen: bool| button(place(n), y, buttons.get(n as usize).copied().unwrap_or(""), chosen);
    let mut now = last;
    for n in 0..=last {
        show(n, n == now);
    }
    let answer = loop {
        let key = match input::wait() {
            Input::Key(key) => key,
            Input::Click(column, line) => {
                let hit = |n: u8| column >= place(n) && column < place(n) + BUTTON && line >= y && line < y + BUTTON_HIGH;
                if hit(0) {
                    break 0;
                }
                if hit(last) {
                    break last;
                }
                continue;
            }
        };
        match key {
            Key::Return | Key::Char(' ') => break now,
            Key::Stop | Key::Char('←') => break last,
            Key::Left | Key::Right | Key::Up | Key::Down if last != 0 => {
                show(now, false);
                now = last - now;
                show(now, true);
            }
            _ => {}
        }
    };
    layer.close();
    answer
}

/// A box with a text in its middle; the chosen one is dark.
pub(crate) fn button(column: u8, y: u8, text: &str, chosen: bool) {
    let turn = if chosen { TURNED } else { 0 };
    paint::fill(column, y, BUTTON, BUTTON_HIGH, 0xFF, 0xFF);
    let inside = BUTTON as u16 * 8;
    paint::clear();
    paint::text(inside.saturating_sub(paint::width(text)) / 2, inside, text);
    paint::show(column, y + 1, BUTTON, 2, 2, turn);
    // The frame's sides. A dark button has them already.
    paint::darken(column, y + 1, BUTTON_HIGH - 2, 0x80);
    paint::darken(column + BUTTON - 1, y + 1, BUTTON_HIGH - 2, 0x01);
}
