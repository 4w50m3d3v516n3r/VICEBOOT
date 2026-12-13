// A chart, with a title, numbers and names: lines, rectangles and text on a picture.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const SALES: [(&str, i16); 6] = [("Jan", 42), ("Feb", 35), ("Mar", 61), ("Apr", 78), ("May", 70), ("Jun", 96)];

// The line with the number 0, and how many dots there are from the left.
const BOTTOM: i16 = 168;
const LEFT: i16 = 40;

fn start() {
    vic::BORDER.write(Color::Blue);
    let mut canvas = Canvas::hires(Color::White, Color::Blue);

    canvas.text(64, 8, "Ice cream sold in 1986");
    canvas.line(64, 18, 240, 18);

    // A line for every 20 ice creams, with its number.
    for number in (0..=100).step_by(20) {
        let y = BOTTOM - number * 5 / 4;
        canvas.line(LEFT, y, 303, y);
        canvas.text(8, y - 3, number);
    }

    for (i, (month, sold)) in SALES.into_iter().enumerate() {
        let x = LEFT + 8 + 44 * i as i16;
        let height = sold * 5 / 4;
        canvas.fill_rect(x, BOTTOM - height, 28, height);
        canvas.text(x + 2, BOTTOM + 8, month);
        // The number is in the bar: there we have to take dots away.
        canvas.set_pen(Pen::Erase);
        canvas.text(x + 6, BOTTOM - height + 4, sold);
        canvas.set_pen(Pen::Draw);
    }

    // Colours belong to fields of 8 x 8 dots: the title gets its own.
    canvas.set_colors(0, 0, 40, 2, Color::Yellow, Color::Blue);

    keyboard::wait_key();
    gfx::show_text();
    screen::clear();
}
