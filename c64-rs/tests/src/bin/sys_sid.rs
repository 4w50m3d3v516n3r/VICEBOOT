//! c64-sys: SID registers and helpers (sid.rs). The write-only registers
//! are checked through VICE's SID write dump (the runner compares the
//! `expect-sid:` lines); voice 3 through OSC3 and ENV3.
#![no_std]
#![no_main]

use c64_sys::sid::*;
use c64_test::{expect_sid_writes, log, wait_frames};

fn voices() {
    assert_eq!(Voice::ALL.len(), 3);
    let regs = [
        (VOICE_FREQ_LO, 0xD400u16),
        (VOICE_FREQ_HI, 0xD401),
        (VOICE_PW_LO, 0xD402),
        (VOICE_PW_HI, 0xD403),
        (VOICE_AD, 0xD405),
        (VOICE_SR, 0xD406),
    ];
    for (n, v) in Voice::ALL.iter().enumerate() {
        for (r, base) in regs {
            assert_eq!(r.get(*v).addr(), base + 7 * n as u16);
        }
        assert_eq!(VOICE_CONTROL.get(*v).addr(), 0xD404 + 7 * n as u16);
    }
    assert_eq!(
        [CUTOFF_LO.addr(), CUTOFF_HI.addr(), RESONANCE_ROUTE.addr(), MODE_VOLUME.addr(), POTX.addr(), POTY.addr(), OSC3.addr(), ENV3.addr()],
        [0xD415, 0xD416, 0xD417, 0xD418, 0xD419, 0xD41A, 0xD41B, 0xD41C]
    );
}

fn helpers_write_the_registers() {
    expect_sid_writes(&[(7, 0x34), (8, 0x12)]);
    set_freq(Voice::V2, 0x1234);
    expect_sid_writes(&[(2, 0xBC), (3, 0x0A)]);
    set_pulse_width(Voice::V1, 0xFABC); // only 12 bits
    expect_sid_writes(&[(19, 0x12), (20, 0x34)]);
    set_envelope(Voice::V3, 1, 2, 3, 4);
    expect_sid_writes(&[(21, 0x05), (22, 0xB4)]);
    set_cutoff(0x5A5);
    expect_sid_writes(&[(23, 0x89)]);
    set_resonance(8, FilterRoute::V1 | FilterRoute::EXT);
    expect_sid_writes(&[(24, 0x9F)]);
    set_mode_volume(FilterMode::LOW_PASS | FilterMode::VOICE3_OFF, 15);
    expect_sid_writes(&[(24, 0x6A)]);
    set_mode_volume(FilterMode::BAND_PASS | FilterMode::HIGH_PASS, 0x1A); // volume: 4 bits
}

fn notes() {
    // 440 Hz: 440 * 2^24 / 985248 = 7492.51 (PAL), 7217.9 (NTSC).
    const A4: u16 = frequency(440, c64_sys::cpu::PAL_HZ);
    assert_eq!(A4, 7493);
    assert_eq!(frequency(440, c64_sys::cpu::NTSC_HZ), 7218);
    assert_eq!(frequency(0, c64_sys::cpu::PAL_HZ), 0);
    assert_eq!(frequency(3848, c64_sys::cpu::PAL_HZ), 65525);
    expect_sid_writes(&[(24, 0x0F)]);
    set_volume(15);
    // Gate off, then on: a note that still sounds starts again.
    expect_sid_writes(&[(7, 0x42), (8, 0x1D), (11, 0x20), (11, 0x21)]);
    start_note(Voice::V2, 0x1D42, VoiceControl::SAWTOOTH);
    expect_sid_writes(&[(11, 0x20)]);
    end_note(Voice::V2, VoiceControl::SAWTOOTH);
    // GATE in the waveform makes no difference.
    expect_sid_writes(&[(0, 1), (1, 0), (4, 0x10), (4, 0x11)]);
    start_note(Voice::V1, 1, VoiceControl::TRIANGLE | VoiceControl::GATE);
    expect_sid_writes(&[(4, 0x10)]);
    end_note(Voice::V1, VoiceControl::TRIANGLE | VoiceControl::GATE);
}

fn registers_write_directly() {
    expect_sid_writes(&[(11, 0x41), (12, 0x0F), (13, 0xF0), (14, 1), (15, 2), (16, 3), (17, 4), (21, 7), (22, 0xFF), (23, 0xF7), (24, 0x0F)]);
    VOICE_CONTROL.get(Voice::V2).write(VoiceControl::GATE | VoiceControl::PULSE);
    VOICE_AD.get(Voice::V2).write(0x0F);
    VOICE_SR.get(Voice::V2).write(0xF0);
    VOICE_FREQ_LO.get(Voice::V3).write(1);
    VOICE_FREQ_HI.get(Voice::V3).write(2);
    VOICE_PW_LO.get(Voice::V3).write(3);
    VOICE_PW_HI.get(Voice::V3).write(4);
    CUTOFF_LO.write(7);
    CUTOFF_HI.write(0xFF);
    RESONANCE_ROUTE.write(0xF7);
    MODE_VOLUME.write(0x0F);
}

fn clear_writes_all_25() {
    let mut all = [(0u8, 0u8); 25];
    for (i, w) in all.iter_mut().enumerate() {
        *w = (i as u8, 0);
    }
    expect_sid_writes(&all);
    clear();
}

/// Voice 3 with `ctrl` and `freq`; OSC3 read `n` times.
fn osc3_samples(freq: u16, ctrl: VoiceControl) -> [u8; 32] {
    set_freq(Voice::V3, freq);
    VOICE_CONTROL.get(Voice::V3).write(ctrl);
    let mut s = [0u8; 32];
    for x in s.iter_mut() {
        *x = OSC3.read();
    }
    s
}

fn distinct(s: &[u8]) -> usize {
    let mut seen = [false; 256];
    s.iter().filter(|&&x| !core::mem::replace(&mut seen[x as usize], true)).count()
}

fn osc3_waveforms() {
    clear();
    // TEST holds the oscillator at 0: sawtooth output 0.
    let s = osc3_samples(0x1000, VoiceControl::TEST | VoiceControl::SAWTOOTH);
    assert!(s.iter().all(|&x| x == 0), "sawtooth under TEST: {:?}", s);
    // Frequency 0: the oscillator stays where TEST left it.
    let s = osc3_samples(0, VoiceControl::SAWTOOTH);
    assert!(s.iter().all(|&x| x == 0), "sawtooth at frequency 0: {:?}", s);
    // Running: the sawtooth rises.
    let s = osc3_samples(0x1000, VoiceControl::SAWTOOTH);
    assert!(distinct(&s) > 8, "sawtooth not moving: {:?}", s);
    log!("sawtooth at $1000: {:?}\n", &s[..8]);
    // Pulse: oscillator 0, width 0 -> high; width $800 -> low.
    VOICE_CONTROL.get(Voice::V3).write(VoiceControl::TEST);
    set_pulse_width(Voice::V3, 0);
    assert!(osc3_samples(0, VoiceControl::PULSE).iter().all(|&x| x == 0xFF));
    set_pulse_width(Voice::V3, 0x800);
    assert!(osc3_samples(0, VoiceControl::PULSE).iter().all(|&x| x == 0x00));
    // Noise: random bytes. At the highest frequency, a new one every 16 cycles.
    VOICE_CONTROL.get(Voice::V3).write(VoiceControl::empty());
    let s = osc3_samples(0xFFFF, VoiceControl::NOISE);
    assert!(distinct(&s) > 8, "noise not random: {:?}", s);
    clear();
}

fn env3_envelope() {
    clear();
    // Voice 3 off the output: OSC3/ENV3 still work (and nothing is heard).
    set_mode_volume(FilterMode::VOICE3_OFF, 0);
    set_freq(Voice::V3, 0x1000);
    set_envelope(Voice::V3, 0, 0, 15, 0);
    assert_eq!(ENV3.read(), 0);
    VOICE_CONTROL.get(Voice::V3).write(VoiceControl::GATE | VoiceControl::TRIANGLE);
    wait_frames(3); // attack 0 = 2 ms
    assert_eq!(ENV3.read(), 0xFF);
    VOICE_CONTROL.get(Voice::V3).write(VoiceControl::TRIANGLE); // release, 6 ms
    wait_frames(3);
    assert_eq!(ENV3.read(), 0);
    // Sustain 8: attack to $FF, decay (6 ms) to $88.
    set_envelope(Voice::V3, 0, 0, 8, 0);
    VOICE_CONTROL.get(Voice::V3).write(VoiceControl::GATE | VoiceControl::TRIANGLE);
    wait_frames(3);
    assert_eq!(ENV3.read(), 0x88);
    clear();
}

fn paddles() {
    // Nothing on the control ports: both POT inputs read $FF.
    wait_frames(1);
    assert_eq!(POTX.read(), 0xFF);
    assert_eq!(POTY.read(), 0xFF);
}

c64_test::tests!(voices, helpers_write_the_registers, notes, registers_write_directly, clear_writes_all_25, osc3_waveforms, env3_envelope, paddles);
