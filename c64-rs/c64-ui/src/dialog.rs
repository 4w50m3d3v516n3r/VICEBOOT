use crate::Desk;
use crate::desk::{TITLE, title_bar};
use crate::input::{self, Input, code};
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
/// Where the buttons are: one in the middle, or two at the left and the right.
const MIDDLE: u8 = LEFT + (WIDTH - BUTTON) / 2;
const FIRST: u8 = LEFT + 2;
const SECOND: u8 = LEFT + WIDTH - 2 - BUTTON;

impl Desk {
    /// Shows a box with a text until somebody presses RETURN (or RUN/STOP, the space bar, `←`), or clicks at "OK".
    ///
    /// Long texts get up to 5 lines, about 190 letters; the rest isn't shown. Lines are broken between words.
    /// Afterwards everything looks as before: what the box covers is kept while it is open, and put back.
    ///
    /// The box is 26 columns wide, in the middle of the screen, and as high as the text needs. Use it for what people
    /// must read before they go on; for a question, see [`confirm`](Desk::confirm).
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// desk.message("Drive 8", "There is no disk in the drive. Please put one in and try again.");
    /// ```
    pub fn message(&mut self, title: &str, text: &str) {
        ask(title, text, "OK", 0);
    }

    /// Asks a question with two buttons: `yes`, for which you give the text, and "Cancel". `true`: somebody has chosen `yes`.
    ///
    /// At first "Cancel" is chosen, so nobody deletes something by pressing RETURN once too often. The cursor keys go to
    /// the other button, RETURN or the space bar presses the chosen one, and RUN/STOP or `←` mean "Cancel". Or somebody
    /// clicks at a button.
    ///
    /// The box looks like that of [`message`](Desk::message), with the same room for text, and goes away the same way.
    /// Keep `yes` short: a button is 9 columns wide.
    ///
    /// ```ignore
    /// let mut desk = ui::Desk::open("Inventory");
    /// if desk.confirm("Delete", "Really delete \"Disk drive 1541-II\"?", "Delete") {
    ///     // ... delete it ...
    /// }
    /// ```
    pub fn confirm(&mut self, title: &str, text: &str, yes: &str) -> bool {
        ask(title, text, yes, 1) == 0
    }
}

/// Shows the box and gives the number of the button: 0 for `first`, and `last` is 0 or 1. The button "Cancel" has the number 1.
/// The last one is chosen at first, and is the answer to RUN/STOP.
fn ask(title: &str, text: &str, first: &str, last: u8) -> u8 {
    let lines = text_lines(text.as_bytes(), 0);
    // Between title and text 6 empty lines, and 6 above and below the buttons.
    let height = TITLE + 6 + lines * ROW + 6 + BUTTON_HIGH + 7;
    let top = (200 - height) / 2;
    let layer = Layer::open(LEFT, top, WIDTH, height);
    title_bar(LEFT, top, WIDTH, title);
    text_lines(text.as_bytes(), top + TITLE + 6);
    let y = top + height - 7 - BUTTON_HIGH;
    // One button is in the middle, two are at the left and right.
    let at = if last == 0 { MIDDLE } else { FIRST };
    let mut now = last;
    let answer = 'answer: loop {
        button(at, y, first, now == 0);
        if last != 0 {
            button(SECOND, y, "Cancel", now != 0);
        }
        // Until the other button is chosen.
        let before = now;
        while now == before {
            match input::wait() {
                Input::Key(code::RETURN | code::SPACE) => break 'answer now,
                Input::Key(code::STOP | code::ARROW) => break 'answer last,
                Input::Key(code::LEFT | code::RIGHT | code::UP | code::DOWN) => now = last - now,
                Input::Key(_) => {}
                Input::Click(column, line) => {
                    if line >= y && line < y + BUTTON_HIGH {
                        if column >= at && column < at + BUTTON {
                            break 'answer 0;
                        }
                        if last != 0 && column >= SECOND && column < SECOND + BUTTON {
                            break 'answer 1;
                        }
                    }
                }
            }
        }
    };
    layer.close();
    answer
}

/// Cuts the text into lines, up to `MOST`, and gives how many there are. With `y` other than 0 they are drawn too, the first
/// one there.
#[inline(never)]
fn text_lines(text: &[u8], y: u8) -> u8 {
    let mut rest = text;
    let mut lines = 0;
    while !rest.is_empty() && lines < MOST {
        let (end, next) = paint::cut(rest, TEXT_COLUMNS as u16 * 8 - 4);
        if y != 0 {
            paint::clear();
            paint::text(2, TEXT_COLUMNS as u16 * 8, rest.get(..end as usize).unwrap_or(rest));
            paint::show(TEXT, y + lines * ROW, TEXT_COLUMNS, 0, 0, 0);
        }
        rest = rest.get(next as usize..).unwrap_or(&[]);
        lines += 1;
    }
    lines
}

/// A box with a text in its middle; the chosen one is dark.
#[inline(never)]
pub(crate) fn button(column: u8, y: u8, text: &str, chosen: bool) {
    let turn = if chosen { TURNED } else { 0 };
    paint::fill(column, y, BUTTON, BUTTON_HIGH, 0xFF, 0xFF);
    let inside = BUTTON as u16 * 8;
    paint::clear();
    paint::text(inside.saturating_sub(paint::width(text.as_bytes())) / 2, inside, text.as_bytes());
    paint::show(column, y + 1, BUTTON, 2, 2, turn);
    // The frame's sides. A dark button has them already.
    paint::darken(column, y + 1, BUTTON_HIGH - 2, 0x80);
    paint::darken(column + BUTTON - 1, y + 1, BUTTON_HIGH - 2, 0x01);
}
