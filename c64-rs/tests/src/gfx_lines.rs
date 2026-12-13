// The lines that gfx_canvas_lines.rs and gfx_canvas_lines_multi.rs draw.

use crate::gfx_model::Model;
use c64::prelude::*;

/// (x1, y1, x2, y2) in hires; in multicolor x is halved.
const LINES: [(i16, i16, i16, i16); 32] = [
    (0, 0, 319, 199),
    (0, 199, 319, 0),
    (319, 100, 0, 100), // 320 dots: the counter has two bytes
    (2, 99, 257, 98),   // 256 of them
    (255, 60, 0, 70),
    (10, 0, 10, 199),
    (317, 199, 317, 0),
    (200, 180, 190, 3), // steep, in each direction
    (200, 3, 210, 180),
    (20, 20, 60, 60), // exactly diagonal
    (60, 100, 20, 140),
    (77, 77, 77, 77), // one dot
    (319, 199, 318, 198),
    (-30, 50, 100, -20), // over the border
    (300, 190, 400, 230),
    (-50, -50, -10, 300), // nothing to see
    (-30, -20, 350, 230), // in and out on each side
    (-30, 230, 350, -20),
    (100, -300, 140, 500), // steep, and much longer than the picture
    (140, -300, 100, 500),
    (-900, 90, 1200, 110),
    (-10, 350, 330, -340),
    (-5, 10, 5, 10), // level and upright
    (315, 10, 330, 10),
    (50, -10, 50, 10),
    (50, 190, 50, 220),
    (-10, -10, 330, -1), // just beside it
    (320, 0, 400, 199),
    (-40, 10, 10, -40), // past the corner
    (300, 220, 340, 180),
    (-100, 0, 0, 0), // only one dot
    (319, 199, 500, 320),
];

pub fn all(mut canvas: Canvas, place: VideoLayout, copy: u16, multicolor: bool) {
    let mut model = Model::new(place, copy, multicolor);
    let pens: &[Pen] = if multicolor { &[Pen::Draw, Pen::Draw2, Pen::Draw3, Pen::Invert, Pen::Erase] } else { &[Pen::Draw, Pen::Invert, Pen::Invert, Pen::Erase] };
    for (i, (x1, y1, x2, y2)) in LINES.into_iter().enumerate() {
        let (x1, x2) = if multicolor { (x1 / 2, x2 / 2) } else { (x1, x2) };
        let pen = pens[i % pens.len()];
        canvas.set_pen(pen);
        model.pen = pen;
        canvas.line(x1, y1, x2, y2);
        model.line(x1, y1, x2, y2);
        // Every fourth one, and the last: comparing takes longer than drawing.
        if i % 4 == 3 {
            model.check("line");
        }
    }
}
