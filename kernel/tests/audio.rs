//! Sound tests (Phase 6). QEMU runs this with `intel-hda` + `hda-output`
//! writing what the guest plays into a WAV file; xtask then checks the tones
//! (frequency, length, no clicks or dropouts, the gap). VirtualBox runs it
//! with its HDA (STAC9221) and a null backend: discovery and the DMA rate.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use hda::tone::Sine;
use kernel::{audio, kprintln, time};

kernel::test_entry!(test_main);

const AMPLITUDE: i16 = 16384;

fn coarse() -> bool {
    kernel::cpu::timers_are_coarse()
}

#[test_case]
fn controller_codec_and_paths_found() {
    let c = audio::controllers();
    assert!(!c.is_empty(), "no HD Audio controller");
    let paths: usize = c.iter().flat_map(|c| c.plans.iter()).map(|p| p.paths.len()).sum();
    assert!(paths > 0, "no output path planned");
    assert!(audio::active(), "output stream not running");
    for c in c {
        assert_eq!(*c.verb_timeouts.lock(), 0, "verbs without a response");
    }
}

#[test_case]
fn dma_plays_at_48_khz() {
    let s0 = audio::stats().unwrap();
    assert_eq!(s0.rate, 48000);
    // Emulated controllers move the position in bursts (QEMU: up to ~8 % fast
    // over a second, then behind again; measured in 100 ms steps, 2026-12-01),
    // so they get 5 % over 2 s. Their long-term rate is checked exactly in the
    // recording (xtask). Real hardware (no hypervisor) must be within 1 %.
    let s0 = audio::stats().unwrap();
    let t0 = time::now_ns();
    while time::now_ns() - t0 < 2_000_000_000 {
        kernel::cpu::idle();
    }
    let s1 = audio::stats().unwrap();
    let dt = time::now_ns() - t0;
    let frames = s1.frames_played - s0.frames_played;
    let rate = frames * 1_000_000_000 / dt;
    kprintln!("audio: DMA position advanced {frames} frames in {} us = {rate} Hz", dt / 1000);
    let emulated = kernel::cpu::hypervisor_name() != "none";
    let tol = if emulated || coarse() { 2400 } else { 480 };
    assert!(rate.abs_diff(48000) <= tol, "DMA runs at {rate} Hz");
}

/// Writes `ms` of a sine (or nothing, if `freq` is 0) as fast as the latency
/// limit lets it in. Returns frames written.
fn play(freq: u32, ms: u64) -> u64 {
    let mut sine = Sine::new(freq.max(1), 48000, AMPLITUDE);
    let total = 48 * ms;
    let mut done = 0u64;
    let mut buf = [0i16; 512];
    let mut pending = 0usize; // frames in buf not yet accepted
    let mut off = 0usize;
    let end = time::now_ns() + ms * 1_000_000;
    if freq == 0 {
        while time::now_ns() < end {
            kernel::cpu::idle();
        }
        return 0;
    }
    while done < total {
        if pending == 0 {
            let n = (total - done).min(256) as usize;
            sine.fill_stereo(&mut buf[..n * 2]);
            pending = n;
            off = 0;
        }
        let k = audio::write(&buf[off * 2..(off + pending) * 2]);
        if k == 0 {
            kernel::cpu::idle();
            continue;
        }
        off += k;
        pending -= k;
        done += k as u64;
    }
    done
}

fn cpu_ticks() -> alloc::vec::Vec<u64> {
    (0..kernel::percpu::count()).map(|i| kernel::percpu::cpu(i).map_or(0, |c| c.ticks.load(core::sync::atomic::Ordering::Relaxed))).collect()
}

#[test_case]
fn tones_gap_and_underrun_handling() {
    let s0 = audio::stats().unwrap();
    kprintln!("audio: tone sequence: 1000 Hz 1500 ms, gap 200 ms, 2000 Hz 1000 ms, amplitude {AMPLITUDE}");
    let ticks0 = cpu_ticks();
    play(1000, 1500);
    let s1 = audio::stats().unwrap();
    let g1 = kernel::time::now_ns();
    // Let the queue drain and starve: one underrun, played as silence.
    play(0, 200);
    let s2 = audio::stats().unwrap();
    let g2 = kernel::time::now_ns();
    kprintln!(
        "audio: gap: {} us guest time, DMA played {} frames ({} us at {} Hz) in it",
        (g2 - g1) / 1000,
        s2.frames_played - s1.frames_played,
        (s2.frames_played - s1.frames_played) * 1_000_000 / s2.rate as u64,
        s2.rate
    );
    play(2000, 1000);
    let s3 = audio::stats().unwrap();
    play(0, 300);
    let s4 = audio::stats().unwrap();
    let ticks: alloc::vec::Vec<u64> = cpu_ticks().iter().zip(&ticks0).map(|(a, b)| a - b).collect();
    kprintln!("audio: timer ticks during the tone sequence per CPU {ticks:?}");
    kprintln!(
        "audio: written {} frames, underruns {} (tones) {} (gap) {} (end), max queued {} frames (limit {})",
        s4.frames_written - s0.frames_written,
        s1.underruns - s0.underruns + s3.underruns - s2.underruns,
        s2.underruns - s1.underruns,
        s4.underruns - s3.underruns,
        s4.max_queued_frames,
        s4.max_latency_frames
    );
    assert_eq!(s4.frames_written - s0.frames_written, 48 * 2500, "tone frames");
    assert_eq!(s1.underruns, s0.underruns, "underrun while the first tone was fed");
    assert_eq!(s3.underruns, s2.underruns, "underrun while the second tone was fed");
    assert_eq!(s2.underruns - s1.underruns, 1, "the gap must be exactly one underrun");
    assert_eq!(s4.underruns - s3.underruns, 1, "the end must be one underrun");
    assert!(s4.max_queued_frames <= s4.max_latency_frames, "latency limit exceeded");
    assert!(s4.max_latency_frames <= 48 * 40, "latency limit above 40 ms");
    kprintln!("audio: tone sequence done");
}

/// ADR 0023: verbs through CORB/RIRB unless `hda=immediate` forces the
/// Immediate Command interface; position from the DMA position buffer unless
/// `hda=lpib`. Emulators support both, so there the defaults must be taken
/// (a fallback means a bug); real hardware may legitimately fall back.
#[test_case]
fn command_and_position_paths() {
    let c = audio::controllers().iter().find(|c| c.plans.iter().any(|p| !p.paths.is_empty())).unwrap();
    let source = audio::position_source().unwrap();
    kprintln!("audio: verbs via {:?} ({:?}), position from {:?}", c.cmd_path, c.cmd_note, source);
    let emulated = kernel::cpu::hypervisor_name() != "none";
    if kernel::boot::cmdline_has("hda=immediate") {
        assert_eq!(c.cmd_path, audio::hda::CmdPath::Immediate);
    } else if emulated {
        assert_eq!(c.cmd_path, audio::hda::CmdPath::Rings, "fell back: {:?}", c.cmd_note);
    }
    if kernel::boot::cmdline_has("hda=lpib") {
        assert_eq!(source, audio::hda::PositionSource::Lpib);
    } else if emulated {
        assert_eq!(source, audio::hda::PositionSource::Buffer);
    }
}

/// ADR 0023: codec volume and mute. The recording (xtask) must show the
/// 1000 Hz tone at 50 % clearly quieter, and the muted tone not at all.
#[test_case]
fn volume_and_mute() {
    let outs = audio::outputs();
    assert!(!outs.is_empty(), "no outputs to choose from");
    kprintln!("audio: outputs {:?}", outs);
    play(0, 100);
    audio::set_output_settings(50, false, 0).unwrap();
    kprintln!("audio: 1000 Hz 500 ms at 50 % volume");
    play(1000, 500);
    play(0, 100);
    audio::set_output_settings(50, true, 0).unwrap();
    kprintln!("audio: 1000 Hz 300 ms muted");
    play(1000, 300);
    play(0, 100);
    // Output choice: one output, then a key no output has (saved on another
    // PC: plays everywhere), then back to every output at full volume.
    audio::set_output_settings(100, false, outs[0].key).unwrap();
    assert_eq!(audio::settings().only, Some(((outs[0].key >> 8) as u8, outs[0].key as u16 & 0xFF)));
    audio::set_output_settings(100, false, 0x0E7F).unwrap();
    audio::set_output_settings(100, false, 0).unwrap();
    assert_eq!(audio::settings(), hda::OutputSettings::default());
    for c in audio::controllers() {
        assert_eq!(*c.verb_timeouts.lock(), 0, "verbs without a response");
    }
    kprintln!("audio: volume and mute done");
}
