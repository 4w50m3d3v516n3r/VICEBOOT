<!-- c64lib_common: deutsch -->
<!-- entry: c64lib_common en:7edcd60d59a44505 -->
Zwei Helfer für Bilder: Zeichen und Sprites als Text zeichnen ([`shape`]) und packen, was lange
Folgen desselben Bytes enthält ([`rle`]). Beide erledigen ihre Hauptarbeit beim Kompilieren des
Programms, der C64 bekommt also fertige Bytes.

In einem Programm kommen sie mit dem Crate `c64`: `shape::character(...)` und `rle::pack!(...)`
nach `use c64::prelude::*;`.

```ignore
static FACE: [u8; 8] = shape::character(["..####..", ".#....#.", "#.#..#.#", "#......#", "#.#..#.#", "#..##..#", ".#....#.", "..####.."]);
static SKY: &[u8] = rle::pack!(&[b' '; 400]); // 400 bytes become 5
rle::unpack_to(SKY, 0x0400); // ten rows of the screen
```

Dies ist die Rust-Fassung der Bibliothek `common` von c64lib für KickAssembler
(<https://c64lib.github.io/>, MIT-Lizenz), genauer: dessen, was von ihr übrig bleibt. Das meiste
dieser Bibliothek gibt dem Assembler, was Rust schon eingebaut hat, etwa das Rechnen mit 16 Bit.
Was Speicher verschiebt, steckt im Crate `c64-mem`. `docs/c64lib-coverage.md` im Repository
listet auf, was an die Stelle jedes Makros getreten ist.

<!-- entry: c64lib_common::rle en:7b82b1e583e368af -->
Bilder, Karten und Level beim Kompilieren des Programms packen und auf dem C64 entpacken.

Ein Bildschirm hat oft dasselbe Zeichen viele Male hintereinander. Die Lauflängenkodierung (RLE)
speichert, wie oft und welches: Aus 40 Leerzeichen werden 2 Bytes. Es ist das einfachste
Packverfahren, das es gibt, und das am schnellsten entpackte: 11 Takte pro Byte und etwa 80 für
jede Folge, 30 zum Prüfen und 50 zum Schreiben (`asm/rle.s` zählt sie nach). Daten, die sich ständig ändern, werden damit größer,
bis zur doppelten Größe.

```ignore
// Packed by the compiler: only the packed bytes are in the program.
static ROW: &[u8] = rle::pack!(b"########################......##########");

let mut row = [0; 40];
rle::unpack(ROW, &mut row);
```

# Welches nehmen? {#which-one}

- [`pack!`] packt beim Kompilieren des Programms: Das Programm enthält nur die gepackten Bytes.
  Mit einer Datei heißt es `rle::pack!(include_bytes!("title.bin"))`.
- [`unpack`] schreibt in einen Slice von Ihnen, [`unpack_to`] an eine feste Adresse wie den
  Bildschirm bei `$0400` oder die Farben bei `$D800`.
- [`unpacked_len`] sagt, wie groß der Slice sein muss, und prüft dabei gleich die Daten.

RLE eignet sich für Bildschirme, Karten und Level mit langen Reihen desselben Bytes. Für alles
andere packt `c64::crunch` besser (`cargo c64 pack`, ZX0), und es entpackt mit 18 bis 100 Takten
pro Byte statt 11.

Das Beispiel `packed_picture` ist ein vollständiges Programm: Aus seinem Bild von 720 Bytes
werden 125.

```ignore
// A picture that the compiler packs: 720 bytes become 125.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

const WIDTH: usize = 40;
const ROWS: usize = 18;

// Every character is one place on the screen.
#[rustfmt::skip]
const PICTURE: [[u8; WIDTH]; ROWS] = [
    *b"                   ########             ",
    *b"                 ####....####           ",
    *b"                ###........###          ",
    *b"                ##..........##          ",
    *b"                ###........###          ",
    *b"                 ####....####           ",
    *b"                   ########             ",
    *b"                                        ",
    *b"        ##                          ##  ",
    *b"       ####                        #### ",
    *b"      ######         ##           ######",
    *b"     ########       ####         #######",
    *b"    ##########     ######       ########",
    *b"   ############   ########     #########",
    *b"  ############## ##########   ##########",
    *b"########################################",
    *b"########################################",
    *b"########################################",
];

// This is all that gets into the program.
static PACKED: &[u8] = rle::pack!(PICTURE.as_flattened());

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::Yellow);
    screen::clear();

    // Straight to the screen, which begins at $0400.
    let bytes = rle::unpack_to(PACKED, 0x0400);

    // The mountains are green: their part of the colours, from row 8 on.
    mem::fill(0xD800 + 8 * 40, 10 * 40, Color::Green as u8);

    screen::set_text_color(Color::LightBlue);
    screen::move_to(0, 20);
    println!("{} bytes are on the screen,", bytes);
    println!("{} in the program.", PACKED.len());
    loop {}
}
```

# Das Format {#the-format}

Es ist das von c64libs `compressRLE`: Paare aus einer Anzahl (1 bis 255) und einem Byte, und am
Ende eine 0. 600 Punkte `.` sind drei Paare, mit 255, 255 und 90 davon, dazu die 0: 7 Bytes.
Jede Folge, die länger als 255 Bytes ist, wird so aufgeteilt.

<!-- entry: c64lib_common::rle::pack! en:8d860f4cc0e615d0 -->
Packt Bytes beim Kompilieren des Programms und liefert ein `&'static [u8; N]` mit den gepackten
Bytes. Nur diese stehen im Programm; der C64 tut nichts, bis [`unpack`](crate::rle::unpack) oder
[`unpack_to`](crate::rle::unpack_to) kommt.

Es nimmt eine Referenz auf etwas Konstantes, ein `&[u8]` oder `&[u8; N]`, das der Compiler
ausrechnen kann: eine `const`, einen Byte-String `b"..."` oder eine Datei mit
`rle::pack!(include_bytes!("title.bin"))`. [`packed_len`](crate::rle::packed_len) und
[`pack_array`](crate::rle::pack_array) erledigen die Arbeit; dieses Makro setzt die beiden
zusammen.

```ignore
const EMPTY_LEVEL: [u8; 600] = [b'.'; 600];
static LEVEL: &[u8] = rle::pack!(&EMPTY_LEVEL); // 7 bytes

let mut level = [0; 600];
rle::unpack(LEVEL, &mut level);
```

<!-- entry: c64lib_common::rle::pack_array en:62ef01a6297b65df -->
Packt Bytes in ein Array von genau [`packed_len`] Bytes. [`pack!`] ist einfacher: Es rechnet `N`
für Sie aus. Nehmen Sie diese Funktion, wenn Sie das Array selbst haben wollen, in einer eigenen
`const`.

Bricht ab, wenn `N` nicht `packed_len(bytes)` ist. In einer `const` oder `static` ist das ein
Fehler beim Kompilieren des Programms.

```ignore
const PACKED: [u8; 5] = rle::pack_array(b"aaaaabbbbb");
assert_eq!(PACKED, [5, b'a', 5, b'b', 0]);
```

<!-- entry: c64lib_common::rle::packed_len en:c124fdad71a9498e -->
Wie viele Bytes `bytes` gepackt belegen: 2 für jede Folge gleicher Bytes (höchstens 255 lang) und
1 für das Ende. [`pack!`] bestimmt damit die Größe seines Arrays, und Sie erfahren daraus, was
das Packen sparen würde.

Eine `const fn`: In einer `const` rechnet der Compiler sie aus, und auf dem C64 kostet sie nichts.

```ignore
const SIZE: usize = rle::packed_len(b"aaaaabbbbb");
assert_eq!(SIZE, 5); // 5 × a, 5 × b, the end
```

<!-- entry: c64lib_common::rle::unpack en:ddae8a1de0647b0d -->
Entpackt nach `to`, ab dessen Anfang, und gibt zurück, wie viele Bytes das waren. Was dahinter in
`to` steht, bleibt, wie es war. Für eine feste Adresse wie den Bildschirm ist [`unpack_to`]
kürzer.

Es prüft zuerst die Daten, wie [`unpacked_len`], und schreibt dann: 11 Takte für jedes Byte und
etwa 50 für jedes Paar, nach den 30 der Prüfung (`asm/rle.s`). Der Test `common_shape_rle` entpackt 1.000 gleiche Bytes in
weniger als 12.500 Takten.

Bricht ab, wenn `to` zu klein ist oder die Daten beschädigt sind ([`unpacked_len`] sagt `None`).

```ignore
static STARS: &[u8] = rle::pack!(b"****************....");
let mut line = [0; 40];
assert_eq!(rle::unpack(STARS, &mut line), 20);
```

<!-- entry: c64lib_common::rle::unpack_to en:fcd4c05e7feefc01 -->
Entpackt an eine feste Adresse, etwa den Bildschirm bei `$0400` oder die Farben bei `$D800`, und
gibt zurück, wie viele Bytes das waren. Es kostet so viel wie [`unpack`].

Bricht ab, wenn die Daten beschädigt sind, wenn sie über die letzte Adresse `$FFFF` hinausreichen
würden oder wenn sie etwas davon überschreiben würden: das Programm selbst, seinen Stack, was es
unter dem KERNAL aufbewahrt ([`under_kernal!`](macro@c64_mem::under_kernal)) oder die ersten
512 Bytes des Speichers (die Zero Page und den Stack des Prozessors). Daten, die zu nichts
entpacken, schreiben nichts.

```ignore
static BORDER: &[u8] = rle::pack!(b"########################################");
rle::unpack_to(BORDER, 0x0400); // the first row of the screen
```

<!-- entry: c64lib_common::rle::unpacked_len en:460dafaff0d67dad -->
Wie viele Bytes aus gepackten Daten herauskommen: die Größe, die das Ziel von [`unpack`] braucht.
`None`, wenn die Daten beschädigt sind: Im Slice steht keine Endmarke (eine Anzahl von 0), oder
sie würden zu mehr als 65.534 Bytes entpackt.

Es zählt die Anzahlen zusammen, ohne etwas zu schreiben: etwa 30 Takte für jedes Paar
(`asm/rle.s`). [`unpack`] und [`unpack_to`] machen zuerst dieselbe Prüfung.

```ignore
assert_eq!(rle::unpacked_len(&[5, b'a', 5, b'b', 0]), Some(10));
assert_eq!(rle::unpacked_len(&[5, b'a', 5, b'b']), None); // the end is missing
```

<!-- entry: c64lib_common::shape en:9009722a7bbafd3c -->
Zeichen und Sprites als Text in Ihr Programm zeichnen, und die Punkte eines Zeichens verschieben.

Der VIC zeichnet jedes Zeichen des Bildschirms aus 8 Bytes, einem für jede Reihe aus 8 Punkten;
ein Satz aus 256 solchen Zeichen ist ein **Zeichensatz**. Ein Sprite hat 63 Bytes: 21 Reihen zu
je 3 Bytes. Diese Bytes als Zahlen zu schreiben, ergibt schwer lesbaren Code. Hier zeichnen Sie
sie stattdessen als Text, einen String pro Reihe, und der Compiler macht aus dem Text Bytes: In
einer `static` oder `const` kostet das auf dem C64 nichts, und ein Fehler in der Zeichnung bricht
das Kompilieren ab.

| Sie zeichnen | Mit | Bytes |
|---|---|---|
| ein Zeichen, 8 × 8 Punkte | [`character`] | 8 |
| ein Zeichen in mehreren Farben, 4 × 8 breite Punkte | [`multicolor_character`] | 8 |
| ein Sprite, 24 × 21 Punkte | [`sprite`] | 63 |
| ein Sprite in mehreren Farben, 12 × 21 breite Punkte | [`multicolor_sprite`] | 63 |
| eine Kachel für `c64::tiles`, 16 × 16 Punkte | [`tile`] | 32 |
| eine Reihe | [`hires`], [`multicolor`] | 1 |

[`rotate_right`], [`rotate_left`], [`rotate_down`] und [`rotate_up`] verschieben die Punkte
eines Zeichens, während das Programm läuft: Wasser, das fließt, Sterne, die vorbeiziehen.

Das Beispiel `own_characters` von `c64-mem` bringt so gezeichnete Zeichen in einen eigenen
Zeichensatz; `waterfall` aus diesem Crate bewegt sie.

```ignore
static HEART: [u8; 8] = shape::character([
    ".##..##.",
    "########",
    "########",
    "########",
    ".######.",
    "..####..",
    "...##...",
    "........",
]);
```

<!-- entry: c64lib_common::shape::character en:d99eff2122989833 -->
Ein Zeichen aus 8 Reihen mit je 8 Punkten, als die 8 Bytes, die ein Zeichensatz dafür hat. Jede
Reihe wird geschrieben wie bei [`hires`]: `.` ist der Hintergrund, jedes andere Zeichen ein Punkt
in der Farbe, die das Zeichen im Farb-RAM hat.

Der VIC findet Zeichen `n` eines Satzes bei der Adresse des Satzes + 8 × `n`: Kopieren Sie die
Bytes mit [`ram_copy_in`](c64_mem::ram_copy_in) dorthin, und lassen Sie den VIC den Satz mit
einem [`VideoLayout`](c64_mem::VideoLayout) verwenden.

Bricht ab, wenn eine Reihe nicht 8 Zeichen hat oder ein Leerzeichen enthält. In einer `static`
oder `const` ist das ein Fehler beim Kompilieren des Programms.

```ignore
static BOX: [u8; 8] = shape::character([
    "########",
    "#......#",
    "#......#",
    "#......#",
    "#......#",
    "#......#",
    "#......#",
    "########",
]);
const CHARS: u16 = 0x3000; // a character set of our own
mem::copy_char_rom(mem::CharSet::LowerUpper, CHARS);
mem::ram_copy_in(CHARS + 8 * b'#' as u16, &BOX); // every # on the screen is a box now
VideoLayout::text(0x0400, CHARS).apply();
```

<!-- entry: c64lib_common::shape::hires en:43ccfa9f15ee6403 -->
Eine Reihe aus 8 Punkten als Byte: `.` ist der Hintergrund, jedes andere Zeichen ein Punkt, meist
`#`. Das erste Zeichen ist das höchste Bit, der Punkt ganz links auf dem Bildschirm. [`character`]
und [`sprite`] bestehen aus solchen Reihen; [`multicolor`] ist dasselbe für breite Punkte in
Farben.

Bricht ab, wenn die Reihe nicht 8 Zeichen hat oder ein Leerzeichen darin steht (schreiben Sie
`.`). In einer `static` oder `const` ist das ein Fehler beim Kompilieren des Programms.

```ignore
assert_eq!(shape::hires("#......#"), 0b1000_0001);
assert_eq!(shape::hires("####...."), 0xF0);
```

<!-- entry: c64lib_common::shape::multicolor en:208f87cc340a284f -->
Eine Reihe aus 4 breiten Punkten in mehreren Farben als Byte. In den Multicolor-Modi nimmt der
VIC zwei Bits für jeden Punkt und zeichnet ihn doppelt so breit, eine Reihe hat also 4 davon
statt 8. Die zwei Bits sagen, woher seine Farbe kommt:

| | Bits | Textmodus | Bitmap-Modus | Sprite |
|---|---|---|---|---|
| `.` | `00` | Hintergrund (`$D021`) | Hintergrund (`$D021`) | durchsichtig |
| `+` | `01` | `BACKGROUND1` (`$D022`) | Bildschirmspeicher, obere Hälfte | `SPRITE_MULTICOLOR0` (`$D025`) |
| `o` | `10` | `BACKGROUND2` (`$D023`) | Bildschirmspeicher, untere Hälfte | die eigene Farbe des Sprites |
| `#` | `11` | Farb-RAM, dessen Zahl minus 8 | Farb-RAM | `SPRITE_MULTICOLOR1` (`$D026`) |

[`multicolor_character`] und [`multicolor_sprite`] bestehen aus solchen Reihen.

Bricht ab, wenn die Reihe nicht 4 Zeichen hat oder andere enthält. In einer `static` oder `const`
ist das ein Fehler beim Kompilieren des Programms.

```ignore
assert_eq!(shape::multicolor(".+o#"), 0b00_01_10_11);
```

<!-- entry: c64lib_common::shape::multicolor_character en:e0f19ae59499a29a -->
Ein Zeichen aus 8 Reihen mit je 4 breiten Punkten, in bis zu 4 Farben, als die 8 Bytes, die ein
Zeichensatz dafür hat. Jede Reihe wird geschrieben wie bei [`multicolor`], dessen Tabelle sagt,
welche Farbe jedes Zeichen bekommt. Kopieren Sie es in einen Zeichensatz wie ein [`character`].

Der VIC zeichnet es nur im Modus `vic::Mode::MulticolorText` in mehreren Farben, und nur dort, wo
die Farbe des Zeichens im Farb-RAM 8 oder mehr ist; anderswo zeigt er dieselben Bytes als
8 schmale Punkte.

Bricht ab, wenn eine Reihe nicht 4 Zeichen hat oder andere als `. + o #` enthält. In einer
`static` oder `const` ist das ein Fehler beim Kompilieren des Programms.

```ignore
static BALL: [u8; 8] = shape::multicolor_character([
    ".++.",
    "+oo+",
    "+oo+",
    "+oo+",
    "+oo+",
    "+oo#",
    "+o##",
    ".##.",
]);
const CHARS: u16 = 0x3000;
mem::copy_char_rom(mem::CharSet::LowerUpper, CHARS);
mem::ram_copy_in(CHARS + 8 * b'O' as u16, &BALL); // the letter O becomes the ball
VideoLayout::text(0x0400, CHARS).apply();
vic::set_mode(vic::Mode::MulticolorText);
vic::BACKGROUND1.write(Color::White); // the dots +
vic::BACKGROUND2.write(Color::LightRed); // the dots o
color_ram::fill(Color::Orange); // the dots #: colour 8, so multicolour, and 8 - 8 = black
```

<!-- entry: c64lib_common::shape::multicolor_sprite en:76624e8056c0c50b -->
Ein Sprite aus 21 Reihen mit je 12 breiten Punkten, in bis zu 3 Farben und durchsichtig, als die
63 Bytes, die der VIC dafür liest. Jede Reihe wird geschrieben wie bei [`multicolor`]: `.`
durchsichtig, `+` und `#` die beiden Farben, die sich alle Multicolor-Sprites teilen
(`vic::SPRITE_MULTICOLOR0` und `1`, `$D025` und `$D026`), `o` die eigene Farbe des Sprites.

Der VIC zeichnet es nur dann so, wenn das Bit des Sprites in `vic::SPRITE_MULTICOLOR` (`$D01C`)
gesetzt ist; sonst zeigt er dieselben Bytes als 24 schmale Punkte. Laden Sie es wie ein
[`sprite`].

Bricht ab, wenn eine Reihe nicht 12 Zeichen hat oder andere als `. + o #` enthält. In einer
`static` oder `const` ist das ein Fehler beim Kompilieren des Programms.

```ignore
static MAN: [u8; 63] = shape::multicolor_sprite([
    "............",
    "....####....",
    "..########..",
    ".##########.",
    ".##++##++##.",
    "##++++++++##",
    "##+.+##+.+##",
    "##++++++++##",
    "###++++++###",
    "####++++####",
    ".##########.",
    "..########..",
    "....oooo....",
    "..oooooooo..",
    ".oooooooooo.",
    ".oo.oooo.oo.",
    ".oo.oooo.oo.",
    "....oooo....",
    "...oo..oo...",
    "...oo..oo...",
    "..###..###..",
]);
VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &MAN);
vic::SPRITE_MULTICOLOR.write(vic::Sprites::S0);
vic::SPRITE_MULTICOLOR0.write(Color::LightRed); // the dots `+`: the face
vic::set_sprite_color(Sprite::S0, Color::Blue); // the dots `o`: the clothes
vic::SPRITE_MULTICOLOR1.write(Color::Brown); // the dots `#`: hat and shoes
vic::set_sprite_pos(Sprite::S0, 172, 150);
vic::show_sprite(Sprite::S0);
```

<!-- entry: c64lib_common::shape::rotate_down en:09af1f8888444aab -->
Verschiebt die Punkte eines Zeichens um eine Reihe nach unten; die letzte Reihe kommt nach oben.
Regen oder ein Wasserfall, wenn das Zeichen auf dem Bildschirm übereinander steht. Dasselbe gilt
für Multicolor-Zeichen. Es wendet [`mem::rotate_right`](c64_mem::rotate_right) auf die
8 Bytes an. Wie Sie das Ergebnis zeigen: [`rotate_right`].

```ignore
let mut rain = shape::character(["..#.....", "..#.....", "........", "......#.", "......#.", "........", "#.......", "#......."]);
shape::rotate_down(&mut rain);
vic::wait_frames(1);
mem::ram_copy_in(0x3000 + 8, &rain); // character 1 of a set of your own at $3000
```

<!-- entry: c64lib_common::shape::rotate_left en:594289ffa154a0b0 -->
Verschiebt die Punkte eines Zeichens um einen nach links; was links hinausgeht, kommt rechts
wieder herein. Bei Multicolor-Zeichen rufen Sie die Funktion zweimal auf. Wie Sie das Ergebnis zeigen:
[`rotate_right`].

```ignore
let mut arrow = shape::character(["...#....", "..##....", ".#######", "########", ".#######", "..##....", "...#....", "........"]);
shape::rotate_left(&mut arrow);
vic::wait_frames(1);
mem::ram_copy_in(0x3000 + 8, &arrow); // character 1 of a set of your own at $3000
```

<!-- entry: c64lib_common::shape::rotate_right en:79b4effcf0ccd2ab -->
Verschiebt die Punkte eines Zeichens um einen nach rechts. Was rechts hinausgeht, kommt links
wieder herein: Setzen Sie das Zeichen mehrmals nebeneinander, und etwas fließt ohne Ende.

Es ändert Ihre Kopie der 8 Bytes; kopieren Sie diese danach in den Zeichensatz (mit
[`ram_copy_in`](c64_mem::ram_copy_in)). Der VIC liest den Satz in jedem Bild, also bewegen sich
alle Stellen des Bildschirms mit diesem Zeichen auf einmal, egal wie viele es sind: 8 Bytes Arbeit
für einen halben Bildschirm voll Wasser, Wolken oder Sterne. Einmal in jedem Bild oder in jedem
zweiten reicht. Kopieren Sie gleich nach `vic::wait_frames`, solange der Rasterstrahl unterhalb
des Bildschirms ist, dann zeigt kein Bild nur die Hälfte davon.

Bei Multicolor-Zeichen ist ein Punkt zwei Bits breit: Rufen Sie die Funktion zweimal auf. [`rotate_left`],
[`rotate_down`] und [`rotate_up`] verschieben die Punkte in die anderen Richtungen.

Das Beispiel `waterfall` ist ein vollständiges Programm.

```ignore
let mut cloud = shape::character([
    "........",
    "..###...",
    ".#####..",
    "########",
    "########",
    ".######.",
    "........",
    "........",
]);
// Character 1 of a set of your own, at $3000.
for _ in 0..100 {
    shape::rotate_right(&mut cloud);
    vic::wait_frames(2);
    mem::ram_copy_in(0x3000 + 8, &cloud);
}
```

<!-- entry: c64lib_common::shape::rotate_up en:4272d0f550076d33 -->
Verschiebt die Punkte eines Zeichens um eine Reihe nach oben; die erste Reihe kommt nach unten.
Rauch oder Blasen, die aufsteigen. Dasselbe gilt für Multicolor-Zeichen. Es wendet
[`mem::rotate_left`](c64_mem::rotate_left) auf die 8 Bytes an. Wie Sie das Ergebnis zeigen:
[`rotate_right`].

```ignore
let mut smoke = shape::character(["..##....", "...##...", "....##..", "...##...", "..##....", ".##.....", "..##....", "...##..."]);
shape::rotate_up(&mut smoke);
vic::wait_frames(1);
mem::ram_copy_in(0x3000 + 8, &smoke); // character 1 of a set of your own at $3000
```

<!-- entry: c64lib_common::shape::sprite en:95f4297566d423f7 -->
Ein Sprite aus 21 Reihen mit je 24 Punkten, als die 63 Bytes, die der VIC dafür liest: 3 Bytes
für jede Reihe. Ein Sprite ist ein kleines Bild, das der VIC an eine beliebige Stelle des
Bildschirms setzt, vor oder hinter den Text. Jede Reihe wird geschrieben wie bei [`hires`]: `.`
ist durchsichtig, jedes andere Zeichen ein Punkt in der Farbe des Sprites.

[`VideoLayout::load_sprite`](c64_mem::VideoLayout::load_sprite) kopiert die Bytes an eine Stelle,
die der VIC sehen kann, und lässt das Sprite auf sie zeigen. Das Beispiel `bouncing_ball` von
`c64-sys` verwendet es.

Bricht ab, wenn eine Reihe nicht 24 Zeichen hat oder ein Leerzeichen enthält. In einer `static`
oder `const` ist das ein Fehler beim Kompilieren des Programms.

```ignore
static SHIP: [u8; 63] = shape::sprite([
    "...........##...........",
    "...........##...........",
    "..........####..........",
    "..........####..........",
    "..........####..........",
    ".........######.........",
    ".........######.........",
    ".........##..##.........",
    ".........##..##.........",
    "........###..###........",
    "........########........",
    "........########........",
    ".......##########.......",
    ".....##############.....",
    "...##################...",
    ".######################.",
    "########################",
    "####....########....####",
    "##.......######.......##",
    ".........#.##.#.........",
    "...........##...........",
]);
VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &SHIP); // $0340: free with the usual screen
vic::set_sprite_color(Sprite::S0, Color::White);
vic::set_sprite_pos(Sprite::S0, 172, 200);
vic::show_sprite(Sprite::S0);
```

<!-- entry: c64lib_common::shape::tile en:a73f8c6a395041d5 -->
Vier Zeichen, die zusammengehören: ein Bild aus 16 × 16 Punkten, für die Karten von `c64::tiles`.
Die 32 Bytes sind die vier Zeichen hintereinander, je 8 Bytes: oben links, oben rechts, unten
links, unten rechts. In die Zeichen `n` bis `n + 3` eines Satzes kopiert, sind sie die Kachel,
die `Tile::four(n, color)` von `c64::tiles` erzeugt. Jede Reihe wird geschrieben wie bei
[`hires`].

Bricht ab, wenn eine Reihe nicht 16 Zeichen hat oder ein Leerzeichen enthält. In einer `static`
oder `const` ist das ein Fehler beim Kompilieren des Programms.

```ignore
static COIN: [u8; 32] = shape::tile([
    "................",
    "......####......",
    "....########....",
    "...###....###...",
    "..###..##..###..",
    "..##..####..##..",
    ".###.##..##.###.",
    ".###.##.....###.",
    ".###.##.....###.",
    ".###.##..##.###.",
    "..##..####..##..",
    "..###..##..###..",
    "...###....###...",
    "....########....",
    "......####......",
    "................",
]);
mem::ram_copy_in(0xE000 + 8 * 128, &COIN); // characters 128 to 131 of a set at $E000
```
