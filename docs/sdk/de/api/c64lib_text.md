<!-- c64lib_text: deutsch -->
<!-- entry: c64lib_text en:9e1599702342fe40 -->
Große scrollende Welten für den C64, aus Kacheln gebaut: [`tiles`]. Eine Karte aus bis zu
255 × 255 Kacheln zu je 2 × 2 Zeichen scrollt weich, Punkt für Punkt, in alle acht Richtungen,
auf zwei Bildschirmen, die sich abwechseln.

Mit dem Crate `c64` haben Sie es als `c64::tiles`, und [`Tile`](tiles::Tile),
[`Tiles`](tiles::Tiles), [`Map`](tiles::Map) und [`View`](tiles::View) sind in `c64::prelude`.

```ignore
static TILES: Tiles<2> = Tiles::new([Tile::new([b' '; 4], Color::Black), Tile::new([b'*'; 4], Color::Yellow)]);
static SKY: [[u8; 24]; 14] = [[0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0]; 14];
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
mem::copy_char_rom(mem::CharSet::LowerUpper, 0xE000);
let mut view = View::new(Map::new(&SKY), &TILES, SCREENS);
view.draw(0, 0);
for x in 0..80 {
    view.scroll_to(x, x / 2); // to the right and down
}
```

Es ist eine Portierung der Bibliothek [`text`](https://github.com/c64lib/text) von c64lib,
geschrieben von Maciej Malecki (MIT). Was diese Bibliothek für Text und Zahlen bietet, steckt in
`c64::screen`.

<!-- entry: c64lib_text::tiles en:de5ae62f51300cdb -->
Karten aus Kacheln: Welten, viel größer als der Bildschirm, durch die Sie weich in alle
Richtungen scrollen können.

Der Bildschirm des C64 hat 1.000 Zeichen. Eine Welt aus 10 × 10 Bildschirmen bräuchte 100.000
davon, mehr als der ganze Speicher. Deshalb bauen Spiele sie aus **Kacheln**:
kleinen Bildern aus 2 × 2 Zeichen (16 × 16 Punkte), etwa einem Stück Wasser, einer Mauer oder
einem halben Baum. Die **Karte** sagt nur, welche Kachel wo liegt, ein Byte für jede.

Sie brauchen drei Dinge: die [`Tiles`] (wie jede Kachel aussieht), eine [`Map`] (welche Kachel wo
liegt) und eine [`View`], die einen Teil der Karte auf dem Bildschirm zeigt und ihn bewegt. Mit
[`map_from_text`] zeichnen Sie die Karte als Text, mit `shape::tile` die Zeichen einer Kachel.

```ignore
// A tile is four characters and a colour. These are from the built-in character set.
const GRASS: Tile = Tile::new([b'.', b' ', b' ', b'.'], Color::Green);
const WATER: Tile = Tile::new([b'-', b' ', b' ', b'-'], Color::LightBlue);
const WALL: Tile = Tile::new([b'#'; 4], Color::Brown);
static TILES: Tiles<3> = Tiles::new([GRASS, WATER, WALL]);

// The map as text: one sign for each tile, in the order of TILES.
static WORLD: [[u8; 24]; 14] = tiles::map_from_text(".~#", [
    "########################",
    "#......................#",
    "#...####......~~~......#",
    "#...#..#.....~~~~~.....#",
    "#...#.......~~~~~~~....#",
    "#...#..#.....~~~~~.....#",
    "#...####......~~~......#",
    "#......................#",
    "#......................#",
    "#...~~.................#",
    "#..~~~~.......######...#",
    "#...~~........#........#",
    "#.............######...#",
    "########################",
]);

// Two screens: one is shown while the other is prepared.
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
mem::copy_char_rom(mem::CharSet::LowerUpper, 0xE000);
let mut view = View::new(Map::new(&WORLD), &TILES, SCREENS);

let (mut x, mut y) = (0, 0); // the top left corner of what we see, in dots
view.draw(x, y);
loop {
    let stick = joystick::port2();
    if stick.right() { x += 2 }
    if stick.left() { x = x.saturating_sub(2) }
    if stick.down() { y += 2 }
    if stick.up() { y = y.saturating_sub(2) }
    view.scroll_to(x, y); // waits for the next picture
    (x, y) = view.position(); // not further than the map goes
}
```

Das Beispiel `world_map` ist ein vollständiges Programm mit eigenen Kacheln, und `side_scroller`
hat zwei Zeilen mit dem Punktestand, die stillstehen.

# Wie es funktioniert {#how-it-works}

Der VIC kann sein Bild um bis zu 7 Punkte verschieben. Für mehr müssen alle Zeichen um eine
Stelle wandern, und ihre Farben mit ihnen. Die Zeichen wandern auf einem zweiten Bildschirm, den
noch niemand sieht. Für die Farben gibt es aber nur einen Speicher, also müssen sie zwischen zwei
Bildern wandern, und 1.000 Bytes sind dafür zu viele. Der Ausweg ist der von c64lib: Beide
Hälften einer Kachel haben dieselbe Farbe, also ändert sich nur jede zweite Stelle. [`View`]
erledigt das von oben nach unten, immer dem Rasterstrahl voraus. Die Zeichen für den nächsten
Schritt bereitet sie vor, während sie auf den Strahl wartet, in der Richtung, in die sich die
Karte bewegt. Die ganze Geschichte, mit den gemessenen Takten und einem Vergleich mit AGSP
(`c64::fx::agsp`): `docs/sdk/en/effects/scrolling.md`.

Was es braucht: zwei Bildschirme zu 1.000 Bytes und die Zeichen, die sie verwenden, in den 16 KB,
die der VIC sieht; die Karte, ein Byte pro Kachel; 5 Bytes für jede Art von Kachel; und viel Zeit
des Prozessors, während sich die Karte bewegt ([`View::scroll_to`] hat die Zahlen).

<!-- entry: c64lib_text::tiles::Map en:f3833c616151cc87 -->
Welche Kachel wo liegt: Reihen von Zahlen, ein Byte für jede Kachel, so wie sie in Ihrer `static`
stehen. Die Zahlen zählen in den [`Tiles`] der [`View`]; [`map_from_text`] macht sie aus Text.
Eine `Map` zeigt nur auf die Reihen und kennt ihre Größe, sie ist also klein und lässt sich
kopieren.

```ignore
static CELLS: [[u8; 4]; 2] = [
    [0, 0, 1, 0],
    [2, 2, 2, 2],
];
let map = Map::new(&CELLS);
assert_eq!(map.tile(2, 0), 1); // column 2 of row 0
```

<!-- entry: c64lib_text::tiles::Map::columns en:6f12b4340bd52f30 -->
Wie viele Kacheln die Karte breit ist: `W` von [`Map::new`]. In Punkten ist das 16-mal so viel.

```ignore
static CELLS: [[u8; 100]; 12] = [[0; 100]; 12];
assert_eq!(Map::new(&CELLS).columns(), 100);
```

<!-- entry: c64lib_text::tiles::Map::new en:e0dd76fe23aaf4c6 -->
Eine Karte aus ihren Reihen: bis zu 255 Reihen mit bis zu 255 Kacheln. [`map_from_text`] macht
die Reihen aus Text. Die Reihen müssen bestehen bleiben, solange das Programm läuft
(`&'static`), legen Sie sie also in eine `static`: Die Karte wird von dort gelesen, während die
Ansicht scrollt.

Der Bildschirm zeigt 19 × 12 Kacheln. Wo eine Karte kleiner ist, werden die Kacheln an ihrem
rechten und unteren Rand wiederholt.

Eine Karte ohne Spalten oder Reihen, oder mit mehr als 255 davon, wird nicht kompiliert, ganz
gleich, wo Sie die Funktion aufrufen.

```ignore
static CELLS: [[u8; 100]; 12] = [[0; 100]; 12]; // five screens wide, nothing in it yet
let map = Map::new(&CELLS);
```

<!-- entry: c64lib_text::tiles::Map::rows en:656cf13d114486f8 -->
Wie viele Kacheln die Karte hoch ist: `H` von [`Map::new`]. In Punkten ist das 16-mal so viel.

```ignore
static CELLS: [[u8; 100]; 12] = [[0; 100]; 12];
assert_eq!(Map::new(&CELLS).rows(), 12);
```

<!-- entry: c64lib_text::tiles::Map::tile en:d5c47d49532c5d99 -->
Die Nummer der Kachel in dieser Spalte und Reihe, beide in Kacheln ab 0 gezählt. Außerhalb der
Karte erhalten Sie die nächstgelegene an ihrem Rand, so wie die [`View`] sie zeigt. Für eine
Stelle in Punkten siehe [`tile_at`](Map::tile_at).

```ignore
static CELLS: [[u8; 3]; 2] = [[0, 1, 2], [3, 4, 5]];
let map = Map::new(&CELLS);
assert_eq!(map.tile(1, 1), 4);
assert_eq!(map.tile(99, 0), 2);
```

<!-- entry: c64lib_text::tiles::Map::tile_at en:9d7946d48d338be9 -->
Die Kachel an einer Stelle in Punkten, gezählt ab der oberen linken Ecke der Karte, in denselben
Zahlen wie bei [`View::position`] und [`View::sprite_pos`]. So findet eine Figur heraus, worauf
sie steht oder ob eine Mauer im Weg ist. Außerhalb der Karte erhalten Sie die nächstgelegene
Kachel an ihrem Rand.

```ignore
const WALL: u8 = 2;
static CELLS: [[u8; 3]; 1] = [[0, 0, WALL]];
let map = Map::new(&CELLS);
let (mut x, y) = (29, 8); // the figure
if map.tile_at(x + 2, y) != WALL {
    x += 2; // it can go on to the right
}
```

<!-- entry: c64lib_text::tiles::Tile en:694605f3c7291864 -->
Ein Bild aus 2 × 2 Zeichen in einer Farbe. Eine Karte besteht aus ihnen.

Die vier Zeichen stammen aus dem Zeichensatz, den die Bildschirme der [`View`] verwenden: die
eingebauten Zeichen oder eigene, mit `shape::tile` gezeichnete. Die Farbe ist die aller vier
Stellen im Farb-RAM. Eine Farbe pro Kachel ist der Preis für schnelles Scrollen (siehe die
[Dokumentation des Moduls](crate::tiles)). Fassen Sie die Kacheln einer Karte in [`Tiles`]
zusammen.

```ignore
// The four corners of a frame, from the built-in characters: a window.
const WINDOW: Tile = Tile::new([0x70, 0x6E, 0x6D, 0x7D], Color::Yellow);
```

<!-- entry: c64lib_text::tiles::Tile::four en:effdee37ba465f97 -->
Eine Kachel, deren vier Zeichen aufeinander folgen: `first` ist oben links, dann kommen oben
rechts, unten links und unten rechts. `shape::tile` zeichnet sie in dieser Reihenfolge; seine
32 Bytes, kopiert nach Zeichen `first` Ihres Satzes, sind also genau diese Kachel.

Bricht ab, wenn `first` über 252 liegt: Für die anderen drei wäre kein Platz. In einer `const`
oder `static` wird das Programm dann nicht kompiliert.

```ignore
static TREE: [u8; 32] = shape::tile([
    "......####......",
    "....########....",
    "...##########...",
    "..############..",
    "..############..",
    ".##############.",
    ".##############.",
    ".##############.",
    "..############..",
    "...##########...",
    ".....######.....",
    ".......##.......",
    ".......##.......",
    ".......##.......",
    "......####......",
    "................",
]);
const CHARS: u16 = 0xE000; // where our character set is
mem::ram_copy_in(CHARS + 8 * 128, &TREE); // characters 128 to 131
static TILES: Tiles<1> = Tiles::new([Tile::four(128, Color::Green)]);
```

<!-- entry: c64lib_text::tiles::Tile::new en:aefbd684aadb92d9 -->
Eine Kachel aus diesen vier Zeichen, in dieser Farbe. `chars` sind die Codes der Zeichen im
Zeichensatz (Bildschirmcodes, nicht PETSCII): oben links, oben rechts, unten links, unten rechts.
[`Tile::four`] ist kürzer für vier Zeichen, die aufeinander folgen.

```ignore
const DOOR: Tile = Tile::new(screen::codes("()[]", 0), Color::Brown);
```

<!-- entry: c64lib_text::tiles::Tiles en:543d115234d91668 -->
Alle Kacheln einer Karte. Die erste hat die Nummer 0; die Bytes der Karte sind diese Nummern.

Es hält die Kacheln für den 6502 sortiert: eine Tabelle von höchstens 256 Einträgen für jede Ecke
und eine für die Farben, sodass der Assembler-Code das Zeichen einer Kachel direkt mit ihrer
unveränderten Nummer findet. Das sind 5 Bytes für jede Kachel. Erzeugen Sie es in einer `static`
mit [`Tiles::new`], und geben Sie es [`View::new`].

```ignore
static TILES: Tiles<2> = Tiles::new([
    Tile::new([b' '; 4], Color::Black), // 0: nothing
    Tile::new([b'*'; 4], Color::White), // 1: stars
]);
```

<!-- entry: c64lib_text::tiles::Tiles::new en:5ad608ae3f606db8 -->
Die Kacheln einer Karte, 1 bis 256 davon; Kachel 0 ist die erste. Schreiben Sie es in eine
`static`: Dann wird es beim Kompilieren des Programms erledigt und kostet auf dem C64 nichts.

`N` von 0 oder mehr als 256 wird nicht kompiliert, ganz gleich, wo Sie die Funktion aufrufen.

```ignore
static TILES: Tiles<1> = Tiles::new([Tile::four(128, Color::Red)]);
```

<!-- entry: c64lib_text::tiles::View en:39dc9d5c47d093bd -->
Zeigt einen Teil einer [`Map`] und scrollt ihn.

Stellen werden in Punkten ab der oberen linken Ecke der Karte gezählt. Der Bildschirm zeigt
304 × 192 davon: Für weiches Scrollen versteckt der VIC die Spalte und die Zeile, in denen neue
Zeichen erscheinen (38 Spalten und 24 Zeilen statt 40 und 25).

Die Ansicht besitzt zwei Bildschirme und das Farb-RAM, solange sie läuft: [`View::new`] erzeugt
sie, [`draw`](View::draw) zeigt das erste Bild, [`scroll_to`](View::scroll_to) bewegt sie einmal
pro Bild, und [`leave`](View::leave) gibt den gewohnten Bildschirm zurück.
[`with_panel`](View::with_panel) hält unten Zeilen für Punkte und Leben frei. Wie es funktioniert
und was es kostet: siehe die [Dokumentation des Moduls](crate::tiles).

```ignore
static TILES: Tiles<2> = Tiles::new([Tile::new([b' '; 4], Color::Black), Tile::new([b'*'; 4], Color::White)]);
static CELLS: [[u8; 40]; 25] = [[1; 40]; 25];
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
mem::copy_char_rom(mem::CharSet::LowerUpper, 0xE000);
let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
view.draw(0, 0);
for x in 0..300 {
    view.scroll_to(x, 0);
}
view.leave();
```

<!-- entry: c64lib_text::tiles::View::draw en:234c7d6d9bd49f23 -->
Zeichnet alles, mit `x` und `y` (in Punkten) in der oberen linken Ecke; nicht weiter, als die
Karte reicht. Das ist für den Anfang und für Sprünge: Der Bildschirm ist dunkel, während sie
zeichnet (die Anzeige des VIC ist in `$D011` abgeschaltet), dann zeigt die Ansicht den
Bildschirm, den sie gezeichnet hat, und setzt das feine Scrollen. Sie schreibt die Zeichen und
Farben jeder Zeile der Karte (alle 1.000 ohne Statusleiste), und die Ansicht vergisst, was sie
vorbereitet hatte. Auch [`scroll_to`](View::scroll_to) ruft sie auf, bei einem Sprung von mehr
als 8 Punkten.

Bricht ab, wenn einer der Bildschirme das Programm, seinen Stack, was es unter dem KERNAL
aufbewahrt, oder die ersten 512 Bytes des Speichers überschreiben würde, oder wenn ein Bildschirm
bei `$D000` oder darüber liegt, während der Prozessor bei `$E000` das KERNAL-ROM sieht statt des
RAM dort (`mem::prepare!(mem::Config::Io)` nimmt das ROM weg).

```ignore
# static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
# static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
# const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
view.draw(5 * 16, 2 * 16); // column 5 and row 2 of the map
```

<!-- entry: c64lib_text::tiles::View::leave en:4f45e7bbbe282150 -->
Zurück zu dem Bildschirm, mit dem jedes Programm beginnt: 40 × 25 Zeichen bei `$0400` mit den
Zeichen von [`VideoLayout::START`], nichts gescrollt. Die Ansicht ist danach weg. Das Farb-RAM
behält die Farben der Karte, und der Bildschirm bei `$0400` das, was vorher dort stand: Löschen
Sie ihn.

Die Raster-Interrupts einer Statusleiste ([`show_map`], [`show_panel`]) laufen weiter: Schalten
Sie sie vorher mit `irq::set_rasters(&[])` ab, sonst behält der obere Teil 38 Spalten.

```ignore
# static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
# static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
# const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
# let view = View::new(Map::new(&CELLS), &TILES, SCREENS);
view.leave();
screen::clear();
println!("GAME OVER");
```

<!-- entry: c64lib_text::tiles::View::new en:d313768d915203d7 -->
Eine Ansicht von `map` auf zwei Bildschirmen: Einer wird gezeigt, während die Ansicht den anderen
vorbereitet. Beide müssen dieselben Zeichen verwenden; `$C000` und `$C400` sind gute Plätze, siehe
[`VideoLayout`]. Sie zeigt nichts vor [`draw`](View::draw), und sie sieht sich jedes Byte der
Karte einmal an, um es zu prüfen.

Bricht ab, wenn die Karte eine Kachel enthält, die nicht in `tiles` ist, wenn die beiden
Bildschirme verschiedene Zeichen verwenden, wenn beide derselbe Bildschirm sind oder wenn einer
von ihnen bei `$E000` liegt (das Bewegen der Karte liest bis zu 41 Bytes vor einem Bildschirm,
und vor `$E000` liegen die Chips; nehmen Sie `$E400`).

```ignore
# static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
# static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
const CHARS: u16 = 0xE000;
const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, CHARS), VideoLayout::text(0xC400, CHARS)];
let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
```

<!-- entry: c64lib_text::tiles::View::position en:c52aaea12904ad6b -->
Die Stelle in der oberen linken Ecke dessen, was wir sehen, in Punkten ab der Ecke der Karte:
dort, wohin [`draw`](View::draw) oder [`scroll_to`](View::scroll_to) sie gesetzt hat. Das ist die
Stelle, die Sie verlangt haben, oder die nächstgelegene, an der die Karte den Bildschirm noch
füllt; mit einer Statusleiste ist `y` ein Vielfaches von 8.

```ignore
# static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
# static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
# const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
view.draw(9999, 0);
assert_eq!(view.position(), (40 * 16 - 304, 0)); // the map ends there
```

<!-- entry: c64lib_text::tiles::View::scroll_to en:a0839ae0e0b6ca9c -->
Bewegt die Ansicht im nächsten Bild an diese Stelle (in Punkten, nicht weiter, als die Karte
reicht). Rufen Sie die Funktion einmal pro Bild auf: Sie wartet, bis der Rasterstrahl die Karte
verlassen hat, eine Schleife damit läuft also 50-mal pro Sekunde (60-mal auf einem NTSC-C64).
Rufen Sie [`draw`](View::draw) einmal vor dem ersten `scroll_to` auf.

Bis zu 8 Punkte in jede Richtung scrollt sie. Ist das Ziel weiter weg, zeichnet sie alles neu,
wie [`draw`](View::draw), und bricht ab, wo jene abbricht.

Innerhalb derselben 8 Punkte ändert sich nur das feine Scrollen des VIC. Beim 8. Punkt tauscht
die Ansicht die Bildschirme (`$D018`) und verschiebt die Farben, Zeile für Zeile von oben, dem
Rasterstrahl voraus. Während sie auf den Strahl wartet, verschiebt sie die Zeichen auf den
versteckten Bildschirm, in vier Teilen, für die Stelle, zu der die Bewegung führt. Gemessen in
x64sc bei abgeschaltetem Bildschirm (ADR 0047; ein PAL-Bild hat 19.656 Takte):

| | Takte |
|---|---|
| 1.000 Zeichen auf den anderen Bildschirm, verteilt auf die Bilder vor dem Schritt | 11.248 |
| Farben zur Seite, ohne die neue Spalte | 6.491 |
| Farben nach oben oder unten | 8.970 |
| Farben schräg | 13.704 |

1.000 Zeichen samt ihren Farben zu verschieben, ist harte Arbeit für einen C64. So schnell geht es
mit einer neuen Stelle in jedem Bild (gemessen vom Test `machine_tiles`):

| | PAL | NTSC |
|---|---|---|
| links, rechts, oben oder unten | 4 Punkte | 2 Punkte |
| schräg | 2 Punkte | etwa jedes achte Bild wird zweimal gezeigt |

Schnellere Bewegung geht auch, mit weniger Bildern pro Sekunde. Ihr eigener Code braucht ebenfalls
Zeit: Bei 2 Punkten zur Seite auf einem PAL-C64 bleibt reichlich davon, an den Grenzen dieser
Tabelle fast keine. Auf einem NTSC-C64 können die untersten Zeilen ihre Farben ein Bild zu spät
bekommen, wenn sich die Karte schräg bewegt.

```ignore
# static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
# static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
# const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
# let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS);
view.draw(0, 0);
for step in 0..100 {
    view.scroll_to(step * 2, step); // down to the right
}
```

<!-- entry: c64lib_text::tiles::View::sprite_pos en:fbbbdc7bc04c85aa -->
Wo ein Sprite sein muss, um an dieser Stelle der Karte zu stehen, für `vic::set_sprite_pos`;
`None`, wenn nichts davon auf dem Bildschirm wäre. `x` und `y` sind die obere linke Ecke des
Sprites, in Punkten der Karte, wie bei [`Map::tile_at`].

Sprites scrollen nicht mit dem Bildschirm: Rufen Sie die Funktion nach jedem
[`scroll_to`](View::scroll_to) erneut auf, und bewegen Sie das Sprite. Ein Sprite, das nur
teilweise auf dem Bildschirm ist, wird teilweise gezeigt: Den Rest verdeckt der Rahmen des VIC.
Die Funktion rechnet nur.

```ignore
# static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
# static CELLS: [[u8; 40]; 25] = [[0; 40]; 25];
# const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
# let view = View::new(Map::new(&CELLS), &TILES, SCREENS);
// A monster that lives at (400, 120) of the map.
match view.sprite_pos(400, 120) {
    Some((x, y)) => {
        vic::set_sprite_pos(Sprite::S1, x, y);
        vic::SPRITE_ENABLE.modify(|on| on | vic::Sprites::S1);
    }
    None => vic::SPRITE_ENABLE.modify(|on| on - vic::Sprites::S1),
}
```

<!-- entry: c64lib_text::tiles::View::with_panel en:8dea0214b12f31bb -->
Überlässt Ihnen die untersten `rows` Zeilen des Bildschirms (1 bis 24), für Punkte und Leben. Sie
stehen still, während die Karte darüber scrollt, und `println!` funktioniert dort. Rufen Sie die
Funktion gleich nach [`View::new`] auf, vor [`draw`](View::draw).

Die Karte scrollt dann nur nach links und rechts weich; nach oben und unten geht sie in Schritten
von 8 Punkten, und [`position`](View::position) rundet `y` auf diese ab. Der Bildschirm behält
alle 25 Zeilen. Und sie braucht zwei Raster-Interrupts, [`show_map`] und [`show_panel`]: Das
feine Scrollen zur Seite muss sich dort ändern, wo die Karte endet. Das Beispiel `side_scroller`
ist ein vollständiges Programm.

Bricht ab, wenn `rows` 0 oder mehr als 24 ist.

```ignore
# static TILES: Tiles<1> = Tiles::new([Tile::new([b'.'; 4], Color::Green)]);
# static CELLS: [[u8; 40]; 12] = [[0; 40]; 12];
# const SCREENS: [VideoLayout; 2] = [VideoLayout::text(0xC000, 0xE000), VideoLayout::text(0xC400, 0xE000)];
const PANEL: u8 = 3;
const END: u16 = vic::FIRST_LINE + 8 * (25 - PANEL) as u16; // the line where the map ends
static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(END - 5, tiles::show_panel)];

SCREENS[0].apply();
screen::clear();
screen::move_to(0, 23);
print!("Score: 0");
let mut view = View::new(Map::new(&CELLS), &TILES, SCREENS).with_panel(PANEL);
view.draw(0, 0);
irq::set_rasters(&TABLE);
```

<!-- entry: c64lib_text::tiles::map_from_text en:d53254df945c87ec -->
Macht eine Karte aus Text, sodass Sie sie in Ihrem Programm sehen. Jedes Zeichen steht für eine
Kachel: das erste in `signs` für Kachel 0, das nächste für Kachel 1 und so weiter.

Schreiben Sie es in eine `static`: Dann wird es beim Kompilieren des Programms erledigt, und ein
Fehler im Text fällt schon dort auf. Jedes Zeichen ist ein Byte, verwenden Sie also
ASCII-Zeichen. `W` und `H`, die Größe der Karte, kommen aus dem Typ der `static`.

Bricht ab, wenn `signs` mehr als 256 Zeichen hat, wenn eine Reihe nicht `W` Zeichen hat oder wenn
der Text ein Zeichen enthält, das nicht in `signs` steht. In einer `static` oder `const` wird das
Programm dann nicht kompiliert.

```ignore
// . is tile 0 (grass), ~ is 1 (water), T is 2 (a tree)
static ISLAND: [[u8; 7]; 4] = tiles::map_from_text(".~T", [
    "~~~~~~~",
    "~~.T.~~",
    "~.TT..~",
    "~~~~~~~",
]);
assert_eq!(ISLAND[1], [1, 1, 0, 2, 0, 1, 1]);
```

<!-- entry: c64lib_text::tiles::show_map en:b38b6aee930b05b1 -->
Für eine [`View`] mit Statusleiste: die Interrupt-Funktion, die die Karte bewegt. Sie gehört zu
einer Rasterzeile über dem Bildschirm, in eine Tabelle für `irq::set_rasters`, zusammen mit
[`show_panel`]. Siehe [`View::with_panel`].

Sie schreibt `$D016`: das feine Scrollen zur Seite, das die Ansicht gerade will, und 38 Spalten,
sodass der Rahmen die Spalte verdeckt, in der neue Zeichen erscheinen.

```ignore
static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(206, tiles::show_panel)];
irq::set_rasters(&TABLE);
```

<!-- entry: c64lib_text::tiles::show_panel en:6cab8e5d82d9aee0 -->
Für eine [`View`] mit Statusleiste: die Interrupt-Funktion, die die Statusleiste stillstehen
lässt. Sie gehört zu einer Rasterzeile am Ende der Karte, einige Zeilen vor der ersten Zeile der
Statusleiste, in eine Tabelle für `irq::set_rasters` mit [`show_map`]. Siehe
[`View::with_panel`].

Sie schreibt `$D016`: kein feines Scrollen und 40 Spalten, sodass die Statusleiste stillsteht und
vollständig zu sehen ist.

```ignore
const MAP_ROWS: u16 = 20;
const END: u16 = vic::FIRST_LINE + 8 * MAP_ROWS;
static TABLE: [Raster; 2] = [Raster::new(20, tiles::show_map), Raster::new(END - 5, tiles::show_panel)];
irq::set_rasters(&TABLE);
```
