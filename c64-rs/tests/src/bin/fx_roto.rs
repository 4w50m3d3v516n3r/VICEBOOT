//! c64::fx::Rotozoomer (ADR 0072), on PAL and the two NTSC machines: every cell that `draw` writes,
//! against a model of the routine, for six areas (one cell, one and several groups of 6 rows, the colour
//! RAM) with random textures, angles, steps and places, and nothing beside the cells; the geometry: at 0
//! and 90 degrees, one texel a cell, each cell shows the texel it should; the code's first bytes and the
//! room after it; how long `draw` takes, and whether the example's loop keeps up. The picture: the picture
//! test `fx_roto`.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;

mem::prepare!(mem::Config::Io);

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

/// The work area: $8000 to $9FFF (the program ends below $8000, the stack begins at $D000).
const AREA: u16 = 0x8000;
const AREA_LEN: u16 = 0x2000;
/// Where the cells go, in RAM.
const CELLS: u16 = 0xB400;

struct Layout {
    target: u16,
    columns: u8,
    rows: u8,
}

const LAYOUTS: [Layout; 6] = [
    Layout { target: CELLS, columns: 40, rows: 25 },
    Layout { target: CELLS + 999, columns: 1, rows: 1 },
    Layout { target: CELLS, columns: 40, rows: 6 },
    Layout { target: CELLS + 3 * 40 + 5, columns: 13, rows: 7 },
    Layout { target: CELLS + 40, columns: 39, rows: 13 },
    // The colour RAM: only the low 4 bits exist.
    Layout { target: 0xD800 + 40 + 7, columns: 20, rows: 12 },
];

static SINE: [u8; 256] = fx::sine(128, 127);

fn read(a: u16) -> u8 {
    // SAFETY: RAM of the test, or the colour RAM.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn write(a: u16, v: u8) {
    // SAFETY: as above, outside the program.
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

/// What the routine writes into the cell of row `r`, column `c`, as asm/roto.s says: the steps from
/// angle and step, the top left cell from the middle one (through the high bytes of the columns'
/// steps at hc and hr), 16-bit sums from row to row, the columns' high bytes, and the carry from sum to
/// sum within a row.
fn model(texture: &[u8; 256], l: &Layout, angle: u8, step: u8, u: u8, v: u8, out: &mut [u8; 40], r: u8) {
    let s = SINE[angle as usize] as i16 - 128;
    let c = SINE[angle.wrapping_add(64) as usize] as i16 - 128;
    let du = (step as i16 * c * 2) as u16;
    let dv = (step as i16 * s * 2) as u16;
    let xu = |k: u8| ((k as u16).wrapping_mul(du) >> 8) as u8;
    let xv = |k: u8| ((k as u16).wrapping_mul(dv) >> 8) as u8;
    let (hc, hr) = (l.columns / 2, l.rows / 2);
    let mut uu = (u.wrapping_sub(xu(hc)).wrapping_add(xv(hr)) as u16) << 8;
    let mut vv = (v.wrapping_sub(xv(hc)).wrapping_sub(xu(hr)) as u16) << 8;
    for _ in 0..r {
        uu = uu.wrapping_sub(dv);
        vv = vv.wrapping_add(du);
    }
    let (zu, zv) = ((uu >> 8) as u8, (vv >> 8) as u8);
    let mut carry = 0u16;
    for col in 0..l.columns {
        let xu = ((col as u16).wrapping_mul(du) >> 8) as u8;
        let xv = ((col as u16).wrapping_mul(dv) >> 8) as u8;
        let su = xu as u16 + zu as u16 + carry;
        carry = su >> 8;
        let sv = xv as u16 + zv as u16 + carry;
        carry = sv >> 8;
        out[col as usize] = texture[(sv as u8 & 0xF0 | su as u8 >> 4) as usize];
    }
}

fn cells() {
    let mut wrong = 0u16;
    for l in LAYOUTS.iter() {
        let colour = l.target >= 0xD800;
        let mask = if colour { 0x0F } else { 0xFF };
        for a in AREA..AREA + AREA_LEN {
            write(a, 0x5A);
        }
        let mut roto = fx::Rotozoomer::new(l.target, l.columns, l.rows, mem::Region { start: AREA, len: AREA_LEN });
        let needs = fx::Rotozoomer::needs(l.columns, l.rows);
        assert!(roto.free() == AREA_LEN - needs, "free: the area after the code");
        for a in AREA + needs..AREA + AREA_LEN {
            assert!(read(a) == 0x5A, "nothing written after the code");
        }
        assert!(read(AREA + needs - 1) == 0x60, "the code ends with RTS");
        // The first cell's code, as asm/roto.s describes it (the zero-page bytes left out).
        let page = (AREA >> 8) as u8;
        let want = [0xAD, 0x00, page + 2, 0x65, 0, 0xAA, 0xAD, 0x28, page + 2, 0x65, 0, 0x29, 0xF0, 0x1D, 0x00, page + 1, 0xAA, 0xBD, 0x00, page, 0x99, l.target as u8, (l.target >> 8) as u8];
        for (i, w) in want.iter().enumerate() {
            if !matches!(i, 4 | 10) && read(AREA + 0x260 + i as u16) != *w {
                wrong += 1;
            }
        }
        for _ in 0..3 {
            for t in roto.texture().iter_mut() {
                *t = random() & mask;
            }
            let (angle, step, u, v) = (random(), random() % 127 + 1, random(), random());
            if !colour {
                for a in l.target..l.target + 40 * l.rows as u16 {
                    write(a, 0xA5);
                }
            }
            roto.draw(angle, step, u, v);
            let texture = *roto.texture();
            let mut row = [0u8; 40];
            for r in 0..l.rows {
                model(&texture, l, angle, step, u, v, &mut row, r);
                for c in 0..40u8 {
                    let a = l.target + 40 * r as u16 + c as u16;
                    if c < l.columns {
                        if read(a) & mask != row[c as usize] {
                            wrong += 1;
                        }
                    } else if !colour && a < l.target + 40 * l.rows as u16 && read(a) != 0xA5 {
                        wrong += 1;
                    }
                }
            }
        }
    }
    c64_test::log!("{wrong} wrong cells ");
    assert!(wrong == 0, "every cell as the model says");
}

/// At 0 and 90 degrees, a texel a cell, around the middle of texel (8, 8): each cell shows the texel the
/// turn puts there. The steps are 4,064/4,096 of a texel at 90 degrees (the sine's 127 of 128): over 20
/// cells less than a fifth of a texel, the middle of a texel stays inside it.
fn geometry() {
    let l = Layout { target: CELLS, columns: 40, rows: 25 };
    let mut roto = fx::Rotozoomer::new(l.target, l.columns, l.rows, mem::Region { start: AREA, len: AREA_LEN });
    for (i, t) in roto.texture().iter_mut().enumerate() {
        *t = i as u8;
    }
    let mut wrong = 0u16;
    for angle in [0u8, 64] {
        roto.draw(angle, 16, 0x88, 0x88);
        for r in 0..25u8 {
            for c in 0..40u8 {
                let (dc, dr) = (c.wrapping_sub(20), r.wrapping_sub(12));
                // Angle 0: u to the right, v down. 90 degrees against the clock: u up, v to the right.
                let (tu, tv) = if angle == 0 { (8u8.wrapping_add(dc), 8u8.wrapping_add(dr)) } else { (8u8.wrapping_sub(dr), 8u8.wrapping_add(dc)) };
                if read(CELLS + 40 * r as u16 + c as u16) != (tv & 15) << 4 | tu & 15 {
                    wrong += 1;
                }
            }
        }
    }
    c64_test::log!("{wrong} cells off ");
    assert!(wrong == 0, "turned as the angle says");
}

/// Cycles of `f`, with the timers of CIA 2. Call it without interrupts.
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

/// Cycles of `f`, without the picture (no bad lines) and without interrupts: the processor's own.
fn alone(f: impl FnOnce()) -> u32 {
    let picture = vic::CONTROL1.read();
    vic::CONTROL1.write(vic::Control1::empty());
    c64_test::wait_frames(2);
    let mut n = 0;
    mem::without_irqs(|| n = timed(f));
    vic::CONTROL1.write(picture);
    n
}

/// Whether the picture has `line`: the VIC raises its raster flag when it gets there.
fn has_line(line: u16) -> bool {
    // The test runs without raster interrupts: the compare line is free.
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

fn time() {
    let area = mem::Region { start: AREA, len: AREA_LEN };
    for (columns, rows) in [(40u8, 25u8), (40, 20), (32, 20)] {
        let mut made = None;
        let new = alone(|| made = Some(fx::Rotozoomer::new(CELLS, columns, rows, area)));
        let mut roto = made.unwrap();
        let draw = alone(|| roto.draw(37, 20, 0x40, 0x90));
        c64_test::log!("{columns} x {rows}: new {new}, draw {draw} cycles; ");
        // 33 a cell, 46 + 14 a row (driver, JSR and RTS), 59 a column: the rest is the steps in Rust.
        let counted = 33 * columns as u32 * rows as u32 + 60 * rows as u32 + 59 * columns as u32;
        assert!(draw >= counted && draw < counted + 2500, "33 cycles a cell");
    }
}

/// The loop of the example `rotozoomer`, 40 × 18 cells into two screens in turn, 25 rounds: draw into the
/// hidden screen, then show it below the screen. Each round must fit into two pictures.
fn schedule() {
    let frame = picture_cycles();
    let mut a = fx::Rotozoomer::new(CELLS, 40, 18, mem::Region { start: AREA, len: 0x1000 });
    let mut b = fx::Rotozoomer::new(CELLS - 0x400, 40, 18, mem::Region { start: AREA + 0x1000, len: 0x1000 });
    let mut work = 0;
    let mut angle = 0u8;
    mem::without_irqs(|| {
        for i in 0..25u8 {
            vic::wait_line(251);
            let w = timed(|| {
                let step = SINE[angle.wrapping_mul(2) as usize] / 16 + 3;
                if i & 1 == 0 {
                    a.draw(angle, step, angle, 0x80);
                } else {
                    b.draw(angle, step, angle, 0x80);
                }
            });
            work = work.max(w);
            vic::wait_line(251);
            angle = angle.wrapping_add(3);
        }
    });
    c64_test::log!("the most work of 25 rounds: {work} of {} cycles ", 2 * frame);
    assert!(work + 2 * 65 < 2 * frame, "the example keeps up: 25 pictures a second (30 on NTSC)");
}

c64_test::tests!(cells, geometry, time, schedule);
