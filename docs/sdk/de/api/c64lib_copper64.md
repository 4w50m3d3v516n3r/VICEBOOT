<!-- c64lib_copper64: deutsch -->
<!-- entry: c64lib_copper64 en:00f16f990e8289fa -->
Farben, Balken, Modi und Scrollen an gewählten Zeilen des Bildes: [`copper`]. Sie schreiben eine
Liste dessen, was sich wo ändert, starten sie einmal, und der C64 nimmt die Änderungen in jedem
Bild vor, genau zwischen zwei Zeilen, während Ihr Programm etwas anderes tut.

Mit dem Crate `c64` haben Sie es als `c64::copper`, und [`Copper`](copper::Copper) ist in
`c64::prelude`.

```ignore
static SUNSET: Copper<3> = Copper::new([
    copper::background(51, Color::Blue),
    copper::background(120, Color::Orange),
    copper::background(180, Color::Brown),
]);
SUNSET.start();
```

Es ist eine Portierung der Bibliothek [`copper64`](https://github.com/c64lib/copper64) von
c64lib, geschrieben von Maciej Malecki (MIT).

<!-- entry: c64lib_copper64::copper en:2be7053f826e5143 -->
Farben, Grafik und Scrollen an gewählten Zeilen des Bildes ändern, mit einer Liste.

# Was eine Copper-Liste ist {#what-a-copper-list-is}

Der VIC zeichnet das Bild Zeile für Zeile, von oben nach unten. Ändern Sie die Hintergrundfarbe,
während er in der Mitte ist, und die untere Hälfte bekommt die neue. Eine **Copper-Liste** sagt,
was wo zu ändern ist, und der C64 erledigt das in jedem Bild, während Ihr Programm etwas anderes
tut. (Der Name kommt vom Amiga, dessen Grafikchip dafür einen eigenen Teil hat, den Copper.)

# Das kleinste Beispiel {#the-smallest-example}

```ignore
static SKY: Copper<3> = Copper::new([
    copper::background(40, Color::Cyan),       // the sky
    copper::background(150, Color::LightBlue), // the sea
    copper::background(200, Color::Yellow),    // the beach
]);
SKY.start();
```

Jede Zeile der Liste entsteht mit einer der Funktionen dieses Moduls. Die erste Zahl ist die Zeile
des Bildes: **51 ist die erste des Bildschirms, 250 die letzte**, und jede Textzeile hat 8 davon.
Eine Änderung gilt, bis eine andere kommt; nach dem letzten Eintrag beginnt die Liste wieder oben.
Was der letzte Eintrag setzt, gilt also auch oben im nächsten Bild, bis zur Zeile des ersten Eintrags.

# Was Sie ändern können {#what-you-can-change}

| | |
|---|---|
| Farben | [`border`], [`background`], [`border_and_background`], [`background1`] bis [`background3`] |
| eine Farbe für jede Zeile | [`bar`], [`background_bar`] |
| Text oder Bild, und wo es im Speicher liegt | [`mode`], [`memory`] |
| Scrollen | [`scroll_x`], [`scroll_y`], [`memory_and_scroll_y`] |
| ein anderes Scrollen für jede Zeile | [`wave`] |
| eine Funktion von Ihnen | [`Raster::new`], [`Raster::stable`] |

Alles kann in einer Liste stehen. Musik und Bewegung zum Beispiel: `Raster::new(251, play)`.

# Bewegte Balken {#moving-bars}

Ersetzen Sie einen Eintrag, während die Liste läuft, mit [`Copper::set`]. Dieses vollständige
Programm lässt drei Balken schwingen:

```ignore
// Three bars of colour swing up and down, across the whole picture.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// One colour for each line of a bar.
use Color::*;
static RED: [Color; 13] = [Brown, Red, Orange, LightRed, Yellow, White, White, White, Yellow, LightRed, Orange, Red, Brown];
static GREEN: [Color; 13] = [DarkGray, Green, Green, LightGreen, LightGreen, White, White, White, LightGreen, LightGreen, Green, Green, DarkGray];
static BLUE: [Color; 13] = [Blue, Blue, LightBlue, LightBlue, Cyan, White, White, White, Cyan, LightBlue, LightBlue, Blue, Blue];

// The lines where they begin.
static BARS: Copper<3> = Copper::new([
    copper::bar(60, &RED),
    copper::bar(120, &GREEN),
    copper::bar(180, &BLUE),
]);

// How a bar swings: the way from 0 to 35 lines and back, slow at the ends.
static SWING: [u8; 64] = [
    0, 0, 0, 1, 1, 2, 3, 4, 5, 6, 8, 9, 11, 12, 14, 16, 18, 19, 21, 23, 24, 26, 27, 29, 30, 31, 32, 33, 34, 34, 35, 35,
    35, 35, 35, 34, 34, 33, 32, 31, 30, 29, 27, 26, 24, 23, 21, 19, 18, 16, 14, 12, 11, 9, 8, 6, 5, 4, 3, 2, 1, 1, 0, 0,
];

fn start() {
    vic::BORDER.write(Black);
    vic::BACKGROUND0.write(Black);
    screen::set_text_color(White);
    screen::clear();
    BARS.start();

    let mut time = 0;
    loop {
        // Below the bars, where a change does no harm.
        vic::wait_line(251);
        time += 1;
        let at = |later: usize| SWING[(time + later) % 64] as u16;
        BARS.set(0, copper::bar(60 + at(0), &RED));
        BARS.set(1, copper::bar(120 + at(10), &GREEN));
        BARS.set(2, copper::bar(180 + at(20), &BLUE));
    }
}
```

# Regeln {#rules}

- Die Zeilen steigen an, und von einem Eintrag zum nächsten liegen mindestens 8, eine Textzeile;
  vor einem [`bar`], [`background_bar`] oder [`wave`] mindestens 10. Nach einem von diesen zählen
  Sie ab seinem Ende. Verletzt eine Liste die Regel, wird das Programm nicht kompiliert, und die
  Meldung sagt, warum.
- **Der Prozessor ist beschäftigt**, und zwar ab 8 Zeilen vor einem Eintrag (9 vor [`mode`] und
  [`memory`], 11 vor einer Liste für jede Zeile), bis der Eintrag erledigt ist: Er wartet auf den
  genauen Moment. Gemessen (ADR 0048): Zehn Farben brauchen 31 % der Zeit des Prozessors
  (NTSC 38 %), ein Balken von 100 Zeilen 37 % (NTSC 43 %).
- Auch Sprites nehmen dem Prozessor Zeit. Ein Sprite auf den Zeilen einer [`wave`] schadet nicht;
  mit mehreren davon, oder mit einem Balken, kommt der linke Rand mancher Zeilen ein wenig zu spät.
  Halten Sie Sprites von den Zeilen der Balken fern.
- Die Zeilen reichen auf einem PAL-C64 von 16 bis 311, auf einem NTSC-C64 bis 262 und auf einem alten NTSC-C64 bis 261.
- Ändern Sie `$D011` in Ihrem Programm nur mit [`irq::modify_control1`](c64_irq::modify_control1).

# Für Experten {#for-experts}

Eine Änderung geschieht zwischen zwei Zeilen: Das Register wird in Takt 2 seiner Zeile geschrieben
(bei den Einträgen für Modus und Speicher von Takt 57 der Zeile davor bis Takt 10), auf jedem C64
und auch neben Bad Lines. Dafür braucht es den Timer von
[`irq::start_stable_timer`](c64_irq::start_stable_timer), Timer B von CIA 2, den
[`Copper::start`] startet. Die Routinen stehen in `asm/copper.s`.

<!-- entry: c64lib_copper64::copper::Copper en:437686b45821fa3f -->
Eine Liste von Änderungen für jedes Bild. Legen Sie sie in eine `static`, und starten Sie sie mit
[`start`](Copper::start).

`N` ist die Anzahl der Einträge, erzeugt von den Funktionen dieses Moduls ([`border`], [`bar`],
[`mode`] und den anderen) oder von [`Raster::new`] für eine Funktion von Ihnen. Jeder Eintrag
belegt 8 Bytes; die Farben eines [`bar`] oder die Werte einer [`wave`] bleiben, wo sie sind, und
werden nicht kopiert. In einer `static` prüft [`Copper::new`] die Liste beim Kompilieren des
Programms. Während sie läuft, ersetzt [`Copper::set`] einen Eintrag, und [`Copper::stop`] beendet
sie.

```ignore
static LIST: Copper<2> = Copper::new([
    copper::border(51, Color::Red),
    copper::border(150, Color::Blue),
]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::Copper::new en:e80b3dd975ea2506 -->
Eine Liste mit diesen Einträgen, vom oberen Rand des Bildes bis zum unteren. `N` ist ihre Anzahl.
Sie werden nur geprüft und gespeichert; auf dem Bildschirm ändert sich nichts vor
[`start`](Copper::start).

Bricht ab, wenn die Zeilen nicht ansteigen oder zwei Einträge zu dicht beieinander liegen (die
Regeln stehen in der [Dokumentation des Moduls](crate::copper)), wenn der letzte Eintrag dem
ersten des nächsten Bildes zu nahe kommt (gezählt mit 262 Zeilen, dem kürzesten Bild aller C64)
oder wenn es mehr als 255 Einträge sind. In einer `static` wird das Programm dann nicht kompiliert,
und die Meldung sagt, welche Regel es verletzt hat.

```ignore
static FRAME: Copper<2> = Copper::new([
    copper::border_and_background(51, Color::White, Color::Black),
    copper::border_and_background(251, Color::Black, Color::Black),
]);
FRAME.start();
```

<!-- entry: c64lib_copper64::copper::Copper::set en:cd164bfb8757830a -->
Ersetzt den Eintrag Nummer `index`; der erste ist 0. Das geht auch, während die Liste läuft: So
bewegen sich Balken, und so wechseln Farben von Bild zu Bild. Der neue Eintrag kann von anderer
Art sein und an einer anderen Zeile stehen, solange die Zeilen in der Liste weiter ansteigen.

Der beste Moment ist, wenn der Rasterstrahl unter der letzten Zeile der Liste ist, zum Beispiel
nach [`vic::wait_line(251)`](c64_sys::vic::wait_line): Dann zeigt ein Bild nie nur die Hälfte der
Änderung. [`nothing`] hält einen Platz frei für einen Eintrag, der später kommt.

Ein neuer Eintrag kostet etwa 950 Takte, gemessen (ADR 0048): 280, um ihn zu erzeugen, 670 für
`set`.

Bricht ab, wenn es keinen solchen Eintrag gibt oder wenn die neue Zeile zu nahe an der davor oder
danach liegt (die Regeln stehen in der [Dokumentation des Moduls](crate::copper)); dann bleibt die
Liste, wie sie war. Auch die Funktionen, die den Eintrag erzeugen, brechen ab, aus eigenen
Gründen.

```ignore
static LIST: Copper<2> = Copper::new([
    copper::background(60, Color::Red),
    copper::background(100, Color::Black),
]);
LIST.start();
for line in 100..200 {
    vic::wait_line(251);
    LIST.set(1, copper::background(line, Color::Black)); // the red area grows
}
```

<!-- entry: c64lib_copper64::copper::Copper::start en:16ee54c244dc2660 -->
Von jetzt an arbeitet der C64 die Liste in jedem Bild ab, mit Raster-Interrupts: Der VIC
unterbricht das Programm einige Zeilen vor jedem Eintrag, der Eintrag wartet auf seinen genauen
Moment und nimmt seine Änderung vor, und dann geht Ihr Programm weiter. Die Liste tritt an die
Stelle der Liste oder der Tabelle ([`irq::set_rasters`](c64_irq::set_rasters)), die gerade lief.
Rufen Sie die Funktion einmal auf; die Liste läuft dann von selbst bis [`stop`](Copper::stop) oder bis
das Programm endet.

Beim ersten Mal vermisst es diesen C64 mit
[`irq::start_stable_timer`](c64_irq::start_stable_timer): etwa 5 Bilder lang, eine
Zehntelsekunde, und währenddessen warten Interrupts, und Sprites sind versteckt. Von da an gehört
Timer B von CIA 2 dem Copper.

Bricht beim ersten Mal ab, wenn diese Messung fehlschlägt. Das geschieht, wenn ein NMI-Handler
([`irq::set_nmi_handler`](c64_irq::set_nmi_handler)) aktiv ist: Richten Sie den erst später ein.

```ignore
static TITLE: Copper<1> = Copper::new([copper::background(100, Color::Red)]);
static GAME: Copper<1> = Copper::new([copper::background(200, Color::Green)]);
TITLE.start();
vic::wait_frames(100);
GAME.start();
```

<!-- entry: c64lib_copper64::copper::Copper::stop en:1c131fc50221d1a0 -->
Schaltet die Liste ab, ab sofort: keine Raster-Interrupts mehr. Was sie zuletzt geändert hat,
bleibt, wie es ist; setzen Sie also danach die Farben oder den Modus, die Sie haben wollen. Mit
[`start`](Copper::start) starten Sie sie wieder.

Es beendet jede laufende Liste oder Tabelle, auch wenn es nicht diese ist: Es ist
[`irq::set_rasters`](c64_irq::set_rasters) mit einer leeren Tabelle.

```ignore
static LIST: Copper<1> = Copper::new([copper::border(100, Color::Red)]);
LIST.start();
LIST.stop();
vic::BORDER.write(Color::Black);
```

<!-- entry: c64lib_copper64::copper::background en:463fcb8bc8652dec -->
Ab `line` hat der Hintergrund diese Farbe: VIC-Register
[`vic::BACKGROUND0`](c64_sys::vic::BACKGROUND0) (`$D021`), hinter dem Text und in den Punkten
`00` der Multicolor-Modi. Der Rahmen bleibt, wie er ist; [`border_and_background`] ändert beide.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
// The first five rows are red.
static LIST: Copper<2> = Copper::new([
    copper::background(51, Color::Red),
    copper::background(51 + 5 * 8, Color::Black),
]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::background1 en:136c0bef22053f65 -->
Ab `line` ist dies die zweite Hintergrundfarbe
([`vic::BACKGROUND1`](c64_sys::vic::BACKGROUND1), `$D022`): in Multicolor-Text die Punkte `01`
(`+` bei `shape::multicolor`), und der zweite Hintergrund des erweiterten Farbmodus.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
static LIST: Copper<2> = Copper::new([copper::background1(51, Color::Red), copper::background1(150, Color::Blue)]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::background2 en:538de8f324bd56c6 -->
Ab `line` ist dies die dritte Hintergrundfarbe
([`vic::BACKGROUND2`](c64_sys::vic::BACKGROUND2), `$D023`): in Multicolor-Text die Punkte `10`
(`o` bei `shape::multicolor`), und der dritte Hintergrund des erweiterten Farbmodus.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
static LIST: Copper<2> = Copper::new([copper::background2(51, Color::Red), copper::background2(150, Color::Blue)]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::background3 en:d75d7fd1af90178c -->
Ab `line` ist dies die vierte Hintergrundfarbe
([`vic::BACKGROUND3`](c64_sys::vic::BACKGROUND3), `$D024`). Nur der erweiterte Farbmodus, Text
auf vier verschiedenen Hintergründen, verwendet sie.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
static LIST: Copper<2> = Copper::new([copper::background3(51, Color::Red), copper::background3(150, Color::Blue)]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::background_bar en:2144216b1f2db1f3 -->
Wie [`bar`], nur für den Hintergrund (`$D021`): Der Rahmen bleibt, wie er ist, also endet der
Balken an den Rändern des Bildschirms. Unter ihm hat der Hintergrund wieder die Farbe, die er
hatte, als der Balken begann. Er hält den Prozessor beschäftigt wie ein [`bar`].

Bricht ab, wenn `colors` leer ist oder mehr als 240 Farben hat, wenn der Balken über Zeile 311
hinausginge oder wenn `line` unter 16 liegt; in einer `static` wird das Programm dann nicht
kompiliert.

```ignore
static RED: [Color; 5] = [Color::Red, Color::LightRed, Color::White, Color::LightRed, Color::Red];
static LIST: Copper<1> = Copper::new([copper::background_bar(80, &RED)]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::bar en:910f122157d172d1 -->
Ein Balken aus vielen Farben quer über das ganze Bild, Rahmen und Hintergrund: eine Farbe für
jede Zeile, ab `line`, 1 bis 240 davon. Unter ihm haben beide wieder die Farben, die sie hatten,
als der Balken begann. [`background_bar`] lässt den Rahmen in Ruhe.

Der Prozessor kann währenddessen nichts anderes tun: Von 11 Zeilen vor dem Balken bis zu seinem
Ende schreibt er `$D020` und `$D021` in jeder Zeile, auch in den Bad Lines (der ersten Zeile
jeder Textzeile), in denen der VIC dem Prozessor den größten Teil der Zeit nimmt
(`asm/copper.s`). Halten Sie Sprites von seinen Zeilen fern: Auch sie brauchen Zeit, und manche
Zeilen wechseln dann ein wenig zu spät. Die Farben werden in jedem Bild aus `colors` gelesen,
dort, wo sie stehen: Geben Sie [`Copper::set`] einen Balken an einer anderen Zeile oder mit
anderen Farben, um ihn zu bewegen.

Bricht ab, wenn `colors` leer ist oder mehr als 240 Farben hat, wenn der Balken über Zeile 311
hinausginge oder wenn `line` unter 16 liegt; in einer `static` wird das Programm dann nicht
kompiliert.

```ignore
static GOLD: [Color; 7] = [
    Color::Brown, Color::Orange, Color::Yellow, Color::White, Color::Yellow, Color::Orange, Color::Brown,
];
static LIST: Copper<2> = Copper::new([copper::bar(80, &GOLD), copper::bar(200, &GOLD)]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::border en:3ad7df16813944c8 -->
Ab `line` hat der Rahmen diese Farbe, also der Rand um den Bildschirm: VIC-Register
[`vic::BORDER`](c64_sys::vic::BORDER) (`$D020`). Die Farbe wechselt zwischen zwei Zeilen, die
ganze Zeile `line` hat also schon die neue.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
static LIST: Copper<2> = Copper::new([copper::border(51, Color::Green), copper::border(251, Color::Black)]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::border_and_background en:449988e2c764c457 -->
Ab `line` haben der Rahmen ([`border`], `$D020`) und der Hintergrund ([`background`], `$D021`)
diese Farben, beide im selben Moment. Mit zweimal derselben Farbe erhalten Sie einen Streifen
quer über das ganze Bild; einen Streifen mit einer Farbe in jeder Zeile macht [`bar`].

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
static LIST: Copper<2> = Copper::new([
    copper::border_and_background(100, Color::Red, Color::Red),
    copper::border_and_background(108, Color::Black, Color::Blue),
]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::memory en:a6f3d4329b44f82f -->
Ab `line` nimmt der VIC Bildschirm und Zeichen aus `layout`: zum Beispiel für zwei Zeichensätze
in einem Bild oder einen zweiten Bildschirm für den unteren Teil. Der Modus bleibt, wie er ist;
[`mode`] ändert auch ihn.

Es schreibt `$D018` (wo Bildschirm und Zeichen liegen) und `$DD00` (welche 16 KB der VIC sieht;
die Bits des seriellen Busses bleiben, wie sie sind) in den letzten Takten der Zeile vor `line`
und den ersten von `line`. Der Prozessor ist ab 9 Zeilen davor beschäftigt.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
// Small letters above, capitals and graphics below.
static LIST: Copper<2> = Copper::new([
    copper::memory(51, VideoLayout::START),
    copper::memory(51 + 8 * 12, VideoLayout::text(0x0400, 0x1000)),
]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::memory_and_scroll_y en:25027cfde88c9f03 -->
[`memory`] und [`scroll_y`] in derselben Zeile: für einen Teil des Bildes, der nach oben und unten
scrollt, und einen Teil mit einem anderen Bildschirm, der stillsteht. Zwei Einträge bräuchten
8 Zeilen Abstand; dieser ändert beides auf einmal. `dots` ist das feine Scrollen nach oben und
unten, 0 bis 7; 3 ist normal. Was eine Änderung mitten im Bildschirm mit den Textzeilen macht,
steht bei [`scroll_y`].

Bricht ab, wenn `dots` größer als 7 ist oder wenn `line` unter 16 oder über 311 liegt; in einer
`static` wird das Programm dann nicht kompiliert.

```ignore
const MAP: VideoLayout = VideoLayout::text(0x0400, 0x1800);
const PANEL: VideoLayout = VideoLayout::text(0x0400, 0x1000);
static LIST: Copper<2> = Copper::new([
    copper::memory_and_scroll_y(30, MAP, 5),
    copper::memory_and_scroll_y(200, PANEL, 3),
]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::mode en:cb4828749909d383 -->
Ab `line` zeigt der VIC einen anderen [`Mode`] (Text oder einzelne Punkte, in wenigen oder vielen
Farben) und nimmt Bildschirm und Zeichen oder Bitmap aus `layout`. So kann ein Bild über Text
stehen, ohne leere Textzeile dazwischen, wenn `line` die erste Zeile einer Textzeile ist: 51, 59,
67 und so weiter.

Es schreibt vier Register auf einmal, in den letzten Takten der Zeile vor `line` und den ersten
von `line`, bevor der VIC seine ersten Punkte zeichnet: `$D018` (wo Bildschirm und Zeichen
liegen), `$DD00` (welche 16 KB der VIC sieht; die anderen Bits, die des seriellen Busses, bleiben,
wie sie sind) und die Modus-Bits von `$D011` und `$D016`. Das Scrollen und die anderen Bits dieser
beiden bleiben, wie sie sind. Der Prozessor ist ab 9 Zeilen davor beschäftigt. [`memory`] ändert
nur, wo der VIC liest, nicht den Modus.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

Das Beispiel `title_screen` ist ein vollständiges Programm.

```ignore
use c64::vic::Mode;
const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
static LIST: Copper<2> = Copper::new([
    copper::mode(40, Mode::Bitmap, PICTURE),
    copper::mode(51 + 8 * 15, Mode::Text, VideoLayout::START), // ten rows of text
]);
LIST.start();
```

<!-- entry: c64lib_copper64::copper::nothing en:8a69fd00ad38be0e -->
Ein Eintrag, der nichts tut. Er hält in der Liste einen Platz frei für einen, der später mit
[`Copper::set`] kommt: ein Farbblitz, ein Balken, der erscheint. Er folgt trotzdem den Regeln der
Liste (8 Zeilen bis zum nächsten Eintrag) und kostet den Interrupt, aber kein Warten.

Bricht ab, wenn `line` unter 16 oder über 311 liegt; in einer `static` wird das Programm dann
nicht kompiliert.

```ignore
static LIST: Copper<1> = Copper::new([copper::nothing(100)]);
LIST.start();
LIST.set(0, copper::border(100, Color::Red)); // now
LIST.set(0, copper::nothing(100)); // and off again
```

<!-- entry: c64lib_copper64::copper::scroll_x en:09cf3700448f46ca -->
Ab `line` ist alles um `dots` weiter rechts, 0 bis 7. Sprites bleiben, wo sie sind. Das ist für
eine Textzeile, die für sich scrollt, etwa ein Scroller unter einem Bild, das stillsteht.

Es schreibt die untersten drei Bits von `$D016`, das feine Scrollen des VIC zur Seite, zwischen
zwei Zeilen; die anderen Bits (38 oder 40 Spalten, Multicolor) bleiben, wie sie sind. Um weiter
als 7 Punkte zu scrollen, verschieben Sie die Zeichen um eine Stelle und beginnen am anderen Ende
von vorn. [`wave`] gibt jeder Zeile ihre eigene Zahl.

Bricht ab, wenn `dots` größer als 7 ist oder wenn `line` unter 16 oder über 311 liegt; in einer
`static` wird das Programm dann nicht kompiliert.

```ignore
// Rows 20 to 22 can scroll on their own.
static LIST: Copper<2> = Copper::new([copper::scroll_x(51 + 8 * 20, 4), copper::scroll_x(51 + 8 * 23, 0)]);
LIST.start();
for dots in (0..8).rev() {
    vic::wait_line(251);
    LIST.set(0, copper::scroll_x(51 + 8 * 20, dots));
}
```

<!-- entry: c64lib_copper64::copper::scroll_y en:b5cbaa0194cf4a1d -->
Ab `line` ist das Bild um `dots` weiter unten, 0 bis 7. **3 ist normal.**

Es schreibt die untersten drei Bits von `$D011`, das feine Scrollen des VIC nach oben und unten;
die anderen Bits bleiben, wie sie sind. Der VIC beginnt eine Textzeile dort, wo die untersten
drei Bits der Zeile gleich `dots` sind. Ändern Sie das mitten im Bildschirm, wird die Textzeile
davor länger oder kürzer. Zwischen Zeile 247 und der letzten des Bildes sieht das niemand: Setzen
Sie es am besten dort für das nächste Bild, wie im Beispiel. [`memory_and_scroll_y`] ändert im
selben Moment den Bildschirm.

Bricht ab, wenn `dots` größer als 7 ist oder wenn `line` unter 16 oder über 311 liegt; in einer
`static` wird das Programm dann nicht kompiliert.

```ignore
static LIST: Copper<1> = Copper::new([copper::scroll_y(255, 3)]);
LIST.start();
vic::wait_line(251);
LIST.set(0, copper::scroll_y(255, 4)); // one dot down
```

<!-- entry: c64lib_copper64::copper::wave en:d191490827331bb8 -->
Schiebt jede Zeile des Bildes um ihre eigene Zahl von Punkten nach rechts, 0 bis 7, ab `line`:
eine Zahl aus `dots` für jede Zeile, und steckt eine Welle in den Zahlen, wogt das Bild. Unter
ihr ist das Scrollen wieder so, wie es war, als die Welle begann. Sprites bewegen sich nicht mit.

Es schreibt die untersten drei Bits von `$D016`, das feine Scrollen des VIC zur Seite, in jeder
Zeile und hält den Prozessor beschäftigt wie ein [`bar`]. Ein Sprite auf ihren Zeilen schadet
nicht; mit mehreren kommt der linke Rand mancher Zeilen ein wenig zu spät. Bewegen Sie die Welle,
indem Sie [`Copper::set`] einen anderen Slice geben, oder denselben an einer anderen Zeile. Das
Beispiel `waving_text` ist ein vollständiges Programm.

Bricht ab, wenn eine Zahl größer als 7 ist, wenn `dots` leer ist oder mehr als 240 Zahlen hat,
wenn die Welle über Zeile 311 hinausginge oder wenn `line` unter 16 liegt; in einer `static` wird
das Programm dann nicht kompiliert.

```ignore
static WAVE: [u8; 16] = [0, 0, 1, 2, 4, 5, 6, 6, 6, 6, 5, 4, 2, 1, 0, 0];
static LIST: Copper<1> = Copper::new([copper::wave(51 + 8 * 10, &WAVE)]); // rows 10 and 11
LIST.start();
```
