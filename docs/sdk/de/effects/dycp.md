# DYCP: jeder Buchstabe in seiner eigenen Höhe {#dycp-every-letter-at-its-own-height}

[`c64::fx::Dycp`], [`fx::sine`], [`fx::sample`] · Code: [`c64-rs/c64-fx/asm/dycp.s`](../../../../c64-rs/c64-fx/asm/dycp.s) · Test: `c64rs-fx_dycp`, Bildtest
`fx_dycp` · Beispiel [`dycp`](../../../../c64-rs/c64-fx/examples/dycp.rs) · Entscheidung: [ADR 0067](../../../adr/0067-dycp.md)

![Das Beispiel `dycp`: ein Scrolltext in Regenbogenfarben auf einer Welle, jeder Buchstabe in seiner eigenen Höhe](../../../../c64-rs/c64-fx/examples/dycp.png)

## Was Sie sehen {#what-you-see}

Ein Scrolltext, der auf einer Welle reitet: jeder Buchstabe in seiner eigenen Höhe, die Welle rollt durch sie
hindurch, der Text gleitet weiter, weich, 50-mal pro Sekunde. „Different Y Character Position“ ist einer der ältesten
Demo-Effekte und immer noch einer der schönsten. Er ist ein Trick beim Zeichnen, kein Timing-Trick: Kein Register wird in
einem exakten Takt verändert, der VIC zeigt einfach einen Zeichensatz, den das Programm in jedem Bild neu zeichnet.

Die Referenz ist das Netzmagazin C=Hacking #6 (Pasi 'Albert' Ojala, 1991–92, „The Demo Corner: DYCP“), gelesen
auf [Codebase64](https://codebase.c64.org/doku.php?id=magazines:chacking6). Unser Code ist unser eigener.

## Der Trick: Eine Spalte aus Zeichen ist ein Speicherstreifen {#the-trick-a-column-of-characters-is-a-strip-of-memory}

Ein Buchstabe der C64-Schrift hat 8 Bytes, eines pro Rasterzeile. Um ihn 3 Zeilen tiefer zu setzen, müsste
man ihn über zwei Zeichen verteilt zeichnen, die oberen 5 Zeilen in das eine und die unteren 3 in das darunter. DYCP
macht das mit einem besonderen Bildschirm einfach:

- Ein **Band** aus `rows` Textzeilen (2 bis 6), in dem jede Stelle einen anderen Zeichencode zeigt. Spalte `c` enthält
  die Codes `c × rows` bis `c × rows + rows − 1`, untereinander.
- Im Zeichensatz folgen diese Codes aufeinander, also sind die Punkte einer Spalte **ein Streifen von `8 × rows`
  Bytes**: Byte 0 ist die oberste Rasterzeile der Spalte, Byte `8 × rows − 1` ihre unterste.
- Ein Buchstabe, der bei Byte `y` seines Streifens gezeichnet wird, steht `y` Zeilen tiefer. Jedes `y` von 0 bis
  `8 × rows − 8`.

Mit 6 Textzeilen belegt das Band 40 × 6 = 240 der 256 Codes, und jeder Buchstabe kann irgendwo in 41 Rasterzeilen
stehen.

## Ein Bild zeichnen {#drawing-a-picture}

Für jede der 40 Spalten tut `Dycp::draw` zwei Dinge:

1. **Löschen, was der Buchstabe hinterlässt.** Es weiß, wo der Buchstabe der Spalte stand (`old`) und wo er stehen
   wird (`new`). Nur die Bytes der alten Stelle, die die neue nicht überdeckt, bekommen Nullen: Ein Buchstabe, der
   2 Zeilen nach unten gewandert ist, braucht 2 gelöschte Bytes, nicht 48.
2. **Die 8 Bytes des Buchstabens kopieren**, aus der Schrift an Byte `new` des Streifens.

Der 6502-Code hält die Spalte in X und liest die Höhen, den Text und die Stellen mit `absolute,X`; ihre Adressen
werden beim Start in die Schleife geschrieben. Die Adresse des Buchstabens in der Schrift, minus `new`, kommt in
einen Zeiger in der Zero Page, sodass ein einziger Index Y sowohl der Schrift als auch dem Streifen dient:
`lda (font),y / sta (strip),y / iny`, 13 Takte pro Byte. Die Schrift muss an einem Vielfachen von 256 beginnen
(ihre Page plus `code / 32` ist das obere Byte, `8 × code` das untere).

**Gemessen** (`fx_dycp`, Bildschirm aus, 40 Spalten):

| die Buchstaben | Takte | pro Spalte |
|---|---|---|
| stehen still | 8.952 | 224 |
| wandern alle um eine Zeile | 10.392 | 260 |
| springen alle um 8 Zeilen oder mehr | 13.952 | 349 |
| eine Welle mit 16 Winkelschritten pro Spalte, 4 pro Bild | 9.172 bis 12.715 | |
| die Welle des Beispiels: 8 Schritte pro Spalte, 3 pro Bild | 9.534 bis 11.496 | |

Ein PAL-Bild hat 19.656 Takte, ein NTSC-Bild 17.095 (altes NTSC 16.768). DYCP braucht die Hälfte bis zwei Drittel
davon.

## Wann zeichnen {#when-to-draw}

Der VIC liest den Zeichensatz, während er das Band zeigt. Ändert man einen Streifen, während der Strahl darin ist,
zeigt dieses Bild halb den alten und halb den neuen Buchstaben. Also zeichnet das Programm, **nachdem der Strahl das
Band verlassen hat, und muss fertig sein, bevor er zurückkommt**. Mit dem Band in den Zeilen 115 bis 162 bleiben dafür
auf PAL 264 Zeilen, auf NTSC aber nur 215: etwa 14.000 Takte, abzüglich der Bad Lines der Textzeilen darunter und
darüber.

Das ist das wirkliche Budget, und das Beispiel hat es auf die harte Tour gelernt, Schritt für Schritt:

- Die erste Version berechnete Buchstaben und Höhen in Rust (ein Index mit `%` und ein Sinus aus Parabeln pro
  Spalte): 8.300 Takte vor dem Zeichnen. Mit dem Zeichnen dauerte ein Schleifendurchlauf 4,4 Bilder.
- Als Nächstes kamen zwei Zeichensätze: in den verborgenen zeichnen, während der VIC den anderen zeigt, und das
  Zeichnen darf ein ganzes Bild dauern. Auf NTSC brauchte ein Durchlauf trotzdem zwei Bilder (14.700 Takte Zeichnen
  plus 4.100 Takte Rust davor). Und jeder Satz wird nur jedes zweite Bild neu gezeichnet, also wandern seine
  Buchstaben doppelt so weit, mit doppelt so viel zu löschen. Zurück zu einem Satz, und dazu, die Arbeit kleiner zu
  machen.
- `fx::sample` in Assembler, die Nachricht mit ihren ersten 40 Buchstaben am Ende wiederholt (40 Buchstaben ab
  beliebiger Stelle, ohne zu kopieren), der 60-Hz-Tick des KERNAL aus (`irq::install(); irq::set_kernal_tick(false)`),
  und die nächsten Buchstaben und Höhen werden vorbereitet, *während* das Band gezeigt wird (das berührt den
  Zeichensatz nicht).
- **Eine sanfte Welle ist eine schnelle Welle.** Wenn der Scrolltext um eine Spalte weiterrückt, bekommt jede Spalte
  auf einmal den nächsten Buchstaben, und ihre Höhe springt um den Winkel einer Spalte plus den eines Bildes. Mit
  16 Winkelschritten pro Spalte sind das bis zu 9 Zeilen: Bilder mit bis zu 12.715 Takten. Mit 8 Schritten pro Spalte
  und 3 pro Bild höchstens 11.496.
- Der Test `schedule` lässt die Schleife des Beispiels laufen (Bildschirm an, 160 Bilder, drei Maschinen). Mit der
  sanften Welle endete die Routine, wie sie damals war, immer noch in Zeile 116 (NTSC) und 121 (altes NTSC,
  15 Bilder von 160), mitten im Band. Also wurde die Routine schneller: die Spalte in X, `absolute,X` für Höhen, Text
  und Stellen, 660 bis 850 Takte weniger. Jetzt endet das Zeichnen auf PAL in Zeile 54 des nächsten Bildes, auf den
  NTSC-Maschinen in Zeile 100 und 105, jedes Mal vor 115.

## Wellen: `fx::sine` und `fx::sample` {#waves-fxsine-and-fxsample}

Jeder Effekt, der wogt, braucht eine Sinustabelle. `fx::sine(middle, amplitude)` erzeugt beim Kompilieren
256 Einträge, aus einer Viertelwelle in 16 Bit; ein `static` kostet 256 Bytes und keine Zeit.
`fx::sample(table, angle, step, out)` füllt `out[k] = table[angle + k × step]`: die 40 Höhen eines DYCP-Bandes in
1.107 Takten (Assembler, 25 bis 26 Takte pro Wert; dieselbe Schleife in Rust brauchte 3.058).

Das Beispiel verankert die Welle am Bildschirm, nicht an den Buchstaben: Spalte `c` bekommt den Winkel
`phase − fine + 8 c`, wobei `fine` die Punkte des feinen Scrollens sind. So steht die Welle still, während die
Buchstaben durch sie hindurchgleiten.

## Was es kostet, was es braucht {#what-it-costs-what-it-needs}

| | `fx::Dycp` |
|---|---|
| Prozessorzeit | 9.000 bis 14.000 Takte pro Bild (siehe oben) |
| exakter Takt | nein; überhaupt kein Interrupt |
| Speicher | sein Zeichensatz (2 KB, wo der VIC ihn sehen kann), eine Schrift im RAM (bei `$xx00`), 50 Bytes Zustand |
| der Rest des Bildschirms | zeigt die Zeichen des Bandes: Geben Sie ihm ein Zeichen, das keine Spalte benutzt (255, gelöscht), oder schalten Sie den Zeichensatz mit einem Raster-Split um |

## PAL und NTSC {#pal-and-ntsc}

Das Zeichnen ist dasselbe; nur die Zeit zwischen zwei Bändern unterscheidet sich. Der Test `schedule` läuft auf allen
drei Maschinen.

## Ausprobieren {#try-it}

- `dycp` (Beispiel von `c64-fx`): ein Scrolltext in Regenbogenfarben auf einer Welle.
- Der Bildtest `fx_dycp`: jede Spalte bei `(7 c) % 41` Zeilen, Punkt für Punkt auf den drei Maschinen geprüft.
