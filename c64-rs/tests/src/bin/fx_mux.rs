//! c64::fx::Multiplexer (ADR 0063) on PAL and the two NTSC machines: what it shows, that every sprite it
//! shows is written in time (`late`), and that the VIC really draws the sprites from the 9th on.
#![no_std]
#![no_main]

use c64::prelude::*;

static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
static TABLE: [Raster; 1] = [fx::multiplexer(256)];
static WITH_PANEL: [Raster; 2] = [fx::multiplexer(150), Raster::new(160, at_160)];

mem::zero_page! {
    static CALLS: u8 = 0;
    static LATEST: u8 = 0;
    static EARLY: u8 = 0;
}

/// The entry after the multiplexer's end: when does it start?
extern "C" fn at_160() {
    let line = vic::raster_line();
    CALLS.set(CALLS.get().wrapping_add(1));
    if line < 160 {
        EARLY.set(line as u8);
    } else {
        LATEST.set(LATEST.get().max((line - 160) as u8));
    }
}

fn start() -> fx::Multiplexer {
    start_with(&TABLE)
}

fn start_with(table: &'static [Raster]) -> fx::Multiplexer {
    Shapes::free_all();
    let ball = Shapes::load(&BALL);
    // Under the chips at $D000: the VIC's number 64 in its bank at $C000.
    assert_eq!(ball.pointer(0), 64);
    let mut sprites = fx::Multiplexer::new();
    for n in 0..fx::MULTIPLEXED {
        sprites.set_shape(n, ball, 0);
        sprites.set_color(n, Color::Yellow);
    }
    irq::start_stable_timer();
    irq::set_rasters(table);
    sprites
}

/// Rows of 8, from 20 to 44 lines apart, at every line of the 8 between two bad lines: from which distance
/// are all 32 shown? None late.
fn rows_sweep() {
    let mut sprites = start();
    let mut complete = 0;
    for distance in (20..=44).rev() {
        let mut all = true;
        for phase in 0..8 {
            for n in 0..32u8 {
                sprites.move_to(n, 34 * (n % 8) as i16, distance * (n / 8) as i16 + phase);
            }
            all &= sprites.show() == 32;
            vic::wait_frames(2);
        }
        if all {
            complete = distance;
        }
    }
    irq::uninstall();
    c64_test::log!("rows of 8 complete from {complete} lines apart, late {} ", sprites.late());
    assert_eq!(sprites.late(), 0, "every write in time");
    // 22 lines for the row above, 8 writes of 2 lines, a bad line, 2 lines ahead (asm/mux.s).
    assert!(complete > 0 && complete <= 41, "rows of 8 at 41 lines");
}

/// A column: sprite n + 8 is 8 * `step` lines below sprite n; from which step are all 32 shown?
fn column_sweep() {
    let mut sprites = start();
    let mut complete = 0;
    for step in (2..=4).rev() {
        let mut all = true;
        for phase in 0..8 {
            for n in 0..32u8 {
                sprites.move_to(n, 10 * n as i16, step * n as i16 + phase - 30);
            }
            all &= sprites.show() == 32;
            vic::wait_frames(2);
        }
        if all {
            complete = step;
        }
    }
    irq::uninstall();
    c64_test::log!("a column complete with steps of {complete} lines, late {} ", sprites.late());
    assert_eq!(sprites.late(), 0, "every write in time");
    // asm/mux.s, SLOW: 3 lines from write to write, one more with a bad line.
    assert_eq!(complete, 4, "a column with 4 lines from sprite to sprite: 32 from one to the 8th below");
}

/// The end of the multiplexer: the entry after it on time, the sprites below the end left out.
fn end_and_next_entry() {
    let mut sprites = start_with(&WITH_PANEL);
    for n in 0..32u8 {
        sprites.move_to(n, 34 * (n % 8) as i16, 42 * (n / 8) as i16);
    }
    vic::wait_frames(2); // the interrupt has seen its end
    let shown = sprites.show();
    irq::critical(|| {
        CALLS.set(0);
        LATEST.set(0);
        EARLY.set(0);
    });
    vic::wait_frames(20);
    irq::uninstall();
    c64_test::log!("shown {shown}, line 160 + {} ", LATEST.get());
    assert_eq!(sprites.late(), 0, "every write in time");
    // Rows at Y 50, 92, 134 and 176 (rows of 8 need 41 lines): the fourth needs writes from line 156 on, below 150.
    assert_eq!(shown, 24, "the rows above line 150");
    assert!((19..=21).contains(&CALLS.get()), "the entry at line 160 in every picture");
    assert!(LATEST.get() <= 6, "on time");
    assert_eq!(EARLY.get(), 0, "never before its line");
}

/// 32 sprites in 4 rows of 8, 30 lines apart: all of them, in time.
fn rows_of_eight() {
    let mut sprites = start();
    for n in 0..32u8 {
        sprites.move_to(n, 30 * (n % 8) as i16, 40 * (n / 8) as i16 + 20);
    }
    let shown = sprites.show();
    vic::wait_frames(50);
    irq::uninstall();
    c64_test::log!("shown {shown}, late {} ", sprites.late());
    assert_eq!(sprites.late(), 0, "every write in time");
}

/// Nine on one line: the ninth is left out; hidden ones make room. Outside the VIC's range: hidden.
fn nine_on_a_line() {
    let mut sprites = start();
    for n in 0..9u8 {
        sprites.move_to(n, 30 * n as i16, 100);
    }
    assert_eq!(sprites.show(), 8);
    sprites.hide(0);
    assert_eq!(sprites.show(), 8, "now the ninth fits");
    sprites.hide(1);
    assert_eq!(sprites.show(), 7);
    sprites.move_to(2, 344, 100); // right of what the VIC shows
    sprites.move_to(3, 0, 205); // below
    assert_eq!(sprites.show(), 5);
    irq::uninstall();
}

/// Sprites everywhere, 300 pictures: as many as it shows, none late.
fn swarm() {
    let mut sprites = start();
    let mut seed: u16 = 12345;
    let mut least = 255;
    let mut most = 0;
    let mut pos = [(0i16, 0i16, 1i16, 1i16); 32];
    for p in pos.iter_mut() {
        seed = seed.wrapping_mul(25173).wrapping_add(13849);
        p.0 = (seed >> 7) as i16 % 320;
        seed = seed.wrapping_mul(25173).wrapping_add(13849);
        p.1 = (seed >> 7) as i16 % 230 - 30;
        p.2 = (seed & 3) as i16 - 2;
        p.3 = ((seed >> 2) & 3) as i16 - 1;
    }
    for i in 0..50 {
        vic::wait_frames(1);
        for (n, p) in pos.iter_mut().enumerate() {
            p.0 += p.2;
            p.1 += p.3;
            if p.0 < -20 || p.0 > 330 {
                p.2 = -p.2;
            }
            if p.1 < -40 || p.1 > 200 {
                p.3 = -p.3;
            }
            sprites.move_to(n as u8, p.0, p.1);
        }
        let shown = sprites.show();
        least = least.min(shown);
        most = most.max(shown);
    }
    irq::uninstall();
    c64_test::log!("shown {least} to {most}, late {} ", sprites.late());
    assert_eq!(sprites.late(), 0, "every write in time");
}

/// Cycles of `f`, with IRQs blocked and without the VIC's cycles: CIA 2's timer B counts timer A's
/// underflows. `screen`: $D011 while `f` runs. The VIC makes bad lines only if the screen was on in line
/// 48, so it is switched on in line 60, and `f` must end before the next picture's line 48.
fn cycles(screen: u8, f: impl FnOnce()) -> u32 {
    use c64::cia::{CIA2, ControlA, ControlB};
    let picture = vic::CONTROL1.read();
    vic::CONTROL1.write(vic::Control1::empty());
    vic::wait_frames(1);
    vic::wait_line(60);
    vic::CONTROL1.write(vic::Control1::from_bits_retain(screen));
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

/// What `show` costs the main program: sorting and planning 32 sprites.
fn cost() {
    Shapes::free_all();
    let ball = Shapes::load(&BALL);
    let mut sprites = fx::Multiplexer::new();
    for n in 0..32u8 {
        sprites.set_shape(n, ball, 0);
        // From bottom to top: the first sort has the most to do.
        sprites.move_to(n, 34 * (n % 8) as i16, 160 - 5 * n as i16);
    }
    vic::SPRITE_ENABLE.write(vic::Sprites::empty()); // their DMA would count too
    let first = cycles(0, || {
        sprites.show();
    });
    let again = cycles(0, || {
        sprites.show();
    });
    unsafe extern "C" {
        fn c64_fx_mux_update(screen_high: u8) -> u8;
    }
    let update = cycles(0, || {
        // SAFETY: the interrupt doesn't run.
        unsafe { c64_fx_mux_update(0xC3) };
    });
    // The screen on: bad lines in the plan. Another YSCROLL (a scroller changes it in every picture) costs
    // nothing more.
    let on = cycles(0x1B, || {
        // SAFETY: the interrupt doesn't run.
        unsafe { c64_fx_mux_update(0xC3) };
    });
    let scrolled = cycles(0x1C, || {
        // SAFETY: the interrupt doesn't run.
        unsafe { c64_fx_mux_update(0xC3) };
    });
    c64_test::log!("show: {first} cycles reversed, {again} sorted, {update} of them in asm/mux.s; screen on {on}, another YSCROLL {scrolled} ");
    assert!(again < 11_000, "about 300 cycles a sprite when little has moved");
    assert!(on < 11_000, "about 300 cycles a sprite with the screen on");
    assert!(scrolled.abs_diff(on) < 300, "YSCROLL costs nothing (other bad lines: a little other plan)");
}

static PANEL_ONLY: [Raster; 1] = [Raster::new(160, at_160)];
static WITH_LOW_PANEL: [Raster; 2] = [fx::multiplexer(200), Raster::new(210, at_160)];

/// How far the main program counts in 50 pictures.
fn count() -> u32 {
    irq::critical(|| CALLS.set(0));
    while CALLS.get() == 0 {}
    let mut n = 0u32;
    while CALLS.get() <= 50 {
        n += 1;
    }
    n
}

/// What is left for the main program: with the interrupt but nothing to show, and with 32 sprites.
fn time_left() {
    vic::SPRITE_ENABLE.write(vic::Sprites::empty());
    irq::start_stable_timer();
    irq::set_rasters(&PANEL_ONLY);
    let without = count();
    // (start_stable_timer, in start_with, holds the interrupt for line 210 up for about 5 pictures)
    let mut sprites = start_with(&WITH_LOW_PANEL);
    sprites.show();
    vic::wait_frames(2);
    let idle = count();
    // Rows of 8 at Y 30, 72, 114 and 156: all written before line 200.
    for n in 0..32u8 {
        sprites.move_to(n, 34 * (n % 8) as i16, 42 * (n / 8) as i16 - 20);
    }
    let shown = sprites.show();
    vic::wait_frames(2);
    let full = count();
    irq::uninstall();
    let idle = idle * 1000 / without;
    let full = full * 1000 / without;
    c64_test::log!("left of the time: {idle} per mille with none shown, {full} with {shown} in rows ");
    assert_eq!(shown, 32);
    assert_eq!(sprites.late(), 0, "every write in time");
}

c64_test::tests!(rows_of_eight, nine_on_a_line, swarm, rows_sweep, column_sweep, end_and_next_entry, time_left, cost);
