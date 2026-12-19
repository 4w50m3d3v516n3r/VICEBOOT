<!-- entry: c64_sound en:27810f5cb5af54a8 -->
Ton für den C64: Musikstücke und Klangeffekte, die von selbst spielen, während Ihr Programm etwas anderes tut.

Mit dem Crate `c64` haben Sie es als `c64::sound`.

# Eine Zeile für einen Klang {#one-line-for-a-sound}

```ignore
sound::play(Effect::COIN);
```

Das ist alles. Ihr Programm läuft sofort weiter, und der Klang spielt nebenher. Weitere fertige Klänge gibt es
in [`Effect`], und [`Effect::new`] macht Ihre eigenen.

# Ein Musikstück {#a-tune}

Schreiben Sie die Noten mit ihren Namen auf. Das hier ist ein vollständiges Programm:

```ignore
// A tune with two voices plays while the program counts: the Minuet in G by Christian Petzold (1725).
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

static MINUET: Tune = Tune::new(132, &[
    Part::new(Instrument::PIANO, notes!("
        D5 G4:1/2 A4:1/2 B4:1/2 C5:1/2 | D5 G4 G4 | E5 C5:1/2 D5:1/2 E5:1/2 F#5:1/2 | G5 G4 G4 |
        C5 D5:1/2 C5:1/2 B4:1/2 A4:1/2 | B4 C5:1/2 B4:1/2 A4:1/2 G4:1/2 | F#4 G4:1/2 A4:1/2 B4:1/2 G4:1/2 | A4:3 |
        D5 G4:1/2 A4:1/2 B4:1/2 C5:1/2 | D5 G4 G4 | E5 C5:1/2 D5:1/2 E5:1/2 F#5:1/2 | G5 G4 G4 |
        C5 D5:1/2 C5:1/2 B4:1/2 A4:1/2 | B4 C5:1/2 B4:1/2 A4:1/2 G4:1/2 | A4 B4:1/2 A4:1/2 G4:1/2 F#4:1/2 | G4:3
    ")),
    Part::new(Instrument::FLUTE, notes!("
        G3:2 A3 | B3:3 | C4:3 | B3:3 |
        A3:3 | G3:3 | D4 B3 G3 | D4 D3:1/2 C4:1/2 B3:1/2 A3:1/2 |
        B3:2 A3 | G3 B3 G3 | C4:3 | B3 C4:1/2 B3:1/2 A3:1/2 G3:1/2 |
        A3:2 F#3 | G3:2 B3 | C4 D4 D3 | G3:2 G2
    ")),
]);

fn start() {
    vic::BORDER.write(Color::Brown);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::Yellow);
    screen::clear();
    println!("Minuet in G");
    println!("Christian Petzold, 1725");

    sound::play_tune(&MINUET);

    // The music goes on by itself. Here we could have a whole game.
    let mut number = 0u16;
    loop {
        screen::move_to(0, 12);
        print!("I can count meanwhile: {number}");
        number = number.wrapping_add(1);
    }
}
```

[`notes!`] erklärt, wie man Noten schreibt, [`Instrument`], wie sie klingen. Ein Musikstück hat bis zu drei
Spuren, zum Beispiel eine Melodie, einen Bass und einen Rhythmus.

# Drei Stimmen {#three-voices}

Der Klangchip des C64, der SID, hat drei Stimmen: Drei Töne können gleichzeitig klingen. Ein Stück mit zwei
Spuren lässt eine Stimme frei für Effekte. Sind alle belegt, leiht sich ein Effekt die Stimme der letzten Spur
eines Stücks und gibt sie danach zurück.

# Musik aus einem Musikprogramm {#music-from-a-music-program}

Ganze Songs schreibt man in einem Musikprogramm, einem „Tracker“, mit Effekten, die weit über Noten hinausgehen.
Ein [`SidTune`] spielt dessen Datei:

```text
static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));
MUSIC.play();
```

# Gut zu wissen {#good-to-know}

- Es klingt auf jedem C64 gleich: Der SID eines amerikanischen C64 (NTSC) läuft 4 % schneller, und die Töne
  werden dafür korrigiert. Auch das Tempo der Musikstücke ist dasselbe.
- Alles hier können Sie auch aus Interrupt-Routinen aufrufen, außer [`SidTune::play`] und
  [`SidTune::play_song`].
- Während ein Diskettenlaufwerk arbeitet, sperrt das KERNAL immer wieder die Interrupts: Musikstücke werden
  langsamer und stolpern. Viele Spiele sind still, während sie laden.
- Die Klänge enden mit dem Programm.

# Für Experten {#for-experts}

Der Player läuft 60-mal pro Sekunde vom Timer A der CIA 1 aus, vor der Interrupt-Routine des KERNAL, und bei
erlaubten Interrupts: Raster-Interrupts bleiben pünktlich. Eine Stimme, die Sie selbst mit [`c64_sys::sid`]
steuern, kann hier nicht gleichzeitig benutzt werden. Eine neue Note beginnt bis zu 1/60 Sekunde nach ihrem
Aufruf; auf einer Stimme, die noch klingt, 2/60 später, denn die Hüllkurve des SID braucht diese Zeit, um
zuverlässig neu zu beginnen („Hard Restart“).

Die Funktionen fassen den SID nicht selbst an: Sie hinterlassen einen Wunsch in einer kleinen Warteschlange
(acht Plätze), und der Player erfüllt ihn bei seinem nächsten Durchlauf. Nur der Player schreibt in die
Stimmen, also kommt sich nichts in die Quere.

Was der Player kostet, nach den Taktzahlen in `asm/player.s`: Hat er nichts zu tun, 232 Takte pro Durchlauf,
mit dem Interrupt drumherum (222 davon gemessen, 10 gezählt); mit einem Stück aus drei Spuren 560 im Schnitt.
Ein [`SidTune`] braucht, was seine eigene Abspielroutine braucht, plus 82 Takte, und 280 mehr
[`with_effects`](SidTune::with_effects). Eingeschaltet wird der Player von der ersten Funktion hier, die etwas
spielt, anhält oder die Lautstärke setzt.

<!-- entry: c64_sound::Effect en:e2444a57a12bd713 -->
Ein Klangeffekt für [`play`](crate::play): eine Note, oder zwei nacheinander, auf einem [`Instrument`], für
eine feste Zeit, und wenn Sie mögen mit einem Ton, der steigt oder fällt.

Der Compiler macht ihn in einem `const`; er ist 11 Bytes groß. Fertige sind [`COIN`](Self::COIN),
[`JUMP`](Self::JUMP), [`LASER`](Self::LASER), [`EXPLOSION`](Self::EXPLOSION), [`HIT`](Self::HIT),
[`BEEP`](Self::BEEP) und [`WRONG`](Self::WRONG). Ihr eigener beginnt mit [`new`](Self::new):

```ignore
// A falling tone, as if something fell down a well.
const FALL: Effect = Effect::new(Instrument::new(Wave::Triangle), Note::new("C6"), 60).slide(-250);
sound::play(FALL);
```

<!-- entry: c64_sound::Effect::BEEP en:00b7787fdf6a6f6c -->
Ein kurzer, klarer Ton, für ein Menü oder eine Taste.

`A5` auf einer Dreieckswelle, für 6/60 Sekunde.

```ignore
sound::play(Effect::BEEP);
```

<!-- entry: c64_sound::Effect::COIN en:68871bcab029dae6 -->
Zwei helle Töne: Etwas wurde gefunden.

`B5` für 5/60 Sekunde, dann `E6` für 12/60, auf einer Pulswelle.

```ignore
sound::play(Effect::COIN);
```

<!-- entry: c64_sound::Effect::EXPLOSION en:84b866e5f5ab6914 -->
Ein Krachen, das davonrollt.

Rauschen ab `F5`, langsam fallend, anderthalb Sekunden lang, und es klingt nach.

```ignore
sound::play(Effect::EXPLOSION);
```

<!-- entry: c64_sound::Effect::HIT en:6b34a2c9d95fc7f8 -->
Kurz und dumpf: Etwas trifft etwas.

Rauschen ab `A4`, fallend, für 8/60 Sekunde.

```ignore
sound::play(Effect::HIT);
```

<!-- entry: c64_sound::Effect::JUMP en:cc953b34313c0d86 -->
Ein Ton, der schnell steigt.

Ab `C4`, um 350 pro Sechzigstelsekunde steigend, für 14/60.

```ignore
sound::play(Effect::JUMP);
```

<!-- entry: c64_sound::Effect::LASER en:5331a0e3c15a855d -->
Ein heller Ton, der schnell fällt.

Ab `G#7`, um 3.800 pro Sechzigstelsekunde fallend, für 14/60.

```ignore
sound::play(Effect::LASER);
```

<!-- entry: c64_sound::Effect::WRONG en:0d92d15fb42ea975 -->
Zwei tiefe, raue Töne: Das war falsch.

`E3` für 10/60 Sekunde, dann `C3` für 20/60, auf einer Sägezahnwelle.

```ignore
sound::play(Effect::WRONG);
```

<!-- entry: c64_sound::Effect::new en:fd5fa95a5007ec90 -->
Diese Note auf diesem Instrument, für so viele Sechzigstelsekunden (1 bis 255; 60 sind eine Sekunde, auf PAL
und NTSC gleich). Dann endet die Note und klingt so lange nach, wie das Release des Instruments sagt.

[`then`](Self::then) hängt eine zweite Note an, [`slide`](Self::slide) lässt den Ton steigen oder fallen.

Bricht ab (in einem `const`: wird nicht kompiliert) bei 0.

```ignore
const DING: Effect = Effect::new(Instrument::BELL, Note::new("E6"), 30); // half a second
sound::play(DING);
```

<!-- entry: c64_sound::Effect::slide en:40765da446984a84 -->
Der Ton steigt, während er klingt, oder fällt mit einer negativen Zahl. 60-mal pro Sekunde wird dieser Wert
zur Zahl des SID für den Ton addiert: 100 ist langsam, 1.000 schnell. (`A4` hat auf PAL die Zahl 7.493, `A5`
doppelt so viel.) Der Ton bleibt beim höchsten und beim tiefsten stehen, den der SID hat.

Auf einem NTSC-C64 sind die Zahlen für denselben Ton etwa 4 % kleiner (`A4` hat 7.218); dasselbe Gleiten ist
dort also etwas schneller.

```ignore
const SIREN: Effect = Effect::new(Instrument::ORGAN, Note::new("A4"), 60).slide(120);
sound::play(SIREN);
```

<!-- entry: c64_sound::Effect::then en:fa9016f1a078183b -->
Danach eine zweite Note, für so viele Sechzigstelsekunden (1 bis 255), direkt nach der ersten und auf derselben
Stimme. Nach ihr endet die Note und klingt nach, wie bei [`new`](Self::new). Ein [`slide`](Self::slide) geht in
der zweiten Note weiter, von ihrem eigenen Ton aus.

Bricht ab (in einem `const`: wird nicht kompiliert) bei 0.

```ignore
const CUCKOO: Effect = Effect::new(Instrument::FLUTE, Note::new("G5"), 15).then(Note::new("E5"), 25);
sound::play(CUCKOO);
```

<!-- entry: c64_sound::Instrument en:ba3a234f32bff4e8 -->
Wie eine Note klingt: eine Welle ([`Wave`]), und wie sich ihre Lautstärke ändert (ihre „Hüllkurve“, siehe
[`envelope`](Self::envelope)).

Es ist das, was der SID für eine Stimme außer dem Ton braucht: die Welle, die Pulsbreite und die vier Zahlen der
Hüllkurve. Der Player schreibt sie in die Register der Stimme, wenn eine Note beginnt. Ein Instrument ist
5 Bytes groß, vom Compiler in einem `const` gemacht.

Nehmen Sie eines der fertigen, oder machen Sie Ihr eigenes:

```ignore
const HARP: Instrument = Instrument::new(Wave::Triangle).envelope(0, 10, 0, 9);
sound::start_note(Voice::V1, HARP, Note::new("C5"));
```

<!-- entry: c64_sound::Instrument::BASS en:f34bce69571a1f77 -->
Gezupft und voll: für die tiefste Spur, Oktaven 1 und 2.

`Wave::Sawtooth`, Hüllkurve 0, 9, 5, 5.

```ignore
sound::start_note(Voice::V1, Instrument::BASS, Note::new("C2"));
```

<!-- entry: c64_sound::Instrument::BELL en:b8f26cdc4c328f35 -->
Eine Glocke: Sie klingt lange nach.

`Wave::Triangle`, Hüllkurve 0, 11, 0, 11.

```ignore
sound::start_note(Voice::V1, Instrument::BELL, Note::new("C6"));
```

<!-- entry: c64_sound::Instrument::DRUM en:4cb7f480f7e02b7b -->
Ein kurzes Rauschen. Um `C4` ist es eine Trommel, um `A6` ein Becken.

`Wave::Noise`, Hüllkurve 0, 6, 0, 6.

```ignore
static DRUMS: Part = Part::new(Instrument::DRUM, notes!("C4 A6:1/2 A6:1/2 E5"));
```

<!-- entry: c64_sound::Instrument::FLUTE en:7a871c57817ec9bc -->
Weich, mit etwas Atem am Anfang.

`Wave::Triangle`, Hüllkurve 4, 6, 12, 6.

```ignore
sound::start_note(Voice::V1, Instrument::FLUTE, Note::new("C5"));
```

<!-- entry: c64_sound::Instrument::ORGAN en:1222c30b04e6fb89 -->
Am Ende so laut wie am Anfang.

`Wave::Pulse`, Hüllkurve 2, 0, 15, 5.

```ignore
sound::start_note(Voice::V1, Instrument::ORGAN, Note::new("C4"));
```

<!-- entry: c64_sound::Instrument::PIANO en:adb29bb15087ab3d -->
Angeschlagene Saiten: sofort laut, dann verklingt es.

`Wave::Pulse`, Pulsbreite 1.000, Hüllkurve 0, 9, 3, 8.

```ignore
sound::start_note(Voice::V1, Instrument::PIANO, Note::new("C4"));
```

<!-- entry: c64_sound::Instrument::STRINGS en:caec6126b2bdb3ea -->
Schwillt langsam an: für lange Noten.

`Wave::Sawtooth`, Hüllkurve 8, 8, 10, 9.

```ignore
sound::start_note(Voice::V1, Instrument::STRINGS, Note::new("G3"));
```

<!-- entry: c64_sound::Instrument::envelope en:f6635d3c6e47980a -->
Wie sich die Lautstärke ändert, die „Hüllkurve“. Vier Zahlen von 0 bis 15:

- `attack`: wie lange es bis zur vollen Lautstärke dauert: 0 sofort, 8 eine Zehntelsekunde, 15 acht Sekunden;
- `decay`: wie lange sie danach fällt: 0 sofort, 9 eine Dreiviertelsekunde, 15 ganze 24 Sekunden;
- `sustain`: bis zu dieser Lautstärke, 0 (still) bis 15 (voll). Dort bleibt sie, bis die Note endet;
- `release`: wie lange es dann nachklingt, wie `decay`, aber höchstens vier Sekunden: Der Player gibt die
  Stimme nach 255 Sechzigstelsekunden frei.

Der Hüllkurvengenerator des SID macht das von selbst, in jeder Stimme; diese Zahlen kommen in seine Register
`$D405` und `$D406` (Stimme 1). Die Zeiten, aus dem Datenblatt des SID:

| Zahl | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| attack | 2 ms | 8 ms | 16 ms | 24 ms | 38 ms | 56 ms | 68 ms | 80 ms | 100 ms | 250 ms | 500 ms | 800 ms | 1 s | 3 s | 5 s | 8 s |
| decay, release | 6 ms | 24 ms | 48 ms | 72 ms | 114 ms | 168 ms | 204 ms | 240 ms | 300 ms | 750 ms | 1,5 s | 2,4 s | 3 s | 9 s | 15 s | 24 s |

Bricht ab (in einem `const`: wird nicht kompiliert) über 15.

```ignore
const PLUCKED: Instrument = Instrument::new(Wave::Sawtooth).envelope(0, 9, 0, 0);
const SWELLING: Instrument = Instrument::new(Wave::Sawtooth).envelope(10, 0, 15, 9);
```

<!-- entry: c64_sound::Instrument::new en:a329f3c5f912a88f -->
Ein Instrument mit dieser Welle. Es setzt sofort ein, bleibt laut und endet sanft; [`envelope`](Self::envelope)
ändert das. (Seine Hüllkurve ist 0, 0, 15, 5, und eine Pulswelle hat die Breite 2.048.)

```ignore
const WHISTLE: Instrument = Instrument::new(Wave::Triangle);
```

<!-- entry: c64_sound::Instrument::pulse_width en:9df8c02d11e59b56 -->
Für [`Wave::Pulse`]: 2.048 klingt voll und hohl (so klingt es auch ohne diese Funktion), und je weiter davon
entfernt, desto dünner, wie ein Rohrblatt. Die anderen Wellen ändern sich nicht.

Die Pulswelle ist während `width` von 4.096 Teilen jeder Schwingung oben und den Rest unten: 2.048 ist eine
Rechteckwelle. Die Zahl kommt in die 12-Bit-Pulsbreitenregister der Stimme (`$D402` und `$D403` für Stimme 1).

Bricht ab (in einem `const`: wird nicht kompiliert), wenn sie nicht zwischen 1 und 4.095 liegt.

```ignore
const REED: Instrument = Instrument::new(Wave::Pulse).pulse_width(300);
```

<!-- entry: c64_sound::Note en:3c40893089c69ac8 -->
Ein Ton, nach seinem Namen: ein Buchstabe, wenn Sie mögen `#` oder `b`, und die Oktave von 0 (tief) bis 7
(hoch).

`A4` ist der Ton einer Stimmgabel, `C4` das C in der Mitte eines Klaviers. Jede Oktave beginnt mit C, also liegt
`B3` direkt unter `C4`. Es gibt 95 Töne, von `C0` bis `A#7`. Die Namen sind die englischen: Das deutsche H ist `B`,
und das deutsche B ist `Bb` (oder `A#`).

Der SID kennt keine Namen: Er spielt eine Frequenz, eine 16-Bit-Zahl in zwei Registern jeder Stimme. Der Player
hat eine Tabelle mit dieser Zahl für jeden Ton, eine für PAL und eine für NTSC, dessen SID 4 % schneller läuft:
So klingt eine Note auf jedem C64 gleich. Noten lassen sich vergleichen: Ein höherer Ton ist der größere.

```ignore
const C: Note = Note::new("C4");
const HIGHER: Note = Note::new("C5"); // one octave
const F_SHARP: Note = Note::new("F#4");
sound::start_note(Voice::V1, Instrument::PIANO, C);
```

In einem `const` findet der Compiler einen falschen Namen.

<!-- entry: c64_sound::Note::new en:e4a28f8bd288b35f -->
Der Ton mit diesem Namen, von `C0` bis `A#7`: Höher kann der SID nicht. Groß- und Kleinbuchstaben sind gleich:
`c4` ist `C4`.

Schreiben Sie es in ein `const`, dann liest der Compiler den Namen: So kostet es nichts, wenn das Programm
läuft, und ein falscher Name fällt sofort auf.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn es keinen solchen Ton gibt, oder wenn mehr als der
Name dasteht.

```ignore
const A: Note = Note::new("A4");
const E_FLAT: Note = Note::new("Eb4");
```

<!-- entry: c64_sound::Note::up en:cb3da42f1ae14161 -->
Der Ton, der so viele Tasten eines Klaviers höher liegt (die schwarzen zählen mit), oder tiefer mit einer
negativen Zahl. 12 sind eine Oktave.

Bricht ab (in einem `const`: wird nicht kompiliert) unter `C0` und über `A#7`.

```ignore
// A chord: three tones at the same time.
let c = Note::new("C4");
sound::start_note(Voice::V1, Instrument::ORGAN, c);
sound::start_note(Voice::V2, Instrument::ORGAN, c.up(4));
sound::start_note(Voice::V3, Instrument::ORGAN, c.up(7));
```

<!-- entry: c64_sound::Part en:6a4b35787e7ead21 -->
Eine Spur eines Musikstücks ([`Tune`]), gespielt von einer Stimme: ein Instrument und seine Noten, aus [`notes!`](crate::notes!).

Die erste Spur eines Stücks spielt auf Stimme 1 des SID, die zweite auf Stimme 2, die dritte auf Stimme 3. Eine
Spur braucht 11 Bytes, und ihre Noten je zwei Bytes.

```ignore
static TUNE: Tune = Tune::new(120, &[
    Part::new(Instrument::FLUTE, notes!("C4 E4 G4 C5")),
    Part::new(Instrument::BASS, notes!("C2:2 G1:2")),
]);
```

<!-- entry: c64_sound::Part::new en:48890af38b306fc6 -->
Diese Noten auf diesem Instrument. Sind andere Spuren des Stücks länger, beginnt diese wieder von vorn: Einen
Rhythmus muss man nur einmal aufschreiben. Das Stück ist so lang wie seine längste Spur.

Bricht ab (in einem `static`: wird nicht kompiliert) ohne Noten, und über 5.461 Schläge.

```ignore
static DRUMS: Part = Part::new(Instrument::DRUM, notes!("C4 A6:1/2 A6:1/2"));
```

<!-- entry: c64_sound::SidText en:f2acc9e392c99da1 -->
Ein Text aus einer `.sid`-Datei: [`SidTune::title`], [`SidTune::author`] und [`SidTune::released`]. Geben Sie
ihn mit `println!` aus, oder reichen Sie ihn an alles andere weiter, was [`Display`](core::fmt::Display)
annimmt.

Er leiht sich die Bytes der Datei, kostet also keinen Speicher. Sie werden als die Zeichen eines PCs gelesen
(Windows-1252), bis zum ersten Null-Byte.

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
let title: sound::SidText = MUSIC.title();
println!("{title}");
```

<!-- entry: c64_sound::SidTune en:504378c490ec0f51 -->
Musik aus einem Musikprogramm: eine `.sid`-Datei.

Zehntausende Musikstücke für den C64 gibt es in dieser Form, und Musikprogramme wie **GoatTracker** (für den PC)
und **SID-Wizard** (für den C64) schreiben sie. Legen Sie die Datei neben Ihr Programm, und:

```text
static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));

fn start() {
    MUSIC.play();
    // ... your program goes on, and the music plays.
}
```

[`stop_tune`](crate::stop_tune), [`is_tune_playing`](crate::is_tune_playing) und [`stop`](crate::stop)
funktionieren wie bei einem [`Tune`](crate::Tune). [`music_time`] zählt seine Schritte.

# Wie es spielt {#how-it-plays}

Eine `.sid`-Datei hat einen Kopf (wohin der Code gehört, welche Routine einen Song startet, welche ihn spielt,
wie oft) und den Maschinencode des Stücks mit seinem eigenen Player. [`play`](Self::play) kopiert den Code an
seine Adresse, ruft die Routine auf, die den Song startet, und von da an ruft der Player dieses Crates die
Abspielroutine des Stücks auf, meist 50-mal pro Sekunde, vom Timer A der CIA 1 aus, so wie das Stück es
erwartet: Ein PAL-Stück spielt auch auf NTSC in seinem Tempo. Das Stück schreibt selbst in die Register des
SID. Ihr Programm läuft währenddessen weiter.

Jeder Aufruf braucht die Zeit, die die eigene Abspielroutine des Stücks braucht, plus 82 Takte für den Player
dieses Crates.

# Die Adresse {#the-address}

Ein solches Stück ist Maschinencode, gemacht für eine bestimmte Adresse im Speicher, und es funktioniert nur
dort. **Lassen Sie Ihr Musikprogramm es für die Adresse `$A000` schreiben**: Die ist in fast jedem Programm
frei. (GoatTracker fragt danach nach F9, SID-Wizard in seinem SID-Maker.) Die meisten Stücke, die Sie finden,
sind für `$1000` gemacht, wo Ihr Programm liegt. Dann bricht [`play`](Self::play) mit einer Meldung ab. Das
Programm `sidreloc` kann viele davon an eine andere Adresse verschieben.

# Mit Klangeffekten {#with-sound-effects}

Die Musik belegt alle drei Stimmen, und [`play`](crate::play) würde währenddessen nichts tun. Mit
[`with_effects`](Self::with_effects) leihen sich Effekte eine Stimme von ihr.

# Wem gehört das Stück? {#whose-tune-is-it}

Musik gehört denen, die sie gemacht haben. Wenn Sie Ihr Programm veröffentlichen wollen, fragen Sie sie zuerst.

<!-- entry: c64_sound::SidTune::address en:d59eb0c3b46970fe -->
Die Adresse, für die es gemacht ist: wohin [`play`](Self::play) seinen Maschinencode kopiert. Ihr Programm muss
darunter enden, und dort darf kein Bild liegen (siehe „Die Adresse“ auf der Seite von [`SidTune`]).

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
println!("for ${:04X}", MUSIC.address()); // $A000
```

<!-- entry: c64_sound::SidTune::author en:38edc984e8d8471b -->
Wer es gemacht hat: die 32 Bytes des Kopfes für den Autor, wie bei [`title`](Self::title). Leer bei einem Stück
aus [`from_prg`](Self::from_prg).

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
println!("Music: {}", MUSIC.author());
```

<!-- entry: c64_sound::SidTune::from_prg en:0cb82eed2a786591 -->
Ein Stück, das ein Musikprogramm als `.prg`-Datei geschrieben hat: die zwei Bytes seiner Adresse und der
Maschinencode. Das spart 124 Bytes. GoatTracker und SID-Wizard legen die Routine, die einen Song startet, an den
Anfang, und die, die ihn spielt, 3 Bytes dahinter; das erwartet diese Funktion. Das Stück spielt mit 50 Aufrufen
pro Sekunde.

Sie kann nicht wissen, wie viele Songs es gibt; [`play_song`](Self::play_song) glaubt Ihnen also. Es hat auch
keinen [`title`](Self::title), keinen [`author`](Self::author) und kein [`released`](Self::released).

Bricht ab (in einem `static` oder `const`: wird nicht kompiliert), wenn die Datei weniger als 6 Bytes hat, oder
wenn ihre Adresse über `$FFFC` liegt.

```text
static MUSIC: SidTune = SidTune::from_prg(include_bytes!("music.prg"));
```

```ignore
// The shortest tune there is, at $A000: both routines go back at once.
static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static SILENCE: SidTune = SidTune::from_prg(&FILE);
SILENCE.play();
```

<!-- entry: c64_sound::SidTune::new en:c2633f2f7dfd6d42 -->
Ein Stück aus den Bytes seiner `.sid`-Datei. `include_bytes!` liest die Datei, wenn Ihr Programm kompiliert wird;
ihr Name zählt vom Ordner der Quelldatei aus.

In einem `static` oder `const` prüft der Compiler die Datei. Manche Stücke können nicht neben einem Programm
spielen, und dann sagt er, warum: die, die den ganzen C64 für sich brauchen (`RSID`-Dateien und solche ohne
Abspielroutine), und die für zwei oder drei SIDs.

Die Datei bleibt, wo der Compiler sie hingelegt hat, in Ihrem Programm; [`play`](Self::play) kopiert ihren Code
an die Adresse, für die er gemacht ist. Ein Stück braucht seine Größe also zweimal, während es spielt.

Bricht ab (in einem `static` oder `const`: wird nicht kompiliert), wenn die Datei keine `.sid`-Datei in der
`PSID`-Form ist, Version 1 bis 4, oder wenn sie eines dieser Stücke ist; die Meldung sagt, welcher Fall
vorliegt. Anderswo kommt der Abbruch, wenn das Programm läuft.

```text
static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid"));
```

```ignore
# static FILE: [u8; 0x7C + 3] = { let mut f = [0; 0x7F]; let h = *b"PSID\0\x02\0\x7C\xA0\0\xA0\0\xA0\x02\0\x01\0\x01"; let mut i = 0; while i < 18 { f[i] = h[i]; i += 1; } f[0x7C] = 0x60; f };
// FILE has the bytes of a file.
static MUSIC: SidTune = SidTune::new(&FILE);
println!("{} songs", MUSIC.songs());
```

<!-- entry: c64_sound::SidTune::play en:c451a2b75c1fff10 -->
Spielt das Stück: den Song, den sein Autor zuerst hören lassen will. Ein anderes Stück, das gerade spielt, hört
auf; das Programm läuft sofort weiter, und die Musik spielt nebenher.

Es kopiert den Code des Stücks an seine Adresse, ruft die Routine auf, die den Song startet (bei gesperrten
Interrupts), und stellt den Timer A der CIA 1 auf das Tempo des Stücks. Von da an gehört der Speicher dort dem
Stück, bis das Programm endet: [`mem::claim`] vergibt ihn nicht, und Bilder können dort nicht hin.

Nicht für Interrupt-Routinen. Raster-Interrupts kommen kurz zu spät, während sich das Stück vorbereitet.

# Abbruch {#panics}

Wenn etwas anderes an der Adresse des Stücks liegt (Ihr Programm, Speicher von [`mem::claim`], ein Bild), wenn
ein Teil des Stücks an den Adressen der Chips (`$D000` bis `$DFFF`) oder hinter `$FFF9` läge, oder wenn es die
Zeropage unter `$90` benutzt, die Ihrem Programm gehört. Ein Stück [`with_effects`](Self::with_effects) bricht
ab, wenn in seinem Code kein Schreibzugriff auf den SID gefunden wird. Die Meldung sagt, was zu tun ist.

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
MUSIC.play();
keyboard::wait_key();
sound::stop_tune();
```

<!-- entry: c64_sound::SidTune::play_song en:56f0162f3d57c890 -->
Spielt einen der Songs des Stücks: 1 ist der erste, [`songs`](Self::songs) der letzte. Spiele haben oft mehrere
in einer Datei: eine Titelmelodie, die Musik jedes Levels, einen Jingle für „Game Over“. Sonst wie
[`play`](Self::play).

Bricht ab, wenn es diesen Song nicht gibt (0, oder mehr als [`songs`](Self::songs)), und wie
[`play`](Self::play).

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
MUSIC.play_song(1); // while somebody plays
vic::wait_frames(100);
MUSIC.play_song(2); // the game is over
```

<!-- entry: c64_sound::SidTune::released en:853382124be0f287 -->
Wann und von wem es erschienen ist, meist ein Jahr und ein Name: die 32 Bytes des Kopfes dafür, wie bei
[`title`](Self::title). Leer bei einem Stück aus [`from_prg`](Self::from_prg).

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
println!("{}", MUSIC.released());
```

<!-- entry: c64_sound::SidTune::songs en:937a03c9031e7c37 -->
Wie viele Songs es gibt, mindestens 1, wie der Kopf der Datei sagt. (Ein Stück aus [`from_prg`](Self::from_prg)
sagt 256, da es das nicht wissen kann.) Die Nummern für [`play_song`](Self::play_song) gehen von 1 bis zu dieser
Zahl.

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
println!("{} songs", MUSIC.songs());
```

<!-- entry: c64_sound::SidTune::title en:3fbfb723c6f0fdfc -->
Wie es heißt, für [`println!`](https://doc.rust-lang.org/std/macro.println.html) und Verwandte: die 32 Bytes des
Dateikopfes für den Titel, bis zum ersten Null-Byte. Leer bei einem Stück aus [`from_prg`](Self::from_prg).

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
println!("You hear {} by {}", MUSIC.title(), MUSIC.author());
```

<!-- entry: c64_sound::SidTune::with_effects en:784db85bcd52662a -->
Das Stück teilt sich den SID mit den Klangeffekten von [`play`](crate::play) und den Noten von
[`start_note`](crate::start_note): Während einer davon klingt, hat er eine Stimme des Stücks für sich.
[`set_volume`](crate::set_volume) wirkt dann auch auf das Stück.

Der erste Effekt nimmt Stimme 3; legen Sie also dorthin, was man am wenigsten vermisst, zum Beispiel die
Akkorde, und die Melodie in Stimme 1.

```ignore
# static FILE: [u8; 9] = [0x00, 0xA0, 0x60, 0, 0, 0x8D, 0x18, 0xD4, 0x60];
// FILE has the bytes of a file.
static MUSIC: SidTune = SidTune::from_prg(&FILE).with_effects();
MUSIC.play();
sound::play(Effect::LASER);
```

Für Experten: In seinem Maschinencode werden alle `sta`, `stx` und `sty` mit einer Adresse von `$D400` bis
`$D418` so geändert, dass sie in einen Puffer schreiben, und der Player kopiert diesen in den SID. Das
funktioniert bei den üblichen Playern. Es funktioniert nicht bei denen, die in einem Aufruf zweimal in ein
Register schreiben und beide Werte brauchen, oder die die Adresse des SID berechnen. Das Kopieren des Puffers
kostet 280 Takte bei jedem Aufruf (gezählt in `asm/player.s`).

[`play`](Self::play) bricht ab, wenn es keinen solchen Befehl im Stück findet.

<!-- entry: c64_sound::Step en:c528cc692c1211ac -->
Eine Note oder Pause einer Spur ([`Part`]), mit ihrer Länge: zwei Bytes im Programm. Sie bekommen sie von
[`notes!`](crate::notes!), das sie aus einem Text liest; anders lässt sich keine machen.

```ignore
static THREE: &[sound::Step] = notes!("C4 E4 G4");
```

<!-- entry: c64_sound::Tune en:50658efb0238dcf4 -->
Musik für [`play_tune`](crate::play_tune): eine bis drei Spuren ([`Part`]), die zusammen spielen, in einem
Tempo in Schlägen pro Minute.

Alles macht der Compiler in einem `static`; wenn das Programm läuft, liest der Player die Noten von dort,
60-mal pro Sekunde. Ein Stück hat auf PAL und NTSC dasselbe Tempo. Für Musik aus einem Musikprogramm nehmen
Sie stattdessen einen [`SidTune`](crate::SidTune).

```ignore
static TUNE: Tune = Tune::new(140, &[Part::new(Instrument::PIANO, notes!("C5 A4 F4 A4 | C5 A4 F4:2"))]);
sound::play_tune(&TUNE);
```

<!-- entry: c64_sound::Tune::new en:21b2e0feeb789526 -->
Ein Stück in diesem Tempo, in Schlägen pro Minute (20 bis 300): 60 ist langsam, 120 wie ein Marsch, 180
schnell. An seinem Ende beginnt es von vorn, bis Sie es anhalten; siehe [`once`](Self::once).

Bricht ab (in einem `static`: wird nicht kompiliert) bei einem anderen Tempo, oder wenn es nicht eine bis drei
Spuren sind.

```ignore
static TUNE: Tune = Tune::new(120, &[Part::new(Instrument::ORGAN, notes!("C4 D4 E4 C4"))]);
```

<!-- entry: c64_sound::Tune::once en:14f0601610ec9164 -->
Das Stück spielt nur einmal und hört dann von selbst auf: für eine Fanfare oder einen Jingle. Danach sagt
[`is_tune_playing`](crate::is_tune_playing) `false`.

```ignore
static FANFARE: Tune = Tune::new(160, &[Part::new(Instrument::ORGAN, notes!("G4:1/2 G4:1/2 G4:1/2 C5:2"))]).once();
sound::play_tune(&FANFARE);
while sound::is_tune_playing() {}
```

<!-- entry: c64_sound::Wave en:67e4d76f12e88d8b -->
Die Form eines Tons: das, was eine Flöte anders klingen lässt als eine Trompete.

Jede Stimme des SID erzeugt eine von vier Wellen; ihr Steuerregister (`$D404` für Stimme 1) hat für jede ein
Bit. [`Instrument::new`] nimmt eine davon.

```ignore
let soft = Instrument::new(Wave::Triangle); // like a flute
let sharp = Instrument::new(Wave::Sawtooth); // like a trumpet or a violin
let hollow = Instrument::new(Wave::Pulse); // like a clarinet; pulse_width changes it
let drum = Instrument::new(Wave::Noise); // wind, drums and explosions
```

<!-- entry: c64_sound::Wave::Noise en:75fb3be9eae9f8f6 -->
Kein Ton, sondern ein Rauschen. Hohe Noten zischen hell, tiefe rumpeln: Trommeln, Wind, Explosionen. Bit 7
(`$80`).

<!-- entry: c64_sound::Wave::Pulse en:e185212beae16ed7 -->
Von hohl bis dünn, siehe [`Instrument::pulse_width`]: Orgeln, Klarinetten, die typische Melodiestimme des C64.
Bit 6 (`$40`).

<!-- entry: c64_sound::Wave::Sawtooth en:b58f0c26c0a79dad -->
Hell und scharf: Blechbläser, Streicher, ein Bass, der sich durchsetzt. Bit 5 (`$20`).

<!-- entry: c64_sound::Wave::Triangle en:ffa4a65d9721e52f -->
Weich und rund: Flöten, Pfeifen, Glocken. Bit 4 (`$10`) des Steuerregisters.

<!-- entry: c64_sound::end_note en:7f79de63840d4046 -->
Beendet die Note von [`start_note`] auf dieser Stimme: Sie klingt aus, wie das Release ihres Instruments es sagt
(siehe [`Instrument::envelope`]), und dann ist die Stimme wieder frei. Ohne eine solche Note geschieht nichts.
Eine Note, die noch nicht begonnen hat, ist trotzdem zu hören, so kurz wie möglich.

```ignore
sound::start_note(Voice::V2, Instrument::STRINGS, Note::new("D4"));
vic::wait_frames(100);
sound::end_note(Voice::V2);
```

<!-- entry: c64_sound::is_tune_playing en:dc3e7a8b5371a4ca -->
Ob ein Stück spielt: eines von [`play_tune`] oder ein [`SidTune`](crate::SidTune). `true` ab dem Aufruf, der es
startet, `false` nach [`stop_tune`] oder [`stop`]. Ein Stück, das nur einmal spielt ([`once`](Tune::once)),
endet von selbst, und dann sagt dies `false`: Warten Sie darauf, dann geschieht das Nächste, wenn die Musik
vorbei ist.

```ignore
while sound::is_tune_playing() {
    vic::BORDER.write(Color::Red);
    vic::wait_frames(10);
    vic::BORDER.write(Color::Green);
    vic::wait_frames(10);
}
```

<!-- entry: c64_sound::music_time en:ecb427c624aac43d -->
Die Uhr der Musik: wie viele Momente des [`SidTune`], der gerade spielt, seit seinem
[`play`](SidTune::play) vergangen sind, einer bei jedem Aufruf seiner Abspielroutine: 50 pro Sekunde bei den
meisten Stücken, auf PAL und NTSC gleich. Warten Sie darauf, um etwas im Takt der Musik geschehen zu lassen,
wie Demos es tun (`c64::demo`): Die Uhr zählt weiter, während das Programm lädt oder beschäftigt ist, also kommt
nichts zu spät oder gar nicht. Nach 65.535 (etwa 22 Minuten) beginnt sie wieder bei 0.

Nur ein `SidTune` zählt hier, kein [`Tune`](crate::Tune). Wenn die Musik aufhört, steht die Uhr still. Es sind
zwei Bytes, die der Player hochzählt; sie zu lesen sperrt keine Interrupts und kostet nur ein paar Takte.

```ignore
# static FILE: [u8; 6] = [0x00, 0xA0, 0x60, 0, 0, 0x60];
static MUSIC: SidTune = SidTune::from_prg(&FILE); // FILE has the bytes of a file
MUSIC.play();
while sound::music_time() < 8 * 50 {} // the first 8 seconds
vic::BORDER.write(Color::White); // the drums come in
```

<!-- entry: c64_sound::notes! en:8da54a0ab8d78d97 -->
Noten als Text: eine Liste von Schritten ([`Step`](crate::Step)) für eine Spur ([`Part`](crate::Part)).

- Eine **Note** ist ihr Name mit der Oktave: `C4`, `F#3`, `Eb5` (siehe [`Note`](crate::Note)). Sie dauert einen
  Schlag.
- Eine andere **Länge** steht hinter einem Doppelpunkt: `C4:2` dauert zwei Schläge, `C4:1/2` einen halben
  Schlag, `C4:3/2` anderthalb. Auch `1/3`, `1/4`, `1/6` und `1/12` sind möglich; 21 Schläge sind die längste.
- `-` ist eine **Pause**, `-:2` eine längere.
- `|` tut nichts. Setzen Sie einen zwischen die Takte, damit Sie sich nicht verirren.

```ignore
static MELODY: Part = Part::new(Instrument::PIANO, notes!("E4 E4 F4 G4 | G4:3/2 F4:1/2 E4 | - G4:2"));
```

Der Compiler liest den Text. Ist ein Fehler darin, wird das Programm nicht kompiliert, und die Meldung sagt, was
falsch ist. Im Programm braucht jede Note nur zwei Bytes, einen [`Step`](crate::Step).

<!-- entry: c64_sound::play en:fd439cebfb4c22f8 -->
Spielt einen Klangeffekt, neben allem anderen: eine Münze, einen Sprung, einen Laser. Das Programm läuft sofort
weiter.

Der Effekt wartet in einer Warteschlange, und der Player startet ihn innerhalb einer Sechzigstelsekunde (2/60,
wenn seine Stimme noch klingt). Er nimmt sich selbst eine Stimme: eine stille, wenn es eine gibt, sonst eine,
die gerade ausklingt, sonst eine des Musikstücks (zuerst die seiner letzten Spur; schreiben Sie die Melodie also
als erste), sonst die, deren Effekt als erster vorbei ist. Die Spur des Stücks ist auf dieser Stimme still,
solange der Effekt klingt. Noten von [`start_note`] werden nie unterbrochen: Solange alle drei Stimmen eine
halten, fallen Effekte weg. Mehr als fünf in derselben Sechzigstelsekunde sind zu viele: Der Rest fällt
ebenfalls weg.

Während ein [`SidTune`](crate::SidTune) spielt, sind Effekte nur zu hören, wenn er
[`with_effects`](crate::SidTune::with_effects) spielt.

Sie dürfen es auch aus einer Interrupt-Routine aufrufen.

```ignore
if joystick::port2().fire() {
    sound::play(Effect::LASER);
}
```

Siehe auch [`Effect`] für die fertigen und Ihre eigenen, [`start_note`] für eine Note, die so lange dauert, wie
Sie wollen.

<!-- entry: c64_sound::play_tune en:65e450d25ca205d5 -->
Spielt ein Musikstück, von seinem Anfang an. Ein anderes, das gerade spielt, hört auf, auch ein
[`SidTune`](crate::SidTune). Spur 1 bekommt Stimme 1, und so weiter. Das Programm läuft sofort weiter; der
Player spielt das Stück neben allem anderen. Seine ersten Noten klingen innerhalb von 4/60 Sekunde: Der Player
macht zuerst die Stimmen bereit (siehe die Übersicht des Crates, „Hard Restart“).

Es wiederholt sich bis [`stop_tune`] oder [`stop`], außer es wurde mit [`once`](Tune::once) gemacht. Effekte
von [`play`] leihen sich die Stimme seiner letzten Spur, wenn keine andere frei ist. [`is_tune_playing`] sagt,
ob es noch läuft.

```ignore
static TUNE: Tune = Tune::new(100, &[Part::new(Instrument::PIANO, notes!("C4 E4 G4 | F4 D4 B3"))]);
sound::play_tune(&TUNE);
```

<!-- entry: c64_sound::set_volume en:1e62225fdbe06c8a -->
Die Lautstärke von allem, 0 (still) bis 15. Sie beginnt bei 15 und ändert sich sofort.

Der SID hat eine Lautstärke für alle drei Stimmen: die unteren vier Bits seines Registers `$D418`. Diese
Funktion schreibt sie, und der Player hält sie von jetzt an fest.

(Ein [`SidTune`](crate::SidTune) setzt sie, wie es ihm gefällt, viele Male pro Sekunde, außer er spielt
[`with_effects`](crate::SidTune::with_effects).)

Bricht über 15 ab.

```ignore
// The music disappears slowly.
for volume in (0..15).rev() {
    sound::set_volume(volume);
    vic::wait_frames(5);
}
sound::stop();
sound::set_volume(15); // for the next one
```

<!-- entry: c64_sound::start_note en:f15dd57be539d428 -->
Startet eine Note auf dieser Stimme, [`V1`](Voice::V1), [`V2`](Voice::V2) oder [`V3`](Voice::V3). Sie klingt
bis [`end_note`]: für ein Klavier auf der Tastatur, oder einen Motor, der brummt, solange der Joystick gedrückt
ist.

Die Stimme gehört von jetzt an dem Programm: Effekte nehmen sie nicht, und eine Spur eines Stücks, die dort
spielt, ist still, bis die Note endet. Die Note beginnt innerhalb einer Sechzigstelsekunde, oder 2/60, wenn die
Stimme noch klingt. Während ein [`SidTune`](crate::SidTune) ohne [`with_effects`](crate::SidTune::with_effects)
spielt, geschieht nichts.

Für eine Note mit fester Länge ist ein [`Effect`] mit [`play`] einfacher. Um die Register des SID selbst zu
steuern, siehe [`c64_sys::sid`]; benutzen Sie diese Stimme dann hier nicht.

```ignore
// A piano with one key.
loop {
    if joystick::port2().fire() {
        sound::start_note(Voice::V1, Instrument::PIANO, Note::new("C4"));
        while joystick::port2().fire() {}
        sound::end_note(Voice::V1);
    }
}
```

<!-- entry: c64_sound::stop en:ca2d0cf83f02817b -->
Stille: beendet das Musikstück (auch einen [`SidTune`](crate::SidTune)), alle Effekte und die Noten von
[`start_note`], innerhalb einer Sechzigstelsekunde. Nichts klingt aus: Die Stimmen werden abgeschnitten.
[`stop_tune`] beendet nur das Stück.

Die Lautstärke von [`set_volume`] bleibt, wie sie ist.

```ignore
sound::play(Effect::EXPLOSION);
vic::wait_frames(10);
sound::stop(); // the game is paused
```

<!-- entry: c64_sound::stop_tune en:8d1ee90fbf876d1e -->
Hält das Stück von [`play_tune`] oder einen [`SidTune`](crate::SidTune) an, innerhalb einer
Sechzigstelsekunde. Die letzten Noten eines Stücks klingen aus, wie ihr Instrument es tut; die eines `SidTune`
enden sofort. Effekte und die Noten von [`start_note`] laufen weiter. [`stop`] beendet alles.

```ignore
# static TUNE: Tune = Tune::new(100, &[Part::new(Instrument::PIANO, notes!("C4 E4 G4"))]);
sound::play_tune(&TUNE);
keyboard::wait_key();
sound::stop_tune();
```
