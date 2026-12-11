//! SID (MOS 6581 / 8580) at `$D400`–`$D41C`.
//!
//! Registers $D400–$D418 are **write-only**: reading them gives the last
//! value on the SID's data bus, not the register. Keep your own copy if you
//! need to know what you wrote. $D419–$D41C are read-only.

use bitflags::bitflags;

use crate::reg::{Index, RO, WO, WOArray};

/// One of the three voices.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Voice {
    V1 = 0,
    V2 = 1,
    V3 = 2,
}

impl Voice {
    /// All voices, 1 to 3.
    pub const ALL: [Voice; 3] = [Voice::V1, Voice::V2, Voice::V3];
}

impl Index for Voice {
    #[inline(always)]
    fn index(self) -> u8 {
        self as u8
    }
}

bitflags! {
    /// A voice's control register ($D404, $D40B, $D412).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct VoiceControl: u8 {
        /// Start the envelope (attack, decay, sustain); clearing it starts the release.
        const GATE = 1 << 0;
        /// Hard-sync with the previous voice (voice 1: voice 3).
        const SYNC = 1 << 1;
        /// Ring-modulate the triangle with the previous voice.
        const RING = 1 << 2;
        /// Hold the oscillator at 0 (and the noise generator in reset).
        const TEST = 1 << 3;
        const TRIANGLE = 1 << 4;
        const SAWTOOTH = 1 << 5;
        const PULSE = 1 << 6;
        const NOISE = 1 << 7;
    }

    /// Which voices go through the filter ($D417 bits 0–3).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FilterRoute: u8 {
        const V1 = 1 << 0;
        const V2 = 1 << 1;
        const V3 = 1 << 2;
        /// The external audio input (EXT IN on the audio/video port).
        const EXT = 1 << 3;
    }

    /// Filter mode ($D418 bits 4–7; the volume is bits 0–3).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FilterMode: u8 {
        const LOW_PASS = 1 << 4;
        const BAND_PASS = 1 << 5;
        const HIGH_PASS = 1 << 6;
        /// Voice 3 not in the output (its OSC3/ENV3 still work).
        const VOICE3_OFF = 1 << 7;
    }
}
crate::flags_value!(VoiceControl, FilterRoute, FilterMode);

// SAFETY (all registers below): SID registers at their documented
// addresses; accessing them never touches program memory.

/// Frequency, low byte ($D400, $D407, $D40E); see [`set_freq`].
pub const VOICE_FREQ_LO: WOArray<u8, Voice> = unsafe { WOArray::at(0xD400, 7) };
/// Frequency, high byte ($D401, $D408, $D40F).
pub const VOICE_FREQ_HI: WOArray<u8, Voice> = unsafe { WOArray::at(0xD401, 7) };
/// Pulse width, low byte ($D402, ...); see [`set_pulse_width`].
pub const VOICE_PW_LO: WOArray<u8, Voice> = unsafe { WOArray::at(0xD402, 7) };
/// Pulse width, high nibble ($D403, ...).
pub const VOICE_PW_HI: WOArray<u8, Voice> = unsafe { WOArray::at(0xD403, 7) };
/// Waveform and gate ($D404, $D40B, $D412).
pub const VOICE_CONTROL: WOArray<VoiceControl, Voice> = unsafe { WOArray::at(0xD404, 7) };
/// Attack (high nibble) and decay (low nibble) ($D405, ...).
pub const VOICE_AD: WOArray<u8, Voice> = unsafe { WOArray::at(0xD405, 7) };
/// Sustain level (high nibble) and release (low nibble) ($D406, ...).
pub const VOICE_SR: WOArray<u8, Voice> = unsafe { WOArray::at(0xD406, 7) };
/// Filter cutoff, bits 0–2 ($D415); see [`set_cutoff`].
pub const CUTOFF_LO: WO<u8> = unsafe { WO::at(0xD415) };
/// Filter cutoff, bits 3–10 ($D416).
pub const CUTOFF_HI: WO<u8> = unsafe { WO::at(0xD416) };
/// Resonance (high nibble) and filter routing (low nibble) ($D417); see
/// [`set_resonance`].
pub const RESONANCE_ROUTE: WO<u8> = unsafe { WO::at(0xD417) };
/// Filter mode (high nibble) and volume (low nibble) ($D418); see
/// [`set_mode_volume`].
pub const MODE_VOLUME: WO<u8> = unsafe { WO::at(0xD418) };
/// Paddle X (POT X; joystick port selected by CIA 1 port A bits 6–7).
pub const POTX: RO<u8> = unsafe { RO::at(0xD419) };
/// Paddle Y (POT Y).
pub const POTY: RO<u8> = unsafe { RO::at(0xD41A) };
/// Voice 3's waveform output, upper 8 bits (random numbers with NOISE).
pub const OSC3: RO<u8> = unsafe { RO::at(0xD41B) };
/// Voice 3's envelope level.
pub const ENV3: RO<u8> = unsafe { RO::at(0xD41C) };

/// Sets a voice's 16-bit frequency (Hz × 16777216 / clock; PAL clock
/// 985248 Hz: Hz × 17.03).
///
/// ```ignore
/// c64_sys::sid::set_freq(Voice::V1, 7493); // 440 Hz on PAL
/// ```
#[inline]
pub fn set_freq(v: Voice, freq: u16) {
    VOICE_FREQ_LO.get(v).write(freq as u8);
    VOICE_FREQ_HI.get(v).write((freq >> 8) as u8);
}

/// Sets a voice's 12-bit pulse width (0–4095; 2048 = square wave).
///
/// ```ignore
/// c64_sys::sid::set_pulse_width(Voice::V1, 2048);
/// ```
#[inline]
pub fn set_pulse_width(v: Voice, width: u16) {
    VOICE_PW_LO.get(v).write(width as u8);
    VOICE_PW_HI.get(v).write((width >> 8) as u8 & 0x0F);
}

/// Sets a voice's envelope: attack, decay, release 0–15 (2 ms – 8 s,
/// 6 ms – 24 s, 6 ms – 24 s), sustain level 0–15.
///
/// ```ignore
/// c64_sys::sid::set_envelope(Voice::V1, 0, 9, 0, 0);
/// ```
#[inline]
pub fn set_envelope(v: Voice, attack: u8, decay: u8, sustain: u8, release: u8) {
    VOICE_AD.get(v).write(((attack & 0x0F) << 4) | (decay & 0x0F));
    VOICE_SR.get(v).write(((sustain & 0x0F) << 4) | (release & 0x0F));
}

/// Sets the 11-bit filter cutoff (0–2047).
///
/// ```ignore
/// c64_sys::sid::set_cutoff(1024);
/// ```
#[inline]
pub fn set_cutoff(cutoff: u16) {
    CUTOFF_LO.write(cutoff as u8 & 7);
    CUTOFF_HI.write((cutoff >> 3) as u8);
}

/// Sets the filter resonance (0–15) and which voices go through it.
///
/// ```ignore
/// c64_sys::sid::set_resonance(8, FilterRoute::V1);
/// ```
#[inline]
pub fn set_resonance(resonance: u8, route: FilterRoute) {
    RESONANCE_ROUTE.write(((resonance & 0x0F) << 4) | (route.bits() & 0x0F));
}

/// Sets the filter mode and the master volume (0–15).
///
/// ```ignore
/// c64_sys::sid::set_mode_volume(FilterMode::LOW_PASS, 15);
/// ```
#[inline]
pub fn set_mode_volume(mode: FilterMode, volume: u8) {
    MODE_VOLUME.write((mode.bits() & 0xF0) | (volume & 0x0F));
}

/// Writes 0 to all 25 write-only registers: silence, all voices off.
///
/// ```ignore
/// c64_sys::sid::clear();
/// ```
#[inline(never)]
pub fn clear() {
    for a in 0xD400u16..=0xD418 {
        // SAFETY: the SID's write-only registers.
        unsafe { WO::<u8>::at(a) }.write(0);
    }
}
