//! c64::gfx::Canvas: text, also over the border, and with Pen::Invert, where a dot drawn twice would show.
#![no_std]
#![no_main]

use c64::gfx::{PLACE, SECOND_PLACE};
use c64::prelude::*;

#[path = "../gfx_model.rs"]
#[allow(dead_code)] // each program uses a part of it
mod gfx_model;
use gfx_model::Model;

fn start(multicolor: bool) -> (Canvas, Model) {
    let canvas = if multicolor { Canvas::multicolor(Color::Blue, [Color::Red, Color::Green, Color::White]) } else { Canvas::hires(Color::White, Color::Black) };
    (canvas, Model::new(PLACE, SECOND_PLACE.chars(), multicolor))
}

const PENS: [Pen; 5] = [Pen::Draw, Pen::Draw2, Pen::Draw3, Pen::Invert, Pen::Erase];

fn pen(canvas: &mut Canvas, model: &mut Model, i: usize) {
    let pen = if model.multicolor { PENS[i % 5] } else { [Pen::Draw, Pen::Invert, Pen::Erase][i % 3] };
    canvas.set_pen(pen);
    model.pen = pen;
}

fn text() {
    for multicolor in [false, true] {
        let (mut canvas, mut model) = start(multicolor);
        for i in 0..11 {
            pen(&mut canvas, &mut model, i as usize / 2 * 3);
            canvas.text(i * 9, 20 + i, "A");
            model.letter_a(i * 9, 20 + i);
        }
        pen(&mut canvas, &mut model, 0);
        let width = canvas.width();
        for (x, y) in [(-3, 50), (width - 4, 50), (width - 8, 60), (30, -5), (30, 195), (-8, 80), (width, 80)] {
            canvas.text(x, y, "A");
            model.letter_a(x, y);
        }
        canvas.text(5, 100, "AA\nA");
        model.letter_a(5, 100);
        model.letter_a(13, 100);
        model.letter_a(5, 108);
        model.check("text");
        // Everything that can be printed. £ has two bytes, and is one character.
        canvas.set_pen(Pen::Invert);
        canvas.text(8, 120, format_args!("{}£{}", 12, 'x'));
        canvas.text(8, 120, "12£x");
        model.check("text with numbers");
    }
}

c64_test::tests!(text);
