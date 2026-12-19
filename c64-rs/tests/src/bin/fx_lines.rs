//! c64::fx::Lines (ADR 0073), on PAL and the two NTSC machines: every byte of the canvas after lines in
//! all directions (flat and steep, both ways, straight, one dot, across all columns), many random ones and
//! shapes of `edges`, against a model of Bresenham as asm/lines.s does it, for five canvases (one character, 256 dots wide,
//! columns that cross pages); `clear` (the box round what was drawn, nothing else), `clear_all` (the canvas's pages, nothing
//! after them), code 255, `show`; how long a dot, a line and a clear take. The picture: the picture test `fx_lines`; the example `vectors`:
//! `fx_vectors`.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;

mem::zero_page! {
    static SEED: u16 = 0xACE1;
}

fn random() -> u8 {
    // 16-bit Galois LFSR.
    let s = SEED.get();
    let s = (s >> 1) ^ (0u16.wrapping_sub(s & 1) & 0xB400);
    SEED.set(s);
    s as u8
}

/// A random number from 0 to max.
fn upto(max: u8) -> u8 {
    (random() as u16 % (max as u16 + 1)) as u8
}

/// The canvases' set: $C000 to $C7FF (the program and its model end below $9000, the stack begins at $D000),
/// and the byte after it.
const SET: u16 = 0xC000;

const SIZES: [(u8, u8); 5] = [(16, 15), (32, 7), (1, 1), (5, 25), (31, 8)];

/// The model: the canvas's bytes, as the routine should leave them.
static mut MODEL: [u8; 2048] = [0; 2048];

fn model() -> &'static mut [u8; 2048] {
    // SAFETY: only this test uses it, one borrow at a time.
    unsafe { &mut *(&raw mut MODEL) }
}

fn read(a: u16) -> u8 {
    // SAFETY: RAM of the test.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn write(a: u16, v: u8) {
    // SAFETY: as above, outside the program.
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

fn dot(m: &mut [u8; 2048], rows: u8, x: u8, y: u8) {
    m[(x >> 3) as usize * 8 * rows as usize + y as usize] |= 0x80 >> (x & 7);
}

/// Bresenham as asm/lines.s draws it: flat lines (dx >= dy) from left to right, the error from dx / 2
/// down by dy, a step when it would go below 0; steep lines from top to bottom, the same with dx and dy
/// swapped.
fn model_line(m: &mut [u8; 2048], rows: u8, x1: u8, y1: u8, x2: u8, y2: u8) {
    let (dx, dy) = (x1.abs_diff(x2), y1.abs_diff(y2));
    if dx >= dy {
        let ((x1, y1), (x2, y2)) = if x2 < x1 { ((x2, y2), (x1, y1)) } else { ((x1, y1), (x2, y2)) };
        let (mut y, mut e) = (y1, dx / 2);
        for x in x1..=x2 {
            dot(m, rows, x, y);
            if e < dy {
                e = e.wrapping_add(dx).wrapping_sub(dy); // below dx: exact, as in the asm
                y = if y2 >= y1 { y.wrapping_add(1) } else { y.wrapping_sub(1) };
            } else {
                e -= dy;
            }
        }
    } else {
        let ((x1, y1), (x2, y2)) = if y2 < y1 { ((x2, y2), (x1, y1)) } else { ((x1, y1), (x2, y2)) };
        let (mut x, mut e) = (x1, dy / 2);
        for y in y1..=y2 {
            dot(m, rows, x, y);
            if e < dx {
                e = e.wrapping_add(dy).wrapping_sub(dx);
                x = if x2 >= x1 { x.wrapping_add(1) } else { x.wrapping_sub(1) };
            } else {
                e -= dx;
            }
        }
    }
}

/// The canvas's bytes that differ from the model.
fn differences(columns: u8, rows: u8) -> u16 {
    let m = model();
    let mut wrong = 0;
    for i in 0..columns as u16 * rows as u16 * 8 {
        if read(SET + i) != m[i as usize] {
            wrong += 1;
        }
    }
    wrong
}

fn lines() {
    let mut wrong = 0u16;
    let mut drawn = 0u16;
    for (columns, rows) in SIZES {
        for a in SET..SET + 2049 {
            write(a, 0xA5);
        }
        let mut lines = fx::Lines::new(SET, columns, rows);
        let (w, h) = ((lines.width() - 1) as u8, lines.height() - 1);
        let len = columns as u16 * rows as u16 * 8;
        let pages = len.div_ceil(256);
        // new: the canvas's pages and code 255 zero, nothing else touched.
        for a in SET..SET + 2049 {
            let zero = a < SET + 256 * pages || (a >= SET + 255 * 8 && a < SET + 2048);
            if read(a) != if zero { 0 } else { 0xA5 } {
                wrong += 1;
            }
        }
        model().fill(0);
        // Every direction, through the middle and from the corners; one dot; across the canvas.
        let (mx, my) = (w / 2, h / 2);
        let fixed = [
            (0, 0, w, h), (w, h, 0, 0), (0, h, w, 0), (w, 0, 0, h),
            (0, my, w, my), (w, my, 0, my), (mx, 0, mx, h), (mx, h, mx, 0),
            (mx, my, mx, my), (0, 0, w, 0), (0, h, w, h / 3), (w / 3, 0, 0, h), (1, 0, w, 2), (w, 0, w - 2, h),
        ];
        for (x1, y1, x2, y2) in fixed {
            lines.line(x1, y1, x2, y2);
            model_line(model(), rows, x1, y1, x2, y2);
            drawn += 1;
        }
        wrong += differences(columns, rows);
        for round in 0..4 {
            lines.clear();
            model().fill(0);
            for _ in 0..40 {
                let (x1, y1, x2, y2) = (upto(w), upto(h), upto(w), upto(h));
                // Short lines too: in the second half, the second point near the first.
                let (x2, y2) = if round >= 2 { (x1.saturating_add(x2 & 7).min(w), y1.saturating_add(y2 & 7).min(h)) } else { (x2, y2) };
                lines.line(x1, y1, x2, y2);
                model_line(model(), rows, x1, y1, x2, y2);
                drawn += 1;
            }
            wrong += differences(columns, rows);
        }
        // A shape: 12 points, 30 edges between them, in one call.
        lines.clear();
        model().fill(0);
        let mut points = [[0u8; 2]; 12];
        for p in points.iter_mut() {
            *p = [upto(w), upto(h)];
        }
        let mut edges = [[0u8; 2]; 30];
        for e in edges.iter_mut() {
            *e = [random() % 12, random() % 12];
        }
        lines.edges(&points, &edges);
        for [a, b] in edges {
            let ([x1, y1], [x2, y2]) = (points[a as usize], points[b as usize]);
            model_line(model(), rows, x1, y1, x2, y2);
            drawn += 1;
        }
        wrong += differences(columns, rows);
        // Nothing written after the canvas's last page.
        for a in SET + 256 * pages..SET + 2048 {
            if a < SET + 255 * 8 && read(a) != 0xA5 {
                wrong += 1;
            }
        }
        if read(SET + 2048) != 0xA5 {
            wrong += 1;
        }
    }
    c64_test::log!("{drawn} lines, {wrong} wrong bytes ");
    assert!(wrong == 0, "every byte as the model says");
}

unsafe extern "C" {
    /// asm/lines.s: what `edges` checks with.
    fn c64_fx_lines_max(pairs: *const [u8; 2], count: u8) -> u16;
}

/// The largest first and second bytes, for 1, 2, 127 and 128 pairs, with the largest first, last and
/// anywhere: `edges` relies on them for its checks.
fn largest() {
    let mut pairs = [[0u8; 2]; 128];
    let mut wrong = 0;
    for round in 0..12u8 {
        for p in pairs.iter_mut() {
            *p = [random() & 0x7F, random() & 0x7F];
        }
        let count = [1u8, 2, 127, 128][(round & 3) as usize];
        match round >> 2 {
            0 => pairs[0] = [200 + round, 201 + round],
            1 => pairs[count as usize - 1] = [210 + round, 220 - round],
            _ => {}
        }
        let mut want = [0u8; 2];
        for p in &pairs[..count as usize] {
            want = [want[0].max(p[0]), want[1].max(p[1])];
        }
        // SAFETY: count pairs of the array.
        let m = unsafe { c64_fx_lines_max(pairs.as_ptr(), count) };
        if [m as u8, (m >> 8) as u8] != want {
            wrong += 1;
        }
    }
    assert!(wrong == 0, "the largest of each byte");
}

fn show() {
    let lines = fx::Lines::new(SET, 5, 3);
    let screen = 0xC800;
    for a in screen..screen + 1000 {
        write(a, 0xA5);
    }
    lines.show(screen, 21, 34);
    let mut wrong = 0;
    for r in 0..25u8 {
        for c in 0..40u8 {
            let inside = r >= 21 && r < 24 && c >= 34 && c < 39;
            let want = if inside { (c - 34) * 3 + (r - 21) } else { 0xA5 };
            if read(screen + 40 * r as u16 + c as u16) != want {
                wrong += 1;
            }
        }
    }
    assert!(wrong == 0, "codes down the columns");
}

/// Cycles of `f`, with the timers of CIA 2 (they don't nest).
fn timed(f: impl FnOnce()) -> u32 {
    CIA2.set_timer_a(0xFFFF);
    CIA2.set_timer_b(0xFFFF);
    CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
    CIA2.control_a().write(ControlA::LOAD | ControlA::START);
    f();
    CIA2.control_a().write(ControlA::empty());
    CIA2.control_b().write(ControlB::empty());
    (0xFFFF - CIA2.timer_b() as u32) << 16 | (0xFFFF - CIA2.timer_a() as u32)
}

/// Cycles of `f`, without the picture and interrupts.
fn cycles(f: impl FnOnce()) -> u32 {
    let picture = vic::CONTROL1.read();
    vic::CONTROL1.write(vic::Control1::empty());
    c64_test::wait_frames(2);
    let mut n = 0;
    mem::without_irqs(|| n = timed(f));
    vic::CONTROL1.write(picture);
    n
}

fn time() {
    let empty = cycles(|| {});
    let mut lines = fx::Lines::new(SET, 16, 15);
    let short_down = cycles(|| lines.line(3, 0, 3, 1));
    let down = cycles(|| lines.line(3, 0, 3, 119));
    let flat = cycles(|| lines.line(0, 10, 127, 10));
    let flat_steps = cycles(|| lines.line(0, 0, 119, 119));
    let short_steps = cycles(|| lines.line(0, 0, 7, 7));
    let steep = cycles(|| lines.line(0, 0, 63, 119));
    let clear = cycles(|| lines.clear());
    lines.line(0, 0, 127, 119);
    let clear_all = cycles(|| lines.clear_all());
    lines.line(16, 20, 47, 29);
    let clear_box = cycles(|| lines.clear());
    let mut wide = fx::Lines::new(SET, 32, 7);
    let short_flat = cycles(|| wide.line(0, 0, 7, 0));
    let flat256 = cycles(|| wide.line(0, 0, 255, 0));
    // 12 edges of 8 flat dots each, in one call.
    let shape = cycles(|| wide.edges(&[[0, 0], [7, 0]], &[[0, 1]; 12]));
    let shape24 = cycles(|| wide.edges(&[[0, 0], [7, 0]], &[[0, 1]; 24]));
    // What a line costs besides its dots: 8 flat dots in the last column are 8 * (23 + 2) - 3 + 6 (rts).
    let call = short_flat - empty - (8 * 25 + 3);
    // Each more edge: the checks, the loop, the line's setup.
    let edge = (shape24 - shape) / 12 - (8 * 25 + 3);
    c64_test::log!(
        "empty {empty}; a line {call} cycles and its dots, an edge {edge}; flat 128 dots {flat}; 120 dots: 45 degrees {flat_steps} (8: {short_steps}), straight down {down}, steep {steep}; flat 256 {flat256}; clear 1,920 bytes {clear}, 4 columns of 10 {clear_box}, all 2 KB {clear_all} cycles "
    );
    // Flat: 31 columns collected, 5 cycles a dot and 44 for the byte (84 a column), 2 more to enter the
    // last column; 4 more where a column begins in the next page, one where a branch crosses one.
    let wide_dots = flat256 - short_flat;
    assert!(wide_dots >= 84 * 31 + 2 && wide_dots <= 84 * 31 + 2 + 4 * 31 + 31, "flat: 5 cycles a dot, 44 a byte");
    // 45 degrees: a step after every dot, 219 cycles a column of 8; the first 13 more (its first test and
    // S), into the last 3 fewer. 14 columns more than in a line of 8 dots; one more for each dot in the next
    // page (here 56) and 4 for each column that begins in the next (here 6): 80, measured.
    let steps = flat_steps - short_steps;
    assert!(steps >= 219 * 14 + 10 && steps <= 219 * 14 + 10 + 8 * 15 + 4 * 14, "45 degrees: 27.4 cycles a dot");
    // Straight down: 18 a dot, one more in the next page.
    let down_dots = down - short_down;
    assert!(down_dots >= 18 * 118 && down_dots <= 19 * 118, "straight down: 18 cycles a dot");
    // Steep, 63 steps in 119: 27 a dot, 31 with a step, 22 to 26 to the next column, one more in the next
    // page; and its setup takes about 50 cycles more than a straight line's.
    let steep_dots = steep - short_down;
    assert!(steep_dots >= 27 * 118 + 4 * 63 + 22 * 7 - 20 && steep_dots <= 27 * 118 + 4 * 63 + 26 * 7 + 118 + 70, "steep: 27 to 31 cycles a dot");
    // An edge: its check (31), the loop (90), the setup of its line (about 205); a line alone also Rust's call.
    assert!(edge >= 290 && edge <= 350, "an edge's fixed cost");
    // Rust's call and checks (about 230), the box (about 110), the setup (about 210). Rust's part is slower with `--small`.
    assert!(call < 560 || c64_test::SMALL, "a line's fixed cost");
    // The box of all lines: 120 rows of 16 columns, 5 cycles a byte and 12 a row.
    // The box of all lines: 120 rows of 16 columns, 5 cycles a byte and 12 a row, and about 170 to set up.
    assert!(clear - empty >= 120 * (16 * 5 + 12) && clear - empty < 120 * (16 * 5 + 12) + 300, "clear: 5 cycles a byte, 12 a row");
    assert!(clear_box - empty >= 10 * (4 * 5 + 12) && clear_box - empty < 10 * (4 * 5 + 12) + 300, "clear: only the box");
    // 8 stores and the loop for each of 256 places: 45 cycles, 5.6 a byte.
    assert!(clear_all >= 45 * 256 && clear_all < 45 * 256 + 200, "clear_all: 5.6 cycles a byte");
}

/// The box of a line or the points of `edges`: smallest x, largest x, smallest y, largest y.
fn widen(b: &mut [u8; 4], [x, y]: [u8; 2]) {
    b[0] = b[0].min(x);
    b[1] = b[1].max(x);
    b[2] = b[2].min(y);
    b[3] = b[3].max(y);
}

/// The canvas's bytes outside the box `b` (in dots) that aren't `outside`, and inside it that aren't 0.
fn check_box(columns: u8, rows: u8, b: [u8; 4], outside: u8) -> u16 {
    let mut wrong = 0;
    for i in 0..columns as u16 * rows as u16 * 8 {
        let (c, y) = ((i / (8 * rows as u16)) as u8, (i % (8 * rows as u16)) as u8);
        let inside = c >= b[0] >> 3 && c <= b[1] >> 3 && y >= b[2] && y <= b[3];
        if read(SET + i) != if inside { 0 } else { outside } {
            wrong += 1;
        }
    }
    wrong
}

/// Every byte of the canvas $FF.
fn fill(columns: u8, rows: u8) {
    for a in SET..SET + columns as u16 * rows as u16 * 8 {
        write(a, 0xFF);
    }
}

/// `clear` zeros the box round what was drawn since the last clear, nothing else of the canvas: random
/// lines and shapes on all five canvases, boxes up to the last column of 32 (where the wipe's own JMP is
/// the store after it), and a second clear without lines in between that does nothing.
fn wipe() {
    let mut wrong = 0u16;
    let mut boxes = 0u16;
    for (columns, rows) in SIZES {
        let mut lines = fx::Lines::new(SET, columns, rows);
        let (w, h) = ((lines.width() - 1) as u8, lines.height() - 1);
        for round in 0..8 {
            let mut b = [255, 0, 255, 0];
            let n = 1 + round % 3;
            let mut points = [[0u8; 2]; 3];
            for p in points.iter_mut().take(n) {
                *p = [upto(w), upto(h)];
                widen(&mut b, *p);
            }
            if round % 2 == 0 {
                lines.edges(&points[..n], &[[0, n as u8 - 1]]);
            } else {
                let ([x1, y1], [x2, y2]) = (points[0], points[n - 1]);
                lines.line(x1, y1, x2, y2);
                if n == 3 {
                    // The middle point drawn too.
                    lines.line(points[1][0], points[1][1], x2, y2);
                }
            }
            fill(columns, rows);
            lines.clear();
            wrong += check_box(columns, rows, b, 0xFF);
            boxes += 1;
        }
        // The whole canvas, from corner to corner.
        lines.line(w, 0, 0, h);
        fill(columns, rows);
        lines.clear();
        wrong += check_box(columns, rows, [0, w, 0, h], 0xFF);
        // Nothing drawn since: nothing to clear.
        fill(columns, rows);
        lines.clear();
        wrong += check_box(columns, rows, [255, 0, 255, 0], 0xFF);
        boxes += 2;
    }
    c64_test::log!("{boxes} boxes, {wrong} wrong bytes ");
    assert!(wrong == 0, "clear: the box, nothing else");
}

c64_test::tests!(lines, largest, show, time, wipe);
