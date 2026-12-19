# Rotozoomer: ein Kachelboden, der sich dreht und heranstürzt {#rotozoomer-a-floor-of-tiles-that-turns-and-swoops}

[`c64::fx::Rotozoomer`] · Code: [`c64-rs/c64-fx/asm/roto.s`](../../../../c64-rs/c64-fx/asm/roto.s), [`c64-rs/c64-fx/src/roto.rs`](../../../../c64-rs/c64-fx/src/roto.rs) · Test: `c64rs-fx_roto`,
Bildtest `fx_roto` · Beispiel [`rotozoomer`](../../../../c64-rs/c64-fx/examples/rotozoomer.rs) · Entscheidung: [ADR 0072](../../../adr/0072-rotozoomer.md)

![Das Beispiel `rotozoomer`: ein Schachbrett mit Ringen, das sich dreht und heranstürzt](../../../../c64-rs/c64-fx/examples/rotozoomer.png)

## Was Sie sehen {#what-you-see}

Ein Kachelmuster, das sich dreht wie eine Schallplatte und auf Sie zurast, dann wieder weg, in einer einzigen
fließenden Bewegung. Auf dem Amiga und dem PC der frühen Neunziger war der Rotozoomer der Effekt, der zeigte, dass
eine Maschine schnell rechnen kann. Der C64 hat dafür keine Pixel übrig, aber er hat 1.000 Zeichenzellen, und eine
Zelle gibt ein gutes Pixel ab, ein großes, klobiges.

Jede Zelle des Bildschirms fragt: Welcher Punkt der Textur liegt unter mir, wenn die Textur um diesen Winkel gedreht
und um so viel skaliert ist? Dann zeigt sie dieses Texel. Ehrlich für jede Zelle gerechnet, sind das zwei
Multiplikationen und zwei Additionen pro Zelle, viel zu langsam. Geschickt gerechnet, sind es zwei Additionen.

Auf Codebase64 gibt es keinen Rotozoomer (sein Verzeichnis der Demo-Effekte hat keinen; `base:rotozoomer` und
`base:rotator` gibt es nicht, geprüft am 16.12.2026), daher ist der Entwurf hier unser eigener, gebaut aus dem
Code-Schreiben des Plasmas (ADR 0071).

## Zwei Additionen pro Zelle {#two-additions-a-cell}

Gehen Sie auf dem Bildschirm eine Zelle nach rechts, und der Punkt in der Textur wandert jedes Mal um denselben
Schritt: `(du, dv) = scale × (cos a, sin a)`. Gehen Sie eine Zeile nach unten, und er wandert um denselben Schritt,
um 90 Grad gedreht: `(-dv, du)`. Der Texturpunkt der Zelle in Zeile `r`, Spalte `c` ist also

```text
(u, v) = start(r) + c × (du, dv)
```

`c × (du, dv)` ist für jede Zeile gleich: zwei Tabellen mit 40 Einträgen, `XU` und `XV`, einmal pro Bild gefüllt.
`start(r)` ändert sich von Zeile zu Zeile um eine Addition. Eine Zelle sind dann zwei Additionen und ein
Tabellenzugriff.

**Positionen sind Bytes.** Die Textur hat 16 × 16 Texel, und eine Position ist ein Byte im Festkommaformat 4.4: die
oberen 4 Bits das Texel, die unteren 4 Bits Sechzehntel davon. Ein Byte läuft bei 256 über, die Textur bei 16 Texeln:
dasselbe, also wiederholen sich die Kacheln in jede Richtung, ohne einen einzigen Vergleich. Der Index des Texels ist
`(v & $F0) | (u >> 4)`, und eine Tabelle mit 256 Werten `x >> 4` (`NIB`) spart die vier Schiebebefehle:

```text
lda XU+c         ; 4
adc ustart       ; 3
tax              ; 2
lda XV+c         ; 4
adc vstart       ; 3
and #$f0         ; 2
ora NIB,x        ; 4
tax              ; 2
lda TEX,x        ; 4
sta base+c,y     ; 5  33 cycles
```

Kein `CLC` zwischen den Additionen: Ein Übertrag addiert ein Sechzehntel Texel zur nächsten Summe. Niemand sieht es,
und das Modell des Tests rechnet es mit.

**Code für 6 Zeilen auf einmal.** Wie beim Plasma schreibt `new` den Code für die Zellen, jede Adresse steht in den
Befehlen. Eine Zelle sind 23 Bytes, ein voller Bildschirm wären 23.000. Aber `sta base+c,y` mit Y = 40 × (Zeile
mod 6) lässt eine Routine 6 Zeilen schreiben: 5 Routinen für 25 Zeilen, und ein Treiber, der Y setzt, die richtige
Routine aufruft und den Zeilenschritt addiert (60 Takte pro Zeile). Ein voller Bildschirm sind 6.214 Bytes.

**Die Schritte.** `draw(angle, step, u, v)` holt Sinus und Kosinus aus `fx::sine`, multipliziert sie in Assembler
mit dem Schritt (8 × 8 Bits, durch Schieben und Addieren), füllt `XU` und `XV` (59 Takte pro Spalte) und findet die
Zelle oben links von der mittleren aus mit den Tabellen selbst: Der Weg zurück von der Mitte ist `XU[hc]`, `XV[hr]`
und so weiter. Nur ihre oberen Bytes werden behalten, also liegt die Mitte um höchstens 2/16 Texel daneben, und
nichts anderes braucht eine Multiplikation. In Rust kostete dieselbe Rechnung 2.700 Takte pro Bild; jetzt kostet
alles, was nicht Zellen sind, etwa 1.050.

## Gemessen {#measured}

`c64rs-fx_roto`, auf PAL, NTSC und altem NTSC: jede Zelle so, wie das Modell es sagt, für sechs Bereiche (eine
Zelle, eine und mehrere Gruppen von 6 Zeilen, 39 × 13 von der Ecke versetzt, das Farb-RAM) mit zufälligen Texturen,
Winkeln, Schritten und Positionen; bei 0 und 90 Grad zeigt jede Zelle genau das Texel, das sie zeigen soll. Zeit,
ohne das Bild:

| Zellen | `draw` | `new` |
|---|---|---|
| 40 × 25 | 37.920 Takte | 95.287 |
| 40 × 20 | 31.000 | 78.437 |
| 32 × 20 | 25.248 | 69.083 |

Ein voller Bildschirm braucht auf PAL fast zwei Bilder, auf NTSC mehr: Ein Rotozoomer zeichnet in einen Bildschirm,
den der VIC nicht zeigt, und zeigt ihn, wenn er fertig ist. Die Schleife des Beispiels, 40 × 18 Zellen, zwei
Bildschirme im Wechsel, brauchte mit eingeschaltetem Bild höchstens 29.692 Takte (PAL), 30.163 (NTSC) und 30.208
(altes NTSC): jeweils zwei Bilder, 25 und 30 Bilder pro Sekunde, mit 3.300 Takten oder mehr Reserve. Mit 40 × 20
Zellen blieben auf altem NTSC nur 296 übrig, zu wenig für ein Beispiel.

## Verwendung {#using-it}

```rust
# const SCREEN: u16 = 0x8000;
# const AREA: mem::Region = mem::Region { start: 0xA000, len: 0x1000 };
# static TILE: [u8; 256] = [0; 256];
# let (angle, step, u, v) = (0u8, 16u8, 0x80u8, 0x80u8);
let mut roto = fx::Rotozoomer::new(SCREEN + 3 * 40, 40, 18, AREA); // AREA: Rotozoomer::needs bytes
roto.texture().copy_from_slice(&TILE);                             // 16 × 16, texel (u, v) at 16 v + u
roto.draw(angle, step, u, v);                                      // step 16: a texel a cell
```

- `step` ist, wie weit eine Zelle in der Textur weiterrückt, in Sechzehnteln eines Texels, 1 bis 127. Unter 16 ist
  die Textur größer als die Zellen des Bildschirms (hineingezoomt); darüber überspringen die Zellen Texel, und ab
  etwa 32 wird das Muster zu Rauschen.
- Der Winkel dreht gegen den Uhrzeigersinn, so wie der Bildschirm es zeigt; 256 ist eine volle Umdrehung.
- Für doppelte Pufferung (Double Buffering): zwei Rotozoomer, jeder mit seinem Bildschirm und seinem Bereich (das Beispiel).
- Die Bytes der Textur sind das, was geschrieben wird: Bildschirmcodes, oder Farben für das Farb-RAM.

## Ausprobieren {#try-it}

`cargo xtask c64 rotozoomer` baut das Beispiel: ein Schachbrett aus Blau und Hellblau mit einem weißen Ring auf
jeder Kachel, das sich dreht und heranstürzt, in Multicolor mit einem Zeichensatz aus vier vollen Blöcken. Machen Sie
die Textur zu Ihrer eigenen: Jedes Bild mit 16 × 16 Punkten in vier Farben kachelt den Boden.
