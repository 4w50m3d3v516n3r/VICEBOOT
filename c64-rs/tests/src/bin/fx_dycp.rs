//! c64::fx::Dycp (ADR 0067): what `draw` leaves in the character set, byte by byte, after hundreds of
//! random pictures (random font, texts and heights, small steps and big jumps, heights past the lowest
//! place), with 6 rows and with 2, and the time it takes. That the VIC shows it shows the picture test
//! `tests/examples/fx_dycp.rs`.
#![no_std]
#![no_main]

use c64::cia::{CIA2, ControlA, ControlB};
use c64::prelude::*;

/// The band's character set (40 strips of up to 48 bytes) and a font of 256 characters. The routine
/// writes into them as into any memory: the VIC needn't see them for this test.
static mut STRIPS: [u8; 40 * 48 + 16] = [0; 40 * 48 + 16];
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

fn strips() -> *mut u8 {
    (&raw mut STRIPS).cast::<u8>()
}

/// A font of random dots, and the strips empty with a guard of $AA after them.
fn prepare(random: &mut Random) {
    // SAFETY: only this test uses them.
    unsafe {
        for b in (*(&raw mut FONT)).0.iter_mut() {
            *b = random.next();
        }
        for b in (*(&raw mut STRIPS)).iter_mut() {
            *b = 0;
        }
        for i in 40 * 48..40 * 48 + 16 {
            STRIPS[i] = 0xAA;
        }
    }
}

/// Every byte of every strip: the character's 8 bytes at its height (at most the lowest place), zero
/// elsewhere; and the guard after the band untouched.
fn check(dycp: &fx::Dycp, text: &[u8; 40], heights: &[u8; 40]) {
    let stride = 8 * dycp.rows() as usize;
    for c in 0..40 {
        let y = heights[c].min(dycp.lowest()) as usize;
        for b in 0..stride {
            let expected = if b >= y && b < y + 8 { unsafe { (*(&raw const FONT)).0[text[c] as usize * 8 + b - y] } } else { 0 };
            // SAFETY: inside STRIPS.
            let got = unsafe { strips().add(c * stride + b).read_volatile() };
            assert!(got == expected, "a byte of the band is wrong");
        }
    }
    for i in 40 * stride..40 * stride + 16 {
        // SAFETY: inside STRIPS.
        let got = unsafe { strips().add(i).read_volatile() };
        assert!(got == if i >= 40 * 48 { 0xAA } else { 0 }, "written past the band");
    }
}

/// `frames` pictures, each with random text and heights: every third one a jump anywhere (also past the
/// lowest place), the others steps of up to 3 lines up or down.
fn random_pictures(rows: u8, frames: u16, seed: u16) {
    let mut random = Random(seed);
    prepare(&mut random);
    let mut dycp = fx::Dycp::new(strips() as u16, rows, (&raw const FONT) as u16);
    let lowest = dycp.lowest();
    let mut heights = [0u8; 40];
    let mut text = [0u8; 40];
    for frame in 0..frames {
        for c in 0..40 {
            text[c] = random.next();
            let r = random.next();
            heights[c] = if frame % 3 == 0 {
                r % (lowest + 12)
            } else {
                let h = heights[c].min(lowest) as i16 + (r % 7) as i16 - 3;
                h.clamp(0, lowest as i16) as u8
            };
        }
        dycp.draw(&text, &heights);
        check(&dycp, &text, &heights);
    }
}

fn six_rows() {
    random_pictures(6, 150, 0x1234);
}

fn two_rows() {
    random_pictures(2, 100, 0x4321);
}

/// All characters from the top to the lowest place and back, one line a picture: each step clears one
/// line of the old place and no more.
fn sweep() {
    let mut random = Random(7);
    prepare(&mut random);
    let mut dycp = fx::Dycp::new(strips() as u16, 4, (&raw const FONT) as u16);
    let text: [u8; 40] = core::array::from_fn(|c| c as u8 * 5);
    for h in (0..=24u8).chain((0..24u8).rev()) {
        let heights = [h; 40];
        dycp.draw(&text, &heights);
        check(&dycp, &text, &heights);
    }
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

/// The time of one picture: all 40 characters one line down (a wave in motion), and all of them
/// jumping by 8 lines or more (nothing to keep, everything to clear).
fn time() {
    let mut random = Random(9);
    prepare(&mut random);
    let mut dycp = fx::Dycp::new(strips() as u16, 6, (&raw const FONT) as u16);
    let text = [1u8; 40];
    dycp.draw(&text, &[10; 40]);
    let step = cycles(|| dycp.draw(&text, &[11; 40]));
    let jump = cycles(|| dycp.draw(&text, &[30; 40]));
    let still = cycles(|| dycp.draw(&text, &[30; 40]));
    c64_test::log!("one line: {step} cycles, a jump: {jump}, standing still: {still} ");
    // Waves as the example moves them: the angle `speed` on a picture and `step` a column, so on each
    // 8th picture, when the fine scrolling begins again and every column gets the next letter, a jump
    // of `step + speed` (the letters stay where they are, the columns move under them). The most and
    // the least of 32 pictures.
    static WAVE: [u8; 256] = fx::sine(20, 20);
    let mut heights = [0u8; 40];
    for (step, speed) in [(16u8, 4u8), (8, 3)] {
        let (mut most, mut least) = (0u32, u32::MAX);
        for t in 0..32u8 {
            let fine = t % 8;
            fx::sample(&WAVE, (speed * t).wrapping_sub(step / 8 * fine), step, &mut heights);
            let n = cycles(|| dycp.draw(&text, &heights));
            if t > 0 {
                // (the first comes from wherever the last test left the letters)
                (most, least) = (most.max(n), least.min(n));
            }
        }
        c64_test::log!("a wave of {step} a column, {speed} a picture: {least} to {most} cycles ");
    }
    assert!(still < step && step < jump);
    // Measured: 8,952 standing still, 10,392 one line, 13,952 a jump (224, 260 and 349 cycles a character:
    // its 8 bytes, and the old ones cleared at 13 cycles a byte).
    assert!(step < 11_000, "a wave in motion in less than 11,000 cycles");
    assert!(jump < 14_500, "the worst case in less than 14,500 cycles");
}

/// fx::sine: the four points of the circle, the mirror symmetry, and rounding (20 × sin 45° = 14.14).
fn sine_table() {
    static WAVE: [u8; 256] = fx::sine(20, 20);
    static BIG: [u8; 256] = fx::sine(128, 127);
    assert_eq!((WAVE[0], WAVE[64], WAVE[128], WAVE[192]), (20, 40, 20, 0));
    assert_eq!((WAVE[32], WAVE[96], WAVE[160], WAVE[224]), (34, 34, 6, 6));
    assert_eq!((BIG[64], BIG[192], BIG[0]), (255, 1, 128));
    for a in 1..128 {
        assert_eq!(WAVE[a] as i16 - 20, 20 - WAVE[256 - a] as i16, "odd around 0");
        assert_eq!(WAVE[a], WAVE[128 - a], "mirrored around 90 degrees");
    }
}

/// fx::sample: 40 heights from a wave, and the time it takes.
fn sample() {
    static WAVE: [u8; 256] = fx::sine(20, 20);
    let mut heights = [0u8; 40];
    fx::sample(&WAVE, 250, 16, &mut heights);
    for (k, h) in heights.iter().enumerate() {
        assert_eq!(*h, WAVE[(250 + 16 * k) % 256]);
    }
    let n = cycles(|| fx::sample(&WAVE, 3, 7, &mut heights));
    c64_test::log!("40 samples: {n} cycles ");
    // Counted: 25 to 26 a value, about 1,030, and 30 to prepare.
    assert!(n < 1_200);
}

/// The example `dycp`'s schedule, with the screen on (25 rows of bad lines) and the KERNAL's tick off:
/// a band of 6 rows at lines 115 to 162, drawn from line 163 on, must be done before line 115 of the
/// next picture, in each of 160 pictures (20 times the letters move on by a column).
fn schedule() {
    static WAVE: [u8; 256] = fx::sine(20, 20);
    let mut random = Random(11);
    prepare(&mut random);
    let mut dycp = fx::Dycp::new(strips() as u16, 6, (&raw const FONT) as u16);
    let text = [1u8; 40];
    let mut heights = [0u8; 40];
    irq::install();
    irq::set_kernal_tick(false);
    let (mut latest, mut late) = (0u16, 0u8);
    let (mut fine, mut phase) = (0u8, 0u8);
    for t in 0..161u16 {
        fx::sample(&WAVE, phase.wrapping_sub(fine), 8, &mut heights);
        vic::wait_line(163);
        dycp.draw(&text, &heights);
        let line = vic::raster_line();
        // Done in this picture (163 and later) or in the next one before 115; the first comes from 0.
        if t > 0 && line < 163 {
            latest = latest.max(line);
            if line >= 115 {
                late += 1;
            }
        }
        fine = (fine + 1) % 8;
        phase = phase.wrapping_add(3);
    }
    irq::set_kernal_tick(true);
    irq::uninstall();
    c64_test::log!("done at line {latest} of the next picture at the latest, {late} pictures late ");
    assert_eq!(late, 0, "the drawing reaches into the band");
}

c64_test::tests!(six_rows, two_rows, sweep, time, sine_table, sample, schedule);
