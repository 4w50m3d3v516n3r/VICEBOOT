# DYSP: Sprites in beliebiger Höhe, durch den seitlichen Rahmen {#dysp-sprites-at-any-height-through-the-side-borders}

[`c64::fx::open_sides`], [`fx::open_sides_late`] · Code: [`c64-rs/c64-fx/asm/sides.s`](../../../../c64-rs/c64-fx/asm/sides.s) · Test: `c64rs-fx_sides`, Bildtests
`fx_sides` und `fx_sides_end` · Beispiel [`dysp`](../../../../c64-rs/c64-fx/examples/dysp.rs) · Entscheidung: [ADR 0068](../../../adr/0068-dysp-open-sides.md)

![Das Beispiel `dysp`: acht schattierte Kugeln in einer Schlange, durch beide seitlichen Rahmen](../../../../c64-rs/c64-fx/examples/dysp.png)

## Was Sie sehen {#what-you-see}

Acht Sprites, die sich wellenförmig durch das Bild bewegen, aus dem Bildschirm hinaus in den linken Rahmen, wieder
hinüber, hinaus in den rechten Rahmen, jedes in seiner eigenen Höhe, als gäbe es den Rahmen des C64 nicht.
„Different Y Sprite Positions“, DYSP, ist der Sprite-Vetter von [DYCP](dycp.md) und seit den späten Achtzigern ein
Klassiker der Demos.

Acht Sprites in acht Höhen sind auf dem C64 nichts Besonderes: Jedes Sprite hat sein eigenes Y-Register. Der Trick
ist, *wo* sie sind. Der seitliche Rahmen verdeckt alles außerhalb der 320 Punkte des Bildschirms, Sprites auch. Um
sie dort zu zeigen, muss der Rahmen in **jeder Rasterzeile** geöffnet werden, die sie kreuzen, und da wird es
schwierig.

Die Referenzen sind zwei Artikel von Compyx (2016) auf
Codebase64:
[DYSP mit Strecken über `$D017`](https://codebase.c64.org/doku.php?id=base:dysp_d017) und
[mit einer Takttabelle](https://codebase.c64.org/doku.php?id=base:dysp_cycle_table). Unser Code ist unser eigener; er
geht einen dritten Weg.

## Zwei Tricks in jeder Zeile {#two-tricks-in-every-line}

**Der seitliche Rahmen.** Der VIC schließt den rechten Rahmen, wenn sein Strahl den rechten Rand des Bildschirms
erreicht: X 344 bei 40 Spalten, X 335 bei 38. Schalten Sie genau zwischen beiden von 40 auf 38 Spalten um, in Takt 55
der Zeile, und er sieht seinen Rand nie: Der Rahmen bleibt offen bis zum Ende der Zeile und weiter in den linken
Rahmen der nächsten hinein ([Rahmen](borders.md), `fx::open_borders`). Einen Takt zu früh oder zu spät, und er
schließt sich. `dec $d016` / `inc $d016` schreibt in den Takten 54 und 55.

**Keine Bad Lines.** Im Bereich des Bildschirms beginnt der VIC alle 8 Rasterzeilen eine Textzeile, und in dieser
Zeile nimmt er dem Prozessor 40 Takte weg: eine *Bad Line*. Steht der Prozessor, landet kein Schreibzugriff in
Takt 55. Das Band darf also überhaupt keine Textzeilen haben: In jeder Rasterzeile setzt die Routine das vertikale
Scrollen auf einen Wert, der zu keiner Zeile in der Nähe passt, der Trick von [FLD](fld.md). Der VIC zeigt dann im
Band seinen Hintergrund (und das letzte Byte seines Speichers, als schwarze Punkte: Schreiben Sie eine 0 nach
`$3FFF`).

## Die Sprites nehmen sich ihre Takte {#the-sprites-take-their-cycles}

Jedes Sprite, das in einer Zeile gezeichnet wird, nimmt dem Prozessor 2 Takte davon weg, und der VIC fordert den Bus
3 Takte früher an: 0 bis 19 Takte pro Zeile, je nachdem, *welche* Sprites darin sind. Ein DYSP bewegt seine Sprites
ständig, also unterscheidet sich jede Zeile von der vorigen, und der Schreibzugriff in Takt 55 muss trotzdem exakt
sein.

Die klassischen Antworten:

- **Strecken über `$D017`** (Compyx' erster Artikel): alle 8 Sprites immer in allen Zeilen, in Y-Richtung vergrößert,
  und das Bit für die Y-Vergrößerung wird in jeder Zeile so umgeschaltet, dass ein Sprite seine Zeilen nur dort
  zeigt, wo es sein soll. Die Kosten sind in jeder Zeile gleich. Aber ein Sprite hat nur 19 Zeilen Bild, und alle 8
  sind im ganzen Band an.
- **Eine Takttabelle** (der zweite): in jedem Bild eine Tabelle, welche Sprites in welcher Zeile sind, und daraus,
  wie viele Takte zu warten sind (für alle 256 Kombinationen durch Ausprobieren ermittelt).

`fx::open_sides` misst stattdessen. In jeder Zeile liest es nach den Takten der Sprites den CIA-Timer, der im
Gleichschritt mit dem Strahl läuft (`irq::start_stable_timer`), und wartet den Rest in einer *Rutsche* ab: einer
Reihe von Befehlen mit 2 Takten, in die es hineinspringt, sodass es in Takt 50 landet, egal, was die Sprites
gebraucht haben. Keine Tabelle, keine Vorbereitung pro Bild: Die Sprites dürfen überall sein, beliebig viele, in
Y-Richtung vergrößert oder nicht.

## Die Schleife, Takt für Takt {#the-loop-cycle-by-cycle}

Eine Zeile des Bandes besteht aus 13 Befehlen:

| | Takte |
|---|---|
| `ldy #v` / `sty $d011`: das Scrollen für diese Zeile | 6 |
| `lda #K` / `sbc $dd06`: der Timer, gelesen in seinem letzten Takt *c* | 6 |
| `sta` / `jmp` in die Rutsche, *n* Bytes vor ihrem Ende | 7 |
| die Rutsche: `lda #$a9` ..., `bit $ea`, `nop` | *n* + 1 |
| `dec $d016` ab Takt 50: schreibt in 54 und 55 | 6 |
| `inc $d016` (nach den Sprites der nächsten Zeile) | 6 |
| `dex` / `bne` | 5 |

Der Wert für `$d011` hängt von der Zeile ab (`(line + 3) & 7`), also ist die Schleife 8-mal ausgerollt, ein Block
für jedes line & 7, der Wert in den Block eingebaut. Jeder Block ist genau 64 Bytes lang, Block 0 am Anfang einer
Page: Dann muss von der Adresse einer Rutsche nur das untere Byte berechnet werden, `K − timer`, und die Konstanten
der 8 Blöcke unterscheiden sich um 64.

Kleinigkeiten, die hier zählen:

- Die Rutsche besteht aus `lda #$a9` (2 Takte) und endet mit `bit $ea` (3) und `nop` (2): *n* Bytes vor ihrem Ende
  betreten, braucht sie *n* + 1 Takte. `lda` und `bit` lassen das Carry in Ruhe, also braucht `sbc` in der Schleife
  kein `sec`.
- **Die Ausrichtung durch den Assembler ist auch Code.** Die erste Version hatte Blöcke von 61 Bytes und vor jedem ein
  `.p2align 6`. Der Assembler füllte die 3 Bytes mit `nop`, und der Prozessor führte sie aus, 6 Takte in jeder Zeile.
  Die CPU-History von VICE zeigte es. Jetzt endet jeder Block mit `bne next` / `jmp out` und ist genau 64 Bytes lang.

**Gemessen** in VICE mit einem Tracepoint auf dem `sta` jedes Blocks (der Bildtest mit allen 8 Sprites in
21 Zeilen):

| | keine Sprites | alle 8 Sprites in der Zeile |
|---|---|---|
| PAL | gelesen in Takt 15, Rutsche *n* = 26 | 32, *n* = 9 |
| NTSC | 13, 28 | 31, 10 |
| altes NTSC | 14, 27 | 32, 9 |

Die Rutsche hat 36 Bytes: 6 Takte Reserve auf der einen Seite, 8 auf der anderen. (Nach dem `jmp` von Block 7 zurück
zu Block 0 2 Takte weniger; über die Page-Grenze von Block 3 nach 4 1 weniger.)

## Verwendung {#using-it}

```rust
static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);
LIST.start();
```

- **Das Band**: Zeilen `line` bis `line + lines − 1`, innerhalb des Bildschirms (51 bis 250). Lassen Sie es mit einer
  Textzeile beginnen (51, 59, ... beim üblichen vertikalen Scrollen von 3): Eine Textzeile, die vorher begonnen hat,
  wird bis zu ihrem Ende gezeigt. In der zweiten Rasterzeile einer Textzeile (52, 60, ...) tut der Eintrag nichts,
  weil dort die Zeile vor dem Band eine Bad Line wäre.
- **Nach dem Band** noch eine Zeile Hintergrund, dann geht es mit den Textzeilen weiter: mit den Zeilen 3, 4, ... des
  Bildschirms, wenn das Band mit Zeile 3 begann. Wie bei FLD **bleibt das vertikale Scrollen verändert**:
  `copper::scroll_y(258, 3)` stellt es für das nächste Bild zurück.
- **Sprites**: überall, mit den gewöhnlichen Registern. Ein Sprite bei X 0 ist im linken Rahmen, bei X 344 im
  rechten. Ändern Sie ihre Positionen nach dem Band (`vic::wait_line`).
- **Zeit**: Der Interrupt kommt 13 Zeilen vor dem Band; das Hauptprogramm hat die Zeilen vom Ende des Bandes bis
  dahin. Bei einem Band von 160 Zeilen auf PAL (Zeilen 62 bis 236 für den Eintrag) bleiben 138 von 312 Zeilen.
- **Verspätet**: Hält ein anderer Interrupt den Eintrag auf, zeigt dieses Bild kein Band, sondern den Bildschirm, wie
  er ist; `fx::open_sides_late()` zählt solche Bilder. Der Test `fx_sides` führt das absichtlich herbei.

## PAL und NTSC {#pal-and-ntsc}

Derselbe Code: Die Konstanten der Rutsche werden mit der Länge der Zeile berechnet (63, 64 oder 65 Takte), und die
zusätzlichen Takte der NTSC-Maschinen kommen nach Takt 55. Beide Testprogramme und beide Bildtests laufen auf allen
dreien.

## Ausprobieren {#try-it}

- `dysp` (Beispiel von `c64-fx`): acht schattierte Kugeln in einer Schlange, zwei Wellen zur Seite und eine auf und
  ab (`fx::sine`), durch beide Rahmen.
- Die Bildtests `fx_sides` und `fx_sides_end`: eine Reihe aus 8 Sprites über die volle Breite in der ersten und
  letzten Zeile des Bandes, wo jede verspätete Zeile den Rahmen zeigen würde.
