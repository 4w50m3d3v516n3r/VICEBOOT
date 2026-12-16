//! c64::fx::facing (ADR 0073), on PAL and the two NTSC machines: against the sign of the cross product
//! for random triangles, near together and anywhere on 256 × 256 (where the differences are halved), and
//! fixed ones (clockwise, the other way round, three corners in a row); how long a face takes. The
//! example `vectors`: `fx_cube`.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;

mem::zero_page! {
    static SEED: u16 = 0x1D0F;
}

fn random() -> u8 {
    // 16-bit Galois LFSR.
    let s = SEED.get();
    let s = (s >> 1) ^ (0u16.wrapping_sub(s & 1) & 0xB400);
    SEED.set(s);
    s as u8
}

/// `facing` against the sign of the cross product (b - a) x (c - a), the differences halved when one of
/// them doesn't fit a byte: random triangles of 15 faces, near together and anywhere on 256 × 256.
fn faces() {
    let mut wrong = 0;
    let mut shown = 0u16;
    let mut points = [[0u8; 2]; 20];
    let mut faces = [[0u8; 3]; 15];
    for round in 0..40u8 {
        for p in points.iter_mut() {
            *p = if round % 2 == 0 { [100 + random() % 100, 50 + random() % 100] } else { [random(), random()] };
        }
        for f in faces.iter_mut() {
            *f = [random() % 20, random() % 20, random() % 20];
        }
        let n = 1 + round as usize % 15;
        let bits = fx::facing(&points, &faces[..n]);
        for (i, [a, b, c]) in faces[..n].iter().enumerate() {
            let ([ax, ay], [bx, by], [cx, cy]) = (points[*a as usize], points[*b as usize], points[*c as usize]);
            let mut d = [bx as i32 - ax as i32, by as i32 - ay as i32, cx as i32 - ax as i32, cy as i32 - ay as i32];
            if d.iter().any(|v| *v < -128 || *v > 127) {
                d = d.map(|v| v >> 1);
            }
            let front = d[0] * d[3] - d[1] * d[2] > 0;
            if front != (bits >> i & 1 != 0) {
                wrong += 1;
            }
            shown += front as u16;
        }
        if bits >> n != 0 {
            wrong += 1;
        }
    }
    // A square clockwise, the same the other way round, and three corners in a row.
    let square = [[10, 10], [50, 10], [50, 50], [10, 50]];
    let fixed = fx::facing(&square, &[[0, 1, 2], [0, 2, 1], [0, 1, 1], [3, 0, 1]]);
    c64_test::log!("faces: {shown} facing, {wrong} wrong ");
    assert!(wrong == 0 && fixed == 0b1001, "every face as the cross product says");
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
    let square = [[10u8, 10], [50, 10], [50, 50], [10, 50]];
    let mut bits = 0;
    let six = cycles(|| bits = fx::facing(&square, &[[0u8, 1, 2]; 6])) - empty;
    let twelve = cycles(|| bits = fx::facing(&square, &[[0u8, 1, 2]; 12])) - empty;
    let face = (twelve - six) / 6;
    c64_test::log!("6 faces {six}, each more {face} cycles ");
    // The corners (50), their differences (80), two products (130), the sign and the bit (35), on (15).
    assert!(bits == 0xFFF && face >= 320 && face <= 380, "a face: about 340 cycles");
}

c64_test::tests!(faces, time);
