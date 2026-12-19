# Vektoren: schnelle Linien und 3D {#vectors-fast-lines-and-3d}

[`c64::fx::Lines`], [`fx::Matrix`], [`fx::Projection`], [`fx::facing`], [`fx::mul`] · Code: [`c64-rs/c64-fx/asm/lines.s`](../../../../c64-rs/c64-fx/asm/lines.s),
[`c64-rs/c64-fx/asm/vectors.s`](../../../../c64-rs/c64-fx/asm/vectors.s), [`c64-rs/c64-fx/src/lines.rs`](../../../../c64-rs/c64-fx/src/lines.rs), [`c64-rs/c64-fx/src/vectors.rs`](../../../../c64-rs/c64-fx/src/vectors.rs) · Tests:
`c64rs-fx_lines`, `c64rs-fx_vectors`, `c64rs-fx_facing`, `c64rs-fx_cube`, Bildtest `fx_lines` · Beispiel [`vectors`](../../../../c64-rs/c64-fx/examples/vectors.rs) ·
Entscheidung: [ADR 0073](../../../adr/0073-vectors.md)

![Das Beispiel `vectors`: ein Würfel aus Linien, der sich in Perspektive überschlägt und seine Rückseiten verbirgt](../../../../c64-rs/c64-fx/examples/vectors.png)

## Was Sie sehen {#what-you-see}

Ein Würfel aus dünnen Linien überschlägt sich in der Mitte des Bildschirms, in Perspektive: Die Seite, die Ihnen
am nächsten ist, ist größer, und Sie sehen nur die Flächen, die Sie anschauen, so dass er massiv wirkt.
Drahtgittermodelle wie dieses waren ab den späten Achtzigern der Stolz der C64-Demos, lange bevor man der Maschine
überhaupt 3D zutraute. In jedem Bild dreht das Programm 8 Ecken im Raum, bringt sie auf den Bildschirm, rechnet
aus, welche Flächen sichtbar sind, und zeichnet ihre Kanten, 25-mal pro Sekunde.

Zwei Dinge machen das möglich: Linien, die ein paar Dutzend Takte pro Punkt kosten, und 3D-Rechnung ohne
Multiplizieren auf dem üblichen Weg, denn ein 6502 kann überhaupt nicht multiplizieren.

## Eine Leinwand aus Zeichen {#a-canvas-of-characters}

Eine Linie braucht eine Bitmap: Punkte, die man einzeln setzen kann. Ein Zeichensatz ist eine, 8 Bytes pro Zeichen,
und er kann klein sein. `Lines` nimmt `columns × rows` Zeichen eines Zeichensatzes und nummeriert sie **die Spalten
hinunter**: Spalte `c`, Zeile `r` ist Code `c × rows + r`. Dann folgen die Bytes einer Zeichenspalte im Speicher
aufeinander, 8 × rows davon, und das Byte mit dem Punkt (x, y) liegt bei

```text
column_start[x / 8] + y          bit 7 - (x % 8)
```

Ein Schritt nach unten ist also `iny`, und ein Schritt nach rechts innerhalb eines Bytes ist einfach das nächste
Bit. `show` schreibt die Codes in einen Bildschirmspeicher; Code 255 bleibt für den Rest davon leer. Eine Leinwand
hat höchstens 255 Zeichen: 16 × 15 (128 × 120 Punkte), 32 × 7 (256 × 56), 14 × 14 für das Beispiel.

## Bresenham, ausgerollt {#bresenham-unrolled}

Um von (x1, y1) nach (x2, y2) mit `dx ≥ dy` (eine flache Linie) zu zeichnen, gehen Sie jedes Mal einen Punkt nach
rechts und führen einen Fehler, der bei `dx / 2` beginnt. Jeder Punkt zieht `dy` ab; würde er unter 0 fallen,
gehen Sie eine Rasterzeile nach unten (oder oben) und geben `dx` zurück. Keine Multiplikation, keine Division, nur
Bytes (der Wikipedia-Artikel "Bresenham's line algorithm" leitet es her). Auf dem 6502 liegt der Fehler in X, und
jeder der 8 Punkte eines Bytes hat seinen eigenen Code, also ist das Bit des Punkts eine Konstante:

```text
lda (column),y   ; 5
ora #%00100000   ; 2  this dot
sta (column),y   ; 6
txa              ; 2
sbc dy           ; 3  error - dy (the carry is set)
bcs +            ; 3  still ≥ 0: same line
adc dx           ; 3  + dx: the carry is set again
iny              ; 2  one line down (dey for up)
+ tax            ; 2  23 cycles a dot, 27 with a step
```

Das ist die letzte Spalte der Linie. Das Ende der Linie kostet pro Punkt nichts: Dieser Code hat nach jedem Punkt
ein Byte mehr, ein `NOP`, und die Routine schreibt ein `RTS` an die Stelle nach dem letzten Punkt der Linie (und
nimmt das der Linie davor weg).

**Die Spalten vor der letzten sammeln ihre Punkte**, wie Bitbreaker es macht (Codebase64, `base:lines`): Warum ein
Byte achtmal lesen, ODER-verknüpfen und schreiben, wenn man es einmal schreiben kann? Der Fehler liegt in A, und
jeder Punkt ist nur ein Test:

```text
sbc dy           ; 3  error - dy
bcc step_s_k     ; 2  below 0: a step after this dot
```

5 Takte pro Punkt. Der Code weiß, für welchen Punkt jeder Test ist und wo der Lauf von Punkten in diesem Byte begann:
Es gibt eine Kette von Tests für jeden ersten Punkt `s` (8 + 7 + … + 1 = 36 Tests). Ein Schritt springt in einen
kleinen Block, der die Maske des Laufs lädt (Punkte `s` bis `k`, eine Konstante), sie einmal in das Byte
ODER-verknüpft, Y weiterzählt und schon den nächsten Punkt testet, mit beiden Änderungen des Fehlers in einer
Addition (`+ dx − dy`). Macht eine Linie nach jedem Punkt einen Schritt, bleibt sie in dieser Kette von Blöcken:
24 Takte pro Punkt. Ein Byte ohne Schritt bis zu seinem Ende kostet 44 Takte, um es zu schreiben und die nächste
Spalte zu nehmen. Eine flache Linie: 10,5 Takte pro Punkt statt 23; bei 45 Grad 27,4 statt 30,4.

Steile Linien (`dy > dx`) laufen nach unten, eine Rasterzeile pro Punkt, und machen ab und zu einen Schritt zur
Seite. Hier ist das Ende eine Rasterzeile, keine Stelle im Code, also läuft Y bis 0 hinauf: Der Zeiger wird um
ebenso viel tiefer gesetzt, und das Ende ist ein `beq` (27 Takte pro Punkt, 31 mit einem Schritt). Senkrecht nach
unten hat eine eigene Schleife, 18 Takte pro Punkt. Alle Linien werden von links nach rechts (flach) oder von oben
nach unten (steil) gezeichnet, so dass eine Linie in beiden Richtungen dieselben Punkte hat.

Bitbreakers Vektor-Füller auf Codebase64 (`base:filling_the_vectors`) geht an den Kanten seiner Polygone auf
dieselbe Weise entlang: `sbc dy : bcs : adc dx`, ausgerollt, mit selbstveränderndem Code. Seine steilen Linien
brauchen 23 Takte pro Punkt, mit der Adresse der Spalte in den Code geschrieben; für eine Leinwand beliebiger Größe
heißt das, bei jeder neuen Spalte 16 Adressen neu zu schreiben (etwa 70 Takte gegen 4 gesparte pro Punkt): Nach
dieser Rechnung lohnt es sich nur für Linien, die steiler als etwa 65 Grad sind, also bleiben unsere bei 27.

**Was eine Linie außer ihren Punkten kostet**, ist ihre Vorbereitung, etwa 210 Takte: die Differenzen, welcher
Code, wohin das `RTS` kommt. Über `line` aus Rust sind es 537: der Aufruf und die Prüfungen von Rust, und das
Rechteck unten. `edges` zeichnet ein ganzes Drahtgitter mit einem Aufruf: Punkte `[x, y]` und Kanten `[a, b]`
zwischen ihnen. Kleine Assembler-Routinen prüfen alle auf einmal (die größte Punktnummer der Kanten, 31 Takte pro
Kante; das Rechteck um die Punkte, 43 pro Punkt; die eigene Schleife von Rust brauchte 140 pro Kante), und eine
Assembler-Schleife zeichnet jede Kante: 324 Takte pro Kante außer ihren Punkten.

**Nur löschen, was gezeichnet wurde.** Jede Leinwand hat ein Rechteck um die Punkte ihrer Linien seit dem letzten
Löschen (vom Assembler-Code für seinen Zeichensatz geführt). `clear` wischt dieses Rechteck, Zeile für Zeile, von
unten nach oben: ein Speicherbefehl `sta column,y` für jede der 32 Spalten (ihre Adressen werden hineingeschrieben,
wenn die Leinwand gewählt wird), an der ersten Spalte des Rechtecks betreten, mit einem `JMP` zum Ende der Zeile,
das nach ihrer letzten Spalte geschrieben wird: 5 Takte pro Byte und 12 pro Zeile. Das Rechteck des Würfels ist oft
die halbe Leinwand. `clear_all` setzt die ganze Leinwand auf null, 5,6 Takte pro Byte: `sta page,y` für jede Seite
in einer Schleife. Codebase64 (`base:filling_the_vectors`) sagt klar, dass es bei gefüllten Vektoren, wo das
meiste gezeichnet wird, am schnellsten ist, den ganzen Puffer "brainlessly" zu löschen; für Linien gewinnt das
Rechteck.

## Multiplizieren, ohne zu multiplizieren {#multiplying-without-multiplying}

3D braucht Produkte: Einen Punkt zu drehen sind 9 davon. Der 6502 kann nicht multiplizieren, und die Multiplikation
von Rust selbst kostet mit den Überlaufprüfungen, die dieses SDK eingeschaltet lässt, mehrere hundert Takte. Der alte
Trick ist eine Tabelle von Quadraten:

```text
a × b = f(a + b) − f(a − b)        with f(x) = x² / 4
```

Beide Quadrate haben denselben Rest bei der Division durch 4, also ist das Ergebnis exakt. `f` ist eine Tabelle mit
512 Einträgen (2 KB mit den oberen Bytes): vier Zugriffe statt acht Runden Schieben. Schreibt man `a` in das untere
Byte der Tabellenadresse (`lda squares+a,x` mit b in X), erledigt das sogar die Addition umsonst. `fx::mul(a, b)`
ist genau das, für vorzeichenbehaftete Bytes: 61 bis 69 Takte.

**Eine Drehung** (`fx::Matrix::turn(x, y, z)`) sind 9 Zahlen, 127 steht für 1, aus 3 Winkeln: 14 Produkte von Sinus
und Kosinus. Das sind Produkte zweier Werte derselben Art, `a × b / 127`, und dafür gibt es eine eigene Tabelle:
`g(a + b) − g(a − b)` mit `g(x) = x² / 508`, ein Byte pro Eintrag, auf 1 genau. 1.155 Takte für die ganze Drehung.
(Dasselbe in Rust brauchte 3.785.)

**Projizieren** (`fx::Projection::project`) dreht eine Liste von Punkten und bringt sie in Perspektive auf die
Leinwand: `middle + x × d / (d + z)`, mit dem Auge `d` vor der Mitte. Die Division ist ebenfalls eine Tabelle, vom
Compiler aus `d` erstellt (`Projection::new` ist eine `const fn`). Der Weg von Codebase64s `base:3d_rotation`: Die
9 Einträge der Drehung werden einmal pro Aufruf in die Operanden der Tabellenzugriffe geschrieben, so dass jedes
Produkt zwei Zugriffe mit der Koordinate als Index ist (128 dazu addiert, so dass aus −127 bis 127 die Werte 1 bis
255 werden):

```text
lda g+127+m,x    ; 4  g(x + m)      m: the entry, written in once per call
sec              ; 2
sbc g+127-m,x    ; 4  − g(x − m): m × x / 127
```

x steht in X und y in Y, also ist eine Zeile der Matrix zwei Produkte und das z-Produkt (zuerst gebildet, für alle
drei Zeilen) in 26 Takten. Die Perspektive ist ein weiteres Produkt, `q × f / 64` mit `f` aus der Tabelle für das
gedrehte z, aus zwei Tabellen von `x² / 256`. 281 Takte pro Punkt; eine erste Version mit exakten 16-Bit-Produkten
und ihren Vorzeichen brauchte 764. Der Preis: Jede Koordinate ist eine Summe gerundeter Produkte, also kann eine
Stelle bis zu 2 Punkte von der exakten entfernt sein (gemessen: 1,8).

## Verdeckte Flächen {#hidden-faces}

Eine Fläche schaut Sie an, wenn ihre Ecken, so wie sie auf der Leinwand gezeichnet sind, im Uhrzeigersinn
herumgehen: abgewandt gehen dieselben Ecken andersherum. Das ist das Vorzeichen eines Kreuzprodukts zweier ihrer
Kanten, `(b − a) × (c − a)`, zwei Produkte von Differenzen (Codebase64, `base:backface_culling`).
`fx::facing(points, faces)` macht das für bis zu 15 Flächen in Assembler, mit exakten Produkten aus der Tabelle der
Quadrate, solange die Ecken weniger als 128 Punkte auseinander liegen (sonst werden die Differenzen halbiert), und
liefert ein Bit für jede Fläche: 343 Takte pro Fläche. Es funktioniert für jede konvexe Form, deren Flächen ihre
Ecken von außen gesehen im Uhrzeigersinn aufzählen, auch in Perspektive, und stimmt mit dem überein, was gezeichnet
wird, weil es auf die gezeichneten Ecken schaut.

Das Beispiel macht aus den Bits mit einer Tabelle, die beim Kompilieren erstellt wird, die Kanten, die zu zeichnen
sind: 64 Mengen von Flächen, 4 bis 9 Kanten statt 12. Eine erste Version testete die Flächen in Rust: 7.880 Takte,
mehr als die Linien, die sie sparte. Eine zweite schaute stattdessen auf die Drehung (die Richtung einer Fläche,
gedreht, ist eine Spalte der Matrix), etwa 500 Takte, aber nur für einen Würfel, der in seiner Drehung zentriert
ist, und mit einer Schwelle, die für jede Ansicht ausgerechnet werden musste.

## Gemessen {#measured}

`c64rs-fx_lines`, `c64rs-fx_vectors` und `c64rs-fx_cube`, auf PAL, NTSC und altem NTSC.

- **Jedes Byte richtig:** 1.020 Linien (feste in jeder Richtung, zufällige, kurze, Formen aus 30 Kanten) auf fünf
  Leinwänden (ein Zeichen, 256 Punkte breit, Spalten, die Seitengrenzen überschreiten), verglichen mit einem Modell
  des Algorithmus: 0 falsche Bytes; nichts hinter die Leinwand geschrieben.
- **`clear` wischt das Rechteck und sonst nichts**: 50 Rechtecke von Linien und Formen auf den fünf Leinwänden, bis
  zur letzten von 32 Spalten, die Leinwand vor jedem Löschen voller $FF: 0 falsche Bytes.
- **Alle 65.536 Produkte** von `mul` (nur mit Additionen geprüft: `a × (b + 1) = a × b + a`).
- **Drehungen** genau nach ihrer Formel; Zeilen innerhalb von 1,4 % ihrer Länge und 1 Grad von einem rechten Winkel.
- **Projektionen** genau wie das Modell der Tabellenrechnung, nah (Auge 20 entfernt), fern (30.000) und an den Enden
  der Tabelle; höchstens 1,8 Punkte von der exakten Perspektive.
- **`facing`** als das Vorzeichen des Kreuzprodukts für 295 zufällige Flächen, klein und irgendwo auf 256 × 256
  (halbiert), und feste (im Uhrzeigersinn, andersherum, drei Ecken in einer Reihe).

Zeit, ohne das Bild (`fx_lines`, `fx_vectors`):

| | Takte |
|---|---|
| eine flache Linie aus 128 Punkten, über `line` | 2.030 (3.828, wenn jeder Punkt geschrieben wird) |
| 120 Punkte bei 45 Grad | 3.926 (4.147) |
| 120 Punkte senkrecht nach unten | 2.734 |
| 120 Punkte steil (63 Schritte) | 4.239 |
| 256 flache Punkte | 3.372 (7.198) |
| ein Aufruf von `line`, außer seinen Punkten | 537 |
| eine Kante, außer ihren Punkten | 324 |
| `clear`, ein Rechteck aus 4 Spalten zu 10 Punkten | 558 |
| `clear`, 1.920 Bytes | 11.278 |
| `clear_all`, 2 KB | 11.606 |
| `mul` (mit dem Aufruf aus Rust) | 108 |
| `Matrix::turn` | 1.155 |
| `project`, 8 Punkte | 3.140 (281 pro Punkt; vorher 764) |
| `facing`, 6 Flächen | 2.190 (343 pro Fläche) |

**Die Schleife des Beispiels** (`fx_cube`), jede ihrer 256 Runden (danach wiederholen sich die Winkel), mit
eingeschaltetem Bild: Drehung, Ecken, Flächen, Löschen, Kanten in die verborgene Leinwand. Sie muss in zwei Bilder
passen, mit Zeit, um auf Rasterzeile 251 zu warten und umzuschalten:

| | die meiste Arbeit | zwei Bilder |
|---|---|---|
| PAL | 28.702 | 39.312 |
| NTSC | 29.172 | 34.190 |
| altes NTSC | 29.252 | 33.536 |

Höchstens: Drehung und Ecken 4.478, Flächen 2.675, Löschen 8.248, Kanten 13.982. Die erste Version (jeder Punkt
geschrieben, die ganze Leinwand gelöscht, Produkte mit ihren Vorzeichen, verdeckte Flächen aus der Drehung) brauchte
auf altem NTSC 31.937 Takte für einen Würfel von 22 in einer Leinwand von 12 × 12; eine Leinwand von 13 × 13
verfehlte es um 10 Takte. Diese zeichnet einen Würfel von 26 in 14 × 14 (112 × 112 Punkte), mit 4.000 Takten
Reserve.

## Benutzung {#using-it}

```rust
use c64::prelude::*;

static VIEW: fx::Projection = fx::Projection::new(200, [56, 56]);
const CUBE: [[i8; 3]; 8] = [
    [-26, -26, -26], [26, -26, -26], [-26, 26, -26], [26, 26, -26],
    [-26, -26, 26], [26, -26, 26], [-26, 26, 26], [26, 26, 26],
];
// Three corners of each face, clockwise as seen from outside.
const FACES: [[u8; 3]; 6] = [[0, 2, 6], [1, 5, 7], [0, 4, 5], [2, 3, 7], [0, 1, 3], [4, 6, 7]];
// The edges for each set of faces that look at the eye: the example `vectors` makes them at compile time.
static SHOWN: [([[u8; 2]; 12], u8); 64] = edges_for_faces();
# const fn edges_for_faces() -> [([[u8; 2]; 12], u8); 64] { [([[0; 2]; 12], 0); 64] }
# let (a, b) = (0u8, 0u8);

let mut canvas = fx::Lines::new(0x8800, 14, 14);   // 112 × 112 dots, character set at $8800
canvas.show(0x8400, 5, 13);
let mut points = [[0u8; 2]; 8];
VIEW.project(&fx::Matrix::turn(a, b, 0), &CUBE, &mut points);
let (edges, n) = &SHOWN[fx::facing(&points, &FACES) as usize];
canvas.clear();
canvas.edges(&points, &edges[..*n as usize]);
```

Zeichnen Sie in eine Leinwand, während der VIC eine andere zeigt (zwei Zeichensätze, dieselben Codes auf dem
Bildschirm), und schalten Sie `$D018` unterhalb des Bildschirms um: Das Beispiel `vectors` macht genau das.

## Grenzen {#limits}

- 255 Zeichen pro Leinwand, 32 Spalten, 25 Zeilen; Linien werden ODER-verknüpft (einzelne Linien lassen sich nicht
  löschen; löschen Sie das Rechteck mit `clear`).
- Punkte für `project` nicht weiter als 120 von der Mitte entfernt (69 in jeder Richtung); Stellen, die von der
  Leinwand fallen, lassen `edges` abbrechen: Halten Sie die Form klein genug für ihren nächsten Punkt.
- Die Routinen schreiben in sich selbst: nicht reentrant, nicht aus einem Interrupt, während das Hauptprogramm
  zeichnet.
- Drehungen sind auf etwa 1 % genau: gut fürs Auge, nicht um Tausende kleiner Drehungen aufzusummieren (beginnen Sie
  die Drehung jedes Bilds bei den Winkeln, wie das Beispiel es tut).
