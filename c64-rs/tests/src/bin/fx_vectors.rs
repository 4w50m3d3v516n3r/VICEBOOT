//! c64::fx::mul, fx::Matrix, fx::Projection (ADR 0073), on PAL and the two NTSC machines: all 65,536
//! products (checked with additions: a × (b + 1) = a × b + a); `turn` against its formula in i32 for 64
//! angles, and its rows' lengths and right angles; `project` against a model for random points and
//! turns, near and far, and both table ends; how long each takes. The example `vectors`: `fx_cube`.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;

mem::zero_page! {
    static SEED: u16 = 0xBEEF;
}

fn random() -> u8 {
    let s = SEED.get();
    let s = (s >> 1) ^ (0u16.wrapping_sub(s & 1) & 0xB400);
    SEED.set(s);
    s as u8
}

fn products() {
    let mut wrong = 0u16;
    for a in -128i16..=127 {
        // a × -128, then a more for each b.
        let mut want = a * -128;
        for b in -128i16..=127 {
            if fx::mul(a as i8, b as i8) != want {
                wrong += 1;
            }
            want = want.wrapping_add(a);
        }
    }
    c64_test::log!("65536 products, {wrong} wrong ");
    assert!(wrong == 0, "every product");
}

static SINE: [u8; 256] = fx::sine(128, 127);

fn sin(a: u8) -> i32 {
    SINE[a as usize] as i32 - 128
}

/// The turn's formula in i32 (fx::Matrix::turn: Rz Ry Rx, each product a b / 127 as g(a + b) - g(a - b),
/// g(x) = x² / 508 rounded; sums kept to ±127).
fn model_turn(x: u8, y: u8, z: u8) -> [i8; 9] {
    let (sx, cx, sy, cy, sz, cz) = (sin(x), sin(x.wrapping_add(64)), sin(y), sin(y.wrapping_add(64)), sin(z), sin(z.wrapping_add(64)));
    let g = |x: i32| (x * x + 254) / 508;
    let p = |a: i32, b: i32| g(a + b) - g(a - b);
    let e = |v: i32| v.clamp(-127, 127) as i8;
    let (sxsy, cxsy) = (p(sx, sy), p(cx, sy));
    [
        e(p(cy, cz)),
        e(p(sxsy, cz) - p(cx, sz)),
        e(p(cxsy, cz) + p(sx, sz)),
        e(p(cy, sz)),
        e(p(sxsy, sz) + p(cx, cz)),
        e(p(cxsy, sz) - p(sx, cz)),
        -sy as i8,
        e(p(sx, cy)),
        e(p(cx, cy)),
    ]
}

fn turns() {
    let mut wrong = 0;
    let (mut worst_length, mut worst_angle) = (0i32, 0i32);
    for i in 0..64u8 {
        let (x, y, z) = (random(), random(), if i < 32 { 0 } else { random() });
        let m = fx::Matrix::turn(x, y, z).0;
        if m != model_turn(x, y, z) {
            wrong += 1;
        }
        // The rows of a turn are 127 long and at right angles (16,129 and 0), up to its rounding.
        let r = |k: usize| [m[3 * k] as i32, m[3 * k + 1] as i32, m[3 * k + 2] as i32];
        let dot = |a: [i32; 3], b: [i32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for k in 0..3 {
            worst_length = worst_length.max((dot(r(k), r(k)) - 127 * 127).abs());
            worst_angle = worst_angle.max(dot(r(k), r((k + 1) % 3)).abs());
        }
    }
    c64_test::log!("64 turns, {wrong} wrong; lengths off by up to {worst_length}, right angles by {worst_angle} of 16129 ");
    assert!(wrong == 0, "as the formula says");
    // Each product within 1 of a b / 127, an entry within 2 or 3: 1.4 % of a row's length (455 of its square)
    // and 1 degree (321) measured, under a dot at 50 dots from the middle.
    assert!(worst_length < 600 && worst_angle < 450, "a turn: rows 127 long, at right angles");
    assert!(fx::Matrix::turn(0, 0, 0) == fx::Matrix::NONE, "no turn");
}

const DISTANCE: u16 = 200;
static VIEW: fx::Projection = fx::Projection::new(DISTANCE, [52, 60]);
static FLAT: fx::Projection = fx::Projection::new(30000, [128, 100]);
static CLOSE: fx::Projection = fx::Projection::new(20, [100, 100]);

/// asm/vectors.s's arithmetic: the turned point's coordinates / 128 as bytes (wrapping), the place
/// middle + q × near[q.z] / 128 (wrapping).
fn model_place(distance: u16, middle: [u8; 2], m: &[i8; 9], p: [i8; 3]) -> [u8; 2] {
    let row = |k: usize| ((m[3 * k] as i32 * p[0] as i32 + m[3 * k + 1] as i32 * p[1] as i32 + m[3 * k + 2] as i32 * p[2] as i32) >> 7) as i8;
    let z = row(2) as i32;
    let d = distance as i32;
    let near = if d + z <= 0 { 255 } else { (128 * d / (d + z)).min(255) };
    let place = |q: i8, mid: u8| mid.wrapping_add(((q as i32 * near) >> 7) as u8);
    [place(row(0), middle[0]), place(row(1), middle[1])]
}

fn projections() {
    let mut wrong = 0;
    let mut points = [[0i8; 3]; 40];
    let mut out = [[0u8; 2]; 41];
    for round in 0..12u8 {
        for p in points.iter_mut() {
            // Up to 73 in each direction: no further than 127 from the middle.
            let c = || (random() % 147) as i16 - 73;
            *p = [c() as i8, c() as i8, c() as i8];
        }
        points[0] = [0, 0, 0];
        points[1] = [73, -73, 73];
        let m = fx::Matrix::turn(random(), random(), random());
        let (view, distance, middle) = match round % 3 {
            0 => (&VIEW, DISTANCE, [52, 60]),
            1 => (&FLAT, 30000, [128, 100]),
            _ => (&CLOSE, 20, [100, 100]),
        };
        let n = 1 + round as usize * 3;
        out[n..].fill([0xA5, 0x5A]);
        view.project(&m, &points[..n], &mut out);
        for i in 0..n {
            if out[i] != model_place(distance, middle, &m.0, points[i]) {
                wrong += 1;
            }
        }
        // Nothing after the last place.
        if out[n] != [0xA5, 0x5A] {
            wrong += 1;
        }
    }
    let mut middle = [[0u8; 2]; 1];
    VIEW.project(&fx::Matrix::NONE, &[[0, 0, 0]], &mut middle);
    c64_test::log!("projections: {wrong} wrong ");
    assert!(wrong == 0 && middle[0] == [52, 60], "every place as the model says");
}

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
    let mut r = 0i16;
    let one = cycles(|| r = fx::mul(-100, -77)) - empty;
    let mut m = fx::Matrix::NONE;
    let turn = cycles(|| m = fx::Matrix::turn(30, 77, 200)) - empty;
    let points = [[-40i8, -50, -60]; 16];
    let mut out = [[0u8; 2]; 16];
    let eight = cycles(|| VIEW.project(&m, &points[..8], &mut out)) - empty;
    let sixteen = cycles(|| VIEW.project(&m, &points, &mut out)) - empty;
    let point = (sixteen - eight) / 8;
    c64_test::log!("mul {one}, turn {turn}, 8 points {eight}, each more {point} cycles ({r}) ");
    assert!(r == 7700, "the product");
    // A point: 30 to load, 9 products (3 × 37 + 6 × 57, + 5 each with both negative), the factor 52,
    // 3 × 10 for the rows, 2 places (52), 36 to go on.
    assert!(point >= 30 + 3 * 37 + 6 * 57 + 52 + 30 + 2 * 48 + 30 && point <= 1000, "a point: about 750 cycles");
    assert!(one < 120 && turn < 3500, "mul and turn");
}

c64_test::tests!(products, turns, projections, time);
