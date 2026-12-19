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
//!
//! | Address | Register | What it holds |
//! |---|---|---|
//! | `$D400`–`$D406` | voice 1: [`VOICE_FREQ_LO`], [`VOICE_FREQ_HI`], [`VOICE_PW_LO`], [`VOICE_PW_HI`], [`VOICE_CONTROL`], [`VOICE_AD`], [`VOICE_SR`] | tone, pulse width, waveform, envelope |
//! | `$D407`–`$D40D` | voice 2: the same 7 registers | the same, for voice 2 |
//! | `$D40E`–`$D414` | voice 3: the same 7 registers | the same, for voice 3 |
//! | `$D415`, `$D416` | [`CUTOFF_LO`], [`CUTOFF_HI`] | the filter's cutoff |
//! | `$D417` | [`RESONANCE_ROUTE`] | resonance, which voices are filtered |
//! | `$D418` | [`MODE_VOLUME`] | kind of filter, volume |
//! | `$D419`, `$D41A` | [`POTX`], [`POTY`] | paddles (read-only) |
//! | `$D41B`, `$D41C` | [`OSC3`], [`ENV3`] | voice 3's wave and envelope (read-only) |

use bitflags::bitflags;

use crate::reg::{Index, RO, WO, WOArray};

/// One of the three voices. They sound alike; only voice 3's output can also be
/// read back ([`OSC3`], [`ENV3`]).
///
/// ```ignore
/// sid::set_envelope(Voice::V1, 0, 9, 4, 8); // the melody
/// sid::set_envelope(Voice::V2, 0, 10, 8, 4); // the bass
/// sid::set_envelope(Voice::V3, 0, 4, 0, 0); // the drums
/// ```
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Voice {
    /// Voice 1, registers `$D400`–`$D406`. Its `SYNC` and `RING` use voice 3.
    V1 = 0,
    /// Voice 2, registers `$D407`–`$D40D`. Its `SYNC` and `RING` use voice 1.
    V2 = 1,
    /// Voice 3, registers `$D40E`–`$D414`. Its `SYNC` and `RING` use voice 2. Its output
    /// can be read ([`OSC3`], [`ENV3`]) and switched off ([`FilterMode::VOICE3_OFF`]).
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
    ///
    /// ```ignore
    /// use c64::sid::VoiceControl;
    /// sid::set_volume(15);
    /// sid::set_envelope(Voice::V1, 0, 9, 8, 8);
    /// sid::set_pulse_width(Voice::V1, 2048); // for PULSE
    ///
    /// // The four waveforms, one after the other.
    /// for wave in [VoiceControl::TRIANGLE, VoiceControl::SAWTOOTH, VoiceControl::PULSE, VoiceControl::NOISE] {
    ///     sid::start_note(Voice::V1, 7000, wave);
    ///     vic::wait_frames(25);
    ///     sid::end_note(Voice::V1, wave);
    ///     vic::wait_frames(25);
    /// }
    ///
    /// // Two voices together make new sounds. The second tone comes from voice 3, which stays
    /// // silent itself.
    /// sid::set_freq(Voice::V3, 4300);
    /// sid::start_note(Voice::V1, 7000, VoiceControl::TRIANGLE | VoiceControl::RING); // like a bell
    /// vic::wait_frames(25);
    /// sid::start_note(Voice::V1, 9000, VoiceControl::SAWTOOTH | VoiceControl::SYNC); // sharp, metallic
    /// vic::wait_frames(25);
    ///
    /// // Without the functions: GATE starts the note, and without it the note fades out.
    /// let control = sid::VOICE_CONTROL.get(Voice::V1);
    /// control.write(VoiceControl::TRIANGLE | VoiceControl::GATE);
    /// vic::wait_frames(25);
    /// control.write(VoiceControl::TRIANGLE);
    /// vic::wait_frames(25);
    /// control.write(VoiceControl::TEST); // the voice stands still
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct VoiceControl: u8 {
        /// Bit 0: set, the envelope starts (attack, decay, then sustain as long as it stays
        /// set); cleared, the release starts. [`start_note`] and [`end_note`] switch it.
        const GATE = 1 << 0;
        /// Bit 1: hard-sync with the previous voice (voice 1: voice 3): this voice's wave
        /// starts again with each wave of that one.
        const SYNC = 1 << 1;
        /// Bit 2: ring-modulate the triangle with the previous voice (voice 1: voice 3).
        /// Works with `TRIANGLE`.
        const RING = 1 << 2;
        /// Bit 3: hold the oscillator at 0 (and the noise generator in reset).
        const TEST = 1 << 3;
        /// Bit 4, waveform: soft, like a flute.
        const TRIANGLE = 1 << 4;
        /// Bit 5, waveform: bright, like a trumpet.
        const SAWTOOTH = 1 << 5;
        /// Bit 6, waveform: hollow; needs [`set_pulse_width`], else it is silent.
        const PULSE = 1 << 6;
        /// Bit 7, waveform: noise, for drums and explosions.
        const NOISE = 1 << 7;
    }

    /// Which voices go through the filter ($D417 bits 0–3). The others go past it,
    /// unchanged. [`set_resonance`] sets it, together with the resonance.
    ///
    /// ```ignore
    /// use c64::sid::FilterRoute;
    /// sid::set_resonance(8, FilterRoute::V1 | FilterRoute::V2); // voice 3 sounds as before
    /// sid::set_resonance(8, FilterRoute::V3 | FilterRoute::EXT); // voice 3 and what comes from outside
    /// sid::set_resonance(0, FilterRoute::empty()); // nothing is filtered
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FilterRoute: u8 {
        /// Bit 0: voice 1 through the filter.
        const V1 = 1 << 0;
        /// Bit 1: voice 2 through the filter.
        const V2 = 1 << 1;
        /// Bit 2: voice 3 through the filter.
        const V3 = 1 << 2;
        /// Bit 3: the external audio input (EXT IN on the audio/video port) through the filter.
        const EXT = 1 << 3;
    }

    /// Filter mode ($D418 bits 4–7; the volume is bits 0–3). [`set_mode_volume`] sets both.
    /// The filter only changes the voices that go through it ([`FilterRoute`]); without one
    /// of `LOW_PASS`, `BAND_PASS` and `HIGH_PASS` those voices are silent. `LOW_PASS |
    /// HIGH_PASS` takes away the tones near the cutoff (a "notch").
    ///
    /// ```ignore
    /// use c64::sid::{FilterMode, FilterRoute};
    /// sid::set_resonance(10, FilterRoute::V1);
    /// for mode in [FilterMode::LOW_PASS, FilterMode::BAND_PASS, FilterMode::HIGH_PASS] {
    ///     sid::set_mode_volume(mode, 15);
    ///     // The filter moves through all tones.
    ///     for cutoff in (0..2048).step_by(32) {
    ///         sid::set_cutoff(cutoff);
    ///         vic::wait_frames(1);
    ///     }
    /// }
    /// // Voice 3 is silent, and can make random numbers (see OSC3).
    /// sid::set_mode_volume(FilterMode::LOW_PASS | FilterMode::VOICE3_OFF, 15);
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct FilterMode: u8 {
        /// Bit 4: lets low tones through: dull, warm.
        const LOW_PASS = 1 << 4;
        /// Bit 5: lets only tones near the cutoff through: thin, like a telephone.
        const BAND_PASS = 1 << 5;
        /// Bit 6: lets high tones through: sharp.
        const HIGH_PASS = 1 << 6;
        /// Bit 7: voice 3 not in the output (its [`OSC3`] and [`ENV3`] still work).
        const VOICE3_OFF = 1 << 7;
    }
}
crate::flags_value!(VoiceControl, FilterRoute, FilterMode);

// SAFETY (all registers below): SID registers at their documented
// addresses; accessing them never touches program memory.

/// A voice's frequency, low byte: `$D400`, `$D407`, `$D40E` (write-only).
///
/// The frequency is a 16-bit number, high byte in [`VOICE_FREQ_HI`]. The tone is that
/// number × clock / 16,777,216 Hz: about 0.059 Hz a step on PAL, 0.061 on NTSC.
/// [`frequency`] calculates the number for a tone, [`set_freq`] writes both bytes.
///
/// Write-only: the SID doesn't give back what you wrote, and this register has no
/// `read`. Keep a copy if you need the value.
///
/// ```ignore
/// const TONE: u16 = sid::frequency(440, PAL_HZ);
/// sid::VOICE_FREQ_LO.get(Voice::V1).write(TONE as u8);
/// sid::VOICE_FREQ_HI.get(Voice::V1).write((TONE >> 8) as u8);
/// ```
pub const VOICE_FREQ_LO: WOArray<u8, Voice> = unsafe { WOArray::at(0xD400, 7) };
/// A voice's frequency, high byte: `$D401`, `$D408`, `$D40F` (write-only, like
/// [`VOICE_FREQ_LO`]). One step here is 256 steps of the low byte, about 15 Hz on PAL.
///
/// ```ignore
/// // The high byte alone is enough for sound effects: something falls down.
/// for high in (10..80).rev() {
///     sid::VOICE_FREQ_HI.get(Voice::V1).write(high);
///     vic::wait_frames(1);
/// }
/// ```
pub const VOICE_FREQ_HI: WOArray<u8, Voice> = unsafe { WOArray::at(0xD401, 7) };
/// A voice's pulse width, low 8 bits: `$D402`, `$D409`, `$D410` (write-only).
///
/// The width is a 12-bit number, 0 to 4095, bits 8–11 in [`VOICE_PW_HI`]. It divides
/// each wave of the `PULSE` waveform into a high and a low part, in 4096ths: 2048 is
/// half and half, a square wave. [`set_pulse_width`] writes both registers.
///
/// ```ignore
/// sid::VOICE_PW_LO.get(Voice::V1).write(0x80);
/// ```
pub const VOICE_PW_LO: WOArray<u8, Voice> = unsafe { WOArray::at(0xD402, 7) };
/// A voice's pulse width, bits 8–11 in the lower 4 bits: `$D403`, `$D40A`, `$D411`
/// (write-only). The upper 4 bits do nothing. See [`VOICE_PW_LO`].
///
/// ```ignore
/// sid::VOICE_PW_HI.get(Voice::V1).write(8); // 8 * 256 = 2048, a square wave
/// ```
pub const VOICE_PW_HI: WOArray<u8, Voice> = unsafe { WOArray::at(0xD403, 7) };
/// A voice's waveform and gate: `$D404`, `$D40B`, `$D412` (write-only). The bits are
/// [`VoiceControl`]. [`start_note`] and [`end_note`] write it.
///
/// ```ignore
/// use c64::sid::VoiceControl;
/// sid::VOICE_CONTROL.get(Voice::V1).write(VoiceControl::SAWTOOTH | VoiceControl::GATE); // on
/// vic::wait_frames(10);
/// sid::VOICE_CONTROL.get(Voice::V1).write(VoiceControl::SAWTOOTH); // it fades out
/// ```
pub const VOICE_CONTROL: WOArray<VoiceControl, Voice> = unsafe { WOArray::at(0xD404, 7) };
/// A voice's attack (upper 4 bits) and decay (lower 4 bits): `$D405`, `$D40C`, `$D413`
/// (write-only). [`set_envelope`] writes it, and has the table of times.
///
/// ```ignore
/// sid::VOICE_AD.get(Voice::V1).write(0x2A); // attack 2, decay 10
/// ```
pub const VOICE_AD: WOArray<u8, Voice> = unsafe { WOArray::at(0xD405, 7) };
/// A voice's sustain level (upper 4 bits, 0 silent to 15 full) and release (lower 4
/// bits): `$D406`, `$D40D`, `$D414` (write-only). [`set_envelope`] writes it.
///
/// ```ignore
/// sid::VOICE_SR.get(Voice::V1).write(0xF9); // sustain 15, release 9
/// ```
pub const VOICE_SR: WOArray<u8, Voice> = unsafe { WOArray::at(0xD406, 7) };
/// The filter's cutoff, bits 0–2 in the lower 3 bits, `$D415` (write-only). The cutoff is
/// an 11-bit number; bits 3–10 are in [`CUTOFF_HI`]. [`set_cutoff`] writes both.
///
/// ```ignore
/// let cutoff: u16 = 1023;
/// sid::CUTOFF_LO.write(cutoff as u8 & 7);
/// sid::CUTOFF_HI.write((cutoff >> 3) as u8);
/// ```
pub const CUTOFF_LO: WO<u8> = unsafe { WO::at(0xD415) };
/// The filter's cutoff, bits 3–10, `$D416` (write-only). See [`CUTOFF_LO`].
///
/// ```ignore
/// sid::CUTOFF_HI.write(128); // the middle; CUTOFF_LO only makes the steps finer
/// ```
pub const CUTOFF_HI: WO<u8> = unsafe { WO::at(0xD416) };
/// Resonance (upper 4 bits, 0 to 15) and which voices go through the filter (lower 4
/// bits, [`FilterRoute`]), `$D417` (write-only). [`set_resonance`] writes it.
///
/// ```ignore
/// sid::RESONANCE_ROUTE.write(0x83); // resonance 8, voices 1 and 2 (bits 0 and 1)
/// ```
pub const RESONANCE_ROUTE: WO<u8> = unsafe { WO::at(0xD417) };
/// Filter mode (upper 4 bits, [`FilterMode`]) and the volume of everything (lower 4 bits,
/// 0 to 15), `$D418` (write-only). [`set_volume`] and [`set_mode_volume`] write it.
///
/// ```ignore
/// sid::MODE_VOLUME.write(0x1F); // low-pass filter ($10), volume 15
/// ```
pub const MODE_VOLUME: WO<u8> = unsafe { WO::at(0xD418) };
/// Paddle X, `$D419` (read-only): the position of the paddle, 0 to 255, measured by the
/// SID again and again. Bits 6–7 of CIA 1's port A choose the control port it measures.
/// With nothing connected it reads 255. The 1351 mouse uses it, too.
///
/// ```ignore
/// // A paddle in control port 1 moves a sprite.
/// vic::set_sprite_x(Sprite::S0, 24 + sid::POTX.read() as u16);
/// ```
pub const POTX: RO<u8> = unsafe { RO::at(0xD419) };
/// Paddle Y, `$D41A` (read-only): the second paddle of the same port, as [`POTX`].
///
/// ```ignore
/// let second_paddle = sid::POTY.read(); // 0 to 255
/// ```
pub const POTY: RO<u8> = unsafe { RO::at(0xD41A) };
/// Voice 3's waveform output, upper 8 bits, `$D41B` (read-only). It follows the
/// oscillator whether the voice is heard or not, with any envelope: with `SAWTOOTH` it
/// rises, with `NOISE` it gives random numbers. [`FilterMode::VOICE3_OFF`] keeps voice 3
/// silent meanwhile.
///
/// ```ignore
/// // Voice 3 makes noise, as fast as it can. Nobody hears it: its envelope never starts.
/// sid::set_freq(Voice::V3, 0xFFFF);
/// sid::VOICE_CONTROL.get(Voice::V3).write(sid::VoiceControl::NOISE);
/// let dice = sid::OSC3.read() % 6 + 1;
/// println!("You have thrown a {dice}");
/// ```
pub const OSC3: RO<u8> = unsafe { RO::at(0xD41B) };
/// Voice 3's envelope level, `$D41C` (read-only): 0 (silent) to 255 (full), as the
/// envelope goes through attack, decay, sustain and release. A sustain level `s` reads
/// as `s * 17` (8: $88).
///
/// ```ignore
/// // The border flashes with the drum on voice 3.
/// vic::BORDER.write(if sid::ENV3.read() > 100 { Color::White } else { Color::Black });
/// ```
pub const ENV3: RO<u8> = unsafe { RO::at(0xD41C) };

/// The number the SID needs for a tone of `hz` Hertz, on a C64 with this clock
/// ([`PAL_HZ`](crate::cpu::PAL_HZ) or [`NTSC_HZ`](crate::cpu::NTSC_HZ)):
/// `hz × 16,777,216 / clock`, rounded.
///
/// Use it in a `const`: the compiler then does the calculation, a division of 64-bit
/// numbers that the C64 would have to do in many steps. The NTSC clock is 4 % faster; a
/// number made for PAL sounds a little more than half a semitone too high there.
///
/// Panics above the highest tone, 3,848 Hz on PAL (3,994 Hz on NTSC), and if `clock` is 0.
/// In a `const` that doesn't compile.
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
/// It writes 4 registers: the frequency ([`set_freq`]), then [`VOICE_CONTROL`] twice,
/// with `waveform` without and with `GATE`. So a note that is still held starts again
/// with its attack. (`GATE` in `waveform` makes no difference.)
///
/// The SID can begin a note up to 33 ms late, when the envelope's counter has to go
/// once around first. Measured in x64sc: with attack, decay, sustain and release at 0
/// and the gate off for two 60ths of a second before each note, none was late.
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
/// It writes `waveform` without `GATE` to [`VOICE_CONTROL`]. For a note that stops nearly
/// at once, give the voice a release of 0, 6 ms ([`set_envelope`]).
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
/// It writes [`MODE_VOLUME`], so it also clears [`FilterMode::VOICE3_OFF`].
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
/// It writes the low byte to [`VOICE_FREQ_LO`], then the high byte to [`VOICE_FREQ_HI`].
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
/// It writes [`VOICE_PW_LO`] and [`VOICE_PW_HI`]. Changing it a little in every picture,
/// while the note sounds, makes the pulse sound alive.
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
/// | Value | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |
/// |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
/// | attack | 2 ms | 8 ms | 16 ms | 24 ms | 38 ms | 56 ms | 68 ms | 80 ms | 100 ms | 250 ms | 500 ms | 800 ms | 1 s | 3 s | 5 s | 8 s |
/// | decay, release | 6 ms | 24 ms | 48 ms | 72 ms | 114 ms | 168 ms | 204 ms | 240 ms | 300 ms | 750 ms | 1.5 s | 2.4 s | 3 s | 9 s | 15 s | 24 s |
///
/// It writes [`VOICE_AD`] and [`VOICE_SR`]. Set it before [`start_note`].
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
/// It writes [`CUTOFF_LO`] and [`CUTOFF_HI`]. The filter works only on the voices of
/// [`set_resonance`], in the mode of [`set_mode_volume`].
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
/// stresses the tones at the cutoff, 0 to 15 (of higher numbers only the lower 4 bits
/// count). Both are in one register, [`RESONANCE_ROUTE`]: this sets both at once.
///
/// ```ignore
/// sid::set_resonance(8, sid::FilterRoute::V1);
/// ```
#[inline]
pub fn set_resonance(resonance: u8, route: FilterRoute) {
    RESONANCE_ROUTE.write(((resonance & 0x0F) << 4) | (route.bits() & 0x0F));
}

/// Sets the kind of filter and the volume (0–15); they share a register,
/// [`MODE_VOLUME`]. Without a filter, [`set_volume`] is simpler. Of volumes above 15
/// only the lower 4 bits count.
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
/// It writes 0 to all 25 write-only registers, `$D400`–`$D418`, one after the other.
/// Use it at the start of a program that makes sound, so that nothing is left from
/// before, and when the sound has to stop at once.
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
