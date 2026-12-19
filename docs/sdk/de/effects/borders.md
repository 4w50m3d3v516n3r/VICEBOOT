# Den Rahmen öffnen {#opening-the-borders}

[`c64::fx::open_borders`] · Code: [`c64-rs/c64-fx/asm/borders.s`](../../../../c64-rs/c64-fx/asm/borders.s) · Test: `c64rs-fx_borders`, Bildtests
`fx_borders` und `fx_borders_full`, Beispiel [`no_borders`](../../../../c64-rs/c64-fx/examples/no_borders.rs) · Entscheidung: [ADR 0062](../../../adr/0062-fx.md)

![Das Beispiel `no_borders`: Kugeln fliegen durch den Rahmen unter und über dem Text](../../../../c64-rs/c64-fx/examples/no_borders.png)

## Was Sie sehen {#what-you-see}

Der C64 zeichnet einen Rahmen um seine 320 × 200 Punkte. Sprites können hineinfahren und verschwinden: Der Rahmen
verdeckt alles. Seit Mitte der 1980er-Jahre zeigen Demos trotzdem Sprites dort, unter dem Text, über ihm und
schließlich links und rechts davon, in jeder Zeile des Bildes. Nichts davon ist ein Fehler im Emulator oder ein
Umbau der Hardware; der VIC-II hat einfach einen Schalter für seinen Rahmen, und man kann ihn den Moment verpassen
lassen, in dem er den Rahmen einschalten sollte.

## Wie der VIC seinen Rahmen zeichnet {#how-the-vic-draws-its-border}

Christian Bauers Artikel über den VIC-II (Abschnitt 3.9, „The border unit“) beschreibt zwei Flipflops:

- **Das vertikale Rahmen-Flipflop** wird gesetzt, wenn der Strahl die *untere* Zeile erreicht, und an der *oberen*
  Zeile gelöscht. Die untere Zeile ist 251 bei 25 Textzeilen (`RSEL`, Bit 3 von `$D011`, ist 1) und 247 bei
  24 Textzeilen; die obere Zeile ist 51 bzw. 55. Der VIC vergleicht im letzten Takt der Zeile und noch einmal dort,
  wo der linke Rahmen endet.
- **Das Haupt-Rahmen-Flipflop** wird gesetzt, wenn der Strahl den *rechten* Rand erreicht, und am *linken*
  gelöscht, aber nur, solange das vertikale Flipflop nicht gesetzt ist. Rechter Rand: X 344 bei 40 Spalten (`CSEL`,
  Bit 3 von `$D016`, ist 1), X 335 bei 38 Spalten. Links: 24 bzw. 31.

Die Vergleiche sind exakt: „die Zeile ist 251“, nicht „die Zeile ist 251 oder größer“. Das ist schon der ganze Trick.

## Unter und über dem Text {#below-and-above-the-text}

Schalten Sie *nach* Zeile 247 und *vor* Zeile 251 auf 24 Textzeilen um. Zeile 247 ist vorbei, also trifft der
Vergleich für 24 Textzeilen nie zu; in Zeile 251 vergleicht der VIC mit 247, und das trifft auch nicht zu. Das
vertikale Flipflop bleibt gelöscht, das Haupt-Flipflop wird am linken Rand jeder Zeile gelöscht: kein Rahmen, ganz
nach unten und herum bis zur Zeile 51 des nächsten Bildes, wo der VIC es ohnehin löschen würde.

Dann schalten Sie zurück auf 25 Textzeilen, aber nicht vor Zeile 252. Der Vergleich am *linken* Rahmen von Zeile 251
zählt ebenfalls: Mit 25 Textzeilen dort wird das Flipflop doch gesetzt (Regel 4 in Bauers Liste). Unsere Routine
schreibt `RSEL = 0` in Takt 0 von Zeile 249 und `RSEL = 1` in Zeile 252, 3 Zeilen auseinander; das Fenster ist
Zeile 248 bis 250 für den ersten Schreibzugriff und 252 bis 246 für den zweiten.

`$D011` hat einen Haken: Bit 7 ist beim Lesen Bit 8 der Zeile des Strahls und beim Schreiben Bit 8 der Zeile des
Raster-Interrupts. Die Routine schreibt das Bit, das `c64-irq` für den nächsten Interrupt aufbewahrt
(`c64_irq_compare8`), nicht das, das sie gelesen hat.

## Links und rechts vom Text {#left-and-right-of-the-text}

Dasselbe mit Spalten, aber das Fenster ist einen Taktzyklus breit. Der VIC vergleicht X in derselben Zeile mit 335
(38 Spalten) und 344 (40 Spalten), 9 Punkte auseinander; der Strahl bewegt sich 8 Punkte pro Takt. Ein Wechsel auf
38 Spalten in genau Takt 55 der Zeile (Bauer zählt ihn als Takt 56: Er beginnt bei 1) kommt nach X 335 und vor
X 344: Keiner der Vergleiche trifft zu, und der Rahmen beginnt in dieser Zeile nicht. Danach zurück auf 40 Spalten,
und dasselbe noch einmal in jeder Zeile, die keinen Rahmen haben soll.

Zwei Dinge machen es schwer, diesen Takt zu treffen:

**Der Jitter des Interrupts.** Ein Interrupt beginnt 0 bis 7 Takte zu spät, je nach dem Befehl, den er
unterbricht. `c64-irq` misst den Strahl mit Timer B von CIA 2, der genau eine Zeile zählt (ADR 0041,
`Raster::stable`); seine direkten Einträge beginnen in jedem Bild im selben Takt ihrer Zeile (`c64_beam_wait`).

**Die Sprites.** Um ein Sprite zu zeichnen, braucht der VIC in jeder Zeile, in der er es zeigt, 2 Takte des Busses,
für seine drei Bytes. Die Sprites 0 bis 2 werden in den Takten 57 bis 62 geholt, die Sprites 3 bis 7 in den Takten
0 bis 9 der nächsten Zeile. Drei Takte vorher zieht der VIC BA herunter: Ab dann hält der Prozessor bei seinem
nächsten Lesezugriff an. So gehören 0 bis 19 Takte einer Zeile dem VIC, je nach den Sprites darin. Eine Schleife mit
einer festen Zahl von Takten pro Zeile müsste wissen, welche Sprites wo sind.

Unsere Routine muss das nicht: In jeder Zeile liest sie den Timer erneut, nach den Takten der Sprites, und wartet den
Rest in einer „Rutsche“ ab (einer Reihe von `cmp #$c9`, ein Takt pro Byte, das später betreten wird):

```
SYNC    ; lda #N-21 / sec / sbc $dd06 / ... / jmp into the slide: continues in cycle 50
dec $d016       ; 6 cycles: writes the old value in cycle 54, the new one (38 columns) in 55
inc $d016       ; 6 cycles: 40 columns again; after the sprites, if there are any
dex / bne
```

**Warum `dec` und nicht `sta`?** Mit Sprite 0 in der Zeile geht BA in Takt 54 auf low. Ein `sta $d016`, das in
Takt 55 schreibt, würde sein letztes Byte in Takt 54 lesen und anhalten. Ein Read-Modify-Write-Befehl liest in den
Takten 50 bis 53 und schreibt zweimal, in 54 und 55: Schreibzugriffe laufen nach BA noch drei Takte weiter. Der
Preis: `$D016` muss `%00x01000` sein (40 Spalten, kein feines Scrollen): `dec` macht daraus `%00x00111`, und `inc`
stellt es wieder her. Die Routine setzt es ab Zeile 249 bis zum Ende und schreibt dann den alten Wert zurück.

## Taktbudget (PAL, 63 Takte pro Zeile) {#cycle-budget-pal-63-cycles-per-line}

| | Takte |
|---|---|
| `SYNC` bis zur Rutsche | 21 |
| Rutsche | 2 bis 31 |
| `dec`, `inc` | 12 |
| `dex`, `bne` | 5 |
| der VIC: 8 Sprites | 19 |

Mit acht Sprites in einer Zeile braucht die Rutsche 5 bis 8 Takte; ohne Sprites etwa 26. Der Timer muss in Takt 3
bis 33 gelesen werden; in `borders.s` gezählt, wird er in Takt 7 bis 31 gelesen. Am spätesten wird er in der
ersten Zeile nach Zeile 252 mit allen acht Sprites gelesen (dort das `sty $d011`); der Bildtest `fx_borders_full` hat sie
nebeneinander über die ganze Breite, ab Zeile 251.

**Beweis, dass der Takt exakt ist**: Mit der Konstante um eins höher oder niedriger (`sbc #20`, `sbc #22`) zeigt der
Bildtest den seitlichen Rahmen in jeder Zeile geschlossen und den oberen und unteren offen.

## Keine Bad Lines {#no-bad-lines}

In jeder 8. Rasterzeile des Textes (einer „Bad Line“) nimmt sich der VIC die Takte 11 bis 53 für die nächste
Zeichenzeile. Ein `dec` in Takt 50 kann dort nicht stattfinden, also öffnet die Routine den seitlichen Rahmen erst ab
Zeile 251 und hört in Zeile 47 des nächsten Bildes auf: Die erste Bad Line kann 48 sein. Den seitlichen Rahmen neben
dem Text zu öffnen, braucht andere Mittel (FLD oder überhaupt keine Bad Lines), für einen späteren Effekt.

## PAL und NTSC {#pal-and-ntsc}

Die zusätzlichen Takte der NTSC-VICs (64 pro Zeile beim ältesten, 65 bei den anderen) kommen nach Takt 55, also ist
der Takt auf allen derselbe. Aber der Timer zählt auf das *Ende* einer Zeile hin: Seine Konstante ist `N - 21` für
N Takte pro Zeile, aus `c64_beam_cycles`, das `irq::start_stable_timer` schreibt.

NTSC-Bilder haben 262 oder 263 Zeilen: Von Zeile 251 bis Zeile 47 sind das 59 Zeilen, nicht 109; die Routine hört
dort von selbst auf. Der Bildtest läuft auf allen drei Maschinen.

## Was im offenen Rahmen zu sehen ist {#what-shows-in-the-open-border}

Das vertikale Flipflop schaltet auch die Grafik ab: Im offenen Rahmen ist der VIC in seinem „Idle-Zustand“ und
wiederholt das Byte bei `$3FFF` seiner 16-KB-Bank (`$39FF` im Extended-Color-Modus). Im Textmodus sind seine 1-Bits
schwarze Punkte auf der Hintergrundfarbe, in den Bitmap-Modi ist alles schwarz. Eine Demo legt dort eine 0 ab oder
macht den Hintergrund schwarz.

Die Y-Position eines Sprites hat 8 Bits. Auf einer PAL-Maschine (312 Zeilen) kommen Y 0 bis 55 in einem Bild zweimal
vor: Ein Sprite mit Y 10 erscheint in Zeile 11, über dem Text, und in Zeile 267, darunter. Das Beispiel `no_borders`
zeigt 16 Kugeln mit 8 Sprites.

## Quellen {#sources}

- Christian Bauer, „The MOS 6567/6569 video controller (VIC-II) and its application in the Commodore
  64“, Abschnitte 3.6.3 (Timing einer Zeile), 3.9 (die Rahmeneinheit), 3.14.1 (Hyperscreen):
  https://cebix.net/VIC-Article.txt (nur gelesen; keine Lizenz angegeben).
- Gemessen in VICE x64sc (PAL 6569, NTSC 6567R8 und 6567R56A).
