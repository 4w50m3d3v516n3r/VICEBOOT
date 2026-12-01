//! Test tones without a math library: a 1024-entry sine table built by
//! repeated rotation (only multiply/add, which `no_std` has), played through a
//! 32-bit phase accumulator, so the frequency is exact to 2^-32 of the rate
//! and the amplitude never drifts.

use alloc::vec::Vec;

const N: usize = 1024;

pub struct Sine {
    table: Vec<i16>,
    phase: u32,
    step: u32,
}

/// cos and sin of 2π/N by Taylor series (x ≈ 0.006: the terms shrink fast).
fn cos_sin_step() -> (f64, f64) {
    let x = 2.0 * core::f64::consts::PI / N as f64;
    let (mut c, mut s, mut term_c, mut term_s) = (0.0, 0.0, 1.0, x);
    for k in 0..10 {
        c += term_c;
        s += term_s;
        let n = (2 * k + 1) as f64;
        term_c *= -x * x / (n * (n + 1.0));
        term_s *= -x * x / ((n + 1.0) * (n + 2.0));
    }
    (c, s)
}

impl Sine {
    /// A sine of `freq` Hz at `rate` Hz, peak `amplitude` (of 32767).
    pub fn new(freq: u32, rate: u32, amplitude: i16) -> Sine {
        let (cs, sn) = cos_sin_step();
        let (mut x, mut y) = (1.0f64, 0.0f64);
        let mut table = Vec::with_capacity(N);
        for _ in 0..N {
            let v = y * amplitude as f64;
            table.push((if v >= 0.0 { v + 0.5 } else { v - 0.5 }) as i16);
            (x, y) = (x * cs - y * sn, x * sn + y * cs);
        }
        Sine { table, phase: 0, step: ((freq as u64) << 32).div_ceil(rate as u64) as u32 }
    }

    pub fn next_sample(&mut self) -> i16 {
        let s = self.table[(self.phase >> 22) as usize];
        self.phase = self.phase.wrapping_add(self.step);
        s
    }

    /// Fills interleaved stereo frames (same sample on both channels).
    pub fn fill_stereo(&mut self, out: &mut [i16]) {
        for f in out.as_chunks_mut::<2>().0 {
            let s = self.next_sample();
            f[0] = s;
            f[1] = s;
        }
    }
}
