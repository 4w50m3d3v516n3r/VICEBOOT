//! Sound output (Phase 6, ADR 0015): Intel HD Audio, 16-bit stereo PCM.
//!
//! The DMA engine plays a 32 KiB cyclic buffer forever. Positions are kept
//! as absolute byte counts (`play`: where the DMA is, `write`: where queued
//! data ends), extended over buffer wraps by polling LPIB every millisecond
//! (the 1 kHz timer tick; one wrap takes 170 ms at 48 kHz).
//!
//! - **Latency limit**: `write` accepts data only up to `max_latency` ahead
//!   of `play` (40 ms by default, SPEC).
//! - **Underruns**: every byte of the ring that isn't queued audio is zero:
//!   what the DMA has played is zeroed right behind it (the buffer starts
//!   zeroed). So when the producer falls behind, the controller plays silence,
//!   however far ahead it fetches, never stale data (which repeats as a buzz).
//!   New data then restarts just past the DMA's FIFO, and the underrun is counted.

pub mod hda;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use spin::{Mutex, Once};

use crate::kprintln;

static CONTROLLERS: Once<Vec<hda::Controller>> = Once::new();
static OUT: Mutex<Option<Output>> = Mutex::new(None);
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);

struct Output {
    ctrl: usize,
    stream: hda::Stream,
    /// Absolute byte positions (see module docs).
    write: u64,
    /// `play` at the last update: [prev_play, play) has been played since.
    prev_play: u64,
    last_pos: usize,
    wraps: u64,
    started: bool,
    in_underrun: bool,
    stats: Stats,
    max_latency: u64,
    /// Bytes the DMA engine may already have fetched beyond LPIB, plus 1 ms.
    lead: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub rate: u32,
    /// Frames accepted by `write`.
    pub frames_written: u64,
    /// Frames the DMA engine has played (from the position counter).
    pub frames_played: u64,
    pub underruns: u64,
    /// The most audio ever queued ahead of the DMA, in frames.
    pub max_queued_frames: u64,
    pub max_latency_frames: u64,
}

const FRAME: u64 = 4; // 16-bit stereo

impl Output {
    fn play(&mut self) -> u64 {
        let pos = self.stream.position();
        if pos < self.last_pos {
            self.wraps += hda::RING_BYTES as u64;
        }
        self.last_pos = pos;
        self.wraps + pos as u64
    }

    fn zero(&mut self, from: u64, to: u64) {
        let ring = hda::RING_BYTES as u64;
        let mut p = from;
        while p < to {
            let off = (p % ring) as usize;
            let n = ((to - p) as usize).min(hda::RING_BYTES - off);
            // SAFETY: [off, off+n) lies inside the ring buffer.
            unsafe { core::ptr::write_bytes(self.stream.ring.virt().add(off), 0, n) };
            p += n as u64;
        }
    }

    fn update(&mut self) -> u64 {
        let play = self.play();
        self.stats.frames_played = play / FRAME;
        // Played audio becomes silence (the part beyond `write` already is).
        let end = play.min(self.write);
        if self.prev_play < end {
            let from = self.prev_play.max(end.saturating_sub(hda::RING_BYTES as u64));
            self.zero(from, end);
        }
        self.prev_play = play;
        let safe = (play + self.lead).next_multiple_of(FRAME);
        if self.write < safe {
            if self.started && !self.in_underrun {
                self.stats.underruns += 1;
            }
            self.in_underrun = true;
            self.write = safe;
        }
        play
    }

    fn push(&mut self, frames: &[i16]) -> usize {
        let play = self.update();
        let room = (play + self.max_latency).saturating_sub(self.write) / FRAME;
        let n = (frames.len() / 2).min(room as usize);
        if n == 0 {
            return 0;
        }
        let bytes = n * FRAME as usize;
        let src = frames.as_ptr() as *const u8;
        let ring = hda::RING_BYTES;
        let mut done = 0;
        while done < bytes {
            let off = ((self.write + done as u64) % ring as u64) as usize;
            let k = (bytes - done).min(ring - off);
            // SAFETY: k bytes from `frames` (which has `bytes` bytes) into the ring.
            unsafe { core::ptr::copy_nonoverlapping(src.add(done), self.stream.ring.virt().add(off), k) };
            done += k;
        }
        self.write += bytes as u64;
        self.started = true;
        self.in_underrun = false;
        self.stats.frames_written += n as u64;
        let queued = (self.write - play) / FRAME;
        self.stats.max_queued_frames = self.stats.max_queued_frames.max(queued);
        n
    }
}

/// Finds the controllers and codecs and starts the output stream at 48 kHz
/// (silent until something is written).
pub fn init() {
    let ctrls = CONTROLLERS.call_once(hda::find_controllers);
    let Some(i) = ctrls.iter().position(|c| c.plans.iter().any(|p| !p.paths.is_empty())) else {
        *PROBLEM.lock() = Some(if ctrls.is_empty() { "no HD Audio controller".into() } else { "no codec with an analog output".into() });
        return;
    };
    match ctrls[i].start_output(48000) {
        Ok(stream) => {
            let rate = stream.rate as u64;
            let lead = (stream.fifo_bytes as u64 + rate * FRAME / 1000).next_multiple_of(FRAME);
            *OUT.lock() = Some(Output {
                ctrl: i,
                write: 0,
                prev_play: 0,
                last_pos: 0,
                wraps: 0,
                started: false,
                in_underrun: false,
                stats: Stats { rate: stream.rate, max_latency_frames: rate * 40 / 1000, ..Default::default() },
                max_latency: rate * FRAME * 40 / 1000,
                lead,
                stream,
            });
        }
        Err(e) => *PROBLEM.lock() = Some(format!("hda{i}: output stream: {e}")),
    }
}

/// Every millisecond (boot CPU timer tick): track the DMA position, keep
/// silence ahead of it.
pub fn poll() {
    if let Some(mut g) = OUT.try_lock()
        && let Some(o) = g.as_mut()
    {
        o.update();
    }
}

/// Queues interleaved stereo frames (L, R, L, R, ...). Returns how many frames
/// were taken: never more than fit under the latency limit.
pub fn write(frames: &[i16]) -> usize {
    OUT.lock().as_mut().map_or(0, |o| o.push(frames))
}

/// Frames queued ahead of the DMA engine right now.
pub fn queued_frames() -> u64 {
    OUT.lock().as_mut().map_or(0, |o| {
        let play = o.update();
        o.write.saturating_sub(play) / FRAME
    })
}

pub fn stats() -> Option<Stats> {
    OUT.lock().as_mut().map(|o| {
        o.update();
        o.stats
    })
}

/// Sets the latency limit (ms of audio queued ahead at most).
pub fn set_max_latency_ms(ms: u32) {
    if let Some(o) = OUT.lock().as_mut() {
        o.max_latency = o.stats.rate as u64 * FRAME * ms as u64 / 1000;
        o.stats.max_latency_frames = o.stats.rate as u64 * ms as u64 / 1000;
    }
}

pub fn controllers() -> &'static [hda::Controller] {
    CONTROLLERS.get().map_or(&[], |v| v.as_slice())
}

pub fn active() -> bool {
    OUT.lock().is_some()
}

fn device_name(d: ::hda::Device) -> &'static str {
    match d {
        ::hda::Device::LineOut => "line-out",
        ::hda::Device::Speaker => "speaker",
        ::hda::Device::HeadphoneOut => "headphones",
        _ => "other",
    }
}

pub fn report() {
    for (n, c) in controllers().iter().enumerate() {
        kprintln!(
            "audio.hda{n}: {} version {}.{}, {} out / {} in streams, {} codec(s)",
            c.pci,
            c.version.0,
            c.version.1,
            c.out_streams,
            c.in_streams,
            c.codecs.len()
        );
        for (codec, plan) in c.codecs.iter().zip(&c.plans) {
            kprintln!("audio.codec: hda{n} address {} vendor {:08x}, AFG {:#x}, {} widgets", codec.addr, codec.vendor, codec.afg, codec.widgets.len());
            for p in &plan.paths {
                let hops: Vec<String> = p.hops.iter().map(|(nid, _)| format!("{nid:#04x}")).collect();
                kprintln!("audio.path: pin {:#04x} {} -> {} (DAC {:#04x})", p.pin, device_name(p.device), hops.join(" -> "), p.dac());
            }
            for (pin, why) in &plan.skipped {
                kprintln!("audio.skip: pin {pin:#04x}: {why}");
            }
        }
    }
    let problem = PROBLEM.lock().clone();
    match (OUT.lock().as_ref(), problem) {
        (Some(o), _) => kprintln!(
            "audio.out: hda{} {} Hz 16-bit stereo, ring {} KiB, FIFO {} B, latency limit {} ms",
            o.ctrl,
            o.stats.rate,
            hda::RING_BYTES / 1024,
            o.stream.fifo_bytes,
            o.max_latency * 1000 / (o.stats.rate as u64 * FRAME)
        ),
        (None, Some(p)) => kprintln!("audio.out: none ({p})"),
        (None, None) => kprintln!("audio.out: none (not initialised)"),
    }
}
