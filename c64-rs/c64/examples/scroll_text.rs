// One line of text that runs smoothly from the right to the left, under a title that stands still.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

static TEXT: &str = "Hello! This line moves by two dots in every picture, and the rest of the screen \
stands still ... That is the work of two raster interrupts ... Change this text and send your \
greetings to everybody ...                    ";

// The row of the text, and how far it is scrolled now (0 to 7 dots).
const ROW: u8 = 20;
static FINE: mem::ZeroPage<u8> = mem::ZeroPage::new(0);

// The C64 calls this one just before the beam draws the row. 38 columns instead of 40: the two at
// the edge, where characters come and go, are hidden.
extern "C" fn moving() {
    vic::CONTROL2.modify(|c| c - vic::Control2::COLS40);
    vic::set_scroll_x(FINE.get());
}

// And this one below it: everything as usual.
extern "C" fn still() {
    vic::set_scroll_x(0);
    vic::CONTROL2.modify(|c| c | vic::Control2::COLS40);
}

const TOP: u16 = vic::FIRST_LINE + 8 * ROW as u16;
static TABLE: [Raster; 2] = [Raster::new(TOP - 5, moving), Raster::new(TOP + 8, still)];

// Dark at the edges, bright in the middle.
const COLORS: [Color; 20] = [
    Color::Blue, Color::Blue, Color::Purple, Color::Purple, Color::LightBlue, Color::LightBlue, Color::LightBlue,
    Color::Cyan, Color::Cyan, Color::Cyan, Color::Cyan, Color::LightGreen, Color::LightGreen, Color::LightGreen,
    Color::LightGreen, Color::White, Color::White, Color::White, Color::White, Color::White,
];

// A big C64: five rows of 22 characters.
static TITLE: [[u8; 22]; 5] = [
    screen::codes(" #####   #####  ##  ##", 0),
    screen::codes("##      ##      ##  ##", 0),
    screen::codes("##      ######  ######", 0),
    screen::codes("##      ##  ##      ##", 0),
    screen::codes(" #####   ####       ##", 0),
];

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    screen::draw_block(9, 6, 22, TITLE.as_flattened(), |_| Color::LightBlue);
    for (column, color) in (0..20).zip(COLORS) {
        color_ram::write(screen::cell(column, ROW), color);
        color_ram::write(screen::cell(39 - column, ROW), color);
    }

    irq::set_rasters(&TABLE);
    let mut scroller = screen::Scroller::new(TEXT, ROW);
    loop {
        // Below the row, where nobody sees the change.
        vic::wait_line(TOP + 12);
        FINE.set(scroller.advance(2));
    }
}
