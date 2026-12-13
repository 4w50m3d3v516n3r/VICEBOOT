//! c64::gfx::Canvas: dots and rectangles, also over the border, and with Pen::Invert, where a dot drawn twice
//! would show.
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

fn dots() {
    for multicolor in [false, true] {
        let (mut canvas, mut model) = start(multicolor);
        for i in 0..60i16 {
            pen(&mut canvas, &mut model, i as usize);
            // The corners, and all places in a byte.
            let (x, y) = match i {
                0..5 => (0, 0),
                5..10 => (canvas.width() - 1, 199),
                10..15 => (canvas.width(), 10),
                15..20 => (-1, 10),
                20..25 => (10, 200),
                25..30 => (10, -1),
                _ => (100 + i, 50 + i / 2),
            };
            canvas.dot(x, y);
            model.dot(x, y);
        }
        model.check("dots");
        canvas.clear();
        let colors = if multicolor { 3 } else { 1 };
        for x in 0..12 {
            for c in 0..=colors {
                canvas.set_pen([Pen::Erase, Pen::Draw, Pen::Draw2, Pen::Draw3][c as usize]);
                canvas.dot(150 + x, 77);
                let seen = if 150 + x < canvas.width() { c } else { 0 };
                assert!(canvas.dot_at(150 + x, 77) == seen, "dot_at {}", x);
            }
        }
        assert!(canvas.dot_at(-1, 0) == 0 && canvas.dot_at(0, 200) == 0);
    }
}

fn rectangles() {
    for multicolor in [false, true] {
        let (mut canvas, mut model) = start(multicolor);
        // Each beginning and each end in a byte, also both in the same one; and whole bytes between them.
        for (i, (x, y, w, h)) in [
            (0, 0, 320, 3), (3, 4, 2, 3), (8, 8, 8, 2), (5, 10, 3, 5), (7, 16, 1, 2), (9, 20, 7, 2), (16, 24, 17, 2), (15, 28, 25, 3), (1, 33, 254, 2),
            (2, 36, 300, 2), (319, 40, 1, 2), (256, 44, 64, 2), (-5, 48, 20, 4), (300, 50, 100, 4), (40, 190, 30, 30), (90, -10, 20, 20), (30, 60, 0, 5),
            (30, 60, 5, 0), (30, 60, -5, 5), (0, 100, 255, 2), (0, 104, 257, 2), (4, 110, 4, 1),
        ].into_iter().enumerate()
        {
            let (x, w) = if multicolor { (x / 2, w / 2) } else { (x, w) };
            pen(&mut canvas, &mut model, i / 2);
            canvas.fill_rect(x, y, w, h);
            for y in y..y + h {
                (x..x + w).for_each(|x| model.dot(x, y));
            }
        }
        model.check("fill_rect");
        pen(&mut canvas, &mut model, if multicolor { 3 } else { 1 }); // Invert
        for (x, y, w, h) in [(10, 120, 50, 40), (5, 5, 1, 1), (6, 70, 1, 30), (8, 72, 2, 2), (12, 72, 30, 1), (12, 75, 3, 3), (-10, -10, 60, 60), (100, 150, 60, 100), (32760, 0, 100, 5), (0, 32760, 5, 100)] {
            canvas.rect(x, y, w, h);
            let (right, bottom) = (x.saturating_add(w - 1), y.saturating_add(h - 1));
            if x < 400 && y < 400 {
                for y in y..=bottom {
                    for x in x..=right {
                        if x == right || y == bottom || x == x.min(right) && (x == right - w + 1) || y == bottom - h + 1 {
                            model.dot(x, y);
                        }
                    }
                }
            }
        }
        model.check("rect");
    }
}

c64_test::tests!(dots, rectangles);
