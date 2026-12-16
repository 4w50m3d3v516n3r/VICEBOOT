//! The example `vectors` (c64::fx::Lines, fx::Matrix, fx::Projection; ADR 0073), on PAL and the two NTSC
//! machines: round by round for its whole cycle of 256 (turn, corners, hidden faces, clear, edges in two
//! canvases in turn), with the picture on: each round fits two pictures with time to wait for line 251
//! and switch; and that it hides the back faces, not the front ones.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;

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

// The example `vectors`, round by round: turn, corners, clear, edges, in two canvases in turn.
/// The cube: corners 22 dots from the middle in each direction; x in bit 0, y in bit 1, z in bit 2 of
/// their number, so the edges join corners that differ in one bit.
const CUBE: [[i8; 3]; 8] = [
    [-22, -22, -22], [22, -22, -22], [-22, 22, -22], [22, 22, -22],
    [-22, -22, 22], [22, -22, 22], [-22, 22, 22], [22, 22, 22],
];
const EDGES: [[u8; 2]; 12] = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
/// The eye 200 dots in front of the cube; the middle of a canvas of 104 × 104 dots. The nearest corner,
/// 38 from the middle, falls at most 47 dots from it.
static CUBE_VIEW: fx::Projection = fx::Projection::new(200, [48, 48]);

/// The faces: -x, +x, -y, +y, -z, +z. The two at each edge of EDGES.
const SIDES: [[u8; 2]; 12] = [[2, 4], [3, 4], [2, 5], [3, 5], [0, 4], [1, 4], [0, 5], [1, 5], [0, 2], [1, 2], [0, 3], [1, 3]];

/// The edges to draw for each set of faces that look at the eye: at most one of -x and +x, the same for
/// y and z, so 27 sets, number 9 x + 3 y + z with 0 for neither, 1 for the - face, 2 for the + face. An
/// edge shows if one of its faces does; the others are hidden behind the cube: it looks solid, and there
/// are fewer lines to draw. Made at compile time.
static SHOWN: [([[u8; 2]; 12], u8); 27] = {
    let mut t = [([[0u8; 2]; 12], 0u8); 27];
    let mut set = 0;
    while set < 27 {
        let mut e = 0;
        while e < 12 {
            let mut shows = false;
            let mut k = 0;
            while k < 2 {
                let face = SIDES[e][k] as usize;
                let which = [set / 9, set / 3 % 3, set % 3][face / 2];
                shows |= which == 1 + face % 2;
                k += 1;
            }
            if shows {
                let n = t[set].1 as usize;
                t[set].0[n] = EDGES[e];
                t[set].1 += 1;
            }
            e += 1;
        }
        set += 1;
    }
    t
};

/// The edges that show for a turn. A face looks at the eye when it points towards it: the eye is 200 in
/// front of the middle and the face 22 from it, so when the z of its normal is below -22 / 200 of its
/// length. Its normal, turned, is a column of the matrix: z of -x's is -m[6], of +x's m[6].
fn shown(m: &fx::Matrix) -> &'static [[u8; 2]] {
    let side = |z: i8| if z > 14 { 1 } else if z < -14 { 2 } else { 0usize };
    let (edges, n) = &SHOWN[side(m.0[6]) * 9 + side(m.0[7]) * 3 + side(m.0[8])];
    &edges[..*n as usize]
}

/// Whether the picture has `line`: the VIC raises its raster flag when it gets there.
fn has_line(line: u16) -> bool {
    vic::set_raster_compare(line);
    vic::acknowledge(vic::Interrupts::RASTER);
    c64_test::wait_frames(2);
    let seen = vic::IRQ_STATUS.read().contains(vic::Interrupts::RASTER);
    vic::acknowledge(vic::Interrupts::RASTER);
    seen
}

/// The cycles of a picture: 312 lines of 63 (PAL), 263 of 65 (NTSC) or 262 of 64 (old NTSC).
fn picture_cycles() -> u32 {
    if has_line(311) {
        312 * 63
    } else if has_line(262) {
        263 * 65
    } else {
        262 * 64
    }
}

/// The example's loop for 128 rounds, with the picture on (its bad lines count): each round's work
/// must leave time to wait for line 251 and switch within two pictures.
fn schedule() {
    let frame = picture_cycles();
    // After the program, below the stack at $D000: 4.5 pages each.
    let mut canvases = [0xA000u16, 0xB000].map(|set| fx::Lines::new(set, 12, 12));
    let (mut a, mut b) = (0u8, 0u8);
    let mut work = 0;
    let (mut math, mut hidden, mut clearing, mut drawing) = (0, 0, 0, 0);
    mem::without_irqs(|| {
        for i in 0..=255u8 {
            vic::wait_line(251);
            let mut points = [[0u8; 2]; 8];
            // One after the other: the timers of CIA 2 don't nest.
            let mut turn = fx::Matrix::NONE;
            let t = timed(|| turn = fx::Matrix::turn(a, b, 0));
            let m = t + timed(|| CUBE_VIEW.project(&turn, &CUBE, &mut points));
            let canvas = &mut canvases[(i & 1) as usize];
            let mut edges: &[[u8; 2]] = &[];
            let v = timed(|| edges = shown(&turn));
            let c = timed(|| canvas.clear());
            let d = timed(|| canvas.edges(&points, edges));
            math = math.max(m);
            hidden = hidden.max(v);
            clearing = clearing.max(c);
            drawing = drawing.max(d);
            work = work.max(m + v + c + d);
            a = a.wrapping_add(2);
            b = b.wrapping_add(3);
        }
    });
    c64_test::log!("the most work of 256 rounds (the example's whole cycle): {work} of {} cycles (at most: turn and corners {math}, hidden faces {hidden}, clear {clearing}, edges {drawing}) ", 2 * frame);
    assert!(work + 2 * 65 < 2 * frame, "the example keeps up: 25 pictures a second (30 on NTSC)");
}

/// The example's faces: with no turn only the -z face looks at the eye (it is nearest), after a quarter
/// turn round y (x goes to -z) only +x: the front ones, never the back.
fn faces() {
    assert!(shown(&fx::Matrix::NONE) == [[0, 1], [2, 3], [0, 2], [1, 3]], "no turn: the -z face");
    assert!(shown(&fx::Matrix::turn(0, 64, 0)) == [[1, 3], [5, 7], [1, 5], [3, 7]], "a quarter turn: the +x face");
    // Each set of 27: 1 to 3 faces, 4 to 9 edges, or none.
    for (_, n) in SHOWN.iter() {
        assert!(*n == 0 || (4..=9).contains(n), "4 to 9 edges");
    }
}

c64_test::tests!(faces, schedule);
