# Plasma: Farbwolken, Zelle für Zelle {#plasma-clouds-of-colour-a-cell-at-a-time}

[`c64::fx::Plasma`], [`fx::sample_add`] · Code: [`c64-rs/c64-fx/asm/plasma.s`](../../../../c64-rs/c64-fx/asm/plasma.s), [`c64-rs/c64-fx/src/plasma.rs`](../../../../c64-rs/c64-fx/src/plasma.rs) · Test:
`c64rs-fx_plasma`, Bildtest `fx_plasma` · Beispiel [`plasma`](../../../../c64-rs/c64-fx/examples/plasma.rs) · Entscheidung: [ADR 0071](../../../adr/0071-plasma.md)

![Das Beispiel `plasma`: Feuer über den ganzen Bildschirm, 49 Abstufungen in Multicolor](../../../../c64-rs/c64-fx/examples/plasma.png)

## Was Sie sehen {#what-you-see}

Weiche Farbwolken, die über den ganzen Bildschirm treiben, wirbeln und ineinanderfließen, wie eine Lavalampe oder
das Meer bei Sonnenuntergang. Das Plasma ist der älteste Bildschirmschoner der Demoszene und immer noch ein
Liebling: Es kostet überhaupt keine Grafik, nur Rechenarbeit, und davon hat der C64 überraschend viel übrig.

Der Trick ist eine Summe von Wellen. Jede Zelle des Bildschirms bekommt einen Wert
`v = wave1(column) + wave2(row) + ...`, und der Wert wählt eine Farbe. Die Wellen bewegen sich in jedem Bild ein
wenig, und die Berge und Täler ihrer Summe fließen über den Bildschirm. Je mehr Wellen, desto weniger wiederholt es
sich; je sanfter die Stufen zwischen benachbarten Farben, desto mehr sieht es nach Wolken aus und desto weniger nach
einem Schachbrett.

Die Referenzen, vier Routinen auf Codebase64 (nur gelesen, keine nennt eine Lizenz): Testicles
[Plasma unter einem Proportionalzeichensatz](https://codebase.c64.org/doku.php?id=base:proportional-charset-noter_with_plasma-effect)
(1995: 14 Zeilen mit Farben, zwei Sinus und zwei Zähler pro Zelle, etwa 30 Takte), sein
[AFLI-Plasma](https://codebase.c64.org/doku.php?id=base:afli-plasma), und Cruzers Plasmas
[mit Sprites](https://codebase.c64.org/doku.php?id=base:colorcycleplasma) und
[in FLI](https://codebase.c64.org/doku.php?id=base:copper_style_fli_plasma) (2002-2004). Unsere Routine ist unsere
eigene.

## Drei Tabellen und eine Summe {#three-tables-and-a-sum}

`fx::Plasma` gibt jeder Zelle in Zeile `r`, Spalte `c`:

```text
v = xs[c + shifts[r]] + ys[r] + cycle        (wrapping at 256)
```

- `xs`: 256 Werte entlang einer Linie. Füllen Sie sie aus einem Sinus mit `fx::sample`, oder aus zweien mit
  `fx::sample_add`.
- `ys`: ein Wert pro Zeile. Ohne die Verschiebungen wäre jede Zeile dieselbe Linie, nur heller oder dunkler.
- `shifts`: wo jede Zeile in `xs` zu lesen beginnt. Zeilen, die gegeneinander gleiten, biegen das Plasma
  diagonal, und das lässt es wie Wolken aussehen statt wie ein gewebtes Tuch. Es kostet nichts: Ein Indexregister
  erledigt das.
- `cycle`: wird zu allem addiert, so laufen die Farben durch das Plasma, ohne eine einzige neue Tabelle.

Das geschriebene Byte ist `v` selbst, oder `palette[v]`. In einen Bildschirm geschrieben, sind die Werte
Bildschirmcodes: Mit einem Zeichensatz aus 256 Abstufungen (das Beispiel erzeugt einen) zeigt das Plasma die
Abstufungen. Ins Farb-RAM bei `$D800` geschrieben, sind die Werte Farben: über eine Palette der 16 Farben, und auf
dem Bildschirm ein voll gefülltes Zeichen.

## Code ohne Schleifen: 11 Takte pro Zelle {#code-without-loops-11-cycles-a-cell}

Eine Schleife über 1.000 Zellen kostet Zeit in ihren Zählern: ein `inx`, ein `cpx`, ein Sprung, 7 Takte pro Zelle,
und die Adresse der Zelle in der Zeile muss irgendwoher kommen. `Plasma::new` schreibt stattdessen den Code, einmal,
für genau den Bereich, den es bekommt: Jede Zeile beginnt mit

```text
ldy S+r          ; 4  the row's shift
lda Y+r          ; 4
clc              ; 2
adc cycle        ; 3
sta yv           ; 3
clc              ; 2  18 cycles
```

und jede Zelle ist

```text
lda X+c,y        ; 4  X at a multiple of 256: no page is crossed
adc yv           ; 3
sta target+c     ; 4  11 cycles, 8 bytes
```

Mit einer Palette kommt `tax : lda P,x` vor das `sta`: 17 Takte, 12 Bytes. Jede Adresse steht in den Befehlen
selbst; nichts wird gezählt. Ein voller Bildschirm sind 8.877 Bytes Code (12.877 mit Palette).

**Kein `CLC` in einer Zelle.** Wo die Summe einer Zelle über 255 geht, wandert der Übertrag in die nächste Zelle
der Zeile: Sie bekommt eins mehr. Bei einem Plasma sieht das kein Auge, und es spart 2 von 11 Takten, ein Sechstel.
Das Modell des Tests rechnet den Übertrag exakt mit (2.903 Überträge in seinen zufälligen Tabellen, 0 falsche
Zellen).

## Gemessen {#measured}

`c64rs-fx_plasma`, auf PAL, NTSC und altem NTSC:

| | ohne das Bild | mit Bild, ab Zeile 251 |
|---|---|---|
| 40 × 25 Bildschirmcodes | 11.486 Takte | 11.915 (PAL) bis 12.217 (altes NTSC) |
| 40 × 25 über eine Palette | 17.486 | 18.473 bis 18.560 |
| `new` (schreibt den Code) | 151.001 / 195.396 | |

Ein Bild hat auf PAL 19.656 Takte, auf NTSC 17.095 und auf altem NTSC 16.768. Ein voller Bildschirm mit Codes läuft
also auf jedem C64 mit 50 oder 60 Bildern pro Sekunde, mit reichlich Reserve, und über eine Palette (für das
Farb-RAM) nur auf PAL, mit wenig Luft. Für NTSC zeichnen Sie weniger Zeilen, oder nur jedes zweite Bild.

Die ganze Schleife des Beispiels (zeichnen, dann die nächsten Tabellen mit `fx::sample`) braucht in 50 Durchläufen
höchstens 15.195 Takte auf PAL, 15.452 auf NTSC und 15.455 auf altem NTSC: 50 und 60 Bilder pro Sekunde. Eine
zweite Welle in den Zeilen mit `fx::sample_add` (32 Takte pro Wert) kostete weitere 850 bis 1.000 Takte und ließ auf
altem NTSC 281 Takte übrig: zu wenig für ein Beispiel, das Sie erweitern werden, also flog sie raus.

## Kein Zerreißen: unterhalb des Bildschirms zeichnen {#no-tearing-draw-below-the-screen}

Das Plasma schreibt in das, was der VIC zeigt. Läuft der Strahl über eine Zeile, während sie halb geschrieben ist,
zeigt dieses Bild zwei Hälften aus zwei Bildern. Die Abhilfe hier ist einfach: in Zeile 251 beginnen, unterhalb des
Bildschirms. Dann wird jede Zeile geschrieben, nachdem der VIC sie in diesem Bild gezeigt hat und bevor er sie im
nächsten zeigt. Mit Bildschirmcodes braucht eine Textzeile etwa 460 Takte, etwas weniger als die 464, die der VIC
für ihre 8 Rasterzeilen braucht; der Schreiber startet mit Vorsprung und behält ihn. Mit Palette sind es 700 Takte
pro Zeile: langsamer als der Strahl, aber er startet auf PAL 112 Zeilen vor ihm, und die letzte Zeile ist etwa
11 Zeilen geschrieben, bevor der Strahl sie erreicht (gemessene Summe: 18.473 Takte ab Zeile 251). Das sind die
gemessenen Summen, gleichmäßig auf die Zeilen verteilt, keine Messung jeder einzelnen Zeile.

## Verwendung {#using-it}

```rust
# const SCREEN: u16 = 0x8400;
# const AREA: mem::Region = mem::Region { start: 0x9000, len: 0x2400 };
# static WAVE: [u8; 256] = fx::sine(64, 63);
# static BEND: [u8; 256] = fx::sine(8, 8);
# let (a, b, c, t) = (0u8, 0u8, 0u8, 0u8);
let mut plasma = fx::Plasma::new(SCREEN, 40, 25, None, AREA); // AREA at a multiple of 256, Plasma::needs bytes
loop {
    vic::wait_line(251);
    plasma.draw(t);
    fx::sample(&WAVE, a, 5, &mut plasma.xs()[..56]);          // 40 columns + the largest shift
    fx::sample(&WAVE, b, 7, plasma.ys());
    fx::sample(&BEND, c, 9, plasma.shifts());
    // a, b, c, t: on by different steps
}
```

- `shifts[r] + columns` darf 256 nicht überschreiten: Darüber hinaus lesen die Zellen die Page der Palette (und
  brauchen einen Takt mehr).
- Mehrere Plasmas können nebeneinander leben, jedes in seinem eigenen Bereich (der Bildtest lässt zwei laufen).
- `draw` schreibt seinen eigenen Sprung: nicht aus einem Interrupt heraus aufrufen, während das Hauptprogramm
  zeichnet.

## Ausprobieren {#try-it}

`cargo xtask c64 plasma` baut das Beispiel: Feuer über den ganzen Bildschirm in Multicolor, von Schwarz über Rot
und Orange bis Gelb. Der Zeichensatz enthält 49 Abstufungen, gemischt mit einem 4 × 4-Dithermuster, jeder Wert bis
127 hinauf und wieder hinunter, so laufen die Wellen ohne Naht über. Ändern Sie die Farben in `start`, oder die
Schritte in der Schleife: Ein größerer Schritt in `xs` ergibt feinere Wolken; ein größerer in `shifts` lässt sie
wirbeln.
