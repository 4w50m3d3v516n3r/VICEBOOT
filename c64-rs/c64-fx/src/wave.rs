//! Sine tables for the effects that wave: built while compiling, read in steps.

/// A quarter of a sine wave, 0 to 90 degrees in 64 steps, times 32,767.
const QUARTER: [i32; 65] = [
    0, 804, 1608, 2410, 3212, 4011, 4808, 5602, 6393, 7179, 7962, 8739, 9512, 10278, 11039, 11793, 12539, 13279, 14010, 14732,
    15446, 16151, 16846, 17530, 18204, 18868, 19519, 20159, 20787, 21403, 22005, 22594, 23170, 23731, 24279, 24811, 25329,
    25832, 26319, 26790, 27245, 27683, 28105, 28510, 28898, 29268, 29621, 29956, 30273, 30571, 30852, 31113, 31356, 31580,
    31785, 31971, 32137, 32285, 32412, 32521, 32609, 32678, 32728, 32757, 32767,
];

/// A sine wave of 256 steps around `middle`, `amplitude` up and down: entry `a` is
/// `middle + amplitude × sin(a × 360° / 256)`, rounded. Made while compiling, from a table of a
/// quarter wave in 16 bits: a `static` costs 256 bytes and no time.
///
/// Panics (in a `const`: doesn't compile) if the wave leaves 0 to 255: `middle` must be at least
/// `amplitude`, and `middle + amplitude` at most 255. Best in a `static` or a `const`: called while
/// the program runs, it may compute the 256 entries there, with 32-bit arithmetic.
///
/// ```ignore
/// # use c64::prelude::*;
/// // Heights for a DYCP band of 6 rows: 0 to 40 lines.
/// static WAVE: [u8; 256] = fx::sine(20, 20);
/// assert_eq!((WAVE[0], WAVE[64], WAVE[128], WAVE[192]), (20, 40, 20, 0));
/// ```
pub const fn sine(middle: u8, amplitude: u8) -> [u8; 256] {
    assert!(middle as u16 + amplitude as u16 <= 255 && middle >= amplitude, "fx::sine: middle ± amplitude must stay within 0 to 255");
    let mut table = [0u8; 256];
    let mut a = 0;
    while a < 256 {
        let q = a % 128;
        let s = if q <= 64 { QUARTER[q] } else { QUARTER[128 - q] };
        let s = if a < 128 { s } else { -s };
        // Rounded to the nearest: (2 × amplitude × s + 32,767) / 65,534, as floor.
        let v = middle as i32 + (2 * amplitude as i32 * s + 32767).div_euclid(65534);
        table[a] = v as u8;
        a += 1;
    }
    table
}

/// Fills `out` from a wave table: `out[k] = table[angle + k × step]` (angles wrap at 256). The heights
/// of a DYCP band, the positions of sprites in a wave, one entry per line of a tech-tech: every
/// effect that waves needs this, 50 times a second.
///
/// ```ignore
/// # use c64::prelude::*;
/// static WAVE: [u8; 256] = fx::sine(20, 20);
/// let mut heights = [0u8; 40];
/// fx::sample(&WAVE, 0, 16, &mut heights); // two waves over 40 columns
/// assert_eq!(heights[4], 40);
/// ```
///
/// Panics if `out` has more than 255 places. 40 values take 1,107 cycles, 25 to 26 a value (measured:
/// `fx_dycp`; the same loop in Rust took 3,058). [`sample_add`] adds a second wave. Not
/// from an interrupt while the main program samples: the routine writes into its own code.
pub fn sample(table: &[u8; 256], angle: u8, step: u8, out: &mut [u8]) {
    assert!(out.len() < 256, "fx::sample: 255 values at most");
    if out.is_empty() {
        return;
    }
    // SAFETY: the routine reads the table at 8-bit indexes (all 256 exist) and writes out.len() bytes.
    unsafe { c64_fx_sample(table.as_ptr(), out.as_mut_ptr(), out.len() as u8, angle, step) }
}

/// Adds a wave to `out`: `out[k] += table[angle + k × step]` (angles and sums wrap at 256). Two waves
/// of other lengths, added, give the clouds of a plasma, which never quite repeat.
///
/// ```ignore
/// # use c64::prelude::*;
/// static WAVE: [u8; 256] = fx::sine(64, 63);
/// let mut values = [0u8; 25];
/// fx::sample(&WAVE, 0, 7, &mut values);
/// fx::sample_add(&WAVE, 64, 3, &mut values);
/// assert_eq!(values[0], 64 + 127);
/// ```
///
/// Panics if `out` has more than 255 places. 32 to 34 cycles a value (counted in `asm/dycp.s`); fill `out` with
/// [`sample`] first. [`Plasma`](crate::Plasma) takes its tables this way. Not from an interrupt
/// while the main program samples: the routine writes into its own code.
pub fn sample_add(table: &[u8; 256], angle: u8, step: u8, out: &mut [u8]) {
    assert!(out.len() < 256, "fx::sample_add: 255 values at most");
    if out.is_empty() {
        return;
    }
    // SAFETY: the routine reads the table at 8-bit indexes (all 256 exist) and changes out.len() bytes.
    unsafe { c64_fx_sample_add(table.as_ptr(), out.as_mut_ptr(), out.len() as u8, angle, step) }
}

unsafe extern "C" {
    fn c64_fx_sample(table: *const u8, out: *mut u8, len: u8, angle: u8, step: u8);
    fn c64_fx_sample_add(table: *const u8, out: *mut u8, len: u8, angle: u8, step: u8);
}
