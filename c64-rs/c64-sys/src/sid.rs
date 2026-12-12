//! The SID, the chip that makes the sound: three voices, a filter, one volume.
//!
//! # A note
//!
//! ```ignore
//! const A: u16 = sid::frequency(440, PAL_HZ); // the tone "A", 440 Hz
//!
//! sid::set_volume(15);                              // 0 (silent) to 15
//! sid::set_envelope(Voice::V1, 0, 9, 4, 8);         // how it starts and fades
//! sid::start_note(Voice::V1, A, sid::VoiceControl::SAWTOOTH);
//! vic::wait_frames(20);
//! sid::end_note(Voice::V1, sid::VoiceControl::SAWTOOTH);
//! ```
//!
//! The example `melody` plays a tune.
//!
//! # The words
//!
//! - A **voice** plays one tone at a time; three voices make a chord, or melody,
//!   bass and drums.
//! - The **waveform** is the character of the tone: `TRIANGLE` soft like a flute,
//!   `SAWTOOTH` bright like a trumpet, `PULSE` hollow (set its width, see
//!   [`set_pulse_width`]), `NOISE` for drums, wind and explosions.
//! - The **envelope** is how the loudness changes: **attack** (time to full
//!   volume), **decay** (time to fall to the **sustain** level, held as long as the
//!   note lasts), **release** (time to fade out after [`end_note`]).
//!
//! # No sound?
//!
//! Four things have to be set: the volume ([`set_volume`]), an envelope that isn't
//! all 0, a frequency and a waveform (`PULSE` also needs a width).
//!
//! # For experts
//!
//! MOS 6581 and 8580, `$D400`–`$D41C`. The registers $D400–$D418 are
//! **write-only**: reading them gives the last value on the SID's data bus. Keep
//! your own copy if you need to know what you wrote. $D419–$D41C are read-only.
//! [`start_note`] writes the frequency, then the waveform without and with `GATE`:
//! a note that is still held starts again.

use bitflags::bitflags;

use crate::reg::{Index, RO, WO, WOArray};

/// One of the three voices. They sound alike; only voice 3's output can also be
/// read back ([`OSC3`], [`ENV3`]).
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Voice {
    /// Voice 1.
    V1 = 0,
    /// Voice 2.
    V2 = 1,
    /// Voice 3.
    V3 = 2,
}

impl Voice {
    /// All voices, 1 to 3.
    ///
    /// ```ignore
    /// for v in Voice::ALL {
    ///     sid::set_envelope(v, 0, 9, 4, 8);
    /// }
    /// ```
    pub const ALL: [Voice; 3] = [Voice::V1, Voice::V2, Voice::V3];
}

impl Index for Voice {
    #[inline(always)]
    fn index(self) -> u8 {
        self as u8
    }
}

bitflags! {
    /// A voice's waveform and switches ([`VOICE_CONTROL`]).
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
        /// Waveform: soft, like a flute.
        const TRIANGLE = 1 << 4;
        /// Waveform: bright, like a trumpet.
        const SAWTOOTH = 1 << 5;
        /// Waveform: hollow; needs [`set_pulse_width`], else it is silent.
        const PULSE = 1 << 6;
        /// Waveform: noise, for drums and explosions.
        const NOISE = 1 << 7;
    }

    /// Which voices go through the filter ($D417 bits 0–3).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FilterRoute: u8 {
        /// Voice 1.
        const V1 = 1 << 0;
        /// Voice 2.
        const V2 = 1 << 1;
        /// Voice 3.
        const V3 = 1 << 2;
        /// The external audio input (EXT IN on the audio/video port).
        const EXT = 1 << 3;
    }

    /// Filter mode ($D418 bits 4–7; the volume is bits 0–3).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FilterMode: u8 {
        /// Lets low tones through: dull, warm.
        const LOW_PASS = 1 << 4;
        /// Lets only tones near the cutoff through: thin, like a telephone.
        const BAND_PASS = 1 << 5;
        /// Lets high tones through: sharp.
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

/// The number the SID needs for a tone of `hz` Hertz, on a C64 with this clock
/// ([`PAL_HZ`](crate::cpu::PAL_HZ) or [`NTSC_HZ`](crate::cpu::NTSC_HZ)).
///
/// Use it in a `const`: the compiler then does the calculation, which would take
/// the C64 thousands of cycles. The NTSC clock is 4 % faster; a number made for PAL
/// sounds a little more than half a semitone too high there.
///
/// Panics (in a `const`: doesn't compile) above the highest tone, 3848 Hz on PAL.
///
/// ```ignore
/// const C: u16 = sid::frequency(262, PAL_HZ);
/// const E: u16 = sid::frequency(330, PAL_HZ);
/// const G: u16 = sid::frequency(392, PAL_HZ);
/// ```
pub const fn frequency(hz: u16, clock: u32) -> u16 {
    let n = (hz as u64 * 16_777_216 + clock as u64 / 2) / clock as u64;
    assert!(n <= 0xFFFF, "sid::frequency: the SID can't play a tone that high (3848 Hz is the limit on PAL)");
    n as u16
}

/// Starts a note: frequency (see [`frequency`]) and waveform. It sounds until
/// [`end_note`]. Set the volume and the voice's envelope once before.
///
/// ```ignore
/// const A: u16 = sid::frequency(440, PAL_HZ);
/// sid::start_note(Voice::V1, A, sid::VoiceControl::TRIANGLE);
/// ```
#[inline]
pub fn start_note(v: Voice, freq: u16, waveform: VoiceControl) {
    set_freq(v, freq);
    let c = VOICE_CONTROL.get(v);
    c.write(waveform - VoiceControl::GATE);
    c.write(waveform | VoiceControl::GATE);
}

/// Ends a note: it fades out with the envelope's release time. `waveform` is the
/// one it was started with (with another one the sound changes while it fades).
///
/// ```ignore
/// sid::end_note(Voice::V1, sid::VoiceControl::TRIANGLE);
/// ```
#[inline]
pub fn end_note(v: Voice, waveform: VoiceControl) {
    VOICE_CONTROL.get(v).write(waveform - VoiceControl::GATE);
}

/// Sets the volume of everything, 0 (silent) to 15, and switches the filter off.
/// Of higher numbers only the lower 4 bits count. With a filter, use
/// [`set_mode_volume`].
///
/// ```ignore
/// sid::set_volume(15);
/// ```
#[inline]
pub fn set_volume(volume: u8) {
    set_mode_volume(FilterMode::empty(), volume);
}

/// Sets a voice's frequency: changes the tone while it sounds. `freq` is the
/// SID's number, not Hertz: [`frequency`] calculates it.
///
/// ```ignore
/// for f in (2000..8000).step_by(100) {
///     sid::set_freq(Voice::V1, f); // a rising siren
///     vic::wait_frames(1);
/// }
/// ```
#[inline]
pub fn set_freq(v: Voice, freq: u16) {
    VOICE_FREQ_LO.get(v).write(freq as u8);
    VOICE_FREQ_HI.get(v).write((freq >> 8) as u8);
}

/// Sets the width of the `PULSE` waveform, 1 to 4095. 2048 is a square wave, full
/// and hollow; small or large numbers sound thin. With 0 there is no sound. Of
/// numbers above 4095 only the lower 12 bits count.
///
/// ```ignore
/// sid::set_pulse_width(Voice::V1, 2048);
/// ```
#[inline]
pub fn set_pulse_width(v: Voice, width: u16) {
    VOICE_PW_LO.get(v).write(width as u8);
    VOICE_PW_HI.get(v).write((width >> 8) as u8 & 0x0F);
}

/// Sets a voice's envelope, four numbers from 0 to 15 (of higher ones only the
/// lower 4 bits count):
///
/// - `attack`: time to full loudness, 2 ms (0) to 8 s (15);
/// - `decay`: time to fall to the sustain level, 6 ms to 24 s;
/// - `sustain`: the loudness while the note is held, 0 (silent) to 15 (full);
/// - `release`: time to fade out after [`end_note`], 6 ms to 24 s.
///
/// ```ignore
/// sid::set_envelope(Voice::V1, 0, 9, 0, 0);  // plucked, like a guitar
/// sid::set_envelope(Voice::V2, 8, 0, 15, 9); // swelling, like an organ
/// ```
#[inline]
pub fn set_envelope(v: Voice, attack: u8, decay: u8, sustain: u8, release: u8) {
    VOICE_AD.get(v).write(((attack & 0x0F) << 4) | (decay & 0x0F));
    VOICE_SR.get(v).write(((sustain & 0x0F) << 4) | (release & 0x0F));
}

/// Sets the filter's cutoff, the tone where it begins to work: 0 (low) to 2047
/// (high). The exact tone differs from one SID to the next. Of higher numbers
/// only the lower 11 bits count.
///
/// ```ignore
/// sid::set_cutoff(1024);
/// ```
#[inline]
pub fn set_cutoff(cutoff: u16) {
    CUTOFF_LO.write(cutoff as u8 & 7);
    CUTOFF_HI.write((cutoff >> 3) as u8);
}

/// Sets which voices go through the filter, and its resonance: how much it
/// stresses the tones at the cutoff, 0 to 15.
///
/// ```ignore
/// sid::set_resonance(8, sid::FilterRoute::V1);
/// ```
#[inline]
pub fn set_resonance(resonance: u8, route: FilterRoute) {
    RESONANCE_ROUTE.write(((resonance & 0x0F) << 4) | (route.bits() & 0x0F));
}

/// Sets the kind of filter and the volume (0–15); they share a register. Without
/// a filter, [`set_volume`] is simpler.
///
/// ```ignore
/// sid::set_mode_volume(sid::FilterMode::LOW_PASS, 15);
/// ```
#[inline]
pub fn set_mode_volume(mode: FilterMode, volume: u8) {
    MODE_VOLUME.write((mode.bits() & 0xF0) | (volume & 0x0F));
}

/// Silence: sets everything in the SID to 0, also the volume and the envelopes.
///
/// ```ignore
/// sid::clear();
/// ```
#[inline(never)]
pub fn clear() {
    for a in 0xD400u16..=0xD418 {
        // SAFETY: the SID's write-only registers.
        unsafe { WO::<u8>::at(a) }.write(0);
    }
}
