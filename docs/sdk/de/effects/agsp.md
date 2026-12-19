# AGSP: Der Bildschirm beginnt an beliebiger Stelle und scrollt in jede Richtung {#agsp-the-screen-begins-anywhere-and-scrolls-in-every-direction}

[`c64::fx::agsp`] · Code: [`c64-rs/c64-fx/asm/agsp.s`](../../../../c64-rs/c64-fx/asm/agsp.s) · Test: `c64rs-fx_vsp`, Bildtest `fx_agsp` · Beispiel
[`wander`](../../../../c64-rs/c64-fx/examples/wander.rs) · Entscheidung: [ADR 0066](../../../adr/0066-vsp-agsp.md) · gebaut aus [FLD und Line Crunch](fld.md) und [VSP](vsp.md)

![Das Beispiel `wander`: Eine Welt aus 64 × 64 Zeichen gleitet in jede Richtung vorbei, und der Bildschirm wird nie kopiert](../../../../c64-rs/c64-fx/examples/wander.png)

## Was Sie sehen {#what-you-see}

Eine Welt, viermal so groß wie der Bildschirm, gleitet vorbei, nach oben, nach unten, seitwärts, diagonal, weich,
50 Bilder pro Sekunde, und der C64 kopiert seinen Bildschirm nie. „Any Given Screen Position“ lässt den Bildschirm
bei **jedem seiner 1024 Zeichen** beginnen. Ein Schritt um ein Zeichen zur Seite verschiebt den Anfang um 1, ein
Schritt um eine Textzeile um 40, und nur die Zeichen, die an den Rändern hereinkommen, müssen geschrieben werden:
22 bei einem Schritt zur Seite, 40 bei einem Schritt nach oben oder unten, und ihre Farben. Ein Scroller, der
kopiert, bewegt pro Schritt 1000 Zeichen und 1000 Farben.

## Drei Tricks hintereinander {#three-tricks-in-a-row}

AGSP ist kein neuer Trick des VIC. Es kombiniert drei, die dieses SDK schon hat, in einem schwarzen Band aus
Rasterzeilen über der ersten Textzeile (von Zeile 48 bis 74 + `fine`), in dieser Reihenfolge:

1. **Eine Lücke** ([FLD](fld.md)): Zeilen, in denen keine Textzeile beginnt, von Zeile 48 bis kurz vor dem Crunch.
2. **Line Crunch** ([FLD](fld.md)): `start / 40` Zeilen, von denen jede den Anfang des Bildschirms um 40 Zeichen
   verschiebt, eine Textzeile.
3. **VSP** ([VSP](vsp.md)): eine Zeile, die ihn um den Rest verschiebt, `start % 40` Zeichen.

Dann beginnt die erste Textzeile in Zeile 75 + `fine`. Die Lücke ist so lang, wie der Crunch kurz ist, also steht
die erste Textzeile immer in derselben Rasterzeile, egal, welchen Wert `start` hat. Mit `fine` (0 bis 7) verschiebt
die Routine die erste Textzeile pixelweise nach unten; mit `vic::set_scroll_x` und 38 Spalten verschiebt das Programm
den Bildschirm pixelweise zur Seite. Zusammen: weiches Scrollen in jede Richtung.

Die Zähler `VC` und `VCBASE` des VIC haben 10 Bits: Nach Zeichen 1023 kommt Zeichen 0. Und das Farb-RAM hat 1024
Plätze, gelesen mit demselben Zähler: **Die Farben wandern mit den Zeichen**, umsonst, und laufen mit ihnen über.

## Warum VSP zuletzt kommen muss {#why-vsp-must-come-last}

Die erste Version machte VSP zuerst, in Zeile 48, und crunchte danach. Das funktionierte nicht: `r` gecrunchte
Zeilen verschoben den Bildschirm nur um `max(1, r − 7)` Textzeilen (gemessen). Der Grund liegt in den letzten Takten
von VSP. Die Routine schreibt den alten Modus in Takt 59 zurück, aber der VIC fragt in Takt 58 „ist die Textzeile
vorbei?“: YSCROLL passt dann noch zur VSP-Zeile, also ist die Zeile immer noch eine Bad Line, und der VIC bleibt im
Display-Zustand, wobei `RC` von 7 auf 0 geht. Die nächsten 7 Zeilen sind dann eine gewöhnliche Textzeile (schwarz,
im ungültigen Modus), und ein Crunch funktioniert nur, wenn `RC` 7 ist.

Als letzte Zeile vor der ersten Textzeile schadet das nicht: Die erste Textzeile beginnt mit einer richtigen Bad Line,
die `RC` in Takt 13 ohnehin auf 0 setzt.

## Die Takte {#the-cycles}

| Zeile | was die Routine tut |
|---|---|
| 34 | der Interrupt; die Routine bereitet ihre Werte vor (ihre 14 Zeilen Vorlauf, gemessen: Ihr Einsprung läuft ab Zeile 37, der Code der Lücke ab 41, 6 Zeilen Reserve) |
| 48 bis G − 1 | die Lücke: YSCROLL = `(r + 3) & 7`, was zu keiner Zeile in der Nähe passt |
| G bis F − 2 | Crunch: der Schreibzugriff in Takt 6 jeder Zeile, eine Schleife von genau einer Zeile durch eine Rutsche |
| F − 1 | VSP: der Schreibzugriff in Takt 13 + v (v = 40 − `start % 40`), nach einer Rutsche von N − 21 + v Takten |
| F = 75 + `fine` | der alte Modus (geschrieben in Takt 59 von F − 1), die erste Textzeile |

Mit `start % 40 = 0` passt der VSP-Schreibzugriff zu keiner Zeile: **Es findet kein VSP statt**, und damit auch nichts
von [seinem Risiko](vsp.md#the-dark-side-vsp-can-corrupt-memory). VICE mit `-VICIIvspbug` bestätigt es: Für `start` 0
und 40 protokolliert es keine VSP-Zeile, für 517 schon (77 in einem Lauf von 6 Millionen Takten).

Warum 75? 25 gecrunchte Zeilen und eine VSP-Zeile brauchen 26 Zeilen, und die Lücke braucht eine Zeile (48) davor:
Der Crunch muss mit einer Bad Line beginnen, die der letzte Schreibzugriff der Lücke vorbereitet. 48 + 1 + 26 = 75.

**Gemessen in VICE** auf PAL, NTSC und altem NTSC, jede Zelle von 21 bis 22 Textzeilen gegen die erwartete Stelle
geprüft (der Testbildschirm markiert jedes 40. Zeichen mit einem Buchstaben, sodass nur ein Anfang passt): `start` 0,
39, 40, 77, 517, 1000 und 1023, mit `fine` 0, 1, 2, 3, 5 und 7: alle exakt. Das Testprogramm prüft das vertikale
Scrollen, das jedes `fine` hinterlässt, alle acht, in 64 Bildern, die jeweils woanders beginnen.

## Was es kostet, was es braucht {#what-it-costs-what-it-needs}

| | `fx::agsp` |
|---|---|
| Prozessorzeit | Zeilen 34 bis 75 + `fine`; `time_left` von `fx_vsp`: Auf PAL bleiben 855 Promille der Zeit eines gewöhnlichen Textbildschirms, auf NTSC 825 und 824 (gezählt: 865 und 838) |
| exakter Takt | ja; `irq::start_stable_timer` (`Copper::start` startet ihn) |
| Sprites | keine im Band |
| Textzeilen | höchstens 22 unterhalb von Zeile 75 + `fine`; am besten mit 24 Textzeilen (`ROWS25` aus), siehe unten |
| YSCROLL | bleibt für die Textzeilen auf `(75 + fine) & 7`; das nächste Bild braucht kein `copper::scroll_y` |
| verspätete Bilder | `fx::agsp_late()` zählt sie; sie zeigen den Bildschirm ab Zeichen 0 |

**24 Textzeilen, nicht 25.** Nach Rasterzeile 247 kann keine Textzeile mehr beginnen. Mit `fine` 5 bis 7 würde die
letzte Textzeile in Zeile 248 bis 250 beginnen; sie tut es nicht, und bei 25 Textzeilen zeigt der VIC dort sein
Idle-Byte (`$3FFF` seiner Bank), bis der Rahmen in Zeile 251 beginnt. Bei 24 Textzeilen beginnt der Rahmen in
Zeile 247 und verdeckt es; oben liegt Zeile 55 statt 51 ohnehin im schwarzen Band.

## Die Ränder schreiben {#writing-the-edges}

Der Bildschirm fasst 1024 Zeichen, der VIC zeigt 22 Textzeilen mit 40 = 880 davon; 144 sind außer Sicht. Wenn sich
der Bildschirm um ein Zeichen bewegt, sind die Zeichen, die auf einer Seite hereinkommen, dieselben, die auf der
anderen hinausgehen, eine Textzeile versetzt. Das Programm schreibt sie, und dann muss sich alles auf einmal ändern:
der Anfang, das feine Scrollen nach unten (beide im Eintrag) und das feine Scrollen zur Seite (`$D016`). Mitten in
einem Bild geändert, reißt das Bild, und der Bildschirm springt für ein Bild um 8 Pixel.

Die Zeit zwischen zwei Bildern ist kurz: von Zeile 247 bis zum Eintrag in Zeile 34, auf PAL 99 Zeilen, auf NTSC nur
50. Die erste Version von `wander` erledigte dort ihre ganze Arbeit, und wenn eine Textzeile und eine Spalte zugleich
hereinkamen, brauchte sie 233 Zeilen und endete in Zeile 168 bis 222 des nächsten Bildes: Der Bildschirm flackerte
unterwegs (gemessen, Test `fx_wander`). Der Ausweg ist, jedes neue Zeichen dort zu schreiben, wo das Bild auf dem
Bildschirm es nicht zeigt:

| der Bildschirm bewegt sich | die neuen Zeichen | wo sie im Bild auf dem Bildschirm sind | geschrieben |
|---|---|---|---|
| nach oben (`start − 40`) | Textzeile 0 | außer Sicht, unter den 22 Textzeilen | vor der Änderung |
| nach unten (`start + 40`) | Textzeile 21 | außer Sicht, unter den 22 Textzeilen | vor der Änderung |
| nach links (`start − 1`) | Spalte 0 | Spalte 39, die 38 Spalten immer verdecken | vor der Änderung |
| nach rechts (`start + 1`) | Spalte 39 | Spalte 0, von der 38 Spalten noch 1 bis 8 Pixel zeigen | **nach** der Änderung: Dann ist sie Spalte 39 |

38 Spalten zeigen die Pixel 31 bis 334 (40 Spalten: 24 bis 343): Spalte 0, bei 24 + XSCROLL, behält 1 bis 8 Pixel,
Spalte 39 keines. Ein Schritt nach rechts und nach oben zugleich: Textzeile 0 ohne ihre Spalte 39, die von der Spalte
nach der Änderung geschrieben wird.

Also berechnet die Hauptschleife das nächste Bild und schreibt seine neuen Zeichen, während dieses gezeigt wird,
wartet auf Zeile 250 und ändert den Anfang, `fine` und XSCROLL zusammen (bauen Sie den Eintrag, `fx::agsp(start, fine)`, vor dem Warten; `Copper::set` braucht dann etwa 600 Takte). Damit bleibt das ganze Bild für die Arbeit,
abzüglich der Zeilen des Eintrags.

## Ausprobieren {#try-it}

- `wander` (Beispiel von `c64-fx`): Eine Welt aus Räumen gleitet in einer Acht herum, weich, mit bis zu 4 Pixeln pro
  Bild.
- Der Bildtest `fx_agsp`: Der Bildschirm beginnt bei Zeichen 517, eine Zeile tiefer (`fine` 1).
