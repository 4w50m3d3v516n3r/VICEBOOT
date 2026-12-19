# Tech-Tech: jede Rasterzeile eines Logos an ihrem eigenen Platz {#tech-tech-every-line-of-a-logo-at-its-own-place}

[`c64::fx::TechTech`], [`fx::tech_tech`], [`fx::tech_tech_late`], [`fx::TECH_TECH_LINES`] · Code: [`c64-rs/c64-fx/asm/techtech.s`](../../../../c64-rs/c64-fx/asm/techtech.s),
[`c64-rs/c64-fx/src/techtech.rs`](../../../../c64-rs/c64-fx/src/techtech.rs) · Tests: `c64rs-fx_techtech`, `c64rs-fx_techtech_band`, Bildtests `fx_techtech`
und `fx_techtech_end` · Beispiel [`tech_tech`](../../../../c64-rs/c64-fx/examples/tech_tech.rs) · Entscheidung: [ADR 0070](../../../adr/0070-tech-tech.md)

![Das Beispiel `tech_tech`: "C64" aus Kugeln, jede Rasterzeile schwingt für sich](../../../../c64-rs/c64-fx/examples/tech_tech.png)

## Was Sie sehen {#what-you-see}

Ein großes Logo, das wie eine Fahne im Wind weht: Jede seiner Rasterzeilen gleitet für sich zur Seite, die oberste
in die eine Richtung, die mittlere in die andere, und die Welle läuft 50-mal pro Sekunde hindurch. Tech-Tech ist
einer der ältesten Demo-Effekte und einer der überraschendsten, denn das Logo besteht aus *Zeichen*: Der
Bildschirm enthält Codes, keine Punkte, und die bewegen sich überhaupt nicht.

Die Quellen: Pasi 'Albert' Ojalas Artikel in [C=Hacking #7](https://codebase.c64.org/doku.php?id=magazines:chacking7)
(1991), mit Zeichensätzen, und Compyx' [Tech-Tech mit einer FLI-Routine](https://codebase.c64.org/doku.php?id=base:techtech_fli)
(2016), mit 14 Bildschirmen und einer Bad Line in jeder Rasterzeile. Wir haben beide gelesen; der Code hier ist
unser eigener und geht Alberts Weg.

## Zwei Register in jeder Rasterzeile {#two-registers-in-every-line}

**Das feine Scrollen.** Die untersten drei Bits von `$D016` schieben das ganze Bild um 0 bis 7 Punkte nach rechts.
Schreiben Sie es in jeder Rasterzeile, und jede Rasterzeile hat ihre eigene Verschiebung: Das ist
[`copper::wave`](../../../../c64-rs/c64lib-copper64/src/copper.rs). Acht Punkte sind keine große Welle.

**Der Zeichensatz.** Für mehr steckt der Trick darin, *wann* der VIC was liest. Die 40 Codes einer Zeile liest er
nur in deren erster Rasterzeile, der *Bad Line*, und behält sie. Aber die **Punkte** jedes Zeichens liest er in
jeder Rasterzeile, aus dem Zeichensatz, den `$D018` in diesem Augenblick nennt. Wechselt der Zeichensatz also von
einer Rasterzeile zur nächsten, zeigen dieselben Codes andere Punkte. Legen Sie das Logo in mehrere Zeichensätze,
jeden 8 Punkte (ein Zeichen) weiter rechts als den vorigen, und eine Rasterzeile des Logos bewegt sich um 8 Punkte,
wenn ihr Zeichensatz wechselt. Zeichensatz und feines Scrollen zusammen: Mit 8 Zeichensätzen kann eine Rasterzeile
bei 0 bis 63 Punkten stehen.

Der Bildschirm bekommt eigene Codes für das Logo: in einer Zeile `width + sets - 1` Codes nebeneinander, weil das
Logo im letzten Zeichensatz so weit reicht. Code 0 ist leer. Das Logo braucht also `rows × (width + sets - 1)`
Codes, höchstens 255: 8 Zeilen zu 24 mit 8 Zeichensätzen, 6 Zeilen zu 35. In jedem Zeichensatz sind das die ersten
`8 × (1 + codes)` Bytes; sind es 1 KB oder weniger, kann der Bildschirm in der zweiten Hälfte eines Zeichensatzes
wohnen, und 8 Zeichensätze und der Bildschirm passen in die 16 KB des VIC.

## Die Routine: 22 Takte pro Rasterzeile {#the-routine-22-cycles-a-line}

Die beiden Schreibzugriffe müssen kommen, bevor der VIC die ersten Punkte der Rasterzeile liest, in Takt 15. Die
Routine schreibt `$D016` in Takt 2 und `$D018` in Takt 10. In einer Bad Line ist das gerade rechtzeitig: Von Takt 11
bis 53 hat der VIC den Prozessor, und ein Schreibzugriff in Takt 10 geht noch durch. Nach den Takten des VIC
schreibt die Routine sofort die Werte der nächsten Rasterzeile (Takte 2 und 6 dieser Rasterzeile auf PAL, 0 und 4
auf NTSC), ohne zu warten.

Zwischen den Rasterzeilen wartet sie wie [die Listen von Copper](../../../../c64-rs/c64lib-copper64/asm/copper.s):
Sie liest den Timer, den `irq::start_stable_timer` laufen lässt, und rutscht bis Takt N − 1, so dass eine
Rasterzeile, die ein paar Takte zu spät begann, in der nächsten nichts kostet. Die Schleife von Copper braucht in
einer Rasterzeile 36 Takte für ihre eigene Arbeit, weil sie zählt: die verbleibenden Rasterzeilen und die
Rasterzeilen bis zur nächsten Bad Line. Das Tech-Tech zählt nichts:

- **Die Bits 6 und 7 von `$D016` bedeuten dem VIC nichts**, also kann die Tabelle sie mitführen. Bit 6 markiert
  eine Bad Line, Bit 7 die Rasterzeile nach dem Band.
- So ist eine Rasterzeile `stx $d016`, `lda`, `sta $d018`, `iny`, `ldx` den nächsten Wert, `cpx #$40`, `bcs`:
  **22 Takte**, und das Warten. Was von den 63 übrig bleibt, dürfen Sprites nehmen (unten).
- Die Rasterzeile nach dem Band bekommt die alten Werte beider Register, mit Bit 7, aus derselben Tabelle. Sie
  steht dort zweimal: Nach einer Bad Line schreibt die Routine die Werte der nächsten Rasterzeile, ohne zu fragen,
  und war die Bad Line die letzte des Bands, ist diese nächste Rasterzeile die danach.

**Wo die Bad Lines liegen**, hängt davon ab, wo das Band ist, und vom vertikalen Scrolling. Die Routine rechnet es
aus, wenn ihr Interrupt kommt, und teilt es in zwei Bytes mit; `set` markiert die Bad Lines in dem Puffer, den es
als Nächstes füllt, und schreibt diese zwei Bytes als Kennung hinein. Die Routine prüft die Kennung: Passt sie
nicht (im ersten Bild nach `show` oder nachdem sich das vertikale Scrolling geändert hat), lässt sie dieses Bild in
Ruhe, und das nächste stimmt. Eine erste Version markierte die Rasterzeilen im Interrupt selbst und brauchte zu
lange: Auf PAL war sie nicht rechtzeitig fertig.

**Zwei Puffer.** `set` füllt den Puffer, den die Routine nicht liest, benennt ihn, und die Routine übernimmt ihn,
wenn ihr Interrupt kommt. Bevor es den anderen wieder füllt, wartet `set`, bis die Routine den letzten übernommen
hat: Es wartet also auch auf das Bild, einmal pro Bild, wie `vic::wait_frames(1)`. Die Werte kommen aus einer
Tabelle der 64 Plätze, die `show` schreibt: 33 Takte pro Rasterzeile in einer kleinen 6502-Schleife
(`c64_fx_techtech_fill`). **48 Rasterzeilen brauchen 1.928 Takte, 120 Rasterzeilen 4.304**
(`c64rs-fx_techtech`); eine Version in Rust brauchte 4.855 und 11.695, und ein Band von 120 Rasterzeilen lief dann
mit 25 Bildern pro Sekunde.

## Timing, gemessen {#timing-measured}

Der Interrupt kommt 13 Rasterzeilen vor dem Band; von dort bis zum Ende des Bands gehört der Prozessor der Routine.
Die Listen von Copper kommen 11 Rasterzeilen früher; mit ihnen erreichte die Routine ihr Warten auf PAL zu spät,
wenn das Band direkt nach einer Bad Line begann: Der Bildtest `fx_techtech_end` zeigte die erste Rasterzeile des
Bands an Platz 0 und ihre zweite halb rechts. Mit 13: 0 falsche Punkte auf allen drei Maschinen.

`fx::tech_tech_late` zählt die Bilder, in denen das Band zu spät begann oder in der falschen Rasterzeile endete.
Alle Messungen sind 40 Bilder mit neuen Plätzen vor jedem (`c64rs-fx_techtech_band`):

| Band | PAL | NTSC | altes NTSC |
|---|---|---|---|
| erste Rasterzeile eine Bad Line, die danach auch (115, 48 Rasterzeilen) | 0 zu spät | 0 | 0 |
| nach einer Bad Line, letzte Rasterzeile eine Bad Line (116, 40 Rasterzeilen) | 0 | 0 | 0 |
| 120 Rasterzeilen (100 bis 219) | 0 | 0 | 0 |
| ganz unten (240 bis 250), ganz oben (30 bis 50), eine Rasterzeile | 0 | 0 | 0 |
| von einem anderen Eintrag aufgehalten (die Positivkontrolle) | 40 von 40 | 40 von 40 | 39 von 39 |

Und die Bilder, in den Bildtests (Logo aus 6 × 30 in 4 Zeichensätzen, Plätze `sine(15, 15)[6i]`): **0 falsche
Punkte** von 64.000 auf PAL, NTSC und altem NTSC, für beide Bänder. Das Band um eine Rasterzeile versetzt, als
Kontrolle, ergibt 3.912 und 2.837.

## Sprites nehmen sich ihre Takte {#sprites-take-their-cycles}

Jedes Sprite, das in einer Rasterzeile gezeichnet wird, nimmt 2 Takte davon, und der VIC verlangt den Bus 3 Takte
vor einer Gruppe: die Sprites 0 bis 2 am Ende einer Rasterzeile, 3 bis 7 an ihrem Anfang, genau dort, wo die
Routine schreibt. Verspätete Bilder von 40, mit den Sprites in den Rasterzeilen 110 bis 151:

| Sprites | PAL | NTSC | altes NTSC |
|---|---|---|---|
| irgendeines davon | 0 | 0 | 0 |
| Sprite 5, 6 oder 7, in der Bad Line direkt vor einem Band (116) | 27 | 0 | 0 |
| 0-1, 3-4, 0+7, 0-2, 3-5 | 0, wenn das Band nicht direkt nach einer Bad Line mit ihnen beginnt | 0 | 0 |
| 0-3 | 40 | 0 | 0 |
| alle 8 | 40 | 40 | 40 |

In einer Bad Line direkt vor dem Band rechnet `c64_beam_wait` damit, dass der VIC 43 Takte nimmt; mit denen eines
Sprites nimmt er mehr. Also: **Halten Sie Sprites aus dem Band und den zwei Rasterzeilen davor heraus**; ein Sprite
in den Rasterzeilen des Bands ist in Ordnung, wo keine Bad Line mit ihm direkt vor dem Band kommt. Mit mehr kann der
linke Rand mancher Rasterzeilen zu spät kommen, auch wenn das Bild nicht als verspätet gezählt wird.

## Benutzung {#using-it}

```rust
# const SETS: [u16; 7] = [0xC000, 0xC800, 0xD000, 0xD800, 0xE000, 0xE800, 0xF000];
# const SCREEN: u16 = 0xF800;
# static FONT: [u8; 16] = [0; 16];
# static LOGO: [u8; 192] = [0; 192];
# static WAVE: [u8; 256] = fx::sine(28, 27);
# let mut places = [0u8; 64];
# let mut angle = 0u8;
static LIST: Copper<1> = Copper::new([fx::tech_tech(115, 64)]); // rows 8 to 15
let mut tech = fx::TechTech::new(&SETS, SCREEN);                // 1 to 8 sets, one bank
tech.show(&FONT, &LOGO, 24, 8, 5);                               // logo of 24 × 8 codes at row 8, column 5
VideoLayout::text(SCREEN, SETS[0]).apply();                      // outside the band: place 0
LIST.start();
loop {
    fx::sample(&WAVE, angle, 2, &mut places);                    // 0 to reach() - 1
    tech.set(&places);                                           // waits for the picture
    angle = angle.wrapping_add(2);
}
```

- Die Rasterzeilen des Bands sollten die des Logos sein: `fx::tech_tech(51 + 8 * row, 8 * rows)` mit dem
  vertikalen Scrolling auf 3. Ein Band zur Zeit: Die Tabellen gehören der Routine.
- `places` hat einen Eintrag pro Rasterzeile des Bands. Mit weniger behalten die Rasterzeilen darunter frühere
  Plätze.
- Die Farben kommen aus dem Farb-RAM; `show` nimmt die 38/40 Spalten und Multicolor von `$D016`, wie sie sind.
- `set` wartet auf das Band; läuft der Eintrag nicht, wartet der zweite Aufruf ewig: `ready()` sagt, ob er warten
  würde.
- `show` schreibt die Zeichensätze mit `mem::ram_copy_in`, auch unter die Chips und das KERNAL: etwa 270.000 Takte
  für 8 Zeichensätze eines Logos aus 4 Zeilen zu 24. Tun Sie es einmal.

## Ausprobieren {#try-it}

`cargo xtask c64 tech_tech` baut das Beispiel: "C64" aus Kugeln, eine für jeden Punkt der eigenen Buchstaben des
C64, in 7 Zeichensätzen (56 Punkte Reichweite), auf einer halben Sinuswelle, die hindurchläuft. Ändern Sie die `2`
in `fx::sample` in 4, und das Logo verdreht sich zur Kursivschrift; in 1, und es biegt sich wie ein Schilfrohr.
