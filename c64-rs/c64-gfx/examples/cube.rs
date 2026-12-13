// A cube that turns. You never see how it is drawn: that happens on a second picture, and flip()
// shows it when it is complete.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// This program needs nothing from the KERNAL. Without it, lines are a quarter faster.
mem::prepare!(mem::Config::Io);

// A whole turn has 64 steps. The sine of each, times 64: the compiler calculates the table, because the C64
// would take long for it.
static SINE: [i16; 64] = {
    let mut table = [0; 64];
    let (mut sin, mut cos) = (0.0, 1.0);
    let mut i = 0;
    while i < 64 {
        table[i] = (sin * 64.0) as i16;
        // One step further: sine and cosine of 360 / 64 degrees.
        (sin, cos) = (sin * 0.995185 + cos * 0.098017, cos * 0.995185 - sin * 0.098017);
        i += 1;
    }
    table
};

fn sin(angle: u8) -> i16 {
    SINE[(angle % 64) as usize]
}

fn cos(angle: u8) -> i16 {
    sin(angle + 16) // a quarter of a turn ahead
}

// The eight corners: is it left or right, above or below, behind or in front? And the twelve edges: from which
// corner to which one.
const CORNERS: [[bool; 3]; 8] = [
    [false, false, false], [true, false, false], [true, true, false], [false, true, false],
    [false, false, true], [true, false, true], [true, true, true], [false, true, true],
];
const EDGES: [(usize, usize); 12] = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];

fn start() {
    vic::BORDER.write(Color::Black);
    let mut canvas = Canvas::hires(Color::Cyan, Color::Black);
    canvas.double(gfx::SECOND_PLACE);

    let (mut a, mut b) = (3, 5);
    loop {
        let places = turn(a, b);
        canvas.clear();
        for (from, to) in EDGES {
            let ((x1, y1), (x2, y2)) = (places[from], places[to]);
            canvas.line(x1, y1, x2, y2);
        }
        canvas.flip();
        a = (a + 1) % 64;
        b = (b + 2) % 64;
    }
}

// Where the corners are on the screen: turned by `a` around the upright axis, then by `b` around the one from
// left to right.
//
// Multiplying takes the C64 long. So we don't turn all eight corners, but only three arrows from the middle: to
// the right, down and to the front. Each corner is their sum, or with a minus the other way.
fn turn(a: u8, b: u8) -> [(i16, i16); 8] {
    let (sin_a, cos_a, sin_b, cos_b) = (sin(a), cos(a), sin(b), cos(b));
    // x, y and z of each arrow. 64 is the length; `>> 6` is the fast way to divide by it.
    let arrows = [
        (cos_a, -(sin_a * sin_b >> 6), sin_a * cos_b >> 6),
        (0, cos_b, sin_b),
        (-sin_a, -(cos_a * sin_b >> 6), cos_a * cos_b >> 6),
    ];
    let mut places = [(0, 0); 8];
    for (place, corner) in places.iter_mut().zip(CORNERS) {
        let (mut x, mut y, mut z) = (0, 0, 0);
        for (forward, arrow) in corner.into_iter().zip(&arrows) {
            if forward {
                (x, y, z) = (x + arrow.0, y + arrow.1, z + arrow.2);
            } else {
                (x, y, z) = (x - arrow.0, y - arrow.1, z - arrow.2);
            }
        }
        // What is nearer is larger.
        let size = (320 - z) >> 2;
        *place = (160 + (x * size >> 7), 100 + (y * size >> 7));
    }
    places
}
