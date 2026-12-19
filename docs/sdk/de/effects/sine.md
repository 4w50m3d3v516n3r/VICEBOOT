# Sinus-Scroller: jede Punktspalte in ihrer eigenen Höhe {#sine-scroller-every-column-of-dots-at-its-own-height}

[`c64::fx::SineScroller`] · Code: [`c64-rs/c64-fx/asm/sine.s`](../../../../c64-rs/c64-fx/asm/sine.s) · Test: `c64rs-fx_sine`, Bildtest `fx_sine` · Beispiel
[`sine_scroller`](../../../../c64-rs/c64-fx/examples/sine_scroller.rs) · Entscheidung: [ADR 0069](../../../adr/0069-sine-scroller.md)

![Das Beispiel `sine_scroller`: ein Regenbogentext auf zwei Wellen, jede Punktspalte in ihrer eigenen Höhe](../../../../c64-rs/c64-fx/examples/sine_scroller.png)

## Was Sie sehen {#what-you-see}

Eine Textzeile, die an einer Welle entlangläuft, und die Buchstaben *biegen* sich mit: Der linke Rand eines "M"
kann drei Rasterzeilen höher stehen als sein rechter, ein "O" lehnt sich in den Hang. Wo ein [DYCP](dycp.md) ganze
Buchstaben anhebt, gibt der Sinus-Scroller jeder der 320 Punktspalten ihre eigene Höhe. Er ist der geschmeidige
große Bruder des DYCP und einer der Effekte, an die man sich aus Intros erinnert.

Wie der DYCP ist er ein Zeichentrick, kein Timing-Trick: Kein Register ändert sich in einem genauen Takt. Die ganze
Arbeit steckt im Zeichnen, und davon gibt es reichlich.

Codebase64s Verzeichnis der Demo-Effekte ([`vic:demo_programming`](https://codebase.c64.org/doku.php?id=vic:demo_programming))
hat 1×1-Scroller, den DYCP, Tech-Tech und vieles mehr, aber keinen Artikel über einen Scroller, der Punktspalte für
Punktspalte wogt. Also ist dieser von Grund auf neu entworfen und bei jedem Schritt gemessen.

## Das Band: das des DYCP {#the-band-the-dycps}

Der Scroller benutzt denselben besonderen Bildschirm wie der DYCP:

- Ein **Band** aus `rows` Zeilen (2 bis 6), in dem jede Stelle einen anderen Zeichencode zeigt. Spalte `c` enthält
  die Codes `c × rows` bis `c × rows + rows − 1`, untereinander.
- Die Punkte einer Spalte sind also **ein Streifen aus `8 × rows` Bytes** im Zeichensatz. Byte `y` liegt `y`
  Rasterzeilen unter der Oberkante des Bands.

Beim DYCP kommen die 8 Bytes eines Buchstabens in Byte `h` seines Streifens. Hier hat jede seiner 8 **Punktspalten**
ihre eigene Höhe: Punktspalte `k` der Bildschirmspalte `c` steht `wave[phase + 8 c + k]` Rasterzeilen tiefer. Ein
Punkt aus Zeile `r` des Buchstabens in Punktspalte `k` ist Bit `7 − k` von Byte `h_k + r` im Streifen.

## Der erste Weg: Läufe (gemessen, dann verworfen) {#the-first-way-runs-measured-then-dropped}

Der naheliegende Weg: Benachbarte Punktspalten in derselben Höhe bilden einen *Lauf*, mit einer Maske ihrer Bits.
Pro Spalte: die Läufe finden, die alte Stelle löschen, dann für jeden Lauf die 8 Bytes des Buchstabens kopieren,
mit der Maske des Laufs UND-verknüpfen und in den Streifen ODER-verknüpfen
(`lda (font),y : and mask : ora (strip),y : sta (strip),y`, 21 Takte pro Byte). Eine Spalte, deren 8 Punktspalten
in einer Höhe stehen, ist eine DYCP-Spalte: eine Kopie, keine Maske.

Das ist kurz und braucht keinen Speicher. Es ist auch langsam, und seine Zeit wächst mit der Steilheit der Welle,
denn eine steilere Welle zerschneidet einen Buchstaben in mehr Läufe, und jeder Lauf kostet wieder alle 8 Bytes.
Gemessen (`fx_sine`, 40 Spalten, 6 Zeilen, Bildschirm aus), nach drei Verbesserungen (nur die alte Stelle löschen,
den ersten Lauf speichern statt ihn zu ODER-verknüpfen, Zeilen überspringen, die die Maske eines Laufs leer lässt):

| Welle | Takte pro Bild |
|---|---|
| flach (alles in einer Höhe) | 20.809 |
| `fx::sine(20, 8)`: sanft | 30.107 bis 31.030 |
| `fx::sine(20, 20)` | 42.384 bis 44.534 |
| dasselbe in 2-Punkt-Schritten | 40.212 |
| dasselbe in 4-Punkt-Schritten | 30.919 |

Zu langsam selbst für jedes zweite Bild: Mit eingeschaltetem Bildschirm war der Zeitplan des Beispiels (unten) auf
den NTSC-Maschinen in 51 bis 62 von 62 Bildern zu spät, sogar mit der sanften Welle.

## Wie es gemacht wird: ein kleines Programm für jeden Buchstaben {#the-way-it-is-done-a-little-program-for-each-letter}

Der Trick der Demo-Coder: nicht über die Bytes des Buchstabens laufen, sondern Code schreiben, der der Buchstabe
*ist*. Für jeden Buchstaben des Texts schreibt `SineScroller::new` eine Routine, die genau die Punkte setzt, die
der Buchstabe hat:

```
ldy wave+k,x          ; for each dot column k with dots: its height (X = phase + 8 c)
lda (strip),y         ; for each of its dots, top to bottom:
ora #%00100000        ;   the dot's bit
sta (strip),y         ;   13 cycles a dot
iny                   ; from row to row
...
rts
```

Ein Großbuchstabe des C64-Zeichensatzes hat etwa 26 Punkte: etwa 420 Takte, **egal wie die Welle aussieht**. Keine
Masken, keine Läufe, kein UND. Vorher bekommt die alte Stelle der Spalte Nullen (ein ausgerolltes
`sta (strip),y : dey`, an der richtigen Stelle betreten: 8 Takte pro Byte), und wo alle 8 Punktspalten in einer
Höhe stehen, ist die Kopie des DYCP schneller (13 Takte pro Byte), also nimmt das Zeichnen die.

Woher die Höhen kommen: Die Welle liegt im Arbeitsbereich, 256 Höhen und die ersten 8 noch einmal (damit kein
Index überläuft), und der Code der Buchstaben liest sie mit `ldy wave+k,x`. Zwei Tabellen zu 256 Bytes enthalten
die kleinste und die größte Höhe der 8 Punktspalten ab jedem Index: die alte und die neue Stelle einer Spalte, ohne
Schleife.

**Gemessen** (`fx_sine`, 40 Spalten, 6 Zeilen, der Zeichensatz des C64, Bildschirm aus; die Bewegung des Beispiels,
32 Bilder):

| Welle | Takte pro Bild | die Läufe, zum Vergleich |
|---|---|---|
| flach | 16.430 bis 16.493 | 20.809 |
| `fx::sine(20, 8)` | 20.250 bis 23.771 | 30.107 bis 31.030 |
| `fx::sine(20, 20)` | 23.712 bis 25.391 | 42.384 bis 44.534 |
| doppelt so steil (zwei Wellen über 256 Punkte) | 24.545 bis 26.268 | |
| schlimmster Fall: jede Punktspalte springt von oben nach unten | 37.461 | 85.846 |

Der schlimmste Fall ist keine Welle mehr: Die 48 Bytes jeder Spalte müssen gelöscht werden. Für jede glatte Welle
bleibt die Zeit zwischen 16.000 und 27.000 Takten.

## Zwei Zeichensätze, 25 Bilder pro Sekunde {#two-character-sets-25-pictures-a-second}

Ein PAL-Bild hat 19.656 Takte, ein NTSC-Bild 17.095 (altes NTSC 16.768), und die Bad Lines des Texts nehmen etwa
1.000 davon. 25.000 Takte passen nicht in eines. Deshalb hat der Scroller **zwei Zeichensätze**: `draw` schreibt
in den, den der VIC nicht zeigt, und `flip` tauscht sie.

Das Beispiel lässt einen Raster-Interrupt unterhalb des Bildschirms (Rasterzeile 252) den Tausch erledigen: Er
schreibt `$D018` (den Zeichensatz) und `$D016` (das feine Scrollen), sobald ein Bild fertig ist **und** seit dem
letzten Tausch zwei Bilder vergangen sind. So läuft der Scroller mit genau 25 Bildern pro Sekunde, gleichmäßig,
auch wenn ein Bild schneller gezeichnet ist. Der Test `schedules` lässt diese Schleife mit eingeschaltetem
Bildschirm laufen, auf PAL und beiden NTSC-Maschinen, 62 Bilder für jede von drei Wellen:

| Maschine | verspätete Bilder | Rasterzeilen Reserve mindestens: `sine(20, 8)` / `sine(20, 20)` / doppelt so steil |
|---|---|---|
| PAL | 0 | 203 / 186 / 171 |
| NTSC | 0 | 110 / 93 / 79 |
| altes NTSC | 0 | 101 / 84 / 70 |

Jeder Zeichensatz führt sein eigenes Verzeichnis darüber, wo die Punkte jeder Spalte stehen, so dass das Löschen
funktioniert, obwohl jeder Zeichensatz nur in jedem zweiten Bild gezeichnet wird.

## Scrollen und die Welle {#scrolling-and-the-wave}

Der Text bewegt sich seitlich mit dem feinen Scrollen (`$D016`, 0 bis 7 Punkte) und alle 8 Punkte um einen ganzen
Buchstaben, wie in jedem Scrolltext. Die Welle gehört zum Bildschirm, nicht zu den Buchstaben: Mit dem
feinen Scrollen `s` stehen die Buchstaben `s` Punkte weiter rechts, also hält `phase = p + s` die Welle an ihrem
Platz, während die Buchstaben an ihr entlanglaufen. Ändern Sie `p`, damit die Welle wandert. Das Band benutzt den
38-Spalten-Modus, so dass die Buchstaben hinter dem Rahmen kommen und gehen.

## Der Arbeitsbereich {#the-work-area}

`new` braucht einen Arbeitsbereich an einem Vielfachen von 256:

| | Bytes |
|---|---|
| die kleinste und die größte Höhe ab jedem Index | 512 |
| die Routine jedes Bildschirmcodes (unteres und oberes Byte; oberes 0: keine Routine, die Spalte bleibt leer) | 512 |
| die Welle und ihre ersten 8 Höhen noch einmal | 264 |
| der Code der Buchstaben | 160 bis 260 für jeden Buchstaben des C64-Zeichensatzes (29 Buchstaben: 5.411 Bytes) |

Das Beispiel legt ihn unter das KERNAL (`mem::prepare!(mem::Config::Io)`, `mem::claim_under_kernal()`): 8 KB,
genug für Großbuchstaben, Leerzeichen und ein paar Zeichen. Übergeben Sie den Scrolltext selbst als die Buchstaben:
Jeder bekommt seinen Code einmal. `free()` sagt, was übrig ist. Das Schreiben des Codes braucht etwa 20.000 Takte
pro Buchstabe (29 Buchstaben: 640.000, eine Drittelsekunde, in Assembler: dasselbe in Rust mit Iteratoren brauchte
1.670.000 und 2,7 KB Programm); `set_wave` etwa 56.000.

## Was es kostet, was es braucht {#what-it-costs-what-it-needs}

| | `fx::SineScroller` |
|---|---|
| Prozessorzeit | 16.000 bis 27.000 Takte pro Bild für eine glatte Welle; jedes zweite Bild |
| taktgenau | nein; der Tausch gehört unter das Band |
| Speicher | zwei Zeichensätze (je 2 KB, wo der VIC sie sehen kann), eine Schrift im RAM (bei `$xx00`), der Arbeitsbereich (1.288 Bytes und der Code der Buchstaben), 190 Bytes Zustand |
| der Rest des Bildschirms | zeigt die Zeichen des Bands: Geben Sie ihm ein Zeichen, das keine Spalte benutzt (255, in beiden Zeichensätzen gelöscht), oder eine Rasterteilung |

## Fehler, die man nicht wiederholen sollte {#mistakes-worth-not-repeating}

- **Der Stack liegt unter `$D000`.** Der Test legte den Arbeitsbereich zuerst nach `$B000` bis `$CBFF`.
  `mem::check_target` war zufrieden, weil es auf den Stackzeiger des Augenblicks schaut; tiefere Aufrufe schrieben
  später ihren Stack in die Tabellen. Die Abbruchmeldung gab dann die Welle als Text aus. Lassen Sie dem Stack
  Platz, oder benutzen Sie das RAM unter dem KERNAL.
- **`8 * c as u8`** mit `c` bis 39 läuft über (Release-Builds prüfen das): schon wieder. `(8 * c) as u8`.

## Ausprobieren {#try-it}

- `sine_scroller` (Beispiel von `c64-fx`): ein Regenbogentext auf zwei Wellen, 25 Bilder pro Sekunde.
- Der Bildtest `fx_sine`: Punktspalte `x` bei `fx::sine(20, 20)[3 x]`, Punkt für Punkt im Rohbild von VICE auf den
  drei Maschinen geprüft (0 falsche von 64.000; mit der Welle um einen Schritt versetzt 210 falsche).
