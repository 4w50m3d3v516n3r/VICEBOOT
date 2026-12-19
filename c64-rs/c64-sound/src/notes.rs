//! What can be played: notes, instruments, effects and tunes. All of it is calculated by the compiler.

use c64_sys::sid::VoiceControl;

/// `note` of a [`Step`] without a tone.
pub(crate) const REST: u8 = 0xFF;
/// Steps count in twelfths of a beat: halves, thirds and quarters are whole numbers.
const BEAT: u16 = 12;

/// A tone, by its name: a letter, `#` or `b` if you like, and the octave from 0 (low) to 7 (high).
///
/// `A4` is the tone of a tuning fork, `C4` the C in the middle of a piano. Each octave begins with C, so `B3` is
/// right below `C4`. There are 95 tones, from `C0` to `A#7`. The names are the English ones: the German H is `B`, and
/// the German B is `Bb` (or `A#`).
///
/// The SID doesn't know names: it plays a frequency, a 16-bit number in two registers of each voice. The player
/// has a table with that number for each tone, one for PAL and one for NTSC, whose SID runs 4 % faster: so a
/// note sounds the same on every C64. Notes can be compared: a higher tone is the larger one.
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
    /// The tone with this name, from `C0` to `A#7`: the SID can't go higher. Upper and lower case letters are
    /// the same: `c4` is `C4`.
    ///
    /// Write it into a `const`, and the compiler reads the name: then it costs nothing when the program runs, and a
    /// wrong name is found at once.
    ///
    /// Panics (in a `const`: doesn't compile) if there is no such tone, or if there is more than the name.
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
    /// Panics (in a `const`: doesn't compile) below `C0` and above `A#7`.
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

/// One note or pause of a [`Part`], with its length: two bytes in the program. You get them from
/// [`notes!`](crate::notes!), which reads them from a text; there is no other way to make one.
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
/// The compiler reads the text. With a mistake in it the program doesn't compile, and the message
/// says what is wrong. In the program each note needs only two bytes, a [`Step`](crate::Step).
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
///
/// Panics (in a `const`: doesn't compile) if the text has a mistake, or if `N` is less than the number of notes.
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
/// Each voice of the SID makes one of four waves; its control register (`$D404` for voice 1) has a bit for each.
/// [`Instrument::new`] takes one.
///
/// ```ignore
/// let soft = Instrument::new(Wave::Triangle); // like a flute
/// let sharp = Instrument::new(Wave::Sawtooth); // like a trumpet or a violin
/// let hollow = Instrument::new(Wave::Pulse); // like a clarinet; pulse_width changes it
/// let drum = Instrument::new(Wave::Noise); // wind, drums and explosions
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    /// Soft and round: flutes, whistles, bells. Bit 4 (`$10`) of the control register.
    Triangle,
    /// Bright and sharp: brass, strings, a bass that cuts through. Bit 5 (`$20`).
    Sawtooth,
    /// From hollow to thin, see [`Instrument::pulse_width`]: organs, clarinets, the typical C64 lead. Bit 6 (`$40`).
    Pulse,
    /// No tone but a hiss. High notes hiss brightly, low ones rumble: drums, wind, explosions. Bit 7 (`$80`).
    Noise,
}

/// What a note sounds like: a [`Wave`], and how its loudness changes (its "envelope", see
/// [`envelope`](Self::envelope)).
///
/// It is what the SID needs for a voice besides the tone: the wave, the pulse width and the four numbers of the
/// envelope. The player writes them into the voice's registers when a note begins. An instrument is 5 bytes,
/// made by the compiler in a `const`.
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
    /// `Wave::Pulse`, pulse width 1,000, envelope 0, 9, 3, 8.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::PIANO, Note::new("C4"));
    /// ```
    pub const PIANO: Instrument = Instrument::new(Wave::Pulse).pulse_width(1000).envelope(0, 9, 3, 8);
    /// As loud at the end as at the beginning.
    ///
    /// `Wave::Pulse`, envelope 2, 0, 15, 5.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::ORGAN, Note::new("C4"));
    /// ```
    pub const ORGAN: Instrument = Instrument::new(Wave::Pulse).envelope(2, 0, 15, 5);
    /// Soft, with a little breath at the beginning.
    ///
    /// `Wave::Triangle`, envelope 4, 6, 12, 6.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::FLUTE, Note::new("C5"));
    /// ```
    pub const FLUTE: Instrument = Instrument::new(Wave::Triangle).envelope(4, 6, 12, 6);
    /// Swells slowly: for long notes.
    ///
    /// `Wave::Sawtooth`, envelope 8, 8, 10, 9.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::STRINGS, Note::new("G3"));
    /// ```
    pub const STRINGS: Instrument = Instrument::new(Wave::Sawtooth).envelope(8, 8, 10, 9);
    /// Plucked and full: for the lowest part, octaves 1 and 2.
    ///
    /// `Wave::Sawtooth`, envelope 0, 9, 5, 5.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::BASS, Note::new("C2"));
    /// ```
    pub const BASS: Instrument = Instrument::new(Wave::Sawtooth).envelope(0, 9, 5, 5);
    /// A bell: it rings on for a long time.
    ///
    /// `Wave::Triangle`, envelope 0, 11, 0, 11.
    ///
    /// ```ignore
    /// sound::start_note(Voice::V1, Instrument::BELL, Note::new("C6"));
    /// ```
    pub const BELL: Instrument = Instrument::new(Wave::Triangle).envelope(0, 11, 0, 11);
    /// A short noise. Around `C4` it is a drum, around `A6` a cymbal.
    ///
    /// `Wave::Noise`, envelope 0, 6, 0, 6.
    ///
    /// ```ignore
    /// static DRUMS: Part = Part::new(Instrument::DRUM, notes!("C4 A6:1/2 A6:1/2 E5"));
    /// ```
    pub const DRUM: Instrument = Instrument::new(Wave::Noise).envelope(0, 6, 0, 6);

    /// An instrument with this wave. It begins at once, stays loud, and ends softly; [`envelope`](Self::envelope)
    /// changes that. (Its envelope is 0, 0, 15, 5, and a pulse wave has the width 2,048.)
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

    /// How the loudness changes, the "envelope". Four numbers from 0 to 15:
    ///
    /// - `attack`: how long it takes to full loudness: 0 at once, 8 a tenth of a second, 15 eight seconds;
    /// - `decay`: how long it then falls: 0 at once, 9 three quarters of a second, 15 as long as 24 seconds;
    /// - `sustain`: down to this loudness, 0 (silent) to 15 (full). There it stays until the note ends;
    /// - `release`: how long it then rings on, like `decay`, but four seconds at most: the player frees the voice
    ///   after 255 sixtieths of a second.
    ///
    /// The SID's envelope generator does this by itself, in each voice; these numbers go into its registers
    /// `$D405` and `$D406` (voice 1). The times, from the SID's data sheet:
    ///
    /// | Number | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |
    /// |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    /// | attack | 2 ms | 8 ms | 16 ms | 24 ms | 38 ms | 56 ms | 68 ms | 80 ms | 100 ms | 250 ms | 500 ms | 800 ms | 1 s | 3 s | 5 s | 8 s |
    /// | decay, release | 6 ms | 24 ms | 48 ms | 72 ms | 114 ms | 168 ms | 204 ms | 240 ms | 300 ms | 750 ms | 1.5 s | 2.4 s | 3 s | 9 s | 15 s | 24 s |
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
    /// The pulse wave is high for `width` 4096ths of each wave and low for the rest: 2048 is a square wave. The
    /// number goes into the voice's 12-bit pulse width registers (`$D402` and `$D403` for voice 1).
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

/// A sound effect for [`play`](crate::play): one note, or two after each other, on an [`Instrument`], for a fixed
/// time, and if you like with a tone that rises or falls.
///
/// The compiler makes it in a `const`; it is 11 bytes. Ready-made ones are [`COIN`](Self::COIN),
/// [`JUMP`](Self::JUMP), [`LASER`](Self::LASER), [`EXPLOSION`](Self::EXPLOSION), [`HIT`](Self::HIT),
/// [`BEEP`](Self::BEEP) and [`WRONG`](Self::WRONG). Your own begins with [`new`](Self::new):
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
    /// `B5` for 5/60 of a second, then `E6` for 12/60, on a pulse wave.
    ///
    /// ```ignore
    /// sound::play(Effect::COIN);
    /// ```
    pub const COIN: Effect = Effect::new(Instrument::new(Wave::Pulse).envelope(0, 9, 4, 8), Note::new("B5"), 5).then(Note::new("E6"), 12);
    /// A tone that rises quickly.
    ///
    /// From `C4`, rising by 350 in each 60th of a second, for 14/60.
    ///
    /// ```ignore
    /// sound::play(Effect::JUMP);
    /// ```
    pub const JUMP: Effect = Effect::new(Instrument::new(Wave::Pulse).envelope(0, 0, 15, 4), Note::new("C4"), 14).slide(350);
    /// A bright tone that falls quickly.
    ///
    /// From `G#7`, falling by 3,800 in each 60th of a second, for 14/60.
    ///
    /// ```ignore
    /// sound::play(Effect::LASER);
    /// ```
    pub const LASER: Effect = Effect::new(Instrument::new(Wave::Sawtooth).envelope(0, 0, 15, 3), Note::new("G#7"), 14).slide(-3800);
    /// A crash that rolls away.
    ///
    /// Noise from `F5`, falling slowly, for 1 1/2 seconds, and it rings on.
    ///
    /// ```ignore
    /// sound::play(Effect::EXPLOSION);
    /// ```
    pub const EXPLOSION: Effect = Effect::new(Instrument::new(Wave::Noise).envelope(0, 11, 0, 11), Note::new("F5"), 90).slide(-120);
    /// Short and dull: something hits something.
    ///
    /// Noise from `A4`, falling, for 8/60 of a second.
    ///
    /// ```ignore
    /// sound::play(Effect::HIT);
    /// ```
    pub const HIT: Effect = Effect::new(Instrument::new(Wave::Noise).envelope(0, 5, 0, 5), Note::new("A4"), 8).slide(-400);
    /// A short clear tone, for a menu or a key.
    ///
    /// `A5` on a triangle wave, for 6/60 of a second.
    ///
    /// ```ignore
    /// sound::play(Effect::BEEP);
    /// ```
    pub const BEEP: Effect = Effect::new(Instrument::new(Wave::Triangle), Note::new("A5"), 6);
    /// Two low, rough tones: that was wrong.
    ///
    /// `E3` for 10/60 of a second, then `C3` for 20/60, on a sawtooth wave.
    ///
    /// ```ignore
    /// sound::play(Effect::WRONG);
    /// ```
    pub const WRONG: Effect = Effect::new(Instrument::new(Wave::Sawtooth).envelope(0, 0, 15, 4), Note::new("E3"), 10).then(Note::new("C3"), 20);

    /// This note on this instrument, for so many 60ths of a second (1 to 255; 60 is a second, on PAL and NTSC
    /// alike). Then the note ends and rings on as long as the instrument's release says.
    ///
    /// [`then`](Self::then) adds a second note, [`slide`](Self::slide) lets the tone rise or fall.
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

    /// Then a second note, for so many 60ths of a second (1 to 255), right after the first one and on the same
    /// voice. After it the note ends and rings on, as in [`new`](Self::new). A [`slide`](Self::slide) goes on in
    /// the second note, from its own tone.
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
    /// The tone stops at the highest and the lowest one the SID has.
    ///
    /// On an NTSC C64 the numbers for the same tone are about 4 % smaller (`A4` has 7218), so the same slide is a
    /// little faster there.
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

/// One part of a [`Tune`], played by one voice: an instrument and its notes, from [`notes!`](crate::notes!).
///
/// The first part of a tune plays on voice 1 of the SID, the second on voice 2, the third on voice 3. A part
/// takes 11 bytes, and its notes two bytes each.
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
    /// rhythm needs to be written down only once. The tune's length is that of its longest part.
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

/// Music for [`play_tune`](crate::play_tune): one to three [`Part`]s that play together, at a speed in beats per
/// minute.
///
/// Everything is made by the compiler in a `static`; when the program runs, the player reads the notes from
/// there, 60 times per second. A tune has the same speed on PAL and NTSC. Use a [`SidTune`](crate::SidTune) for
/// music from a music program instead.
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

    /// The tune plays only once, and then stops by itself: for a fanfare or a jingle. Afterwards
    /// [`is_tune_playing`](crate::is_tune_playing) says `false`.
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
