//! c64::fx::SineScroller (ADR 0069): what `draw` leaves in the two character sets, byte by byte, after
//! random pictures (a random font, texts with letters that have code and some that don't, random waves
//! with a new height in any dot column, sines, random phases), with 6 rows and with 2; the set the VIC
//! shows untouched; the time it takes for flat, gentle and steep waves; and the example's schedule,
//! 25 pictures a second, with the screen on. That the VIC shows it shows the picture test
//! `tests/examples/fx_sine.rs`.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;

/// The two character sets (the VIC needn't see them here).
const SETS: [u16; 2] = [0xB000, 0xB800];
/// The work area: the RAM under the KERNAL, which this test switches off.
const AREA: mem::Region = mem::Region { start: 0xE000, len: 0x1FFA };

mem::prepare!(mem::Config::Io);
/// Bytes after each band that must stay as they are.
const GUARD: usize = 16;

static mut FONT: Font = Font([0; 2048]);

/// A font begins at a multiple of 256.
#[repr(C, align(256))]
struct Font([u8; 2048]);

/// xorshift: the same random numbers on every machine.
struct Random(u16);
impl Random {
    fn next(&mut self) -> u8 {
        let mut x = self.0;
        x ^= x << 7;
        x ^= x >> 9;
        x ^= x << 8;
        self.0 = x;
        (x >> 4) as u8
    }
}

fn font() -> u16 {
    (&raw const FONT) as u16
}

fn byte(addr: u16) -> u8 {
    // SAFETY: the sets, RAM that only this test uses.
    unsafe { (addr as *const u8).read_volatile() }
}

/// Both sets filled with $AA (`show` must clear the bands), and a font of random dots.
fn random_font(random: &mut Random) {
    // SAFETY: only this test uses them.
    unsafe {
        for b in (*(&raw mut FONT)).0.iter_mut() {
            *b = random.next();
        }
        core::ptr::write_bytes(SETS[0] as *mut u8, 0xAA, 0x1000);
    }
}

/// Both sets filled with $AA, and the C64's characters with lower case as the font.
fn rom_font() {
    // SAFETY: the character ROM's second half, seen at $D800 with Config::Char; FONT belongs to this test.
    mem::with(mem::Config::Char, || unsafe {
        for i in 0..2048u16 {
            (*(&raw mut FONT)).0[i as usize] = ((0xD800 + i) as *const u8).read_volatile();
        }
    });
    // SAFETY: the sets, only used by this test.
    unsafe { core::ptr::write_bytes(SETS[0] as *mut u8, 0xAA, 0x1000) };
}

/// Every byte of the band in `set`: for each dot column its character's dots at its height, nothing
/// elsewhere and nothing for codes without letter code; the guard after the band untouched.
fn check(set: u16, rows: u8, text: &[u8; 40], wave: &[u8; 256], phase: u8, letters: &[u8]) {
    let stride = 8 * rows as usize;
    let mut column = [0u8; 48];
    for c in 0..40 {
        column[..stride].fill(0);
        if letters.contains(&text[c]) {
            for k in 0..8 {
                let h = wave[phase.wrapping_add((8 * c) as u8).wrapping_add(k) as usize] as usize;
                let mask = 0x80u8 >> k;
                for r in 0..8 {
                    // SAFETY: inside FONT.
                    column[h + r] |= unsafe { (*(&raw const FONT)).0[text[c] as usize * 8 + r] } & mask;
                }
            }
        }
        for (b, expected) in column[..stride].iter().enumerate() {
            assert!(byte(set + (c * stride + b) as u16) == *expected, "a byte of the band is wrong");
        }
    }
    for i in 40 * stride..40 * stride + GUARD {
        assert!(byte(set + i as u16) == 0xAA, "written past the band");
    }
}

/// A sum of a set's band, to see that drawing leaves the shown set alone.
fn sum(set: u16, rows: u8) -> u16 {
    (0..40 * 8 * rows as u16).fold(0u16, |s, i| s.rotate_left(1) ^ byte(set + i) as u16)
}

/// `frames` pictures, each with random text and phase, on a wave that is random in every second one
/// (a new height in any dot column, jumps of any size) and a sine in the others. 16 random letters
/// have code; one place in 8 of the text has a code that may have none.
fn random_pictures(rows: u8, frames: u16, seed: u16) {
    let mut random = Random(seed);
    random_font(&mut random);
    let lowest = 8 * rows - 8;
    let sine = fx::sine(lowest / 2, lowest / 2);
    let mut noise = [0u8; 256];
    let letters: [u8; 16] = core::array::from_fn(|_| random.next());
    let mut scroller = fx::SineScroller::new(SETS, rows, font(), &sine, &letters, AREA);
    assert!(scroller.rows() == rows && scroller.lowest() == lowest, "rows and lowest place");
    scroller.show(0x0400, 0);
    let mut text = [0u8; 40];
    for frame in 0..frames {
        for t in text.iter_mut() {
            let r = random.next();
            *t = if r % 8 == 0 { random.next() } else { letters[(r / 8 % 16) as usize] };
        }
        let wave = if frame % 2 == 0 {
            for n in noise.iter_mut() {
                *n = random.next() % (lowest + 1);
            }
            &noise
        } else {
            &sine
        };
        scroller.set_wave(wave);
        let phase = random.next();
        let shown = scroller.shown();
        let before = sum(shown, rows);
        scroller.draw(&text, phase);
        assert!(sum(shown, rows) == before, "drawn into the set the VIC shows");
        let drawn = scroller.flip();
        assert!(drawn != shown);
        check(drawn, rows, &text, wave, phase, &letters);
    }
    // SAFETY: the screen at $0400: the scroller's codes, back to spaces for the log.
    unsafe { core::ptr::write_bytes(0x0400 as *mut u8, 32, 240) };
    c64_test::log!("{rows} rows: {frames} pictures right, {} bytes of the area free ", scroller.free());
}

fn six_rows() {
    random_pictures(6, 40, 0x1234);
}

fn two_rows() {
    random_pictures(2, 40, 0x4321);
}

fn cycles(f: impl FnOnce()) -> u32 {
    // Without the picture, the VIC takes no cycles from the processor.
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

/// Letters of a scroll text: capitals, space and two signs.
const LETTERS: [u8; 29] = screen::codes("ABCDEFGHIJKLMNOPQRSTUVWXYZ .,", 0);
/// 40 of them, every capital at least once.
const TEXT: [u8; 40] = screen::codes("THE QUICK BROWN FOX JUMPS OVER A LAZY DG", 0);

static GENTLE: [u8; 256] = fx::sine(20, 8);
static WAVE: [u8; 256] = fx::sine(20, 20);
/// Two waves over the 256 dots: steeper than any of the example.
static STEEP: [u8; 256] = {
    let mut p = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        p[i] = WAVE[2 * i % 256];
        i += 1;
    }
    p
};

/// The most and the least of 32 pictures of a scroll on `wave` as the example moves it.
fn scroll_time(scroller: &mut fx::SineScroller, wave: &[u8; 256]) -> (u32, u32) {
    scroller.set_wave(wave);
    let (mut most, mut least) = (0u32, u32::MAX);
    let (mut fine, mut base) = (0u8, 0u8);
    for t in 0..34u8 {
        let n = cycles(|| scroller.draw(&TEXT, base.wrapping_add(7 - fine)));
        scroller.flip();
        if t >= 2 {
            // (the first two come from wherever the sets were)
            (most, least) = (most.max(n), least.min(n));
        }
        fine = (fine + 2) % 8;
        base = base.wrapping_add(1);
    }
    (least, most)
}

/// The time of `new` for the example's letters, and of one picture for waves from flat to steep
/// (6 rows, the C64's font).
fn time() {
    static FLAT: [u8; 256] = [20; 256];
    rom_font();
    let mut made = None;
    let new = cycles(|| made = Some(fx::SineScroller::new(SETS, 6, font(), &FLAT, &LETTERS, AREA)));
    let mut scroller = made.unwrap();
    let code = AREA.len - 1288 - scroller.free();
    scroller.show(0x0400, 0);
    let set = cycles(|| scroller.set_wave(&WAVE));
    let (flat_least, flat) = scroll_time(&mut scroller, &FLAT);
    let (gentle_least, gentle) = scroll_time(&mut scroller, &GENTLE);
    let (wave_least, wave) = scroll_time(&mut scroller, &WAVE);
    let (steep_least, steep) = scroll_time(&mut scroller, &STEEP);
    // The worst: a new height in every dot column, from the top to the lowest place and back, and
    // every column's 48 bytes to clear.
    let mut noise = [0u8; 256];
    for (i, n) in noise.iter_mut().enumerate() {
        *n = if i % 2 == 0 { 0 } else { 40 };
    }
    scroller.set_wave(&noise);
    scroller.draw(&TEXT, 0);
    scroller.flip();
    scroller.draw(&TEXT, 0);
    scroller.flip();
    let worst = cycles(|| scroller.draw(&TEXT, 0));
    // SAFETY: the screen at $0400, back to spaces for the log.
    unsafe { core::ptr::write_bytes(0x0400 as *mut u8, 32, 240) };
    c64_test::log!("new: {new} cycles, {code} bytes of code for 29 letters; set_wave {set} cycles ");
    c64_test::log!("a picture: flat {flat_least} to {flat}, sine(20, 8) {gentle_least} to {gentle}, sine(20, 20) {wave_least} to {wave}, twice as steep {steep_least} to {steep}, worst {worst} cycles ");
    assert!(flat < gentle && wave < worst && steep < worst);
    // Measured: see docs/sdk/en/effects/sine.md. A smooth wave, however steep, below 27,000.
    assert!(gentle < 27_000 && wave < 27_000 && steep < 27_000, "a smooth wave in less than 27,000 cycles");
}

/// The example `sine_scroller`'s schedule: a picture drawn into the hidden set while the VIC shows the
/// other one, and a raster interrupt below the screen that swaps them once a picture is ready and two
/// pictures have passed since the last swap: 25 pictures a second, evenly. Late is a swap after three.
static READY: mem::ZeroPage<u8> = mem::ZeroPage::new(0);
static SINCE: mem::ZeroPage<u8> = mem::ZeroPage::new(0);
static LATE: mem::ZeroPage<u8> = mem::ZeroPage::new(0);
static SWAPS: mem::ZeroPage<u8> = mem::ZeroPage::new(0);

extern "C" fn below_screen() {
    let n = SINCE.get().saturating_add(1);
    if READY.get() != 0 && n >= 2 {
        // (the example writes $D016 and $D018 here)
        if n > 2 && SWAPS.get() >= 2 {
            LATE.set(LATE.get() + 1);
        }
        SWAPS.set(SWAPS.get().saturating_add(1));
        READY.set(0);
        SINCE.set(0);
    } else {
        SINCE.set(n);
    }
}

static BELOW: [irq::Raster; 1] = [irq::Raster::new(252, below_screen)];

/// `pictures` pictures of the example's motion on `wave` with the screen on (25 rows of bad lines) and
/// the KERNAL's tick off: the letters 2 dots a picture to the left, the wave 1 step a picture along.
/// Returns the late swaps and the fewest lines to spare: those between the end of a drawing and line
/// 252 of the second picture after the swap (more than a picture: 255).
fn schedule(scroller: &mut fx::SineScroller, wave: &[u8; 256], pictures: u8) -> (u8, u8) {
    scroller.set_wave(wave);
    (READY.set(0), SINCE.set(0), LATE.set(0), SWAPS.set(0));
    let mut spare = 255u8;
    irq::install();
    irq::set_kernal_tick(false);
    irq::set_rasters(&BELOW);
    let (mut fine, mut base) = (0u8, 0u8);
    for t in 0..pictures {
        scroller.draw(&TEXT, base.wrapping_add(7 - fine));
        let (since, line) = (SINCE.get(), vic::raster_line());
        if t >= 2 && since == 1 {
            // Before line 252 in the second picture after the swap, or still in the first.
            spare = spare.min(if line < 252 { (252 - line) as u8 } else { 254 });
        }
        scroller.flip();
        READY.set(1);
        while READY.get() != 0 {}
        fine = (fine + 2) % 8;
        base = base.wrapping_add(1);
    }
    irq::set_kernal_tick(true);
    irq::uninstall();
    (LATE.get(), spare)
}

fn schedules() {
    rom_font();
    let mut scroller = fx::SineScroller::new(SETS, 6, font(), &GENTLE, &LETTERS, AREA);
    scroller.show(0x0400, 0);
    let (gentle, gentle_spare) = schedule(&mut scroller, &GENTLE, 64);
    let (wave, wave_spare) = schedule(&mut scroller, &WAVE, 64);
    let (steep, steep_spare) = schedule(&mut scroller, &STEEP, 64);
    // SAFETY: the screen at $0400, back to spaces for the log.
    unsafe { core::ptr::write_bytes(0x0400 as *mut u8, 32, 240) };
    c64_test::log!("late of 62 (lines to spare): sine(20, 8) {gentle} ({gentle_spare}), sine(20, 20) {wave} ({wave_spare}), twice as steep {steep} ({steep_spare}) ");
    assert_eq!(gentle + wave + steep, 0, "a picture late");
}

c64_test::tests!(six_rows, two_rows, time, schedules);
