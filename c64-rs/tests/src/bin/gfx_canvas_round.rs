//! c64::gfx::Canvas: circles, also over the border, and with Pen::Invert, where a dot drawn twice would show.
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

fn circles() {
    for multicolor in [false, true] {
        let (mut canvas, mut model) = start(multicolor);
        pen(&mut canvas, &mut model, if multicolor { 3 } else { 1 }); // Invert
        for (x, y, r) in [(80, 100, 0), (80, 100, 1), (80, 100, 2), (80, 100, 3), (80, 100, 10), (80, 100, 41), (0, 0, 20), (155, 195, 15), (100, -30, 20)] {
            canvas.circle(x, y, r);
            model.round(x, y, r as i16, false);
        }
        model.check("circle");
        for (x, y, r) in [(60, 60, 0), (60, 60, 1), (60, 60, 7), (60, 60, 25), (150, 10, 18), (-5, 190, 14)] {
            canvas.disc(x, y, r);
            model.round(x, y, r as i16, true);
        }
        model.check("disc");
        // Only outside of the picture, and the largest ones.
        canvas.circle(-200, 100, 100);
        canvas.disc(32767, 32767, 255);
        canvas.disc(-32768, -32768, 255);
        model.check("outside");
    }
}

c64_test::tests!(circles);
