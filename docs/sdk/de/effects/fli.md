# FLI und AFLI: eine Farbe für jede Rasterzeile {#fli-and-afli-a-colour-for-every-line}

[`c64::fx::Fli`], [`c64::fx::fli`], [`c64::fx::fli_late`] · Code: [`c64-rs/c64-fx/asm/fli.s`](../../../../c64-rs/c64-fx/asm/fli.s) · Test: `c64rs-fx_fli`,
Bildtests `fx_fli` und `fx_afli`, Beispiel [`aurora`](../../../../c64-rs/c64-fx/examples/aurora.rs) · das Werkzeug für das Bild: `tools/make_fli.py` · Entscheidung: [ADR 0064](../../../adr/0064-fli.md)

![Das Beispiel `aurora`: Nordlichter über einem See, mit anderen Farben in jeder Rasterzeile](../../../../c64-rs/c64-fx/examples/aurora.png)

## Was Sie sehen {#what-you-see}

Eine C64-Bitmap bekommt ihre Farben quadratweise. In Hires haben je 8 × 8 Punkte zwei Farben. In Multicolor haben
4 × 8 (doppelt breite) Punkte drei eigene plus den Hintergrund. Ein blauer Himmel mit einem orangefarbenen
Sonnenuntergang im selben Quadrat aus 8 Rasterzeilen lässt sich nicht zeichnen.

FLI ("Flexible Line Interpretation") gibt jeder *Rasterzeile* des Quadrats ihre eigenen Farben. Je 4 × 1 Punkte
haben drei eigene Farben und einen Hintergrund, der sich von Rasterzeile zu Rasterzeile ändert. In Hires (AFLI)
haben je 8 × 1 Punkte zwei. Bilder sehen aus, als hätte der C64 ein viel feineres Farbraster.

```rust
# #![no_std]
# #![no_main]
# use c64::prelude::*;
c64::main!(start, stack_top = 0xC000); // the picture needs $C000 to $DFFF

static TABLE: [Raster; 1] = [fx::fli()];

fn start() {
    let file = mem::claim(17_474).into_slice(0);
    // ... load an FLI Graph file (.bml) into it, with the IRQ loader for example ...
    fx::Fli::new(file).show();
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
}
```

Das Beispiel [`aurora`](../../../../c64-rs/c64-fx/examples/aurora.rs) macht genau das und zeigt Nordlichter über
einem See.

## Woher die Farben kommen {#where-the-colours-come-from}

Im Bitmap-Modus findet der VIC die Farben jedes Quadrats im **Bildschirmspeicher** (den 1.000 Bytes, die im
Textmodus Zeichen enthalten): Die oberen 4 Bits sind eine Farbe, die unteren 4 eine andere. In Multicolor liefert
das **Farb-RAM** bei `$D800` die dritte. Den Bildschirmspeicher liest der VIC in einer **Bad Line**, der ersten
Rasterzeile jeder Zeichenzeile. Er hält den Prozessor 40 Takte lang an, liest 40 Bytes und behält sie für die
nächsten 8 Rasterzeilen in einem kleinen Speicher (die "c-Zugriffe", Christian Bauers Artikel über den VIC-II,
Abschnitt 3.5).

Zwei Tatsachen machen FLI möglich:

1. Eine Rasterzeile ist eine Bad Line, wenn die untersten 3 Bits ihrer Nummer gleich **YSCROLL** sind, den
   untersten 3 Bits von `$D011`. Das Programm kann YSCROLL in jeder Rasterzeile ändern. Also kann es *jede*
   Rasterzeile zur Bad Line machen, und der VIC liest dann in jeder Rasterzeile 40 neue Farbbytes.
2. Welchen Bildschirmspeicher der VIC liest, bestimmt `$D018`. Mit 8 Bildschirmspeichern und einem neuen `$D018` in
   jeder Rasterzeile bekommt jede Rasterzeile eines Quadrats ihre Farben aus einem eigenen Bildschirmspeicher.

Die Punkte selbst ändern sich nicht: Die Bitmap bei `$E000` wird gelesen wie immer. Der **Zeilenzähler** des VIC
(RC, 0 bis 7), der die Rasterzeile unter den 8 Bytes jedes Quadrats auswählt, muss weiterzählen. Würde eine Bad
Line ihn neu starten, zeigte jede Rasterzeile die Punkte der obersten.

## Der Takt, auf den es ankommt {#the-cycle-that-does-it}

Bauers Artikel (Abschnitte 3.7.2 und 3.14.3) nennt die Regel: In der ersten Hälfte von Takt 14 jeder Rasterzeile
(unser Takt 13; c64-irq zählt ab 0) setzt der VIC RC auf 0, wenn diese Rasterzeile in diesem Augenblick eine Bad
Line ist. Ab Takt 15 (unser 14) liest er Farben (c-Zugriffe), wenn dann eine Bad Line vorliegt.

Also muss der Schreibzugriff auf `$D011` **in der zweiten Hälfte unseres Takts 13** landen, der Hälfte des
Prozessors. Wenn der VIC wegen RC nachsieht, ist die Rasterzeile noch keine Bad Line: RC zählt weiter. Einen Takt
später ist sie eine Bad Line: Der VIC liest die Farben.

Das hat einen Preis. Der VIC muss dem Prozessor 3 Takte im Voraus sagen, dass er den Bus will (BA low), aber die
Entscheidung fiel erst jetzt. Die ersten drei c-Zugriffe geschehen also, während der Prozessor noch den Bus hat, und
sie lesen `$FF`: **Hellgrau** als beide Bildschirmfarben. Die 4 Bits des Farb-RAM kommen über andere Datenleitungen,
die offen sind (Bauer, 3.14.6), aber nicht von der eigenen Stelle der Zelle: irgendeine Farbe. Das ist der berühmte
**FLI-Bug**: Die linken 24 Punkte jeder Rasterzeile von 52 bis 247 zeigen Müll. Nur der Hintergrund stimmt dort.
Gute FLI-Bilder zeichnen in diesen 24 Punkten nur Hintergrund (`tools/make_fli.py` tut das) oder decken sie mit
Sprites ab.

Wir haben es gemessen, mit dem Bildtest `fx_fli`. Jedes Bitmap-Byte hat dort seine vier Farben der Reihe nach, und
jede zweite Rasterzeile hat sie in umgekehrter Reihenfolge. In jeder Rasterzeile einer Zeichenzeile unterscheiden
sich die Bildschirmfarben. Ein Skript liest das Bild von VICE Punkt für Punkt (ohne seinen PAL-Filter) und prüft,
dass jede Rasterzeile ihren Bildschirmspeicher hat, ihre Punktzeile und den Bug in genau den Spalten 0 bis 2:

| Schreibzugriff auf `$D011` in unserem Takt | Ergebnis |
|---|---|
| 12 (einer zu früh) | jede Rasterzeile zeigt die Punkte von Zeile 0 (RC zurückgesetzt), Bug nur in den Spalten 0 und 1 |
| **13** | **alle 200 Rasterzeilen richtig, Bug in den Spalten 0 bis 2, auf PAL und beiden NTSC-Maschinen** |
| 14 (einer zu spät) | Bug in den Spalten 0 bis 3 |

13 ist der einzige richtige Takt: der schmalste Bug, der möglich ist.

## Die Routine {#the-routine}

`fx::fli()` ist ein direkter Eintrag der Rastertabelle (siehe `c64-irq/asm/beam.s`). Ihr Interrupt kommt in
Rasterzeile 43, und `c64_beam_wait` macht ihn in Rasterzeile 50 taktgenau. Rasterzeile 51 ist eine gewöhnliche Bad
Line: YSCROLL ist 3. In ihr setzt die Routine nur Bildschirmspeicher 0 und den Hintergrund der Rasterzeile.

Dann kommen **196 Blöcke, einer pro Rasterzeile von 52 bis 247**, ausgerollt. Jeder schreibt den Hintergrund der
nächsten Rasterzeile nach `$D021`, ihren Bildschirmspeicher `(line − 51) & 7` nach `$D018` und YSCROLL
`= line & 7` nach `$D011`:

```text
lda #bg   ; 2   background, in the right border of the line before
sta $d021 ; 4
lda #scr  ; 2   screen (line - 51) & 7
sta $d018 ; 4
nop       ; 2
bit $ea   ; 3
lda #$3y  ; 2   bitmap, screen on, 25 rows, YSCROLL
sta $d011 ; 4   lands in cycle 13
```

**Der VIC taktet die Schleife selbst.** Jeder Block macht eine Bad Line. Der VIC hält den Prozessor bis zu unserem
Takt 54 dieser Rasterzeile an, egal was der Prozessor gerade tat. Dort beginnt der nächste Block, und sein
Schreibzugriff muss in Takt 13 der nächsten Rasterzeile kommen: `N − 54 + 13 = N − 41` Takte später, wobei N die
Takte pro Rasterzeile sind. Der Block oben hat 23 Takte, sein Schreibzugriff kommt in seinem letzten Takt (dem 22.,
ab 0 gezählt), 3 Takte nachdem sein letzter Speicherbefehl beginnt. Die Befehle vor diesem müssen also
`N − 41 − 3 = N − 44` Takte dauern: **19 auf PAL (63 Takte pro Rasterzeile), wie oben, 20 auf altem NTSC (64), 21 auf
NTSC (65)**. Zwei der Speicherbefehle werden zu `sta $d021,x` und `sta $d018,x` (X = 0, ein Takt mehr, dieselben
3 Bytes). Die Routine ändert sie auf NTSC einmal, im ersten Bild des Programms. PAL braucht keine Änderung, denn die
Blöcke sind so assembliert, wie PAL sie braucht.

Die Rasterzeilen 248 bis 250 können keine Bad Lines sein: Der VIC macht Bad Lines nur von 48 bis 247. **Sie behalten
die Farben von Rasterzeile 247.** RC zählt dort weiter, also stimmen ihre Punkte. Die Routine gibt ihnen trotzdem
ihre eigenen Hintergründe, mit drei kurzen Wartezeiten auf `$D012`.

### Das neunte Bit des Rastervergleichs {#the-ninth-bit-of-the-raster-compare}

Bit 7 von `$D011` gehört nicht zum Bild. Es ist Bit 8 der Rasterzeile, auf die der nächste Raster-Interrupt wartet.
Während die Routine läuft, ist das der nächste Eintrag der Tabelle, bei Rasterzeile 252 oder später. Die Blöcke
schreiben es als 0. Für eine nächste Rasterzeile L ≥ 256 bedeutet der Vergleich dann L − 256 (0 bis 55). Der Strahl
trifft während des Bilds auf 52 bis 55 davon, wenn L 308 bis 311 ist (nur PAL): ein falscher Interrupt. In
Rasterzeile 250 schreibt die Routine Bit 8 zurück und bestätigt den Raster-Interrupt, was 6 Takte kostet.

Die erste Version flickte Bit 8 stattdessen in die Blöcke, aus dem nächsten Eintrag der Tabelle. Das brauchte eine
neue Änderung aller 196 Blöcke, wann immer eine Tabelle mit L < 256 auf eine mit L ≥ 256 folgte. Die Änderung lief
im Interrupt: 196 × 81 Takte, etwa 250 Rasterzeilen, nicht die "6.000 Takte", die ihr Kommentar schätzte. Mit zwei
Tabellen, die alle zwei Bilder getauscht wurden, machte jeder Tausch eines der nächsten Bilder auf NTSC zu spät. Der
Test `switching_tables` hat es gefunden, und die CPU-Historie von VICE (`chis`) zeigte, warum. Jetzt ist es egal,
welche Tabelle läuft.

## Die Kosten {#the-cost}

Der Prozessor bekommt von jeder Rasterzeile des Bilds nur `N − 43` Takte, und die Routine verbraucht sie alle in den
Blöcken: **Die Rasterzeilen 43 bis 250 gehören FLI**. Das Hauptprogramm und andere Interrupts haben den Rest des
Bilds. Gemessen mit einer Zählschleife (`time_left`), verglichen mit einem gewöhnlichen Bitmap-Bild:

| Maschine | Rasterzeilen pro Bild | übrig für das Hauptprogramm |
|---|---|---|
| PAL | 312 | 296 ‰ |
| NTSC | 263 | 167 ‰ |
| altes NTSC | 262 | 162 ‰ |

Genug für Musik und einen Lader. Das Beispiel `aurora` lädt zuerst mit dem Lader und zeigt dann, aber beides
zugleich geht auch. **Keine Sprites in den Rasterzeilen 50 bis 250**: Sie würden den Blöcken Takte nehmen. Der
nächste Eintrag der Tabelle kann ab Rasterzeile 252 kommen. In den Tests begann er 5 oder 6 Rasterzeilen nach
seiner Rasterzeile, wie jeder Eintrag in Rust.

Hält ein anderer Interrupt den von FLI über Rasterzeile 50 hinaus auf, wird dieses Bild ohne FLI gezeigt (mit den
Farben jeder achten Rasterzeile). `fx::fli_late()` zählt solche Bilder. Die Tests verlangen keines in 100 Bildern,
mit Einträgen davor und danach.

## PAL und NTSC {#pal-and-ntsc}

Dieselben 196 Blöcke laufen auf allen drei Maschinen, mit 19, 20 oder 21 Takten vor ihrem letzten Speicherbefehl (oben). Die
Rasterzeilen sind auf allen gleich, weil die Bad Lines des VIC gleich sind: 51 bis 250 ist überall das Bild. NTSC
hat außerhalb weniger Rasterzeilen, deshalb bleibt dort weniger Zeit.

## Speicher {#memory}

Der VIC sieht immer eine Bank von 16 KB. Das Bild braucht 8 Bildschirmspeicher zu 1 KB und eine Bitmap von 8 KB:
16 KB, eine ganze Bank. Wir benutzen **Bank 3**: Bildschirmspeicher bei `$C000` bis `$DFFF` (das RAM unter den Chips,
das der VIC sieht und der Prozessor selten braucht) und die Bitmap bei `$E000` (unter dem KERNAL, das der VIC als
RAM sieht).

Zwei Dinge stehen im Weg:

- **Der Stack des Compilers** beginnt bei `$D000` und wächst nach unten. Ein Programm, das FLI zeigt, lässt seinen
  Stack tiefer beginnen: `c64::main!(start, stack_top = 0xC000)` (ADR 0064). `cargo c64 build` rechnet damit, und
  `show()` bricht mit diesem Rat ab, wenn der Stack noch bei `$D000` beginnt.
- **Die Datei wird kopiert.** Der Lader schreibt mit gewöhnlichen Speicherbefehlen, also kann er nicht nach
  `$D000`–`$DFFF` laden, wo der Prozessor die Chips sieht. Die Datei wird in beanspruchten Speicher geladen, und
  `show()` kopiert sie (430.000 Takte, etwa eine Drittelsekunde, mit ausgeschaltetem Bildschirm). Es kopiert eine
  Seite nach der anderen, also warten Interrupts höchstens 4.100 Takte, und die Musik spielt weiter (eine einzige Kopie von
  8 KB verlor 11 von 16 Interrupts: Test `fx_fli_irq`). Ein Programm mit FLI hat also 48 KB minus die Datei
  (17 KB) minus das Bild (16 KB): etwa **28 KB** für sich selbst, seine Variablen und die Reserve des Stacks.
  `aurora` hat 26,7 KB, weil es seine Fehler ohne die Formatierung von Rust ausgibt. Mit `{e}` waren es 31,7 KB, und
  es passte nicht.
- **Die Punkte können direkt von der Diskette kommen.** `$E000` liegt unter dem KERNAL, und dorthin *kann* der Lader
  schreiben. Legen Sie die Datei in zwei Teilen auf die Diskette (`part = [0x2502, 0x4442]` in `Cargo.toml`, die
  Punkte; `part = [0, 0x2502]`, der Rest), laden Sie die Punkte nach `$E000` und den Kopf in beanspruchten Speicher,
  und zeigen Sie es mit `fx::Fli::without_dots(head)`: 9 KB beanspruchter Speicher statt 17. Die Abnahme-Demo
  (`acceptance/demo`, ADR 0075) macht das, während ihres ersten Teils.

Die beiden Dateiformate sind die der klassischen Editoren (die Liste der Grafikformate von codebase64, siehe
`docs/resources.md`). Ihre eigene Bank ist Bank 1 (`$4000`); unsere ist dieselbe plus `$8000`:

| Format | Länge mit Adresse | Inhalt |
|---|---|---|
| FLI Graph 2.2 (`.bml`), FLI | 17.474 | `$3B00` 200 Hintergründe, `$3C00` Farb-RAM, `$4000` 8 Bildschirmspeicher, `$6000` Bitmap |
| AFLI-editor 2.0 (`.afl`), AFLI | 16.386 | `$4000` 8 Bildschirmspeicher, `$6000` Bitmap |

`Fli::new` unterscheidet sie an ihrer Länge.

## AFLI {#afli}

Dieselbe Routine mit einer Hires-Bitmap: Je 8 × 1 Punkte haben die zwei Farben ihres Bildschirm-Bytes, und es gibt
kein Farb-RAM und keinen Hintergrund. Für feine Linien und Fotos mit scharfen Kanten ist es die bessere Wahl. FLI ist
besser für weiche Farben. Der FLI-Bug erscheint auch in AFLI hellgrau (Bildtest `fx_afli`).

## Noch nicht gemacht {#not-done-yet}

- **IFLI** (zwei FLI-Bilder, um einen Hires-Punkt versetzt, in jedem Bild getauscht, 50 Hz Flackern) und **NUFLI**
  (AFLI plus Sprites unter dem Bild) sind zusätzliche Ziele von SPEC §6.
- Sprites über den 24 Punkten des Bugs, wie manche Betrachter es machen: Sie würden in den Blöcken Takte kosten.
- Ein Lader, der unter den I/O-Bereich schreibt: Mit ihm könnte eine Datei direkt an ihren Platz geladen werden
  (Bank 1 + `$8000` ist genau unsere Aufteilung), und ein Programm könnte die 17 KB der Kopie behalten.

## Quellen {#sources}

- Christian Bauer, "The MOS 6567/6569 video controller (VIC-II) and its application in the Commodore 64",
  Abschnitte 3.5 (Bad Lines), 3.7.2 (VC und RC), 3.14.3 (FLI), 3.14.6 (die offenen Datenleitungen D8 bis D11).
  Seine Taktnummern beginnen bei 1, unsere bei 0.
- codebase64, "C64 grafix files specs list v0.03" (groepaz/hitmen): die Dateiformate.
- Unsere Messungen: Bildtests `fx_fli` und `fx_afli`, Test `c64rs-fx_fli` auf PAL und beiden NTSC-Maschinen.
