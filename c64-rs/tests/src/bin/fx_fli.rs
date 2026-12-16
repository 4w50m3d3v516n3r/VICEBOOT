//! c64::fx::Fli (ADR 0064) on PAL and the two NTSC machines: that every picture runs with FLI (`fli_late`),
//! that the next entry of the table comes on time and finds the VIC as it expects it, and how much time
//! is left. That the picture is right shows the picture test `tests/examples/fx_fli.rs`.
#![no_std]
#![no_main]

use c64::prelude::*;

static TABLE: [Raster; 2] = [fx::fli(), Raster::new(260, at_line)];
static TABLE_252: [Raster; 2] = [fx::fli(), Raster::new(252, at_line)];
static WITHOUT: [Raster; 1] = [Raster::new(260, at_line)];

mem::zero_page! {
    static CALLS: u8 = 0;
    static LATEST: u8 = 0;
    static EARLY: u8 = 0;
    static CONTROL: u8 = 0;
    static MEMORY: u8 = 0;
    static LINES: u16 = 312;
    static WANTED: u16 = 260;
}

/// The entry after the picture: when it starts, and what it finds in $d011 and $d018.
extern "C" fn at_line() {
    let line = vic::raster_line();
    CALLS.set(CALLS.get().wrapping_add(1));
    let lines = LINES.get();
    // (On NTSC, after line 260 it can start in the next picture, from line 0 on.)
    let wanted = WANTED.get();
    let after = (line + lines - wanted) % lines;
    if after > 100 {
        EARLY.set((lines - after) as u8);
    } else {
        LATEST.set(LATEST.get().max(after as u8));
    }
    CONTROL.set(vic::CONTROL1.read().bits() & 0x7F);
    let m = vic::MEMORY.read();
    MEMORY.set(((m.screen() >> 10) as u8) << 4 | ((m.chars() >> 11) as u8) << 1);
}

/// A "picture" of the given length (17,474: FLI, 16,386: AFLI): the program's own first bytes. The timing
/// doesn't depend on what the picture shows (the picture test shows a real one), and a copy of a file
/// wouldn't fit beside this program below $C000.
fn file(len: usize) -> &'static [u8] {
    // SAFETY: the program, from $0801 on: at least 17,474 bytes long, only read.
    unsafe { core::slice::from_raw_parts(0x0801 as *const u8, len) }
}

/// The stable timer, and the lines of a picture on this machine.
fn start_timer() {
    let cycles = irq::start_stable_timer();
    LINES.set(match cycles {
        63 => 312,
        64 => 262,
        _ => 263,
    });
}

fn reset() {
    irq::critical(|| {
        CALLS.set(0);
        LATEST.set(0);
        EARLY.set(0);
    });
}

/// 100 pictures: none without FLI, the entry at line 260 on time every time, and $d011 and $d018 as the
/// picture's own layout has them (YSCROLL 3, screen 0).
fn on_time() {
    assert_eq!(mem::stack_top(), 0xC000, "tests!(stack_top = 0xC000; ..)");
    let picture = fx::Fli::new(file(17474));
    assert_eq!(picture.kind(), fx::FliKind::Fli);
    picture.show();
    start_timer();
    WANTED.set(260);
    irq::set_rasters(&TABLE);
    vic::wait_frames(10);
    let late = fx::fli_late();
    reset();
    vic::wait_frames(100);
    irq::uninstall();
    c64_test::log!("calls {}, latest +{}, early {}, $d011 {:02x}, $d018 {:02x} ", CALLS.get(), LATEST.get(), EARLY.get(), CONTROL.get(), MEMORY.get());
    assert_eq!(fx::fli_late(), late, "every picture with FLI");
    assert!(CALLS.get() >= 99, "the entry after the picture in every picture");
    assert_eq!(EARLY.get(), 0);
    assert!(LATEST.get() <= 6, "the entry after the picture on time (as fx_mux: a Rust entry starts up to 6 lines later)");
    assert_eq!(CONTROL.get(), 0x3B, "bitmap, 25 rows, YSCROLL 3");
    assert_eq!(MEMORY.get() & 0xF8, 0x08, "screen 0, the dots at $2000 of the bank");
    assert_eq!(vic::MEMORY.read().screen(), 0);
    assert_eq!(mem::VideoLayout::current().screen(), 0xC000);
}

/// The next entry right after the picture, at line 252: the blocks are made again for a line below 256
/// (bit 8 of the compare clear), and it comes on time.
fn next_at_252() {
    fx::Fli::new(file(17474)).show();
    start_timer();
    WANTED.set(252);
    irq::set_rasters(&TABLE_252);
    vic::wait_frames(10);
    let late = fx::fli_late();
    reset();
    vic::wait_frames(100);
    irq::uninstall();
    c64_test::log!("calls {}, latest +{}, early {} ", CALLS.get(), LATEST.get(), EARLY.get());
    assert_eq!(fx::fli_late(), late);
    assert!(CALLS.get() >= 99);
    assert_eq!(EARLY.get(), 0);
    assert!(LATEST.get() <= 6);
    assert_eq!(CONTROL.get(), 0x3B);
}

/// Changing between a table whose next line is above 255 and one whose line is below, every second
/// picture: no picture without FLI (the blocks don't depend on the table).
fn switching_tables() {
    fx::Fli::new(file(17474)).show();
    start_timer();
    let late = fx::fli_late();
    for n in 0..40 {
        irq::set_rasters(if n % 2 == 0 { &TABLE } else { &TABLE_252 });
        vic::wait_frames(2);
    }
    irq::uninstall();
    assert_eq!(fx::fli_late(), late, "every picture with FLI");
}

fn count() -> u32 {
    irq::critical(|| CALLS.set(0));
    while CALLS.get() == 0 {}
    let mut n = 0u32;
    while CALLS.get() <= 50 {
        n += 1;
    }
    n
}

/// What is left for the main program with the picture, compared to an ordinary bitmap picture: the FLI
/// entry takes lines 43 to 250 of each picture.
fn time_left() {
    fx::Fli::new(file(17474)).show();
    start_timer();
    irq::set_rasters(&WITHOUT);
    vic::wait_frames(10);
    let without = count();
    irq::set_rasters(&TABLE);
    vic::wait_frames(10);
    let with = count();
    irq::uninstall();
    let left = with * 1000 / without;
    c64_test::log!("left of the time: {left} per mille of an ordinary bitmap picture's ");
    // The entry takes lines 43 to 250, 208 of 312 (PAL) or 263 (NTSC): measured 296 and 167 per mille.
    let range = if LINES.get() == 312 { 270..330 } else { 140..200 };
    assert!(range.contains(&left), "a third of the time is left on PAL, a sixth on NTSC");
}

/// An AFLI picture: hires, and the same timing.
fn afli() {
    let picture = fx::Fli::new(file(16386));
    assert_eq!(picture.kind(), fx::FliKind::Afli);
    picture.show();
    start_timer();
    WANTED.set(260);
    irq::set_rasters(&TABLE);
    vic::wait_frames(10);
    let late = fx::fli_late();
    reset();
    vic::wait_frames(50);
    irq::uninstall();
    assert_eq!(fx::fli_late(), late);
    assert!(CALLS.get() >= 49 && LATEST.get() <= 6 && EARLY.get() == 0);
    assert!(!vic::CONTROL2.read().contains(vic::Control2::MULTICOLOR), "hires");
    assert_eq!(CONTROL.get(), 0x3B);
}

/// Fli::without_dots: the dots that the program has put at $E000 stay, the screens and the colour RAM come
/// from the head, for FLI and AFLI.
fn without_dots() {
    // The dots: a pattern of the address.
    for i in 0..8000u16 {
        mem::ram_write(0xE000 + i, (i as u8) ^ (i >> 8) as u8 ^ 0x5A);
    }
    for (len, colors) in [(0x2502usize, true), (0x2002, false)] {
        let head = file(len);
        let picture = fx::Fli::without_dots(head);
        assert_eq!(picture.kind(), if colors { fx::FliKind::Fli } else { fx::FliKind::Afli });
        picture.show();
        let screens = if colors { 0x502 } else { 2 };
        let mut wrong = 0u16;
        for i in (0..0x2000u16).step_by(7) {
            if mem::ram_read(0xC000 + i) != head[screens + i as usize] {
                wrong += 1;
            }
        }
        for i in 0..8000u16 {
            if mem::ram_read(0xE000 + i) != (i as u8) ^ (i >> 8) as u8 ^ 0x5A {
                wrong += 1;
            }
        }
        if colors {
            for i in 0..1000u16 {
                // SAFETY: the colour RAM.
                if unsafe { ((0xD800 + i) as *const u8).read_volatile() } & 15 != head[0x102 + i as usize] & 15 {
                    wrong += 1;
                }
            }
        }
        assert_eq!(wrong, 0, "bytes not where they belong");
    }
    gfx::show_text();
}

c64_test::tests!(stack_top = 0xC000; on_time, next_at_252, switching_tables, time_left, afli, without_dots);
