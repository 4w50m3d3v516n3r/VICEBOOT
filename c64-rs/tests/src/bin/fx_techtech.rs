//! c64::fx::TechTech (ADR 0070), on PAL and the two NTSC machines: the character sets and the screen that
//! `show` writes (against a model, with random fonts and logos), the tables that `set` fills, with the marks of
//! the bad lines and the tag, and how it waits for the band; how long `show` and `set` take. The band itself:
//! `fx_techtech_band`, and the picture tests `fx_techtech` and `fx_techtech_end`.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;
use c64::vic::{Control2, MemoryPointers};

// Everything in the last bank, $C000 to $FFFF: the program reaches into the third one. The KERNAL out, the
// stack below $C000.
mem::prepare!(mem::Config::Io);

unsafe extern "C" {
    static c64_fx_techtech_tables: [u8; 512];
    static mut c64_fx_techtech_sel: u8;
    static mut c64_fx_techtech_shown: u8;
    static mut c64_fx_techtech_first: u8;
    static mut c64_fx_techtech_limit: u8;
}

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

/// A font of 64 random characters: the logos use codes 0 to 63.
static mut FONT: [u8; 512] = [0; 512];

fn font() -> &'static [u8] {
    // SAFETY: only this test writes it, and not while the slice lives.
    unsafe { &*(&raw const FONT) }
}

fn random_font() {
    // SAFETY: as above.
    let f = unsafe { &mut *(&raw mut FONT) };
    for b in f.iter_mut() {
        *b = random();
    }
}

/// A layout: the sets, the screen, the logo's width and rows, where it stands.
struct Layout {
    sets: &'static [u16],
    screen: u16,
    width: u8,
    rows: u8,
    row: u8,
    column: u8,
}

const LAYOUTS: [Layout; 4] = [
    // Six sets, two of them under the chips, the screen in the second half of the first one: the logo takes
    // less than 1 KB of each.
    Layout { sets: &[0xC000, 0xC800, 0xD000, 0xD800, 0xE000, 0xE800], screen: 0xC400, width: 30, rows: 3, row: 5, column: 2 },
    // One set, the whole width.
    Layout { sets: &[0xF000], screen: 0xC000, width: 40, rows: 6, row: 19, column: 0 },
    // Three sets, the most characters: 7 rows of 34 + 2 = 252, up to $FFE7.
    Layout { sets: &[0xE800, 0xD000, 0xF800], screen: 0xC000, width: 34, rows: 7, row: 0, column: 4 },
    // Two sets, one character wide.
    Layout { sets: &[0xF000, 0xE800], screen: 0xC400, width: 1, rows: 1, row: 24, column: 38 },
];

/// 0x55 in all of $C000 to $FFF9, also under the chips.
fn old() {
    let buf = [0x55u8; 256];
    let mut at = 0xC000u16;
    while at < 0xFF00 {
        mem::ram_copy_in(at, &buf);
        at += 256;
    }
    mem::ram_copy_in(0xFF00, &buf[..0xFA]);
}

/// `show` writes exactly the model's sets and screen rows: code 0 empty, then for each row `width + sets - 1`
/// codes, set k with the logo k characters further right.
fn layout() {
    for l in &LAYOUTS {
        random_font();
        let mut logo = [0u8; 252];
        let logo = &mut logo[..l.width as usize * l.rows as usize];
        for c in logo.iter_mut() {
            *c = random() & 63;
        }
        // Old contents everywhere, so that a byte left out shows.
        old();
        let mut tech = fx::TechTech::new(l.sets, l.screen);
        assert!(tech.reach() == 8 * l.sets.len() as u8, "reach");
        tech.show(font(), logo, l.width, l.row, l.column);
        let span = l.width + l.sets.len() as u8 - 1;
        for (k, &set) in l.sets.iter().enumerate() {
            for b in 0..8 {
                assert!(mem::ram_read(set + b) == 0, "code 0 is empty");
            }
            for r in 0..l.rows {
                for c in 0..span {
                    let at = set + 8 * (1 + r as u16 * span as u16 + c as u16);
                    let x = c as i16 - k as i16;
                    for b in 0..8u16 {
                        let want = if x >= 0 && x < l.width as i16 { font()[8 * logo[(r * l.width) as usize + x as usize] as usize + b as usize] } else { 0 };
                        if mem::ram_read(at + b) != want {
                            c64_test::log!("set {k} row {r} column {c} byte {b} ");
                            panic!("a byte of a set");
                        }
                    }
                }
            }
        }
        for r in 0..25u8 {
            for c in 0..40u8 {
                let got = mem::ram_read(l.screen + 40 * r as u16 + c as u16);
                let inside = r >= l.row && r < l.row + l.rows;
                let want = if !inside {
                    0x55
                } else if c >= l.column && c < l.column + span {
                    1 + (r - l.row) * span + (c - l.column)
                } else {
                    0
                };
                if got != want {
                    c64_test::log!("screen row {r} column {c}: {got} ");
                    panic!("a byte of the screen");
                }
            }
        }
    }
}

fn table(i: usize) -> u8 {
    // SAFETY: a byte of the routine's tables, only read.
    unsafe { (&raw const c64_fx_techtech_tables as *const u8).add(i).read_volatile() }
}

fn sel() -> u8 {
    // SAFETY: a byte, only read.
    unsafe { core::ptr::read_volatile(&raw const c64_fx_techtech_sel) }
}

/// What the interrupt does at its start: takes the buffer that `sel` names.
fn take() {
    // SAFETY: the interrupt isn't running in this test.
    unsafe { core::ptr::write_volatile(&raw mut c64_fx_techtech_shown, sel()) };
}

/// `show` puts all lines of both buffers at place 0, with a tag that fits no band; `set` writes the buffer the
/// routine doesn't read: the fine scrolling over `$D016` as it was, the set's `$D018`, bit 6 for the bad lines
/// that the routine has seen and those as the tag, and then names it; it waits until the routine has taken it.
fn tables() {
    const SETS: [u16; 4] = [0xE000, 0xC800, 0xF800, 0xF000];
    vic::CONTROL2.write(Control2::MULTICOLOR | Control2::from_bits_retain(5));
    let mut tech = fx::TechTech::new(&SETS, 0xC000);
    tech.show(font(), &[1, 2, 3], 3, 0, 0);
    vic::CONTROL2.write(Control2::COLS40);
    let d018 = |k: usize| MemoryPointers::new(0x0000, SETS[k] & 0x3FFF);
    let p0 = d018(0);
    for i in 0..fx::TECH_TECH_LINES as usize {
        for b in 0..2 {
            assert!(table(256 * b + i) == 0x10 && table(256 * b + 128 + i) == c64::sys::reg::Value::to_byte(p0), "place 0 everywhere");
        }
    }
    for b in 0..2 {
        assert!(table(256 * b + 127) == 0 && table(256 * b + 255) == 0, "a tag that fits no band");
    }
    let first = sel();
    assert!(tech.ready(), "ready at first");
    let mut places = [0u8; 120];
    for (i, p) in places.iter_mut().enumerate() {
        *p = (i * 7 % 32) as u8;
    }
    tech.set(&places);
    let b = first as usize ^ 1;
    assert!(sel() as usize == b, "names the other buffer");
    assert!(!tech.ready(), "not ready before the routine took it");
    for (i, &p) in places.iter().enumerate() {
        assert!(table(256 * b + i) == 0x10 | p & 7, "the fine scrolling");
        assert!(table(256 * b + 128 + i) == c64::sys::reg::Value::to_byte(d018(p as usize >> 3)), "the set");
    }
    take();
    assert!(tech.ready(), "ready when taken");
    // Bad lines from line 3 on, none from line 50 on: as the routine would say.
    // SAFETY: the interrupt isn't running in this test.
    unsafe {
        core::ptr::write_volatile(&raw mut c64_fx_techtech_first, 3);
        core::ptr::write_volatile(&raw mut c64_fx_techtech_limit, 50);
    }
    tech.set(&places);
    let b = first as usize;
    assert!(sel() == first, "names the first buffer again");
    for (i, &p) in places.iter().enumerate() {
        let bad = i >= 3 && i < 50 && i % 8 == 3;
        assert!(table(256 * b + i) == 0x10 | p & 7 | if bad { 0x40 } else { 0 }, "bit 6 for the bad lines");
    }
    assert!(table(256 * b + 127) == 3 && table(256 * b + 255) == 50, "the tag");
    take();
    // SAFETY: as above.
    unsafe {
        core::ptr::write_volatile(&raw mut c64_fx_techtech_first, 0);
        core::ptr::write_volatile(&raw mut c64_fx_techtech_limit, 0);
    }
}


/// Processor cycles of `f`, with the timers of CIA 2, without the picture and interrupts.
fn cycles(f: impl FnOnce()) -> u32 {
    let picture = vic::CONTROL1.read();
    vic::CONTROL1.write(vic::Control1::empty());
    c64_test::wait_frames(2);
    let mut n = 0;
    mem::without_irqs(|| {
        CIA2.set_timer_a(0xFFFF);
        CIA2.set_timer_b(0xFFFF);
        CIA2.control_b().write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
        CIA2.control_a().write(ControlA::LOAD | ControlA::START);
        f();
        CIA2.control_a().write(ControlA::empty());
        CIA2.control_b().write(ControlB::empty());
        n = (0xFFFF - CIA2.timer_b() as u32) << 16 | (0xFFFF - CIA2.timer_a() as u32);
    });
    vic::CONTROL1.write(picture);
    n
}

/// Eight sets: all of the last bank.
const BAND_SETS: [u16; 8] = [0xC000, 0xC800, 0xD000, 0xD800, 0xE000, 0xE800, 0xF000, 0xF800];

fn time() {
    let mut tech = fx::TechTech::new(&BAND_SETS, 0xC400);
    let show = cycles(|| tech.show(font(), &[7; 4 * 24], 24, 8, 0));
    let mut places = [0u8; 120];
    for (i, p) in places.iter_mut().enumerate() {
        *p = (i * 5 % 64) as u8;
    }
    take();
    let set48 = cycles(|| tech.set(&places[..48]));
    take();
    let set120 = cycles(|| tech.set(&places));
    take();
    c64_test::log!("show (8 sets, 4 rows of 24): {show} cycles; set: 48 lines {set48}, 120 lines {set120} cycles ");
    assert!(set48 < 3000, "48 lines in less than 3,000 cycles");
}

c64_test::tests!(stack_top = 0xC000; layout, tables, time);
