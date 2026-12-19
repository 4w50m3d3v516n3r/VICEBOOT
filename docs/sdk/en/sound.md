# Sound and music

The SID is the C64's sound chip: three voices, four waveforms, an envelope for each voice and a filter for all of
them ([the machine](machine.md#the-sid-sound)). Musicians still write for it today. [`sound`] plays effects and
tunes by themselves, while your program does something else; [`sid`] is the chip itself.

## One line for a sound

```rust
sound::play(Effect::COIN);
```

That is all: your program goes on at once, and the sound plays beside it. [`Effect`] has more ready-made ones
(`JUMP`, `LASER`, `EXPLOSION`, `HIT`, `BEEP`, `WRONG`), and [`Effect::new`] makes your own:

```rust
// A falling tone, as if something fell down a well: 60 sixtieths of a second, sliding down.
const FALL: Effect = Effect::new(Instrument::new(Wave::Triangle), Note::new("C6"), 60).slide(-250);
sound::play(FALL);
```

[sound_board](../../../c64-rs/c64-sound/examples/sound_board.rs) has ten effects on ten keys, with drums behind them.

## A tune

Write down the notes with their names: the letter, `#` or `b` for a sharp or flat, the octave, and after a `:` how
many beats it lasts. `|` divides the bars, for your eyes only. [`notes!`](c64_sound::notes) turns the text into the
tune's data while the program is compiled:

```rust
static TWINKLE: Tune = Tune::new(120, &[
    Part::new(Instrument::FLUTE, notes!("C4 C4 G4 G4 | A4 A4 G4:2 | F4 F4 E4 E4 | D4 D4 C4:2")),
    Part::new(Instrument::BASS, notes!("C2:2 E2:2 | F2:2 C2:2 | D2:2 C2:2 | G2:2 C2:2")),
]);
sound::play_tune(&TWINKLE);
```

A tune has up to three parts, one per voice: a melody, a bass, a rhythm. [`Instrument`] says how a part sounds
(`PIANO`, `ORGAN`, `FLUTE`, `STRINGS`, `BASS`, `BELL`, `DRUM`, or your own waveform and envelope). A tune repeats
until [`sound::stop_tune`]; [`Tune::once`] plays it one time.
[music_box](../../../c64-rs/c64-sound/examples/music_box.rs) plays a minuet with two voices and counts meanwhile.

A tune with two parts leaves one voice free for effects. If all three are busy, an effect borrows the voice of the
tune's last part, and gives it back afterwards.

## Music from a music program

Whole songs are written in a music program, a "tracker": GoatTracker, SID-Wizard and others, also on the PC. They
save `.sid` files, and [`SidTune`] plays them:

```text
static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));
MUSIC.play();
```

[sid_player](../../../c64-rs/c64-sound/examples/sid_player.rs) plays one, with a laser in between.
[`sound::music_time`] counts the tune's steps: [`demo`] starts its parts on the beat with it.

## The chip itself

For sounds of your own, every register of the SID is in [`sid`]. A note needs a volume, an envelope for its voice,
a frequency and a waveform:

```rust
const A: u16 = sid::frequency(440, PAL_HZ); // the compiler does the arithmetic
sid::set_volume(15);
sid::set_envelope(Voice::V1, 0, 9, 0, 6); // attack, decay, sustain, release: 0 to 15
sid::start_note(Voice::V1, A, sid::VoiceControl::TRIANGLE);
vic::wait_frames(25); // half a second
sid::end_note(Voice::V1, sid::VoiceControl::TRIANGLE); // it fades with the release
```

The envelope's four numbers are times and a level ([the diagram](machine.md#the-sid-sound) has the table):
attack 0 is 2 ms, decay 9 is 750 ms, sustain 0 means it fades to silence while held, release 6 is 204 ms.
[melody](../../../c64-rs/c64-sys/examples/melody.rs) plays Beethoven this way. A voice you drive yourself can't be
used by [`sound`] at the same time.

## Good to know

- It sounds the same on every C64: an NTSC C64's SID runs 4 % faster, and [`sound`] corrects its tones and its tempo.
  [`sid::frequency`] needs the clock: [`PAL_HZ`] or [`NTSC_HZ`].
- Everything in [`sound`] may be called from interrupt handlers, too.
- While a disk drive works, the KERNAL blocks interrupts again and again: tunes slow down and stumble. Many games
  are silent while they load; [`loader`] loads with interrupts on.
- The sounds end with the program.
