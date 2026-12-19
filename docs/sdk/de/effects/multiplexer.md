# Der Sprite-Multiplexer {#the-sprite-multiplexer}

[`c64::fx::Multiplexer`], [`c64::fx::multiplexer`] · Code: [`c64-rs/c64-fx/asm/mux.s`](../../../../c64-rs/c64-fx/asm/mux.s) · Test: `c64rs-fx_mux`,
Bildtest `fx_mux`, Beispiel [`swarm`](../../../../c64-rs/c64-fx/examples/swarm.rs) · Entscheidung: [ADR 0063](../../../adr/0063-multiplexer.md)

![Das Beispiel `swarm`: 32 Kugeln auf den 8 Sprites des VIC](../../../../c64-rs/c64-fx/examples/swarm.png)

## Was Sie sehen {#what-you-see}

Der VIC-II hat acht Sprites. Spiele der 1980er zeigen dreißig Geschosse, Gegner und Explosionen auf einmal, und
Demos füllen den Bildschirm mit Kugeln. Ein verstecktes neuntes Sprite gibt es nicht. Jedes der acht wird in einem
Bild mehrmals benutzt: Sobald der VIC ein Sprite fertig gezeichnet hat, setzt das Programm es weiter nach unten, und
der VIC zeichnet es dort noch einmal. Ein Programm, das das für viele Sprites tut, ist ein *Multiplexer*.

```rust
static TABLE: [Raster; 1] = [fx::multiplexer(256)];
# static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
# let ball = Shapes::load(&BALL);
# let (x, y) = ([0i16; 32], [0i16; 32]);

let mut sprites = fx::Multiplexer::new();
for n in 0..32 {
    sprites.set_shape(n, ball, 0);
    sprites.move_to(n, x[n as usize], y[n as usize]);
}
irq::start_stable_timer(); // the multiplexer's entry waits for its cycle with the stable timer
irq::set_rasters(&TABLE);
loop {
    // move them ...
    sprites.show(); // they appear in the next picture
    vic::wait_frames(1);
}
```

Bis zu 32 Sprites (`fx::MULTIPLEXED`), mit eigenem Platz, eigener Form und eigener Farbe. Nicht unterstützt:
doppelte Breite oder Höhe und Multicolor pro Sprite. Das sind Register des VIC für alle acht, und die setzen Sie
selbst.

## Wie der VIC ein Sprite zeichnet {#how-the-vic-draws-a-sprite}

Christian Bauers Artikel über den VIC-II (Abschnitt 3.8) beschreibt es, und unsere Tests haben es auf x64sc
gemessen:

- In **Takt 55** jeder Rasterzeile vergleicht der VIC das Y jedes Sprites mit der Rasterzeile des Strahls (deren
  untere 8 Bits). Sind sie gleich, beginnt das Sprite: ab der nächsten Rasterzeile, **Rasterzeilen Y + 1 bis
  Y + 21**, holt es in jeder Rasterzeile drei Bytes der Form und zeichnet sie.
- Den **Sprite-Zeiger** (welche Form: `screen + $3F8 + n`) holt es am Ende jeder Rasterzeile, ab Takt 58. **X,
  Farbe und `$D010`** zählen ab der ersten gezeichneten Rasterzeile.
- Während das Sprite gezeichnet wird, ändert ein neues Y nichts. Ein neuer Zeiger, ein neues X oder eine neue Farbe
  wirken sofort, mitten im Sprite.

Hardware-Sprite 0 kann also ein zweites Sprite zeichnen, sobald das erste vorbei ist, ab Rasterzeile Y_alt + 22.
Das Programm muss das neue Y schreiben, bevor der VIC es vergleicht, spätestens in Rasterzeile Y_neu − 1. Form, X und
Farbe müssen bis dahin ebenfalls geschrieben sein. Unsere Routine schreibt Y zuerst: Das alte Sprite ist vorbei,
also ist das neue Y vom ersten Augenblick an sicher, und die anderen Werte folgen in derselben Rasterzeile.

## Sortieren und die Hardware-Sprites {#sorting-and-the-hardware-sprites}

`show()` sortiert die Sprites nach Y und gibt Sprite 1, 9, 17 und 25 dieser Reihenfolge an Hardware-Sprite 0,
Sprite 2, 10, 18 und 26 an Hardware-Sprite 1 und so weiter. Das 9. Sprite wartet also auf das 1., das 8 Plätze über
ihm. Das ist der klassische Plan im Rundlauf: Eine Spalte von Sprites teilt sich alle acht, und eine Reihe von 8
nimmt acht verschiedene.

Die Sortierung ist ein Sortieren durch Einfügen, das die Reihenfolge des letzten Bilds behält (Oceans Trick,
beschrieben von Lasse Öörni). Sprites bewegen sich von Bild zu Bild nur wenig, also wird jedes etwa einmal
verglichen: 55 Takte. Ein Sprite, das verborgen ist (`hide`, oder außerhalb dessen, was der VIC zeigen kann),
bekommt Y 255 und kommt ans Ende.

`show()` füllt einen von zwei Puffern, während der Interrupt den anderen liest. Der Interrupt des nächsten Bilds
übernimmt oben den neuen; bis dahin bleibt das alte Bild.

## Der Interrupt {#the-interrupt}

`fx::multiplexer(end)` ist ein direkter Eintrag von `c64-irq` (ADR 0062) in Rasterzeile 8. Er schreibt die ersten
8 Sprites ab Rasterzeile 14, alle hintereinander. Für die anderen verlangt er ein paar Rasterzeilen, bevor jedes
fällig ist, einen eigenen Interrupt. Der kurze Weg (`c64_irq_again`, nach etwa 70 Takten) überspringt die
Rastertabelle. Zwischen den Interrupts läuft das Hauptprogramm. Ist das nächste Sprite innerhalb von 5 Rasterzeilen
fällig (`LEAD`), wartet die Routine stattdessen an Ort und Stelle darauf.

```
write:  ldx $d012     ; the line, for the check below
        lda sy,y / sta $d001+2*n        ; Y: 12 cycles in
        lda sptr,y / sta $07f8+n        ; the shape
        lda sx,y / sta $d000+2*n        ; X
        lda sd010,y / sta $d010         ; bit 8 of all X: worked out by show()
        lda scol,y / sta $d027+n        ; the colour
        ; late? (the line read above >= Y)
        ; the next one: due now → its block; due soon → wait; later → an interrupt
```

Acht solche Blöcke, einer für jedes Hardware-Sprite, folgen im Speicher aufeinander. Nach dem 8. Sprite der
Reihenfolge fällt das 9. von Block 7 in Block 0 durch. Alles, was ein Block schreibt, hat `show()` ausgerechnet, auch das Register `$D010` für Bit 8 von X,
das Bit 8 *aller* acht X-Positionen enthält. Der Interrupt kopiert nur.

Jeder Schreibvorgang zählt sich in `late()`, wenn die Rasterzeile, die er vor Y gelesen hat, schon Y oder später
ist. Ein korrektes Programm sieht dort nie etwas anderes als 0; die Tests prüfen das für jedes Bild.

## Taktbudget: warum Sprites weggelassen werden {#cycle-budget-why-sprites-are-left-out}

Mit 8 Sprites in einer Rasterzeile nimmt der VIC 19 ihrer 63 Takte (PAL), und der Prozessor bekommt etwa 44. In
einer Bad Line mit Sprites bekommt er etwa 1. Unser Block braucht von Schreibvorgang zu Schreibvorgang 79 Takte,
wenn der nächste fällig ist, und 107, wenn er zuerst nach der Rasterzeile sehen muss. Also zwei Rasterzeilen pro
Sprite, oder drei, plus eine für eine Bad Line.

`show()` plant das Bild mit genau diesem schlimmsten Fall. Für jedes Sprite rechnet es die Rasterzeile aus, in der
sein Schreibvorgang beginnt, und lässt ein Sprite weg, das zu spät käme. Die Regeln (`asm/mux.s`):

| | Rasterzeilen |
|---|---|
| erster Schreibvorgang eines Bilds | Rasterzeile 14 |
| nächster Schreibvorgang, wenn seine Rasterzeile gekommen ist (er fällt durch) | + 2 (`FALL`) |
| nächster Schreibvorgang, der auf seine Rasterzeile wartet | seine Rasterzeile, aber mindestens + 3 (`SLOW`) |
| eine Bad Line dazwischen | + 1 |
| Y rechtzeitig, wenn der Schreibvorgang beginnt | 2 Rasterzeilen vor Y (`AHEAD`) |
| ein Interrupt für einen Schreibvorgang | 5 Rasterzeilen vorher (`LEAD`): Der Interrupt des KERNAL kann 100 Takte lang im Weg sein |

Was passt, gemessen auf allen drei Maschinen (`c64rs-fx_mux`, jede Rasterzeile der 8 zwischen zwei Bad Lines):

- **Reihen von 8**: vollständig ab **41 Rasterzeilen** Abstand. 22 Rasterzeilen für die Reihe darüber, 8 × 2
  Rasterzeilen zum Schreiben, eine Bad Line, 2 Rasterzeilen Vorlauf.
- **Eine Spalte**: vollständig ab **4 Rasterzeilen** von Sprite zu Sprite, 32 Rasterzeilen von einem bis zum 8.
  darunter.
- **Neun in einer Rasterzeile**: 8 gezeigt. Das 9. wird weggelassen, wie auf jedem C64.

Ein weggelassenes Sprite fehlt für ein Bild. Wird es in jedem zweiten Bild weggelassen, flackert es. Wo zu viele
zusammentreffen, flackern die untersten.

Das Modell irrt zur sicheren Seite, und die Tests prüfen, dass es stimmt:

- **Beweis, dass die Regeln gelten**: Eine Rasterzeile weniger für `FALL` (2 → 1) ergibt 34 bis 58 verspätete
  Schreibvorgänge in `rows_sweep`. Eine Rasterzeile weniger für `SLOW` (3 → 2) bringt den Eintrag nach dem
  Multiplexer 2 Rasterzeilen später als erlaubt. Mit den Regeln, wie sie sind, haben alle Tests `late() == 0` auf
  PAL und beiden NTSC-Maschinen.

## Was es kostet {#what-it-costs}

`show()`, gemessen mit den Timern von CIA 2 (Test `cost`, ohne die Takte des VIC), 32 Sprites:

| | Takte |
|---|---|
| Reihenfolge wie im letzten Bild, Bildschirm aus | 9.671 |
| dasselbe, Bildschirm an (Bad Lines im Plan) | 10.308 |
| ein anderes YSCROLL (ein Scroller ändert es in jedem Bild) | 10.354 |
| Reihenfolge umgekehrt (der schlimmste Fall der Sortierung) | 23.001 |

Etwa 55 Takte pro Sprite für die Sortierung, 260 für den Plan und das Kopieren. Das ist ein halbes Bild: Rufen Sie
`show()` einmal pro Bild auf, und lassen Sie die andere Hälfte für das Spiel.

Der Interrupt, als Anteil der Zeit, die dem Hauptprogramm bleibt (Test `time_left`: wie weit es in 50 Bildern
zählt, verglichen mit einer Tabelle ohne den Multiplexer):

| | PAL | NTSC | altes NTSC |
|---|---|---|---|
| Multiplexer, nichts zu zeigen | 97,6 % | 97,3 % | 97,2 % |
| 32 Sprites in 4 Reihen von 8 | 68,2 % | 62,8 % | 62,2 % |

Die zweite Reihe enthält, was der VIC für das Zeichnen der Sprites nimmt, und das bezahlt jedes Programm mit
Sprites. Der Interrupt wartet an Ort und Stelle auf Schreibvorgänge, die weniger als 5 Rasterzeilen auseinander
liegen; bei Reihen von 8 sind das die meisten.

**Bad Lines ohne Tabelle.** Eine erste Version führte eine Tabelle von 256 Bytes, "Rasterzeilen von hier bis zur
nächsten Bad Line", neu erstellt, wenn sich YSCROLL änderte: jedes Mal 9.250 Takte, ein ganzes Bild für einen
Scroller. Jetzt rechnet es der Plan aus: Ab Rasterzeile L ist die nächste Rasterzeile mit Nummer & 7 = YSCROLL
die Zeile L + ((YSCROLL − L) & 7), und die Regeln umfassen höchstens 4 Rasterzeilen, also kann nur diese eine darin liegen
(26 Takte).

## Zusammen mit anderen Einträgen {#together-with-other-entries}

`fx::multiplexer(end)` schreibt Sprites bis Rasterzeile `end` (40 bis 256). Ein Sprite, das ab `end` einen
Schreibvorgang bräuchte, wird weggelassen. Unterhalb von `end` kann die Tabelle eigene Einträge haben. Der Test
`end_and_next_entry` hat ein Feld bei Rasterzeile 160 unter einem Multiplexer, der bei 150 endet, und der Eintrag
des Felds beginnt höchstens 6 Rasterzeilen zu spät. Während der Multiplexer auf ein Sprite wartet, läuft nichts
anderes: Legen Sie zeitkritische Einträge unter `end`.

Musik im selben Bild ist ein eigener Eintrag, ebenfalls unter `end`.

## PAL und NTSC {#pal-and-ntsc}

Die Takte einer Rasterzeile sind verschieden (63, 64, 65), aber der VIC holt Sprites in denselben Takten, vom
Anfang der Rasterzeile an gezählt, und die Regeln oben gelten für den langsamsten Fall. Die Tests laufen auf allen
drei Maschinen und ergeben dieselben Ergebnisse.

## Quellen {#sources}

- Christian Bauer, "The MOS 6567/6569 video controller (VIC-II) and its application in the Commodore 64",
  Abschnitte 3.6.3 (Timing einer Rasterzeile), 3.8 (Sprites): <https://cebix.net/VIC-Article.txt>
- Lasse Öörni (Cadaver), "Sprite multiplexing", Covert Bitops rants: das Sortieren durch Einfügen, das die letzte
  Reihenfolge behält, die Regel zum Weglassen, Doppelpufferung: <https://cadaver.github.io/rants/sprite.html>
- Unsere Messungen: `c64-rs/tests/src/bin/fx_mux.rs`, `docs/c64-notes.md` (VIC-II, 6502 und Timing)
