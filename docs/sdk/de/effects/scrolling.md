# Hardware-Scrolling: feine Schritte durch den VIC, ganze Zeichen durch Kopieren, Farben vor dem Strahl {#hardware-scrolling-fine-steps-by-the-vic-whole-characters-by-copying-colours-ahead-of-the-beam}

[`c64::tiles::View`] (Crate [`c64lib-text`](../../../../c64-rs/c64lib-text)) · Code: [`c64-rs/c64lib-text/src/tiles.rs`](../../../../c64-rs/c64lib-text/src/tiles.rs), [`c64lib-text/asm/tiles.s`](../../../../c64-rs/c64lib-text/asm/tiles.s) ·
Tests: `c64rs-text_tiles`, `c64rs-text_tiles_scroll`, `c64rs-text_tiles_sprite`, `c64rs-machine_tiles` · Beispiele [`world_map`](../../../../c64-rs/c64lib-text/examples/world_map.rs), [`side_scroller`](../../../../c64-rs/c64lib-text/examples/side_scroller.rs) · Entscheidung: [ADR 0047](../../../adr/0047-c64lib-text.md) ·
der andere Weg: [AGSP](agsp.md)

![Das Beispiel `world_map`: eine Insel, viel größer als der Bildschirm, in jede Richtung](../../../../c64-rs/c64lib-text/examples/world_map.png)

## Was Sie sehen {#what-you-see}

Eine Welt, viel größer als der Bildschirm, gebaut aus Kacheln von 2 × 2 Zeichen, scrollt in alle acht Richtungen,
weich, Punkt für Punkt, 50 Bilder pro Sekunde. Jedes scrollende Spiel auf dem C64 tut das, und jedes kämpft mit
denselben zwei Problemen: Der VIC verschiebt sein Bild nur um bis zu 7 Punkte, und für die Farben gibt es nur einen
Speicher. Diese Seite erklärt, wie `tiles::View` beide löst, auf die klassische Art, ohne die Risiken von
[VSP](vsp.md).

## Bis zu 7 Punkte: der VIC {#up-to-7-dots-the-vic}

Der VIC hat zwei Register für das „feine Scrollen“: XSCROLL (`$D016`, Bits 0–2) und YSCROLL (`$D011`, Bits 0–2).
Jedes verschiebt das ganze Bild um 0 bis 7 Punkte nach rechts bzw. nach unten. Um Platz für die Zeichen zu schaffen,
die an den Rändern hereinkommen, kann der VIC sein Fenster verkleinern: 38 Spalten statt 40 (`$D016` Bit 3 aus),
24 Textzeilen statt 25 (`$D011` Bit 3 aus). Der Rahmen verdeckt dann den Rand, an dem eine neue Spalte oder Zeile
erscheint.

Für eine Karte, die sich um `x` Punkte nach rechts bewegt, ist XSCROLL `7 − (x & 7)`: Bei 0 sitzt das Bild 7 Punkte
weiter rechts, bei 7 ist es ganz nach links gewandert. **Mit 38 Spalten und XSCROLL = 7 − Punkte ist Spalte 39
vollständig verdeckt**: Die neue Spalte kann dort geschrieben werden, bevor jemand sie sieht (getestet mit einem
Sprite-Punkt, der auf einen Punkt der Karte trifft, `text_tiles_sprite`).

## Der 8. Punkt: jedes Zeichen verschieben {#the-8th-dot-move-every-character}

Nach 7 Punkten springt das feine Scrollen auf 0 zurück, und jedes Zeichen muss um eine Stelle wandern: 1000 Bytes.
Unsere handgeschriebene Schleife braucht dafür **11.248 Takte**, mehr als ein halbes PAL-Bild (19.656 Takte), und
mit Bad Lines und dem Interrupt des KERNAL etwa 13.000. Würde man sie kopieren, während der VIC sie zeigt, risse das
Bild in zwei Teile.

Deshalb gibt es **zwei Bildschirme**. Der VIC zeigt den einen, das Programm verschiebt die Zeichen auf den anderen,
und im richtigen Moment tauscht ein einziger Schreibzugriff auf `$D018` die beiden. `View` wartet nicht einmal auf
den 8. Punkt: Es verschiebt die Zeichen im Voraus, in vier Teilen, während es ohnehin auf den Strahl wartet, in die
Richtung, in die die Bewegung führt. Kehrt der Spieler um, fängt es von vorn an.

## Die Farben: ein Speicher, ein Wettlauf mit dem Strahl {#the-colours-one-memory-a-race-with-the-beam}

Das Farb-RAM (`$D800`–`$DBFF`) lässt sich nicht tauschen: Es gibt nur eines. Seine 1000 Farben müssen **zwischen
zwei Bildern** verschoben werden, in der Zeit, in der der VIC sie nicht liest. Dort hat niemand 13.000 Takte.

Der Trick, aus c64lib: **Beide Hälften einer Kachel haben dieselbe Farbe**. Verschiebt man die Karte um ein Zeichen
zur Seite, ändert sich nur jede zweite Farbspalte; die anderen sind schon gleich ihrem Nachbarn. Das halbiert die
Arbeit. Und `View` wartet nicht auf den Rahmen: Es verschiebt die Farben **Zeile für Zeile von oben, direkt nach dem
Tausch**, vor dem Rasterstrahl her. Der Strahl braucht 8 Rasterzeilen für eine Textzeile, etwa 500 Takte; eine
Routine, die pro Zeile weniger braucht, wird nie überholt.

Gemessen in x64sc, Bildschirm aus (ADR 0047):

| | Takte (ein PAL-Bild hat 19.656) |
|---|---|
| 1.000 Zeichen auf den anderen Bildschirm | 11.248 |
| Farben zur Seite, ohne die neue Spalte | 6.491 |
| Farben nach oben oder unten | 8.970 |
| Farben diagonal | 13.704 |

`machine_tiles` misst, was das auf den drei Maschinen erlaubt: eine neue Position in jedem Bild bei Schritten von
bis zu 4 Punkten zur Seite und 2 diagonal auf PAL, 2 zur Seite auf NTSC. Auf dem ältesten NTSC-Chip
(64 Takte × 262 Zeilen) zeigt eine diagonale Bewegung etwa jedes achte Bild zweimal: Die Farben brauchen dort fast
das ganze Bild.

## So oder mit AGSP? {#this-way-or-agsp}

| | `tiles::View` (kopieren) | `fx::agsp` (VSP) |
|---|---|---|
| pro Schritt um ein Zeichen | 1000 Zeichen, etwa 500 Farben (zur Seite) | 22 oder 40 Zeichen und Farben |
| Bildschirme | zwei (Tausch über `$D018`) | einer, mit 1024 Zeichen |
| Zeit | 11.248 Takte für die Zeichen pro Zeichenschritt, verteilt auf die Bilder davor; 6.491 bis 13.704 für die Farben im Bild des Schritts | Zeilen 34 bis 75 + fine, in jedem Bild |
| oberer Bildschirmrand | frei (eine Leiste mit Punkten und Leben) | schwarz von Zeile 51 (55 bei 24 Textzeilen) bis 74 + fine |
| Risiko | keines | **beschädigt auf manchen Maschinen den Speicher** ([VSP](vsp.md)) |
| Kacheln | 2 × 2, je eine Farbe | beliebig |

Für ein Spiel, das niemals seine Daten verlieren darf, ist Kopieren der sichere Weg. Für eine Demo, oder ein Spiel,
dessen Macher das Risiko in Kauf nimmt und die empfindlichen Bytes schützt, lässt AGSP dem Prozessor den größten
Teil seiner Zeit.

## Ausprobieren {#try-it}

- `world_map` (Beispiel von `c64lib-text`): eine Welt aus Kacheln, mit dem Joystick gesteuert.
- `side_scroller`: ein Scroller mit zwei Zeilen für den Punktestand, die stillstehen.
- `wander` (Beispiel von `c64-fx`): dieselbe Art Welt mit AGSP.
