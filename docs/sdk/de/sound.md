# Klang und Musik {#sound-and-music}

Der SID ist der Soundchip des C64: drei Stimmen, vier Wellenformen, eine Hüllkurve für jede Stimme und ein Filter für
alle ([die Maschine](machine.md#the-sid-sound)). Musiker komponieren bis heute für ihn. [`sound`] spielt Effekte und
Melodien von selbst, während Ihr Programm etwas anderes tut; [`sid`] ist der Chip selbst.

## Eine Zeile für einen Klang {#one-line-for-a-sound}

```rust
sound::play(Effect::COIN);
```

Das ist alles: Ihr Programm macht sofort weiter, und der Klang spielt nebenher. [`Effect`] hat weitere fertige
(`JUMP`, `LASER`, `EXPLOSION`, `HIT`, `BEEP`, `WRONG`), und [`Effect::new`] macht Ihre eigenen:

```rust
// A falling tone, as if something fell down a well: 60 sixtieths of a second, sliding down.
const FALL: Effect = Effect::new(Instrument::new(Wave::Triangle), Note::new("C6"), 60).slide(-250);
sound::play(FALL);
```

[sound_board](../../../c64-rs/c64-sound/examples/sound_board.rs) hat zehn Effekte auf zehn Tasten, mit Schlagzeug
dahinter.

## Eine Melodie {#a-tune}

Schreiben Sie die Noten mit ihren Namen auf: der Buchstabe, `#` oder `b` für ein Kreuz oder ein b, die Oktave und
nach einem `:`, wie viele Schläge sie dauert. `|` trennt die Takte, nur fürs Auge. [`notes!`](c64_sound::notes)
macht aus dem Text die Daten der Melodie, während das Programm kompiliert wird:

```rust
static TWINKLE: Tune = Tune::new(120, &[
    Part::new(Instrument::FLUTE, notes!("C4 C4 G4 G4 | A4 A4 G4:2 | F4 F4 E4 E4 | D4 D4 C4:2")),
    Part::new(Instrument::BASS, notes!("C2:2 E2:2 | F2:2 C2:2 | D2:2 C2:2 | G2:2 C2:2")),
]);
sound::play_tune(&TWINKLE);
```

Eine Melodie hat bis zu drei Spuren, eine je Stimme: eine Oberstimme, einen Bass, einen Rhythmus. [`Instrument`]
sagt, wie eine Spur klingt (`PIANO`, `ORGAN`, `FLUTE`, `STRINGS`, `BASS`, `BELL`, `DRUM` oder Ihre eigene
Wellenform und Hüllkurve). Eine Melodie wiederholt sich bis [`sound::stop_tune`]; [`Tune::once`] spielt sie einmal.
[music_box](../../../c64-rs/c64-sound/examples/music_box.rs) spielt ein Menuett mit zwei Stimmen und zählt
währenddessen.

Eine Melodie mit zwei Spuren lässt eine Stimme für Effekte frei. Sind alle drei belegt, leiht sich ein Effekt die
Stimme der letzten Spur der Melodie und gibt sie danach zurück.

## Musik aus einem Musikprogramm {#music-from-a-music-program}

Ganze Songs schreibt man in einem Musikprogramm, einem „Tracker“: GoatTracker, SID-Wizard und andere, auch auf dem PC.
Sie speichern `.sid`-Dateien, und [`SidTune`] spielt sie:

```text
static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));
MUSIC.play();
```

[sid_player](../../../c64-rs/c64-sound/examples/sid_player.rs) spielt einen, mit einem Laser dazwischen.
[`sound::music_time`] zählt die Schritte der Melodie: [`demo`] startet damit seine Teile auf den Schlag.

## Der Chip selbst {#the-chip-itself}

Für Ihre eigenen Klänge ist jedes Register des SID in [`sid`]. Ein Ton braucht eine Lautstärke, eine Hüllkurve für
seine Stimme, eine Frequenz und eine Wellenform:

```rust
const A: u16 = sid::frequency(440, PAL_HZ); // the compiler does the arithmetic
sid::set_volume(15);
sid::set_envelope(Voice::V1, 0, 9, 0, 6); // attack, decay, sustain, release: 0 to 15
sid::start_note(Voice::V1, A, sid::VoiceControl::TRIANGLE);
vic::wait_frames(25); // half a second
sid::end_note(Voice::V1, sid::VoiceControl::TRIANGLE); // it fades with the release
```

Die vier Zahlen der Hüllkurve sind Zeiten und ein Pegel ([das Diagramm](machine.md#the-sid-sound) hat die Tabelle):
Attack 0 sind 2 ms, Decay 9 sind 750 ms, Sustain 0 heißt, der Ton klingt beim Halten bis zur Stille aus, Release 6
sind 204 ms. [melody](../../../c64-rs/c64-sys/examples/melody.rs) spielt so Beethoven. Eine Stimme, die Sie selbst
steuern, kann [`sound`] nicht gleichzeitig verwenden.

## Gut zu wissen {#good-to-know}

- Es klingt auf jedem C64 gleich: Der SID eines NTSC-C64 läuft 4 % schneller, und [`sound`] korrigiert seine Töne und
  sein Tempo. [`sid::frequency`] braucht den Takt: [`PAL_HZ`] oder [`NTSC_HZ`].
- Alles in [`sound`] darf auch aus Interrupt-Handlern aufgerufen werden.
- Während ein Diskettenlaufwerk arbeitet, sperrt der KERNAL immer wieder die Interrupts: Melodien werden langsamer und
  stolpern. Viele Spiele sind still, während sie laden; [`loader`] lädt mit eingeschalteten Interrupts.
- Die Klänge enden mit dem Programm.
