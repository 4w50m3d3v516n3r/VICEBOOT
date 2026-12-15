//! c64::fx::Plasma (ADR 0071), on PAL and the two NTSC machines: every cell that `draw` writes, against a
//! model, for five areas (with and without a palette, one cell, the colour RAM) and random tables, and
//! nothing beside the cells; the code `new` writes and the room after it; `fx::sample_add`; how long `new`
//! and `draw` take, with the picture and without; and whether the loop of the example `plasma` keeps up with
//! the picture. The picture: the picture test `fx_plasma`.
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

/// The work area: $8000 to $B3FF (the program ends below $8000, the stack begins at $D000).
const AREA: u16 = 0x8000;
const AREA_LEN: u16 = 0x3400;
/// Where the cells go, in RAM.
const CELLS: u16 = 0xB400;

/// An area of cells: where, how many, with a palette.
struct Layout {
    target: u16,
    columns: u8,
    rows: u8,
    palette: bool,
}

const LAYOUTS: [Layout; 5] = [
    Layout { target: CELLS, columns: 40, rows: 25, palette: false },
    Layout { target: CELLS, columns: 40, rows: 25, palette: true },
    Layout { target: CELLS + 999, columns: 1, rows: 1, palette: false },
    Layout { target: CELLS + 3 * 40 + 5, columns: 7, rows: 3, palette: true },
    // The colour RAM: only the low 4 bits exist.
    Layout { target: 0xD800 + 2 * 40 + 20, columns: 13, rows: 9, palette: true },
];

static mut PALETTE: [u8; 256] = [0; 256];

fn read(a: u16) -> u8 {
    // SAFETY: RAM of the test, or the colour RAM.
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn write(a: u16, v: u8) {
    // SAFETY: as above, outside the program (checked by Plasma::new for the cells and the area).
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

fn cells() {
    let mut wrong = 0u16;
    let mut carries = 0u16;
    for l in LAYOUTS.iter() {
        let colour = l.target >= 0xD800;
        let mask = if colour { 0x0F } else { 0xFF };
        // SAFETY: only this test writes the palette, and not while it is borrowed.
        let palette = unsafe { &mut *(&raw mut PALETTE) };
        for p in palette.iter_mut() {
            *p = random() & mask;
        }
        // The area: 0x5A everywhere, to see what new writes.
        for a in AREA..AREA + AREA_LEN {
            write(a, 0x5A);
        }
        let area = mem::Region { start: AREA, len: AREA_LEN };
        let mut plasma = fx::Plasma::new(l.target, l.columns, l.rows, if l.palette { Some(palette) } else { None }, area);
        let needs = fx::Plasma::needs(l.columns, l.rows, l.palette);
        assert!(plasma.free() == AREA_LEN - needs, "free: the area after the code");
        for a in AREA + needs..AREA + AREA_LEN {
            assert!(read(a) == 0x5A, "nothing written after the code");
        }
        assert!(read(AREA + needs - 1) == 0x60, "the code ends with RTS");
        // The first row's start and its first cell, as asm/plasma.s describes them (the zero-page bytes
        // of __rc4/__rc5 left out): ldy S / lda Y / clc / adc __rc5 / sta __rc4 / clc, then
        // lda X,y / adc __rc4 / (tax / lda P,x) / sta target.
        let page = (AREA >> 8) as u8;
        let mut want = [0xAC, 0x20, page + 2, 0xAD, 0x00, page + 2, 0x18, 0x65, 0, 0x85, 0, 0x18, 0xB9, 0x00, page, 0x65, 0, 0xAA, 0xBD, 0x00, page + 1, 0x8D, 0, 0];
        let len = if l.palette { 24 } else { 20 };
        if !l.palette {
            want.copy_within(21..24, 17);
        }
        want[len - 2] = l.target as u8;
        want[len - 1] = (l.target >> 8) as u8;
        for (i, w) in want[..len].iter().enumerate() {
            if !matches!(i, 8 | 10 | 16) && read(AREA + 0x240 + i as u16) != *w {
                wrong += 1;
            }
        }
        for _ in 0..3 {
            for x in plasma.xs().iter_mut() {
                *x = random();
            }
            for y in plasma.ys() {
                *y = random();
            }
            let room = 257 - l.columns as u16;
            for s in plasma.shifts() {
                *s = (random() as u16 % room) as u8;
            }
            let cycle = random();
            // Around the cells: 0xA5 in each row's 40 bytes (not in the colour RAM, where the screen is).
            if !colour {
                for a in l.target..l.target + 40 * l.rows as u16 {
                    write(a, 0xA5);
                }
            }
            plasma.draw(cycle);
            let xs = *plasma.xs();
            let mut ys = [0u8; 25];
            let mut shifts = [0u8; 25];
            ys[..l.rows as usize].copy_from_slice(plasma.ys());
            shifts[..l.rows as usize].copy_from_slice(plasma.shifts());
            for r in 0..l.rows {
                let y = ys[r as usize].wrapping_add(cycle);
                let mut carry = 0u16;
                for c in 0..40u8 {
                    let a = l.target + 40 * r as u16 + c as u16;
                    if c < l.columns {
                        let sum = xs[(c + shifts[r as usize]) as usize] as u16 + y as u16 + carry;
                        carry = sum >> 8;
                        carries += carry;
                        let v = sum as u8;
                        let want = if l.palette { palette[v as usize] } else { v };
                        if read(a) & mask != want {
                            wrong += 1;
                        }
                    } else if !colour && a < l.target + 40 * l.rows as u16 && read(a) != 0xA5 {
                        wrong += 1;
                    }
                }
            }
        }
    }
    c64_test::log!("{wrong} wrong cells, {carries} carries ");
    assert!(wrong == 0, "every cell as the model says");
    assert!(carries > 100, "the carry from cell to cell was tried");
}

fn sample_add() {
    static WAVE: [u8; 256] = fx::sine(100, 100);
    let mut out = [0u8; 200];
    for o in out.iter_mut() {
        *o = random();
    }
    let before = out;
    fx::sample_add(&WAVE, 77, 13, &mut out);
    let mut angle = 77u8;
    for (o, b) in out.iter().zip(before.iter()) {
        assert!(*o == b.wrapping_add(WAVE[angle as usize]), "out[k] + table[angle + k × step]");
        angle = angle.wrapping_add(13);
    }
    fx::sample_add(&WAVE, 0, 1, &mut out[..0]);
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

/// Whether the picture has `line`: the VIC raises its raster flag when it gets there. (Reading `$D012`
/// from Rust, about every 100 cycles, can miss a line of 65.)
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
    let frame = picture_cycles();
    let area = mem::Region { start: AREA, len: AREA_LEN };
    let palette = [0u8; 256];
    let mut seen = [0u32; 2];
    for (k, with) in [false, true].into_iter().enumerate() {
        let mut made = None;
        let new = alone(|| made = Some(fx::Plasma::new(CELLS, 40, 25, if with { Some(&palette) } else { None }, area)));
        let mut plasma = made.unwrap();
        let draw = alone(|| plasma.draw(0));
        // With the picture, from line 251 on, as a program does: the VIC takes its cycles in the bad lines.
        c64_test::wait_frames(2);
        mem::without_irqs(|| {
            vic::wait_line(251);
            seen[k] = timed(|| plasma.draw(1));
        });
        c64_test::log!("{}: new {new}, draw {draw} cycles, {} with the picture; ", if with { "palette" } else { "codes" }, seen[k]);
        if with {
            assert!(draw >= 17_450 && draw < 17_550, "palette: 17 cycles a cell, 18 a row");
        } else {
            assert!(draw >= 11_450 && draw < 11_550, "codes: 11 cycles a cell, 18 a row");
        }
    }
    c64_test::log!("a picture {frame} cycles ");
    assert!(seen[0] < frame - 2000, "codes: a full screen in a picture, with room to spare");
}

/// The loop of the example `plasma`, 50 times: below the screen, draw, then the next tables. Each round
/// must fit into one picture, with the picture on.
fn schedule() {
    static WAVE: [u8; 256] = fx::sine(64, 63);
    static BEND: [u8; 256] = fx::sine(8, 8);
    let frame = picture_cycles();
    let mut plasma = fx::Plasma::new(CELLS, 40, 25, None, mem::Region { start: AREA, len: AREA_LEN });
    let (mut a, mut b, mut c, mut d) = (0u8, 0u8, 0u8, 0u8);
    let mut work = 0;
    mem::without_irqs(|| {
        for _ in 0..50 {
            vic::wait_line(251);
            let w = timed(|| {
                plasma.draw(d);
                fx::sample(&WAVE, a, 5, &mut plasma.xs()[..56]);
                fx::sample(&WAVE, b, 7, plasma.ys());
                fx::sample(&BEND, c, 9, plasma.shifts());
            });
            work = work.max(w);
            a = a.wrapping_add(2);
            b = b.wrapping_sub(3);
            c = c.wrapping_add(1);
            d = d.wrapping_add(1);
        }
    });
    // A round must end before line 251 of the next picture, and wait_line may see it 2 lines late.
    c64_test::log!("the most work of 50 rounds: {work} of {frame} cycles ");
    assert!(work + 2 * 65 < frame, "the example keeps up with the picture");
}

c64_test::tests!(cells, sample_add, time, schedule);
