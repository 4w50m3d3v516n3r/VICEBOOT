//! What can be played: notes, instruments, effects and tunes. All of it is calculated by the compiler.

use c64_sys::sid::VoiceControl;

/// `note` of a [`Step`] without a tone.
pub(crate) const REST: u8 = 0xFF;
/// Steps count in twelfths of a beat: halves, thirds and quarters are whole numbers.
const BEAT: u16 = 12;

/// A tone, by its name: a letter, `#` or `b` if you like, and the octave from 0 (low) to 7 (high).
///
/// `A4` is the tone of a tuning fork, `C4` the C in the middle of a piano.
///
/// ```ignore
/// const C: Note = Note::new("C4");
/// const HIGHER: Note = Note::new("C5"); // one octave
/// const F_SHARP: Note = Note::new("F#4");
/// sound::start_note(Voice::V1, Instrument::PIANO, C);
/// ```
///
/// In a `const`, the compiler finds a wrong name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Note(pub(crate) u8);

/// How many tones there are.
pub(crate) const TONES: usize = 95;

impl Note {
    /// The tone with this name, from `C0` to `A#7`: the SID can't go higher.
    ///
    /// Panics (in a `const`: doesn't compile) if there is no such tone.
    ///
    /// ```ignore
    /// const A: Note = Note::new("A4");
    /// const E_FLAT: Note = Note::new("Eb4");
    /// ```
    pub const fn new(name: &str) -> Note {
        let name = name.as_bytes();
        let (note, next) = read_note(name, 0);
        assert!(next == name.len(), "Note::new: a letter, # or b if you like, and the octave: C4, F#3, Eb5");
        Note(note)
    }

    /// The tone this many keys of a piano higher (black ones count, too), or lower with a negative number. 12 are
    /// an octave.
    ///
    /// Panics below `C0` and above `A#7`.
    ///
    /// ```ignore
    /// // A chord: three tones at the same time.
    /// let c = Note::new("C4");
    /// sound::start_note(Voice::V1, Instrument::ORGAN, c);
    /// sound::start_note(Voice::V2, Instrument::ORGAN, c.up(4));
    /// sound::start_note(Voice::V3, Instrument::ORGAN, c.up(7));
    /// ```
    pub const fn up(self, keys: i8) -> Note {
        let n = self.0 as i16 + keys as i16;
        assert!(n >= 0 && n <= HIGHEST, "Note::up: the tones go from C0 to A#7");
        Note(n as u8)
    }
}

/// `A#7`, 3729 Hz. The B above it is too high for the SID of a PAL C64.
const HIGHEST: i16 = TONES as i16 - 1;

/// The note at `s[i..]`, and the place behind it.
const fn read_note(s: &[u8], mut i: usize) -> (u8, usize) {
    assert!(i < s.len(), "a note is missing");
    let mut n = match s[i] {
        b'C' | b'c' => 0,
        b'D' | b'd' => 2,
        b'E' | b'e' => 4,
        b'F' | b'f' => 5,
        b'G' | b'g' => 7,
        b'A' | b'a' => 9,
        b'B' | b'b' => 11,
        _ => panic!("a note begins with a letter from A to G: C4, F#3, Eb5. A pause is a -"),
    };
    i += 1;
    if i < s.len() && s[i] == b'#' {
        n += 1;
        i += 1;
    } else if i < s.len() && s[i] == b'b' {
        n -= 1;
        i += 1;
    }
    assert!(i < s.len() && s[i] >= b'0' && s[i] <= b'7', "a note ends with its octave, 0 to 7: C4, F#3, Eb5");
    n += 12 * (s[i] - b'0') as i16;
    assert!(n >= 0 && n <= HIGHEST, "the tones go from C0 to A#7");
    (n as u8, i + 1)
}

/// One note or pause of a [`Part`]. You get them from [`notes!`](crate::notes!).
///
/// ```ignore
/// static THREE: &[sound::Step] = notes!("C4 E4 G4");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)] // asm/player.s reads it
pub struct Step {
    pub(crate) note: u8,
    /// In twelfths of a beat.
    pub(crate) length: u8,
}

/// Notes as text: a list of [`Step`](crate::Step)s for a [`Part`](crate::Part).
///
/// - A **note** is its name with the octave: `C4`, `F#3`, `Eb5` (see [`Note`](crate::Note)). It lasts one beat.
/// - Another **length** stands behind a colon: `C4:2` lasts two beats, `C4:1/2` half a beat, `C4:3/2` one and a half.
///   `1/3`, `1/4`, `1/6` and `1/12` are possible, too; 21 beats are the longest.
/// - `-` is a **pause**, `-:2` a longer one.
/// - `|` does nothing. Put one between the bars, so that you don't lose your way.
///
/// ```ignore
/// static MELODY: Part = Part::new(Instrument::PIANO, notes!("E4 E4 F4 G4 | G4:3/2 F4:1/2 E4 | - G4:2"));
/// ```
///
/// The compiler reads the text. With a mistake in it the program doesn't compile, and in the
/// program each note needs only two bytes.
#[macro_export]
macro_rules! notes {
    ($text:expr) => {{
        const NOTES: [$crate::Step; $crate::count_notes($text)] = $crate::parse_notes($text);
        &NOTES as &'static [$crate::Step]
    }};
}

const fn is_gap(c: u8) -> bool {
    c.is_ascii_whitespace() || c == b'|'
}

/// For [`notes!`].
#[doc(hidden)]
pub const fn count_notes(text: &str) -> usize {
    let s = text.as_bytes();
    let (mut i, mut n, mut inside) = (0, 0, false);
    while i < s.len() {
        let gap = is_gap(s[i]);
        if !gap && !inside {
            n += 1;
        }
        inside = !gap;
        i += 1;
    }
    n
}

/// For [`notes!`].
#[doc(hidden)]
pub const fn parse_notes<const N: usize>(text: &str) -> [Step; N] {
    let s = text.as_bytes();
    let mut steps = [Step { note: REST, length: 0 }; N];
    let (mut i, mut n) = (0, 0);
    while i < s.len() {
        if is_gap(s[i]) {
            i += 1;
            continue;
        }
        let note;
        if s[i] == b'-' {
            note = REST;
            i += 1;
        } else {
            (note, i) = read_note(s, i);
        }
        let mut length = BEAT;
        if i < s.len() && s[i] == b':' {
            let beats;
            (beats, i) = read_number(s, i + 1);
            length = beats * BEAT;
            if i < s.len() && s[i] == b'/' {
                let part;
                (part, i) = read_number(s, i + 1);
                assert!(length % part == 0, "a length can be in halves, thirds, quarters, sixths and twelfths of a beat");
                length /= part;
            }
        }
        assert!(length <= 255, "the longest note has 21 beats");
        assert!(i == s.len() || is_gap(s[i]), "put a space between two notes. A length is written like this: C4:2 or C4:1/2");
        steps[n] = Step { note, length: length as u8 };
        n += 1;
    }
    steps
}

const fn read_number(s: &[u8], mut i: usize) -> (u16, usize) {
    let mut n = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        n = 10 * n + (s[i] - b'0') as u16;
        assert!(n < 300, "the longest note has 21 beats");
        i += 1;
    }
    assert!(n > 0, "a length is written like this: C4:2 or C4:1/2");
    (n, i)
}

/// The shape of a tone: what makes a flute sound different from a trumpet.
///
/// ```ignore
/// let soft = Instrument::new(Wave::Triangle); // like a flute
/// let sharp = Instrument::new(Wave::Sawtooth); // like a trumpet or a violin
/// let hollow = Instrument::new(Wave::Pulse); // like a clarinet; pulse_width changes it
/// let drum = Instrument::new(Wave::Noise); // wind, drums and explosions
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    /// Soft and round.
    Triangle,
    /// Bright and sharp.
    Sawtooth,
    /// From hollow to thin, see [`Instrument::pulse_width`].
    Pulse,
    /// No tone but a hiss. High notes hiss brightly, low ones rumble.
    Noise,
}

/// What a note sounds like: a [`Wave`], and how its loudness changes.
///
/// Take one of the ready-made ones, or make your own:
///
/// ```ignore
/// const HARP: Instrument = Instrument::new(Wave::Triangle).envelope(0, 10, 0, 9);
/// sound::start_note(Voice::V1, HARP, Note::new("C5"));
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)] // asm/player.s reads it
pub struct Instrument {
    /// The control register, without GATE.
    pub(crate) control: u8,
    pub(crate) attack_decay: u8,
    pub(crate) sustain_release: u8,
    pub(crate) width: u16,
}

impl Instrument {
    /// Struck strings: loud at once, then it fades.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::PIANO, Note::new("C4"));
    /// ```
    pub const PIANO: Instrument = Instrument::new(Wave::Pulse).pulse_width(1000).envelope(0, 9, 3, 8);
    /// As loud at the end as at the beginning.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::ORGAN, Note::new("C4"));
    /// ```
    pub const ORGAN: Instrument = Instrument::new(Wave::Pulse).envelope(2, 0, 15, 5);
    /// Soft, with a little breath at the beginning.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::FLUTE, Note::new("C5"));
    /// ```
    pub const FLUTE: Instrument = Instrument::new(Wave::Triangle).envelope(4, 6, 12, 6);
    /// Swells slowly: for long notes.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::STRINGS, Note::new("G3"));
    /// ```
    pub const STRINGS: Instrument = Instrument::new(Wave::Sawtooth).envelope(8, 8, 10, 9);
    /// Plucked and full: for the lowest part, octaves 1 and 2.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::BASS, Note::new("C2"));
    /// ```
    pub const BASS: Instrument = Instrument::new(Wave::Sawtooth).envelope(0, 9, 5, 5);
    /// A bell: it rings on for a long time.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::BELL, Note::new("C6"));
    /// ```
    pub const BELL: Instrument = Instrument::new(Wave::Triangle).envelope(0, 11, 0, 11);
    /// A short noise. Around `C4` it is a drum, around `A6` a cymbal.
    ///
    /// ```ignore
    /// static DRUMS: Part = Part::new(Instrument::DRUM, notes!("C4 A6:1/2 A6:1/2 E5"));
    /// ```
    pub const DRUM: Instrument = Instrument::new(Wave::Noise).envelope(0, 6, 0, 6);

    /// An instrument with this wave. It begins at once, stays loud, and ends softly; [`envelope`](Self::envelope)
    /// changes that.
    ///
    /// ```ignore
    /// const WHISTLE: Instrument = Instrument::new(Wave::Triangle);
    /// ```
    pub const fn new(wave: Wave) -> Instrument {
        let control = match wave {
            Wave::Triangle => VoiceControl::TRIANGLE,
            Wave::Sawtooth => VoiceControl::SAWTOOTH,
            Wave::Pulse => VoiceControl::PULSE,
            Wave::Noise => VoiceControl::NOISE,
        };
        Instrument { control: control.bits(), attack_decay: 0, sustain_release: 0xF5, width: 2048 }
    }

    /// How the loudness changes. Four numbers from 0 to 15:
    ///
    /// - `attack`: how long it takes to full loudness: 0 at once, 8 a tenth of a second, 15 eight seconds;
    /// - `decay`: how long it then falls: 0 at once, 9 three quarters of a second, 15 24 seconds;
    /// - `sustain`: down to this loudness, 0 (silent) to 15 (full). There it stays until the note ends;
    /// - `release`: how long it then rings on, like `decay`, but four seconds at most.
    ///
    /// Panics (in a `const`: doesn't compile) above 15.
    ///
    /// ```ignore
    /// const PLUCKED: Instrument = Instrument::new(Wave::Sawtooth).envelope(0, 9, 0, 0);
    /// const SWELLING: Instrument = Instrument::new(Wave::Sawtooth).envelope(10, 0, 15, 9);
    /// ```
    pub const fn envelope(mut self, attack: u8, decay: u8, sustain: u8, release: u8) -> Instrument {
        assert!(attack < 16 && decay < 16 && sustain < 16 && release < 16, "Instrument::envelope: the numbers go from 0 to 15");
        self.attack_decay = attack << 4 | decay;
        self.sustain_release = sustain << 4 | release;
        self
    }

    /// For [`Wave::Pulse`]: 2048 sounds full and hollow (this is what you get without it), and the farther
    /// away from it, the thinner, like a reed. The other waves don't change.
    ///
    /// Panics (in a `const`: doesn't compile) if it isn't 1 to 4095.
    ///
    /// ```ignore
    /// const REED: Instrument = Instrument::new(Wave::Pulse).pulse_width(300);
    /// ```
    pub const fn pulse_width(mut self, width: u16) -> Instrument {
        assert!(width > 0 && width < 4096, "Instrument::pulse_width: the width goes from 1 to 4095");
        self.width = width;
        self
    }
}

/// A sound effect for [`play`](crate::play).
///
/// Ready-made ones are [`COIN`](Self::COIN), [`JUMP`](Self::JUMP), [`LASER`](Self::LASER),
/// [`EXPLOSION`](Self::EXPLOSION), [`HIT`](Self::HIT), [`BEEP`](Self::BEEP) and [`WRONG`](Self::WRONG). Your own
/// begins with [`new`](Self::new):
///
/// ```ignore
/// // A falling tone, as if something fell down a well.
/// const FALL: Effect = Effect::new(Instrument::new(Wave::Triangle), Note::new("C6"), 60).slide(-250);
/// sound::play(FALL);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(C)] // asm/player.s reads it
pub struct Effect {
    pub(crate) instrument: Instrument,
    pub(crate) note: u8,
    /// In 60ths of a second; 0: until `end_note`.
    pub(crate) ticks: u8,
    pub(crate) then_note: u8,
    /// 0: there is no second note.
    pub(crate) then_ticks: u8,
    pub(crate) slide: i16,
}

impl Effect {
    /// Two bright tones: something has been found.
    ///
    /// ```ignore
    /// sound::play(Effect::COIN);
    /// ```
    pub const COIN: Effect = Effect::new(Instrument::new(Wave::Pulse).envelope(0, 9, 4, 8), Note::new("B5"), 5).then(Note::new("E6"), 12);
    /// A tone that rises quickly.
    ///
    /// ```ignore
    /// sound::play(Effect::JUMP);
    /// ```
    pub const JUMP: Effect = Effect::new(Instrument::new(Wave::Pulse).envelope(0, 0, 15, 4), Note::new("C4"), 14).slide(350);
    /// A bright tone that falls quickly.
    ///
    /// ```ignore
    /// sound::play(Effect::LASER);
    /// ```
    pub const LASER: Effect = Effect::new(Instrument::new(Wave::Sawtooth).envelope(0, 0, 15, 3), Note::new("G#7"), 14).slide(-3800);
    /// A crash that rolls away.
    ///
    /// ```ignore
    /// sound::play(Effect::EXPLOSION);
    /// ```
    pub const EXPLOSION: Effect = Effect::new(Instrument::new(Wave::Noise).envelope(0, 11, 0, 11), Note::new("F5"), 90).slide(-120);
    /// Short and dull: something hits something.
    ///
    /// ```ignore
    /// sound::play(Effect::HIT);
    /// ```
    pub const HIT: Effect = Effect::new(Instrument::new(Wave::Noise).envelope(0, 5, 0, 5), Note::new("A4"), 8).slide(-400);
    /// A short clear tone, for a menu or a key.
    ///
    /// ```ignore
    /// sound::play(Effect::BEEP);
    /// ```
    pub const BEEP: Effect = Effect::new(Instrument::new(Wave::Triangle), Note::new("A5"), 6);
    /// Two low, rough tones: that was wrong.
    ///
    /// ```ignore
    /// sound::play(Effect::WRONG);
    /// ```
    pub const WRONG: Effect = Effect::new(Instrument::new(Wave::Sawtooth).envelope(0, 0, 15, 4), Note::new("E3"), 10).then(Note::new("C3"), 20);

    /// This note on this instrument, for so many 60ths of a second (1 to 255). Then it rings on, if the
    /// instrument does.
    ///
    /// Panics (in a `const`: doesn't compile) with 0.
    ///
    /// ```ignore
    /// const DING: Effect = Effect::new(Instrument::BELL, Note::new("E6"), 30); // half a second
    /// sound::play(DING);
    /// ```
    pub const fn new(instrument: Instrument, note: Note, ticks: u8) -> Effect {
        assert!(ticks > 0, "Effect::new: the length is in 60ths of a second, at least 1");
        Effect { instrument, note: note.0, ticks, then_note: 0, then_ticks: 0, slide: 0 }
    }

    /// Then a second note, for so many 60ths of a second (1 to 255).
    ///
    /// Panics (in a `const`: doesn't compile) with 0.
    ///
    /// ```ignore
    /// const CUCKOO: Effect = Effect::new(Instrument::FLUTE, Note::new("G5"), 15).then(Note::new("E5"), 25);
    /// sound::play(CUCKOO);
    /// ```
    pub const fn then(mut self, note: Note, ticks: u8) -> Effect {
        assert!(ticks > 0, "Effect::then: the length is in 60ths of a second, at least 1");
        self.then_note = note.0;
        self.then_ticks = ticks;
        self
    }

    /// The tone rises while it sounds, or falls with a negative number. 60 times per second this is added to the
    /// SID's number for the tone: 100 is slow, 1000 fast. (`A4` has the number 7493 on PAL, `A5` twice as much.)
    ///
    /// ```ignore
    /// const SIREN: Effect = Effect::new(Instrument::ORGAN, Note::new("A4"), 60).slide(120);
    /// sound::play(SIREN);
    /// ```
    pub const fn slide(mut self, by: i16) -> Effect {
        self.slide = by;
        self
    }
}

/// One voice of a [`Tune`]: an instrument and its notes.
///
/// ```ignore
/// static TUNE: Tune = Tune::new(120, &[
///     Part::new(Instrument::FLUTE, notes!("C4 E4 G4 C5")),
///     Part::new(Instrument::BASS, notes!("C2:2 G1:2")),
/// ]);
/// ```
#[derive(Clone, Copy, Debug)]
#[repr(C)] // asm/player.s reads it
pub struct Part {
    pub(crate) instrument: Instrument,
    /// The first step, and the place behind the last one.
    pub(crate) begin: *const Step,
    pub(crate) end: *const Step,
    /// Twelfths of a beat.
    pub(crate) length: u16,
}

impl Part {
    /// These notes on this instrument. If other parts of the tune are longer, this one begins again: a
    /// rhythm needs to be written down only once.
    ///
    /// Panics (in a `static`: doesn't compile) without notes, and above 5461 beats.
    ///
    /// ```ignore
    /// static DRUMS: Part = Part::new(Instrument::DRUM, notes!("C4 A6:1/2 A6:1/2"));
    /// ```
    pub const fn new(instrument: Instrument, notes: &'static [Step]) -> Part {
        assert!(!notes.is_empty(), "Part::new: there are no notes");
        let (mut length, mut i) = (0u32, 0);
        while i < notes.len() {
            length += notes[i].length as u32;
            i += 1;
        }
        assert!(length <= 0xFFFF, "Part::new: more than 5461 beats");
        // SAFETY: the place behind the last element.
        let end = unsafe { notes.as_ptr().add(notes.len()) };
        Part { instrument, begin: notes.as_ptr(), end, length: length as u16 }
    }
}

/// Music for [`play_tune`](crate::play_tune): one to three [`Part`]s that play together.
///
/// ```ignore
/// static TUNE: Tune = Tune::new(140, &[Part::new(Instrument::PIANO, notes!("C5 A4 F4 A4 | C5 A4 F4:2"))]);
/// sound::play_tune(&TUNE);
/// ```
#[derive(Clone, Copy, Debug)]
#[repr(C)] // asm/player.s reads it
pub struct Tune {
    /// Added to the player's clock in each tick. 3600 (60 ticks per second, 60 seconds) there are a twelfth of a beat.
    pub(crate) speed: u16,
    pub(crate) length: u16,
    pub(crate) once: bool,
    pub(crate) count: u8,
    pub(crate) parts: *const Part,
}

// SAFETY: the pointers come from `&'static` slices, and nobody writes there.
unsafe impl Sync for Part {}
// SAFETY: as above.
unsafe impl Sync for Tune {}

// What asm/player.s counts on.
#[cfg(target_pointer_width = "16")] // the documentation is made on a PC
const _: () = assert!(size_of::<Effect>() == 11 && size_of::<Step>() == 2 && size_of::<Part>() == 11 && size_of::<Tune>() == 8);

impl Tune {
    /// A tune at this speed, in beats per minute (20 to 300): 60 is slow, 120 like a march, 180 fast. It begins
    /// again at its end, until you stop it; see [`once`](Self::once).
    ///
    /// Panics (in a `static`: doesn't compile) with another speed, or if there aren't one to three parts.
    ///
    /// ```ignore
    /// static TUNE: Tune = Tune::new(120, &[Part::new(Instrument::ORGAN, notes!("C4 D4 E4 C4"))]);
    /// ```
    pub const fn new(beats_per_minute: u16, parts: &'static [Part]) -> Tune {
        assert!(beats_per_minute >= 20 && beats_per_minute <= 300, "Tune::new: the speed goes from 20 to 300 beats per minute");
        assert!(!parts.is_empty() && parts.len() <= 3, "Tune::new: a tune has one, two or three parts: the SID has three voices");
        let (mut length, mut i) = (0, 0);
        while i < parts.len() {
            if parts[i].length > length {
                length = parts[i].length;
            }
            i += 1;
        }
        Tune { speed: beats_per_minute * BEAT, length, once: false, count: parts.len() as u8, parts: parts.as_ptr() }
    }

    /// The tune plays only once.
    ///
    /// ```ignore
    /// static FANFARE: Tune = Tune::new(160, &[Part::new(Instrument::ORGAN, notes!("G4:1/2 G4:1/2 G4:1/2 C5:2"))]).once();
    /// sound::play_tune(&FANFARE);
    /// while sound::is_tune_playing() {}
    /// ```
    pub const fn once(mut self) -> Tune {
        self.once = true;
        self
    }
}
