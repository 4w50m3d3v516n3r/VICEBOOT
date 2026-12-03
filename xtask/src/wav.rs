//! Phase 6: checks what the guest played, as QEMU recorded it (`-audiodev wav`).
//!
//! The kernel's audio test plays 1000 Hz for 1500 ms, nothing for 200 ms
//! (an underrun on purpose), 2000 Hz for 1000 ms, at peak 16384, from a
//! phase-accumulator sine (`hda::tone`). Here: exactly two tone segments, their
//! lengths and frequencies, the gap, a steady level, left = right, and no
//! clicks: a dropped, repeated or stale sample changes the second difference
//! of a sine far beyond what the sine itself can produce.

use std::path::Path;

use crate::util::R;

pub struct Wav {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

pub fn read(path: &Path) -> R<Wav> {
    let d = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err(format!("{}: not a WAV file", path.display()));
    }
    let (mut rate, mut channels, mut bits) = (0, 0, 0);
    let mut i = 12;
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let len = u32::from_le_bytes(d[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = i + 8;
        if id == b"fmt " {
            channels = u16::from_le_bytes([d[body + 2], d[body + 3]]);
            rate = u32::from_le_bytes(d[body + 4..body + 8].try_into().unwrap());
            bits = u16::from_le_bytes([d[body + 14], d[body + 15]]);
        } else if id == b"data" {
            if bits != 16 {
                return Err(format!("{}: {bits}-bit samples, want 16", path.display()));
            }
            // QEMU may not have patched the length (killed): take everything to EOF.
            let end = if len == 0 || body + len > d.len() { d.len() } else { body + len };
            let samples = d[body..end].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
            return Ok(Wav { rate, channels, samples });
        }
        i = body + len + (len & 1);
    }
    Err(format!("{}: no data chunk", path.display()))
}

struct Segment {
    start: usize,
    end: usize, // exclusive
}

/// Checks the tone sequence of `ktest-audio`: 1000 Hz 1.5 s and 2000 Hz 1 s at
/// full level with a silent gap, then 1000 Hz 0.5 s at the codec's 50 % volume
/// (quieter, ADR 0023), then a tone played muted (must not appear at all).
/// Returns a one-line summary.
pub fn check_tone_sequence(path: &Path) -> R<String> {
    let w = read(path)?;
    if w.rate != 48000 || w.channels != 2 {
        return Err(format!("recorded {} Hz {} channels, want 48000 Hz stereo", w.rate, w.channels));
    }
    let left: Vec<i16> = w.samples.iter().step_by(2).copied().collect();
    let right: Vec<i16> = w.samples.iter().skip(1).step_by(2).copied().collect();
    if let Some(i) = left.iter().zip(&right).position(|(l, r)| l != r) {
        return Err(format!("left and right differ at sample {i}"));
    }
    let rate = w.rate as f64;
    // Loud segments: runs of 5 ms windows with RMS above a threshold.
    let win = 240;
    let loud: Vec<bool> = left
        .chunks(win)
        .map(|c| {
            let e: f64 = c.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / c.len() as f64;
            e.sqrt() > 500.0
        })
        .collect();
    let mut segs: Vec<Segment> = Vec::new();
    let mut k = 0;
    while k < loud.len() {
        if loud[k] {
            let s = k;
            while k < loud.len() && loud[k] {
                k += 1;
            }
            // Sample-exact edges: first/last sample of the run's neighbourhood above 64.
            let lo = s.saturating_sub(1) * win;
            let hi = ((k + 1) * win).min(left.len());
            let start = (lo..hi).find(|&i| left[i].unsigned_abs() > 64).unwrap_or(lo).saturating_sub(1);
            let end = (lo..hi).rev().find(|&i| left[i].unsigned_abs() > 64).map_or(hi, |i| i + 2);
            segs.push(Segment { start, end });
        } else {
            k += 1;
        }
    }
    if segs.len() != 3 {
        let list: Vec<String> = segs.iter().map(|s| format!("{:.3}-{:.3} s", s.start as f64 / rate, s.end as f64 / rate)).collect();
        return Err(format!("{} tone segments, want 3 (a dropout splits a tone; a 4th is the muted tone): {}", segs.len(), list.join(", ")));
    }
    let mut notes = Vec::new();
    for (seg, (freq, ms, full)) in segs.iter().zip([(1000.0, 1500.0, true), (2000.0, 1000.0, true), (1000.0, 500.0, false)]) {
        let x = &left[seg.start..seg.end];
        let dur_ms = x.len() as f64 * 1000.0 / rate;
        if (dur_ms - ms).abs() > 25.0 {
            return Err(format!("{freq} Hz tone lasts {dur_ms:.1} ms, want {ms} ms"));
        }
        // Frequency from zero crossings, away from the edges.
        let edge = (rate * 0.01) as usize;
        let inner = &x[edge..x.len() - edge];
        let crossings = inner.windows(2).filter(|p| (p[0] < 0) != (p[1] < 0)).count();
        let f = crossings as f64 / 2.0 / (inner.len() as f64 / rate);
        if (f - freq).abs() > freq * 0.003 {
            return Err(format!("tone measured at {f:.2} Hz, want {freq} Hz"));
        }
        // Level: steady over 10 ms windows, peak near the kernel's amplitude.
        let rms: Vec<f64> = inner.chunks(480).filter(|c| c.len() == 480).map(|c| (c.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / 480.0).sqrt()).collect();
        let (lo, hi) = rms.iter().fold((f64::MAX, 0.0f64), |(a, b), &r| (a.min(r), b.max(r)));
        if hi > lo * 1.02 {
            return Err(format!("{freq} Hz tone level varies {lo:.0}..{hi:.0} RMS (dropout or glitch)"));
        }
        let peak = inner.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0) as f64;
        if full && (peak - 16384.0).abs() > 16384.0 * 0.05 {
            return Err(format!("{freq} Hz tone peaks at {peak}, want 16384 (gain wrong?)"));
        }
        // 50 % volume: clearly quieter but there. How much quieter depends on
        // the codec model (QEMU maps gain steps linearly, real codecs in dB).
        if !full && !(16384.0 * 0.1..=16384.0 * 0.9).contains(&peak) {
            return Err(format!("{freq} Hz tone at 50 % volume peaks at {peak}, want 10..90 % of 16384 (volume not applied?)"));
        }
        // Clicks: |x[n+1] - 2x[n] + x[n-1]| <= peak * (2πf/rate)^2 for a clean sine.
        let w = 2.0 * std::f64::consts::PI * freq / rate;
        let limit = peak * w * w * 1.5 + 4.0;
        if let Some((i, d2)) = inner.windows(3).map(|p| (p[2] as f64 - 2.0 * p[1] as f64 + p[0] as f64).abs()).enumerate().find(|&(_, d)| d > limit) {
            return Err(format!("click in the {freq} Hz tone at {:.4} s (second difference {d2:.0}, limit {limit:.0})", (seg.start + edge + i) as f64 / rate));
        }
        notes.push(format!("{freq:.0} Hz: {f:.2} Hz, {dur_ms:.1} ms, peak {peak:.0}"));
    }
    let gap_ms = (segs[1].start - segs[0].end) as f64 * 1000.0 / rate;
    // 200 ms of nothing, minus what was still queued (≤ 40 ms), plus the restart lead.
    if !(150.0..=230.0).contains(&gap_ms) {
        return Err(format!("gap of {gap_ms:.1} ms between the tones, want ~200 ms"));
    }
    // The gap itself is silence, not stale ring contents.
    let gap = &left[segs[0].end..segs[1].start];
    if let Some(m) = gap.iter().map(|v| v.unsigned_abs()).max().filter(|&m| m > 64) {
        return Err(format!("the gap is not silent (peak {m}): stale buffer played?"));
    }
    Ok(format!("{}; gap {gap_ms:.1} ms silent; no clicks", notes.join("; ")))
}

/// Phase 9: VICE played a SID tone at `freq` (a program autostarted on the
/// emulated C64). The longest loud stretch must last at least `min_ms`, have
/// that frequency (±1 %; reSID's output has a DC offset, so crossings of the
/// mean are counted) and no dropout (10 ms RMS windows within ±10 %: the SID
/// triangle isn't a pure sine, so the click test of the kernel tone doesn't apply).
pub fn check_steady_tone(path: &Path, freq: f64, min_ms: f64) -> R<String> {
    let w = read(path)?;
    if w.channels != 2 || w.rate == 0 {
        return Err(format!("recorded {} Hz {} channels, want stereo", w.rate, w.channels));
    }
    let rate = w.rate as f64;
    let left: Vec<f64> = w.samples.iter().step_by(2).map(|&x| x as f64).collect();
    let win = (rate / 100.0) as usize; // 10 ms
    let rms = |c: &[f64]| {
        let m = c.iter().sum::<f64>() / c.len() as f64;
        (c.iter().map(|x| (x - m).powi(2)).sum::<f64>() / c.len() as f64).sqrt()
    };
    let loud: Vec<bool> = left.chunks(win).map(|c| c.len() == win && rms(c) > 300.0).collect();
    // Longest run of loud windows.
    let (mut best, mut cur_start, mut k) = ((0, 0), 0, 0);
    while k <= loud.len() {
        if k == loud.len() || !loud[k] {
            if k - cur_start > best.1 - best.0 {
                best = (cur_start, k);
            }
            cur_start = k + 1;
        }
        k += 1;
    }
    let dur_ms = (best.1 - best.0) as f64 * 10.0;
    if dur_ms < min_ms {
        return Err(format!("longest tone lasts {dur_ms:.0} ms, want at least {min_ms:.0} ms"));
    }
    // Skip 50 ms at both ends (envelope, start-up).
    let x = &left[(best.0 + 5) * win..(best.1 - 5) * win];
    let mean = x.iter().sum::<f64>() / x.len() as f64;
    let crossings = x.windows(2).filter(|p| (p[0] < mean) != (p[1] < mean)).count();
    let f = crossings as f64 / 2.0 / (x.len() as f64 / rate);
    if (f - freq).abs() > freq * 0.01 {
        return Err(format!("tone measured at {f:.1} Hz, want {freq} Hz"));
    }
    let levels: Vec<f64> = x.chunks(win).filter(|c| c.len() == win).map(rms).collect();
    let avg = levels.iter().sum::<f64>() / levels.len() as f64;
    if let Some((i, l)) = levels.iter().enumerate().find(|(_, l)| (**l - avg).abs() > avg * 0.1) {
        return Err(format!("tone level {l:.0} RMS at {} ms into the tone, average {avg:.0}: dropout or glitch", (i + 5) * 10));
    }
    Ok(format!("{f:.1} Hz for {dur_ms:.0} ms, level {avg:.0} RMS steady"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, frames: &[i16]) {
        let mut d = Vec::new();
        d.extend_from_slice(b"RIFF");
        d.extend_from_slice(&(36 + frames.len() as u32 * 2).to_le_bytes());
        d.extend_from_slice(b"WAVEfmt ");
        d.extend_from_slice(&16u32.to_le_bytes());
        d.extend_from_slice(&[1, 0, 2, 0]);
        d.extend_from_slice(&48000u32.to_le_bytes());
        d.extend_from_slice(&(48000u32 * 4).to_le_bytes());
        d.extend_from_slice(&[4, 0, 16, 0]);
        d.extend_from_slice(b"data");
        d.extend_from_slice(&(frames.len() as u32 * 2).to_le_bytes());
        for s in frames {
            d.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, d).unwrap();
    }

    fn sequence() -> Vec<i16> {
        let mut v = vec![0i16; 2 * 4800];
        for (f, n, amp) in [(1000u32, 72000, 16384), (0, 9600, 0), (2000, 48000, 16384), (0, 14400, 0), (1000, 24000, 11000)] {
            let mut s = hda::tone::Sine::new(f.max(1), 48000, amp);
            for _ in 0..n {
                let x = if f == 0 { 0 } else { s.next_sample() };
                v.push(x);
                v.push(x);
            }
        }
        v.extend(std::iter::repeat_n(0, 2 * 4800));
        v
    }

    /// The analysis accepts the right recording and catches the faults it is for.
    #[test]
    fn tone_check_accepts_good_and_catches_faults() {
        let p = std::env::temp_dir().join(format!("xtask-wav-{}.wav", std::process::id()));
        let good = sequence();
        write_wav(&p, &good);
        let ok = check_tone_sequence(&p);
        assert!(ok.is_ok(), "{ok:?}");
        // One dropped stereo frame in the middle of the first tone: a click.
        let mut bad = good.clone();
        bad.drain(2 * 40000..2 * 40001);
        write_wav(&p, &bad);
        assert!(check_tone_sequence(&p).unwrap_err().starts_with("click"), "dropped sample");
        // 20 ms of silence inside the second tone: three segments.
        let mut bad = good.clone();
        let at = 2 * (4800 + 72000 + 9600 + 20000);
        bad[at..at + 2 * 960].fill(0);
        write_wav(&p, &bad);
        assert!(check_tone_sequence(&p).unwrap_err().contains("tone segments"), "dropout");
        // Stale data repeated in the gap instead of silence.
        let mut bad = good.clone();
        let gap = 2 * (4800 + 72000);
        let src: Vec<i16> = bad[gap - 2 * 4800..gap].to_vec();
        bad[gap..gap + 2 * 4800].copy_from_slice(&src);
        write_wav(&p, &bad);
        assert!(check_tone_sequence(&p).is_err(), "stale gap");
        // The muted tone was heard: a fourth segment.
        let mut bad = good.clone();
        let mut s = hda::tone::Sine::new(1000, 48000, 16384);
        bad.extend(std::iter::repeat_n(0, 2 * 4800));
        for _ in 0..14400 {
            let x = s.next_sample();
            bad.extend([x, x]);
        }
        bad.extend(std::iter::repeat_n(0, 2 * 4800));
        write_wav(&p, &bad);
        assert!(check_tone_sequence(&p).unwrap_err().contains("tone segments"), "mute ignored");
        // The volume change was ignored: the third tone at full level.
        let mut bad = good.clone();
        let third = 2 * (4800 + 72000 + 9600 + 48000 + 14400);
        let mut s = hda::tone::Sine::new(1000, 48000, 16384);
        for i in 0..24000 {
            let x = s.next_sample();
            bad[third + 2 * i] = x;
            bad[third + 2 * i + 1] = x;
        }
        write_wav(&p, &bad);
        assert!(check_tone_sequence(&p).unwrap_err().contains("50 % volume"), "volume ignored");
        std::fs::remove_file(&p).unwrap();
    }
}
