//! All pens in multicolor, over each other and over the border of the picture; text at three places in a
//! byte; fields with other colours; and all that on the second picture, after `flip`.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const PENS: [Pen; 3] = [Pen::Draw, Pen::Draw2, Pen::Draw3];

fn start() {
    vic::BORDER.write(Color::DarkGray);
    let mut canvas = Canvas::multicolor(Color::Black, [Color::Red, Color::Green, Color::LightBlue]);
    canvas.double(gfx::SECOND_PLACE);
    for (i, pen) in PENS.into_iter().enumerate() {
        let i = i as i16;
        canvas.set_pen(pen);
        canvas.disc(30 + 50 * i, 50, 40);
        canvas.circle(160, 199, 30 + 20 * i as u8);
        canvas.rect(4 * i, 100 + 4 * i, 60, 40);
        canvas.line(-20, 190 - 10 * i, 180, 90 - 10 * i);
        canvas.text(1 + 9 * i, 170 + 9 * i, "Pen");
    }
    canvas.set_pen(Pen::Invert);
    canvas.fill_rect(20, 40, 120, 20);
    canvas.set_pen(Pen::Erase);
    canvas.text(40, 46, "Invert");
    canvas.line(0, 0, 159, 199);
    canvas.set_colors(0, 13, 10, 3, Color::Yellow, Color::White);
    canvas.set_third_color(30, 0, 10, 12, Color::Orange);
    canvas.flip();
    loop {}
}
