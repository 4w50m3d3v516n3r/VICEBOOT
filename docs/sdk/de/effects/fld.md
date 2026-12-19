# FLD und Line Crunch: Textzeilen, die sich bewegen, ohne bewegt zu werden {#fld-and-line-crunch-rows-of-text-that-move-without-moving}

[`c64::fx::fld`], [`c64::fx::line_crunch`] · Code: [`c64-rs/c64-fx/asm/fld.s`](../../../../c64-rs/c64-fx/asm/fld.s) · Test: `c64rs-fx_fld`, Bildtests
`fx_fld` und `fx_crunch`, Beispiele [`bounce`](../../../../c64-rs/c64-fx/examples/bounce.rs) und [`roll`](../../../../c64-rs/c64-fx/examples/roll.rs) · Entscheidung: [ADR 0065](../../../adr/0065-fld.md)

![Das Beispiel `bounce`: Ein Logo hüpft auf einer Lücke aus leeren Zeilen, und der Text darunter steht still](../../../../c64-rs/c64-fx/examples/bounce.png)

## Was Sie sehen {#what-you-see}

Ein Logo, das auf und ab hüpft, 50-mal pro Sekunde, weich, während der Text darunter stillsteht. Auf einer Maschine,
die Bytes mit 1 MHz bewegt, würde es den größten Teil eines Bildes verschlingen, einen ganzen Bildschirm Zeile für
Zeile zu verschieben. Diese beiden Tricks bewegen kein einziges Byte. Sie sagen dem VIC-II, *wo* er seine
Textzeilen beginnen soll, und den Rest erledigt der VIC:

- **FLD**, „Flexible Line Distance“, öffnet eine Lücke: So viele Rasterzeilen, wie Sie wollen, beginnt der VIC keine
  Textzeile, und alles darunter kommt um so viel später. Der Bildschirm wandert **nach unten**.
- **Line Crunch** quetscht Textzeilen in je eine Rasterzeile zusammen: Die Textzeilen darunter rücken pro
  gecrunchter Textzeile um 7 Rasterzeilen nach oben, und der Bildschirm zeigt, was weiter hinten in seinem Speicher
  liegt. Der Bildschirm wandert **nach oben**.

Beide stammen aus Christian Bauers Artikel über den VIC-II, Abschnitte 3.14.2 (FLD) und 3.14.4 (Line Crunch). Die
Regeln des VIC dahinter stehen in Abschnitt 3.7; VICE setzt sie in `vice/src/viciisc/vicii-cycle.c` um
(`check_badline`), und dort wurden die Einzelheiten unten geprüft.

## Wie der VIC eine Textzeile beginnt {#how-the-vic-begins-a-row}

Der VIC zeigt Text in Textzeilen von je 8 Rasterzeilen. Er zählt keine Textzeilen: Er schaut sich jede Rasterzeile
von 48 bis 247 an und stellt eine einzige Frage: *Sind die untersten drei Bits dieser Zeile gleich YSCROLL*
(`$D011`, Bits 0–2)? Wenn ja, ist die Zeile eine **Bad Line**, und eine neue Textzeile beginnt:

| wann (unser Takt; Bauers ist eins mehr) | was der VIC in einer Bad Line tut |
|---|---|
| jeder Takt, in dem die Bedingung wahr ist | geht in den *Display-Zustand*: Er zeigt Grafik, und sein Zähler `VC` zählt die 40 Zeichen der Zeile |
| 11 | fordert vom Prozessor den Bus an (BA low): Er braucht ihn ab Takt 14 |
| 13 | setzt seinen Zeilenzähler `RC` auf 0: die erste der 8 Rasterzeilen der Textzeile |
| 14–53 | liest die 40 Zeichen der Textzeile und ihre Farben (der Prozessor wartet) |
| 58 | `RC` ist 7? Dann ist die Textzeile vorbei: Idle-Zustand, und `VCBASE` (wo die nächste Textzeile beginnt) rückt um 40 weiter |

Mit YSCROLL auf 3, dem üblichen Wert, beginnen die Textzeilen in den Rasterzeilen 51, 59, 67 ... 243: 25 Textzeilen.

## FLD: ein Scrollwert, der nie passt {#fld-a-scrolling-that-never-fits}

Ändern Sie YSCROLL in jeder Rasterzeile so, dass es nie gleich den untersten Bits der Zeile ist, und keine Textzeile
beginnt. Die Textzeile, die gerade gezeigt wurde, endet nach ihren 8 Rasterzeilen, dann ist der VIC im Idle-Zustand: Er
zeigt die Hintergrundfarbe und, in Schwarz, die Punkte des letzten Bytes seiner 16 KB (`$3FFF` in der ersten Bank;
im Bitmap-Modus ist alles schwarz). Wenn Sie aufhören, wird YSCROLL so gesetzt, dass es zur nächsten Zeile passt, und
dort beginnt die nächste Textzeile, mit genau den Zeichen, die ohnehin gekommen wären. Sie kommen später, das ist
alles.

Unsere Routine braucht dafür keinen exakten Takt, und das macht sie robust. Sie liest die Zeile `r` aus `$D012` und
schreibt YSCROLL = `(r + 3) & 7`. Dieser Wert passt weder zu `r` noch zu `r + 1` noch zu `r + 2`. Ihr
Schreibzugriff landet höchstens 14 Takte nach dem Lesen (19 mehr, wenn der VIC dazwischen Sprites holt), und die
Schleife schreibt 21 Takte später erneut: Keine Zeile trifft je auf einen Wert, der zu ihr passt. Sprites,
NTSC-Maschinen mit ihren 64 oder 65 Takten pro Zeile, ein verspäteter Interrupt: Nichts davon spielt eine Rolle. Die
letzte Zeile der Lücke bekommt `(last + 1) & 7`, und die Textzeilen gehen weiter.

Eines muss exakt sein: Kein Schreibzugriff darf die erste Zeile der Lücke zu spät erreichen. Wäre diese Zeile eine
Bad Line, versetzt ein Wert, der auch nur einen Takt lang zu ihr passt, den VIC in den Display-Zustand, und das ist
ein Crunch, keine Lücke (siehe unten). Deshalb beginnt die Schleife in der Zeile davor, sobald `$D012` sie anzeigt.
Ihr Interrupt kommt 8 Zeilen vor der Lücke: Wir haben zuerst 4 versucht, und die Routine kam nach der Bad Line an,
die sie verhindern sollte (im Bildtest kam die Lücke eine Textzeile zu spät, Zeilen 101 bis 105 statt 93 bis 105).
8 Zeilen, wie bei den anderen direkten Einträgen, geben ihr Luft.

## Line Crunch: eine Textzeile beginnen und sie zurücknehmen {#line-crunch-begin-a-row-then-take-it-back}

Jetzt das Umgekehrte: Lassen Sie YSCROLL am Anfang der Zeile passen, sodass der VIC in den Display-Zustand geht, und
sorgen Sie dafür, dass es **vor Takt 11** nicht mehr passt, bevor der VIC den Bus anfordert. Was passiert:

- Der VIC ist im Display-Zustand: Er zeigt eine Zeile, und `VC` zählt 40 Zeichen.
- Er hat `RC` nie auf 0 gesetzt (das wäre in Takt 13 gewesen): `RC` ist immer noch 7 von der Textzeile davor.
- In Takt 58 ist `RC` 7: Die Textzeile ist vorbei, und `VCBASE` rückt um 40 Zeichen weiter.

Eine ganze Textzeile ist in einer Rasterzeile vorübergegangen. Tun Sie es in der nächsten Zeile noch einmal, und in
der übernächsten: Jede gecrunchte Zeile überspringt eine Textzeile. Nach `rows` davon passt YSCROLL ordentlich zur
nächsten Zeile, und dort beginnt eine gewöhnliche Textzeile, `rows` Textzeilen weiter im Speicher des Bildschirms.
Der VIC liest in einer gecrunchten Zeile keine Zeichen (er nimmt nie den Bus), also zeigt er die letzte Zeile der
Zeichen der vorigen Textzeile, den „Haufen“, den Bauer beschreibt. Wir verstecken ihn: Die gecrunchten Zeilen werden
in einem ungültigen Modus geschrieben (ECM und Bitmap zugleich), in dem der VIC nur Schwarz zeigt. Der alte Modus
kommt in Takt 61 der letzten gecrunchten Zeile zurück, im rechten Rahmen.

Dieser Trick ist exakt. **Gemessen in VICE auf PAL, NTSC und altem NTSC**, mit dem Schreibzugriff Takt für Takt
verschoben:

| der Schreibzugriff auf `$D011` landet in unserem Takt | Ergebnis |
|---|---|
| −1 (die Zeile davor) | in der Zeile beginnt keine Textzeile: eine Lücke von einer Zeile, kein Crunch |
| 0 bis 11 | Crunch |
| 12 und später | eine gewöhnliche Textzeile (der VIC hat den Bus angefordert und `RC` auf 0 gesetzt) |

Die Routine schreibt in **Takt 6**, in der Mitte. Ihre Schleife dauert genau eine Zeile: `sta $d011` plus 13 Takte,
dann `N - 23` Takte in einer „Rutsche“ (einer Reihe von `cmp #$c9`-Bytes, so weit vor ihrem Ende betreten wie nötig;
jedes Byte kostet einen Takt) und ein `jmp` zurück. `N` ist 63, 64 oder 65, aus der Messung des stabilen Timers.
Der Bildtest `fx_crunch` cruncht 20 Textzeilen: Eine Schleife, die einen Takt zu kurz ist, würde nach 7 Zeilen aus
dem Fenster von 12 Takten herauslaufen, eine, die einen Takt zu lang ist, nach 6. Beide Gegenproben wurden
ausgeführt und schlagen fehl wie vorhergesagt.

## Was es kostet, was es braucht {#what-it-costs-what-it-needs}

| | FLD | Line Crunch |
|---|---|---|
| Prozessorzeit | von 8 Zeilen vor der Lücke bis zu ihrem Ende | von 8 Zeilen davor bis zur letzten gecrunchten Zeile |
| exakter Takt | nein; auch kein stabiler Timer | ja; `irq::start_stable_timer` |
| Sprites | erlaubt | keine in den gecrunchten Zeilen und der Zeile davor |
| `line` | 16 bis 247; am besten die erste Rasterzeile einer Textzeile (51, 59 ...) | die erste Rasterzeile einer Textzeile, 48 bis 247 (sonst passiert nichts) |

`time_left` von `fx_fld` misst eine Lücke von 150 Zeilen ab Zeile 51: Auf PAL bleiben 483 Promille der Zeit eines
gewöhnlichen Textbildschirms (gezählt: 507), auf den NTSC-Maschinen 377 und 374 (gezählt: 409). Der Rest gehört dem
Interrupt.

**Beide hinterlassen YSCROLL verändert**, für den Rest des Bildes: Die Textzeilen unter der Lücke oder dem Crunch
müssen von dort, wo sie beginnen, alle 8 Zeilen weitergehen. Also würde auch das nächste Bild mit diesem Wert
beginnen. Stellen Sie ihn unterhalb von Zeile 247 zurück, wo keine Textzeile mehr beginnen kann:
`copper::scroll_y(258, 3)` in der Tabelle, oder das Hauptprogramm nach `vic::wait_line(251)`. `bounce` braucht
keins von beiden: Seine zwei Lücken ergeben zusammen 40 Zeilen, ein Vielfaches von 8.

**Eine FLD-Lücke kann nicht direkt auf einen Crunch folgen**, und auch nicht umgekehrt: Jedes ist ein direkter
Eintrag, dessen Interrupt 8 Zeilen vor seiner Zeile kommt, während der davor noch läuft. Deshalb kombiniert `roll`
den Crunch mit YSCROLL selbst: `r` Textzeilen zu crunchen schiebt den Text um `7 r` Zeilen nach oben, und die Zeile
der ersten Textzeile, 48 bis 54, fügt noch −3 bis +3 hinzu; die Zeilen 48 bis 50 verdeckt der Rahmen.

## PAL und NTSC {#pal-and-ntsc}

Die Zeilen sind auf allen drei Maschinen dieselben: Bad Lines sind überall von 48 bis 247 möglich. Nur die Schleife
des Crunch kennt die Maschine, über ihre Rutsche. Die Bildtests laufen auf PAL, NTSC und altem NTSC und zeigen auf
jeder dieselben Zeilen.

## Ausprobieren {#try-it}

- `bounce`: ein Logo mit einer Lücke darüber und einer darunter, `40 − gap` Zeilen; der Text darunter steht still.
- `roll`: Der Bildschirm rollt Zeile für Zeile nach oben, 0 bis 161 Zeilen und zurück; eine Lücke unten verdeckt, was
  hinter den 1000 Zeichen des Bildschirms liegt (die Sprite-Zeiger, dann wieder der Anfang des Bildschirms).
