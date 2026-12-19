<!-- entry: c64_sys::vic en:98ee9641c25256ac -->
Der VIC-II, der Chip, der das Bild zeichnet: Farben, Sprites, Scrollen,
der Rasterstrahl.

# Das Bild {#the-picture}

In der Mitte liegt der **Bildschirm**: 320 × 200 Punkte oder 40 × 25 Zeichen. Um
ihn herum liegt der **Rahmen** in einer einzigen Farbe.

```ignore
vic::BORDER.write(Color::Black);
vic::BACKGROUND0.write(Color::Blue);
```

# Sprites {#sprites}

Acht kleine Bilder, je 24 × 21 Punkte, die der VIC über den Bildschirm zeichnet.
Um eines zu bewegen, schreiben Sie seine Position; nichts muss gelöscht oder neu
gezeichnet werden. Vier Schritte zeigen eines an (das Beispiel `bouncing_ball` ist ein
vollständiges Programm):

```ignore,picture
static BALL: [u8; 63] = [0xFF; 63];                             // 1. its dots
VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &BALL);      //    ... where the VIC finds them
vic::set_sprite_color(Sprite::S0, Color::Yellow);               // 2. its colour
vic::set_sprite_pos(Sprite::S0, 160, 120);                      // 3. its place
vic::show_sprite(Sprite::S0);                                   // 4. on
```

# Der Rasterstrahl {#the-raster-beam}

Der VIC schickt das Bild Zeile für Zeile an den Fernseher, von oben nach unten:
312 **Rasterzeilen** bei einem PAL-C64 (Europa), 263 bei einem NTSC-C64 (Amerika), und
dann kommt das nächste Bild (**Frame**). Die erste Zeile des Bildschirms ist Zeile 51,
die letzte ist 250. Ändern Sie etwas, während der Strahl gerade dort ist, ist das Bild
halb alt und halb neu. [`wait_frames`] vermeidet das: Es wartet, bis der Strahl unterhalb
des Bildschirms ist.

```ignore
for x in 24..200 {
    vic::wait_frames(1); // 50 times per second (NTSC: 60)
    vic::set_sprite_x(Sprite::S0, x);
}
```

# Für Experten {#for-experts}

Chips: MOS 6569 und 8565 (PAL), 6567 und 8562 (NTSC), `$D000`–`$D02E`. Die
Namen folgen *Mapping the Commodore 64* (c64ref `c64io`) und Christian
Bauers Artikel über den VIC-II. Unbenutzte Bits lesen sich als 1; ein gelesener Wert kann
deshalb mehr gesetzte Bits haben als die hier genannten.

| Adresse | Register | Was es enthält |
|---|---|---|
| `$D000`–`$D00F` | [`SPRITE_X`], [`SPRITE_Y`] | die Positionen der Sprites |
| `$D010` | [`SPRITE_X_MSB`] | Bit 8 jeder X-Position |
| `$D011` | [`CONTROL1`] | Bildschirm an, Text oder Bitmap, 24 oder 25 Zeilen, vertikales Feinscrollen, Bit 8 der Zeile |
| `$D012` | [`RASTER`] | die Zeile des Strahls (lesen), die Zeile des Raster-Interrupts (schreiben) |
| `$D013`, `$D014` | [`LIGHTPEN_X`], [`LIGHTPEN_Y`] | wo der Lichtgriffel den Strahl gesehen hat |
| `$D015` | [`SPRITE_ENABLE`] | welche Sprites an sind |
| `$D016` | [`CONTROL2`] | 38 oder 40 Spalten, Multicolor, horizontales Feinscrollen |
| `$D017` | [`SPRITE_EXPAND_Y`] | Sprites doppelt so hoch |
| `$D018` | [`MEMORY`] | wo Bildschirm und Zeichen liegen |
| `$D019` | [`IRQ_STATUS`] | was passiert ist (Interrupts) |
| `$D01A` | [`IRQ_ENABLE`] | was das Programm unterbrechen darf |
| `$D01B` | [`SPRITE_PRIORITY`] | Sprites hinter dem Text |
| `$D01C` | [`SPRITE_MULTICOLOR`] | Multicolor-Sprites |
| `$D01D` | [`SPRITE_EXPAND_X`] | Sprites doppelt so breit |
| `$D01E`, `$D01F` | [`SPRITE_SPRITE_COLLISION`], [`SPRITE_BACKGROUND_COLLISION`] | welche Sprites etwas berührt haben |
| `$D020`–`$D026` | [`BORDER`], [`BACKGROUND0`] bis [`BACKGROUND3`], [`SPRITE_MULTICOLOR0`], [`SPRITE_MULTICOLOR1`] | Farben |
| `$D027`–`$D02E` | [`SPRITE_COLOR`] | die eigene Farbe jedes Sprites |

<!-- entry: c64_sys::vic::BACKGROUND0 en:e314d21071b07b17 -->
Die Hintergrundfarbe des Bildschirms, `$D021`: hinter den Punkten des Textes (`0`-Bits), das Paar
`00` in den Multicolor-Modi, die Zeichen 0 bis 63 im Extended-Color-Modus. Nicht benutzt in
[`Mode::Bitmap`], wo der Bildschirmspeicher beide Farben enthält.

```ignore
vic::BACKGROUND0.write(Color::Blue);
```

<!-- entry: c64_sys::vic::BACKGROUND1 en:a319da2d43e0e048 -->
Hintergrundfarbe 1, `$D022`: das Paar `01` in Multicolor-Text und der Hintergrund der
Zeichen 64 bis 127 im Extended-Color-Modus.

```ignore
// Characters in several colours: this one is for the dots `+` of shape::multicolor_character.
vic::CONTROL2.modify(|c| c | vic::Control2::MULTICOLOR);
vic::BACKGROUND1.write(Color::Gray);
```

<!-- entry: c64_sys::vic::BACKGROUND2 en:a045894be90c0476 -->
Hintergrundfarbe 2, `$D023`: das Paar `10` in Multicolor-Text und der Hintergrund der
Zeichen 128 bis 191 im Extended-Color-Modus.

```ignore
vic::BACKGROUND2.write(Color::Brown); // for the dots `o` of shape::multicolor_character
```

<!-- entry: c64_sys::vic::BACKGROUND3 en:906453296626a9b3 -->
Hintergrundfarbe 3, `$D024`: der Hintergrund der Zeichen 192 bis 255 im
Extended-Color-Modus. Kein anderer Modus benutzt sie.

```ignore
// Four colours behind the text. The screen code of a character chooses: 0 to 63 have
// BACKGROUND0, 64 to 127 BACKGROUND1, 128 to 191 BACKGROUND2, and the rest BACKGROUND3.
vic::CONTROL1.modify(|c| c | vic::Control1::EXTENDED_COLOR);
vic::BACKGROUND3.write(Color::Red);
mem::fill(0x0400, 40, 192 + 32); // 32 is the space: a red row
```

<!-- entry: c64_sys::vic::BORDER en:f92c671c4bc34466 -->
Die Farbe des Rahmens, `$D020`. Bei ausgeschaltetem Bildschirm ([`Control1::DISPLAY_ON`] gelöscht)
hat das ganze Bild diese Farbe. Eine neue Farbe erscheint ab der Stelle, an der der Strahl gerade ist:
mitten in einem Bild geschrieben, hat der Rahmen zwei Farben.

```ignore
vic::BORDER.write(Color::Black);
```

<!-- entry: c64_sys::vic::Bank en:f15f0cd7ffe2cf55 -->
Eine der vier Bänke von je 16 KB Speicher. Der VIC sieht immer nur eine davon und sucht
dort Bildschirm, Zeichen, Bitmap und Sprites. [`set_bank`] wählt sie aus.

```ignore
use c64::vic::Bank;
match vic::bank() {
    Bank::B0 | Bank::B2 => println!("The VIC sees the built-in characters."),
    Bank::B1 | Bank::B3 => println!("It needs characters in memory."),
}
```

<!-- entry: c64_sys::vic::Bank::B0 en:6e80b1fa7b90a013 -->
$0000–$3FFF (die Bank beim Start; Zeichen-ROM bei $1000–$1FFF).

<!-- entry: c64_sys::vic::Bank::B1 en:77f4319e09f96d86 -->
$4000–$7FFF (kein Zeichen-ROM): 16 KB reines RAM, für eigene Bildschirme und
Zeichensätze.

<!-- entry: c64_sys::vic::Bank::B2 en:edb2471bc98329e4 -->
$8000–$BFFF (Zeichen-ROM bei $9000–$9FFF).

<!-- entry: c64_sys::vic::Bank::B3 en:c9295c26df6e076a -->
$C000–$FFFF (kein Zeichen-ROM). Der VIC sieht das RAM unter den Chips und dem
KERNAL: Platz für einen Bildschirm bei $C000 und eine Bitmap bei $E000 in einer Bank.

<!-- entry: c64_sys::vic::Bank::base en:baf32c105678ee42 -->
Die erste Adresse der Bank: $0000, $4000, $8000 oder $C000. Zählen Sie einen Abstand aus
[`MemoryPointers`] dazu, dann haben Sie die Adresse, die der Prozessor benutzt.

```ignore
assert_eq!(vic::Bank::B3.base(), 0xC000);
```

<!-- entry: c64_sys::vic::CONTROL1 en:dddc981fb755d071 -->
Steuerregister 1, `$D011`: Bildschirm an oder aus, Text oder Bitmap, 24 oder 25 Zeilen,
vertikales Feinscrollen und Bit 8 der Rasterzeile. Die Bits sind [`Control1`];
[`set_mode`], [`set_scroll_y`] und [`set_raster_compare`] ändern sie für Sie.

Bit 7 bedeutet zweierlei. Gelesen ist es Bit 8 der Zeile, auf der der Strahl gerade ist;
geschrieben ist es Bit 8 der Zeile, in der der Raster-Interrupt kommt. `modify` schreibt
also das Bit des Strahls als Zeile des Interrupts: ohne Raster-Interrupts schadet das nicht,
mit ihnen kommt der Interrupt aber ab und zu 256 Zeilen daneben. Solange sie laufen, ändern
Sie dieses Register mit `c64_irq::modify_control1`.

```ignore
// The screen goes dark. A program runs faster then: the VIC leaves it nearly all clock cycles.
vic::CONTROL1.modify(|c| c - vic::Control1::DISPLAY_ON);
```

<!-- entry: c64_sys::vic::CONTROL2 en:13882ba0a1d4ca8f -->
Steuerregister 2, `$D016`: 38 oder 40 Spalten, Multicolor, horizontales Feinscrollen.
Die Bits sind [`Control2`]; [`set_mode`] und [`set_scroll_x`] ändern sie für Sie.
Die Bits 6 und 7 lesen sich als 1.

```ignore
vic::CONTROL2.modify(|c| c | vic::Control2::MULTICOLOR);
```

<!-- entry: c64_sys::vic::Color en:b1b839f5b71e5a94 -->
Die 16 Farben des C64. Andere gibt es nicht, und eine Helligkeit lässt sich nicht einstellen:
Jedes Farbregister des VIC und jede Zelle des Farb-RAMs enthält eine dieser 16 Nummern.

```ignore
vic::BORDER.write(Color::LightGreen);
```

Es sind wenige, aber sie passen gut zusammen:

```ignore
const FIRE: [Color; 5] = [Color::Red, Color::Orange, Color::Yellow, Color::White, Color::LightRed];
const SEA: [Color; 4] = [Color::Blue, Color::LightBlue, Color::Cyan, Color::White];
const FOREST: [Color; 3] = [Color::Brown, Color::Green, Color::LightGreen];
const METAL: [Color; 5] = [Color::Black, Color::DarkGray, Color::Gray, Color::LightGray, Color::White];
const MAGIC: [Color; 2] = [Color::Purple, Color::LightRed];

// The border glows.
for color in FIRE {
    vic::BORDER.write(color);
    vic::wait_frames(5);
}
```

Jede Farbe hat ihre eigene Helligkeit, und manche Paare teilen sich eine. Für eine Blende
gehen Sie von einer Stufe zur nächsten; für gut lesbaren Text wählen Sie Farben, die weit
auseinanderliegen. (Gemessen von Pepto, in Stufen von 32, für alle VICs nach dem allerersten,
der weniger Stufen hatte. `c64::demo::darker` benutzt sie.)

| Helligkeit | Farben |
|---|---|
| 0 | `Black` |
| 8 | `Blue`, `Brown` |
| 10 | `Red`, `DarkGray` |
| 12 | `Purple`, `Orange` |
| 15 | `Gray`, `LightBlue` |
| 16 | `Green`, `LightRed` |
| 20 | `Cyan`, `LightGray` |
| 24 | `Yellow`, `LightGreen` |
| 32 | `White` |

<!-- entry: c64_sys::vic::Color::ALL en:5fd09903a1057916 -->
Alle Farben, nach ihrer Nummer geordnet.

```ignore
for c in Color::ALL {
    vic::BORDER.write(c);
    vic::wait_frames(10);
}
```

<!-- entry: c64_sys::vic::Color::Black en:c46d2889ee66741e -->
Schwarz.

<!-- entry: c64_sys::vic::Color::Blue en:cb120a331816ebcc -->
Blau: der Hintergrund des Bildschirms nach dem Einschalten.

<!-- entry: c64_sys::vic::Color::Brown en:9a262f3a22e5cdb3 -->
Braun.

<!-- entry: c64_sys::vic::Color::Cyan en:f49b5b5fa609e71c -->
Cyan (Türkis).

<!-- entry: c64_sys::vic::Color::DarkGray en:16409323a526f3c2 -->
Dunkelgrau.

<!-- entry: c64_sys::vic::Color::Gray en:2d2c409894dcfc29 -->
Mittelgrau.

<!-- entry: c64_sys::vic::Color::Green en:53ad7b67ec9a61f6 -->
Grün.

<!-- entry: c64_sys::vic::Color::LightBlue en:b7de84e23d5023d4 -->
Hellblau: Rahmen und Text nach dem Einschalten.

<!-- entry: c64_sys::vic::Color::LightGray en:26e411b34a6af620 -->
Hellgrau.

<!-- entry: c64_sys::vic::Color::LightGreen en:d2ba8da7112ca86e -->
Hellgrün.

<!-- entry: c64_sys::vic::Color::LightRed en:cc8277a9c3a0743f -->
Hellrot (Rosa).

<!-- entry: c64_sys::vic::Color::Orange en:300f5ea837612d1f -->
Orange.

<!-- entry: c64_sys::vic::Color::Purple en:53e5c5e99be9a2e3 -->
Violett.

<!-- entry: c64_sys::vic::Color::Red en:7417b82bbe726c56 -->
Rot.

<!-- entry: c64_sys::vic::Color::White en:b763cbc1f2f9ad58 -->
Weiß.

<!-- entry: c64_sys::vic::Color::Yellow en:950576d089703cc5 -->
Gelb.

<!-- entry: c64_sys::vic::Color::from_nibble en:181cb3c6387e9baf -->
Die Farbe mit der Nummer `n` (0 bis 15). Bei höheren Nummern zählen nur die unteren
4 Bits, wie in den Farbregistern des C64: So wird aus einem Byte, das man aus einem
von ihnen liest, eine Farbe.

```ignore
assert_eq!(Color::from_nibble(2), Color::Red);
assert_eq!(Color::from_nibble(0xF2), Color::Red); // as the border's register reads
```

<!-- entry: c64_sys::vic::Control1 en:c0bedeaf0ee8b99c -->
Die Schalter in [`CONTROL1`], $D011.

```ignore
use c64::vic::Control1;
vic::CONTROL1.modify(|c| c - Control1::DISPLAY_ON); // the screen goes dark
vic::CONTROL1.modify(|c| c | Control1::DISPLAY_ON); // and is back
vic::CONTROL1.modify(|c| c - Control1::ROWS25); // 24 rows, to scroll up and down
vic::CONTROL1.modify(|c| c | Control1::EXTENDED_COLOR); // text on four background colours
vic::CONTROL1.modify(|c| (c - Control1::EXTENDED_COLOR) | Control1::BITMAP); // a picture instead of text

let dots = (vic::CONTROL1.read() & Control1::YSCROLL).bits(); // how far it is scrolled: 0 to 7
let far_down = vic::CONTROL1.read().contains(Control1::RASTER8); // the beam is at line 256 or below
```

<!-- entry: c64_sys::vic::Control1::BITMAP en:1b74eca1df112594 -->
Bit 5: Bitmap-Modus, jeder Punkt für sich ([`Mode::Bitmap`]; [`set_mode`]).

<!-- entry: c64_sys::vic::Control1::DISPLAY_ON en:81f6bc84e0ee0683 -->
Bit 4: Der Bildschirm ist an. Gelöscht: Das ganze Bild zeigt die Rahmenfarbe,
und ab dem nächsten Bild hält der VIC den Prozessor nicht mehr an, um den Text
zu lesen (keine Bad Lines): Programme laufen schneller.

<!-- entry: c64_sys::vic::Control1::EXTENDED_COLOR en:6014e6be9bfb3e46 -->
Bit 6: Extended-Color-Modus, mit erweiterten Hintergrundfarben ([`Mode::ExtendedColorText`]; [`set_mode`]).

<!-- entry: c64_sys::vic::Control1::RASTER8 en:12e17144b8ed9657 -->
Bit 7, zweierlei: gelesen Bit 8 der Zeile, auf der der Strahl ist ([`raster_line`]);
geschrieben Bit 8 der Zeile des Raster-Interrupts ([`set_raster_compare`]).

<!-- entry: c64_sys::vic::Control1::ROWS25 en:6f8379f49a378e30 -->
Bit 3: 25 Textzeilen, der Bildschirm von Zeile 51 bis 250. Gelöscht: 24 Zeilen, Zeilen 55
bis 246; der Rahmen verdeckt den Rest, so kann eine neue Zeile ungesehen hereinscrollen.

<!-- entry: c64_sys::vic::Control1::YSCROLL en:caa931390b69c819 -->
Bits 0–2: vertikales Feinscrollen, verschiebt den Bildschirm um 0 bis 7 Punkte nach unten
(siehe [`set_scroll_y`]). Beim Start 3: Dann beginnt die erste Textzeile in Rasterzeile 51.
Es entscheidet auch, welche Zeilen **Bad Lines** sind, in denen der VIC den Prozessor
für etwa 40 Takte anhält, um eine Zeile Zeichen zu lesen: die Rasterzeilen von 48 bis 247,
deren unterste 3 Bits gleich diesem Wert sind.

<!-- entry: c64_sys::vic::Control1::all en:93416441e9f2d1a8 -->
Ein Flag-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::vic::Control1::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der zurückgegebene Wert enthält genau die Bits, die in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Control1::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`; unbekannte Bits im Ergebnis fallen weg.

<!-- entry: c64_sys::vic::Control1::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::vic::Control1::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `difference` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Control1::empty en:e2ca8a983041a578 -->
Ein Flag-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Control1::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::vic::Control1::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::vic::Control1::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::vic::Control1::from_name en:a94b2a62ef5c519c -->
Ein Flag-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem
benannten Flag gehört.

<!-- entry: c64_sys::vic::Control1::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control1::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control1::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::vic::Control1::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Control1::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Control1::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flag-Werte nacheinander.

Jeder gelieferte Flag-Wert entspricht einem definierten, benannten Flag. Alle unbekannten Bits
kommen zusammen als letzter Flag-Wert.

<!-- entry: c64_sys::vic::Control1::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flag-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur Bits von enthaltenen benannten Flags.
Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, liefert sie nicht.

<!-- entry: c64_sys::vic::Control1::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `remove` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Control1::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::vic::Control1::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control1::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control1::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control2 en:a53d3b1907f845fd -->
Die Schalter in [`CONTROL2`], $D016. Die Bits 6 und 7 haben keine Funktion und lesen
sich als 1: Maskieren Sie sie weg, bevor Sie einen gelesenen Wert vergleichen.

```ignore
use c64::vic::Control2;
vic::CONTROL2.modify(|c| c - Control2::COLS40); // 38 columns, to scroll left and right
vic::CONTROL2.modify(|c| c | Control2::MULTICOLOR); // characters with several colours

let dots = (vic::CONTROL2.read() & Control2::XSCROLL).bits(); // how far it is scrolled: 0 to 7
vic::CONTROL2.modify(|c| c - Control2::RES); // without an effect: the C64's VIC doesn't use this bit
```

<!-- entry: c64_sys::vic::Control2::COLS40 en:f913d9ecddc8db3b -->
Bit 3: 40 Spalten, der Bildschirm von Punkt 24 bis 343. Gelöscht: 38 Spalten, Punkte 31
bis 334; der Rahmen verdeckt links 7 Punkte und rechts 9, so kann eine neue
Spalte ungesehen hereinscrollen.

<!-- entry: c64_sys::vic::Control2::MULTICOLOR en:b4bb7acdfbb4c440 -->
Bit 4: Multicolor-Modus, für Text oder Bitmap ([`Mode::MulticolorText`],
[`Mode::MulticolorBitmap`]; [`set_mode`]).

<!-- entry: c64_sys::vic::Control2::RES en:e17c5fbe8fa51263 -->
Bit 5: ohne Funktion beim 6569/6567 („RES“ beim 6566).

<!-- entry: c64_sys::vic::Control2::XSCROLL en:fe2bbce7c164faee -->
Bits 0–2: horizontales Feinscrollen, verschiebt den Bildschirm um 0 bis 7 Punkte nach rechts
(siehe [`set_scroll_x`]). Beim Start 0.

<!-- entry: c64_sys::vic::Control2::all en:93416441e9f2d1a8 -->
Ein Flag-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::vic::Control2::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der zurückgegebene Wert enthält genau die Bits, die in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Control2::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`; unbekannte Bits im Ergebnis fallen weg.

<!-- entry: c64_sys::vic::Control2::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::vic::Control2::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `difference` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Control2::empty en:e2ca8a983041a578 -->
Ein Flag-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Control2::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::vic::Control2::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::vic::Control2::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::vic::Control2::from_name en:a94b2a62ef5c519c -->
Ein Flag-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem
benannten Flag gehört.

<!-- entry: c64_sys::vic::Control2::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control2::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control2::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::vic::Control2::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Control2::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Control2::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flag-Werte nacheinander.

Jeder gelieferte Flag-Wert entspricht einem definierten, benannten Flag. Alle unbekannten Bits
kommen zusammen als letzter Flag-Wert.

<!-- entry: c64_sys::vic::Control2::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flag-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur Bits von enthaltenen benannten Flags.
Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, liefert sie nicht.

<!-- entry: c64_sys::vic::Control2::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `remove` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Control2::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::vic::Control2::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control2::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Control2::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::FIRST_LINE en:0aaac6d7042e5b96 -->
Die erste Zeile des Bildschirms, wie der Rasterstrahl zählt: 51, bei 25 Zeilen und
vertikalem Feinscrollen auf 3, wie beim Start. Darüber liegt der Rahmen. Ein Sprite mit Y 50
beginnt in dieser Zeile.

```ignore
vic::wait_line(vic::FIRST_LINE + 10 * 8); // the beam begins to draw row 10 of the text
```

<!-- entry: c64_sys::vic::IRQ_ENABLE en:c23101e64bf51d83 -->
Was das Programm unterbrechen darf, `$D01A`: Jedes gesetzte Bit 0 bis 3 von [`Interrupts`]
erlaubt diesem Grund, die IRQ-Leitung des Prozessors zu ziehen. Lesen liefert die Bits 0 bis 3
so, wie sie geschrieben wurden; die anderen lesen sich als 1, `read().is_empty()` ist also nie
wahr: Sehen Sie sich `bits() & 0x0F` an.

Ein Interrupt braucht eine Behandlungsroutine, die ihn bestätigt ([`acknowledge`]); das Crate
`c64-irq` richtet beides zusammen ein.

```ignore
let raster_is_on = vic::IRQ_ENABLE.read().contains(vic::Interrupts::RASTER);
vic::IRQ_ENABLE.write(vic::Interrupts::empty()); // the VIC doesn't interrupt any more
```

<!-- entry: c64_sys::vic::IRQ_STATUS en:1a2461916978a462 -->
Was passiert ist, `$D019`, das Interrupt-Latch des VIC ([`Interrupts`]).

- Gelesen: Die Bits 0 bis 3 sind für jeden Grund gesetzt, der seit der letzten Bestätigung
  eingetreten ist, ob er unterbrechen darf oder nicht ([`IRQ_ENABLE`]). Bit 7 ist gesetzt, wenn
  einer von denen eingetreten ist, die es dürfen. Die Bits 4 bis 6 lesen sich als 1: Maskieren
  Sie sie weg, bevor Sie mit 0 vergleichen.
- Geschrieben: Jedes 1-Bit bestätigt diesen Grund (löscht ihn); 0-Bits ändern nichts.
  [`acknowledge`] erledigt das.

```ignore
// Has the beam been at line 200 since the last time?
vic::set_raster_compare(200);
if vic::IRQ_STATUS.read().contains(vic::Interrupts::RASTER) {
    vic::acknowledge(vic::Interrupts::RASTER);
}
```

<!-- entry: c64_sys::vic::Interrupts en:959692a782099fc6 -->
Die Gründe, aus denen der VIC das Programm unterbrechen kann
([`IRQ_STATUS`], [`IRQ_ENABLE`]). Das Crate `c64-irq` kümmert sich um sie.

```ignore
use c64::vic::Interrupts;
// The VIC notes what happened, also when it doesn't interrupt anybody.
let what = vic::IRQ_STATUS.read();
if what.contains(Interrupts::SPRITE_SPRITE) {
    println!("Two sprites have touched");
}
if what.contains(Interrupts::SPRITE_BACKGROUND) {
    println!("A sprite has touched the picture");
}
if what.contains(Interrupts::LIGHTPEN) {
    println!("The light pen has seen the beam");
}
if what.contains(Interrupts::RASTER) {
    println!("The beam was at the line of set_raster_compare");
}
if what.contains(Interrupts::IRQ) {
    println!("One of them was switched on in IRQ_ENABLE");
}
vic::acknowledge(what); // forget it, and wait for the next time
```

<!-- entry: c64_sys::vic::Interrupts::IRQ en:6afa101a6dec87be -->
Bit 7, nur in $D019, nur lesbar: Einer der in [`IRQ_ENABLE`] eingeschalteten Gründe ist
eingetreten, und der VIC hält die IRQ-Leitung des Prozessors auf Low.

<!-- entry: c64_sys::vic::Interrupts::LIGHTPEN en:579bea5c586e33ba -->
Bit 3: Der Lichtgriffel hat den Strahl gesehen ([`LIGHTPEN_X`], [`LIGHTPEN_Y`]).

<!-- entry: c64_sys::vic::Interrupts::RASTER en:557aa0108cbabd60 -->
Bit 0: Der Strahl hat die Zeile von [`set_raster_compare`] erreicht.

<!-- entry: c64_sys::vic::Interrupts::SPRITE_BACKGROUND en:3b56c4fef85b14f2 -->
Bit 1: Ein Sprite hat einen Punkt des Textes oder Bildes berührt;
[`SPRITE_BACKGROUND_COLLISION`] sagt, welches.

<!-- entry: c64_sys::vic::Interrupts::SPRITE_SPRITE en:8d6a4edb8eb69ef6 -->
Bit 2: Zwei Sprites haben sich berührt; [`SPRITE_SPRITE_COLLISION`] sagt, welche.

<!-- entry: c64_sys::vic::Interrupts::all en:93416441e9f2d1a8 -->
Ein Flag-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::vic::Interrupts::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der zurückgegebene Wert enthält genau die Bits, die in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Interrupts::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`; unbekannte Bits im Ergebnis fallen weg.

<!-- entry: c64_sys::vic::Interrupts::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::vic::Interrupts::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `difference` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Interrupts::empty en:e2ca8a983041a578 -->
Ein Flag-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Interrupts::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::vic::Interrupts::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::vic::Interrupts::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::vic::Interrupts::from_name en:a94b2a62ef5c519c -->
Ein Flag-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem
benannten Flag gehört.

<!-- entry: c64_sys::vic::Interrupts::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Interrupts::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Interrupts::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::vic::Interrupts::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Interrupts::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Interrupts::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flag-Werte nacheinander.

Jeder gelieferte Flag-Wert entspricht einem definierten, benannten Flag. Alle unbekannten Bits
kommen zusammen als letzter Flag-Wert.

<!-- entry: c64_sys::vic::Interrupts::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flag-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur Bits von enthaltenen benannten Flags.
Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, liefert sie nicht.

<!-- entry: c64_sys::vic::Interrupts::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `remove` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Interrupts::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::vic::Interrupts::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Interrupts::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Interrupts::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::LAST_LINE en:1776221872601fa3 -->
Die letzte Zeile des Bildschirms: 250. Der untere Rahmen beginnt in Zeile 251, wo
[`wait_frames`] zurückkehrt.

```ignore
vic::wait_line(vic::LAST_LINE + 1); // now you can change the picture without flicker
```

<!-- entry: c64_sys::vic::LIGHTPEN_X en:9b0ac073a978e77f -->
Wo der Lichtgriffel den Strahl gesehen hat, X / 2, `$D013` (nur lesbar): 0 bis 255 für die
Punkte 0 bis 511.

Der Eingang des Lichtgriffels ist die Feuerleitung von Control-Port 1 (CIA 1, Port B, Bit 4).
Geht sie auf Low, merkt sich der VIC die Position des Strahls hier und in [`LIGHTPEN_Y`] und
setzt [`Interrupts::LIGHTPEN`]. Nur das erste Mal in jedem Bild zählt.

```ignore
let x = vic::LIGHTPEN_X.read() as u16 * 2;
```

<!-- entry: c64_sys::vic::LIGHTPEN_Y en:880b3d6ad0998ff8 -->
Wo der Lichtgriffel den Strahl gesehen hat: seine Zeile, untere 8 Bits, `$D014` (nur lesbar).
Einmal pro Bild festgehalten, wie [`LIGHTPEN_X`].

```ignore
let row = vic::LIGHTPEN_Y.read().saturating_sub(51) / 8; // the row of text it points to
```

<!-- entry: c64_sys::vic::MEMORY en:e6dacdd22e76d28b -->
Wo Bildschirm und Zeichensatz (oder Bitmap) liegen, `$D018`, als Abstände in der
Bank des VIC: siehe [`MemoryPointers`]. `VideoLayout` im Crate `c64-mem` setzt es
zusammen mit der Bank und prüft die Adressen.

Wenn Sie es zwischen zwei Bildern ändern (nach [`wait_frames`]), wechselt das Bild sofort von
einem Bildschirm zum anderen: So funktioniert Double Buffering auf dem C64.

```ignore
// Capitals and graphics instead of small letters and capitals.
vic::MEMORY.write(vic::MemoryPointers::new(0x0400, 0x1000));
```

<!-- entry: c64_sys::vic::MemoryPointers en:48f0465a10ff7c79 -->
Wo der VIC den Bildschirm und den Zeichensatz (oder die Bitmap) liest, $D018.

Der VIC sieht immer nur 16 KB Speicher auf einmal, seine **Bank** ([`set_bank`]); beide
Adressen hier zählen vom Anfang der Bank an. `VideoLayout` im Crate
`c64-mem` nimmt gewöhnliche Adressen, prüft sie und erledigt beides auf einmal: Nehmen Sie das.

Das Byte: Die Bits 4–7 sind der Abstand des Bildschirms / $400, die Bits 1–3 der Abstand der
Zeichen / $800 (im Bitmap-Modus zählt nur Bit 3). Bit 0 hat keine Funktion und
liest sich als 1; beim Lesen fällt es weg.

```ignore
let now = vic::MEMORY.read();
println!("Screen: {}, characters: {}", now.screen(), now.chars());
```

<!-- entry: c64_sys::vic::MemoryPointers::chars en:1cc350b019ba9115 -->
Der Abstand des Zeichensatzes (oder der Bitmap) in der Bank: $0000 bis $3800, ein
Vielfaches von $800.

```ignore
assert_eq!(vic::MEMORY.read().chars(), 0x1000); // at the start: capitals and graphics ($1800: small letters)
```

<!-- entry: c64_sys::vic::MemoryPointers::new en:2aa74b95ee9e0808 -->
Bildschirm bei `screen` (Vielfaches von $400), Zeichen bei `chars`
(Vielfaches von $800; im Bitmap-Modus: Bitmap bei $0000 oder $2000).
Niedrigere Bits werden nicht beachtet.

In den Bänken 0 und 2 sieht der VIC das Zeichen-ROM bei $1000–$1FFF der Bank:
`chars` $1000 ist der Satz mit Großbuchstaben und Grafikzeichen, $1800 der mit Klein- und
Großbuchstaben. Ein Bildschirm oder eine Bitmap dort würde das ROM zeigen.

```ignore
// The character set with capitals and graphics, as at power-on.
vic::MEMORY.write(vic::MemoryPointers::new(0x0400, 0x1000));
```

<!-- entry: c64_sys::vic::MemoryPointers::screen en:d634dcc8983ed7d3 -->
Der Abstand des Bildschirms in der Bank: $0000 bis $3C00, ein Vielfaches von $400.

```ignore
assert_eq!(vic::MEMORY.read().screen(), 0x0400);
```

<!-- entry: c64_sys::vic::Mode en:2429f9e660332d97 -->
Wie der VIC den Bildschirm zeichnet: Text oder ein Bild, und mit wie vielen Farben. Für
[`set_mode`].

| | Punkte | Farben |
|---|---|---|
| `Text` | 8 × 8 in jedem Zeichen | eine für jedes Zeichen, ein Hintergrund |
| `MulticolorText` | 4 × 8, doppelt so breit | bis zu vier in jedem Zeichen, drei davon überall gleich |
| `ExtendedColorText` | 8 × 8 | eine für jedes Zeichen, vier Hintergründe, aber nur 64 verschiedene Zeichen |
| `Bitmap` | 320 × 200, jeder für sich | zwei in jedem Feld von 8 × 8 |
| `MulticolorBitmap` | 160 × 200, doppelt so breit | vier in jedem Feld, eine davon überall gleich |

Jeder Modus ist eine Kombination aus drei Bits: [`Control1::EXTENDED_COLOR`],
[`Control1::BITMAP`] und [`Control2::MULTICOLOR`].

```ignore
use c64::vic::Mode;
vic::set_mode(Mode::MulticolorText); // a game's landscape
vic::set_mode(Mode::ExtendedColorText); // a menu with coloured rows
vic::set_mode(Mode::Bitmap); // a drawing with fine lines
vic::set_mode(Mode::MulticolorBitmap); // a colourful title picture
vic::set_mode(Mode::Text); // as at the start
```

<!-- entry: c64_sys::vic::Mode::Bitmap en:cc5220141f83906e -->
Jeder Punkt für sich: 8.000 Bytes Punkte und in jedem Feld von 8 × 8 Punkten zwei Farben
aus dem Bildschirmspeicher: die oberen 4 Bits seines Bytes für `1`-Punkte, die unteren 4 für
`0`-Punkte. Wo die Punkte liegen: `VideoLayout::bitmap` in `c64-mem`.

<!-- entry: c64_sys::vic::Mode::ExtendedColorText en:848d26390330b8b0 -->
Text auf vier verschiedenen Hintergrundfarben: [`BACKGROUND3`] zeigt, wie es geht.

<!-- entry: c64_sys::vic::Mode::MulticolorBitmap en:e5bbe6f4dcd06749 -->
Jeder Punkt für sich, in mehr Farben: Jedes Bitpaar ist ein Punkt. `00` ist
[`BACKGROUND0`], `01` die oberen 4 Bits des Bytes des Feldes im Bildschirmspeicher, `10`
seine unteren 4 Bits, `11` das Farb-RAM des Feldes.

<!-- entry: c64_sys::vic::Mode::MulticolorText en:e64167108532915b -->
Text, dessen Zeichen mehrere Farben haben können. Ein Zeichen wird so gezeichnet, wenn seine
Farbe im Farb-RAM eine Nummer von 8 oder mehr hat; seine eigene Farbe ist dann diese Nummer
minus 8. Die anderen bleiben, wie sie waren, so können beide Arten auf einem Bildschirm stehen.

Jedes Bitpaar ist ein Punkt: `00` [`BACKGROUND0`], `01` [`BACKGROUND1`], `10`
[`BACKGROUND2`], `11` die eigene Farbe des Zeichens.

<!-- entry: c64_sys::vic::Mode::Text en:19b508d8295fd729 -->
Text, wie beim Start: die `1`-Punkte jedes Zeichens in seiner Farbe aus dem Farb-RAM,
die `0`-Punkte in [`BACKGROUND0`].

<!-- entry: c64_sys::vic::Mode::control1 en:9ebd620e1d90f2f0 -->
Die Bits dieses Modus für [`CONTROL1`]: `EXTENDED_COLOR` und `BITMAP`.

```ignore
assert_eq!(vic::Mode::Bitmap.control1(), vic::Control1::BITMAP);
```

<!-- entry: c64_sys::vic::Mode::control2 en:747ddf94ac90700e -->
Das Bit dieses Modus für [`CONTROL2`]: `MULTICOLOR`.

```ignore
assert_eq!(vic::Mode::MulticolorText.control2(), vic::Control2::MULTICOLOR);
```

<!-- entry: c64_sys::vic::NTSC_LINES en:023d8145d670c5b4 -->
Wie viele Zeilen ein Bild auf einem NTSC-C64 (Amerika) hat: Sie zählen von 0 bis 262. Jede
Zeile dauert 65 Takte, ein Bild 17.095. (Die allerersten, mit dem Chip
6567R56A, haben 262 Zeilen zu 64 Takten: 16.768.)

```ignore
let lines = if kernal::is_pal() { vic::PAL_LINES } else { vic::NTSC_LINES };
```

<!-- entry: c64_sys::vic::PAL_LINES en:6922c08293275bd8 -->
Wie viele Zeilen ein Bild auf einem PAL-C64 (Europa) hat, mit dem Rahmen und den Zeilen, die
niemand sieht: Sie zählen von 0 bis 311. Jede Zeile dauert 63 Takte, ein Bild 19.656.

```ignore
// The time between two pictures, as clock cycles: 63 for each line.
const FRAME: u16 = vic::PAL_LINES * 63; // 19,656
```

<!-- entry: c64_sys::vic::RASTER en:9c424104400c1663 -->
Die Rasterzeile, `$D012`, untere 8 Bits. Gelesen ist es die Zeile, die der Strahl gerade zeichnet;
geschrieben setzt es die Zeile des Raster-Interrupts. Bit 8 von beiden steht in [`CONTROL1`]:
[`raster_line`] und [`set_raster_compare`] behandeln alle 9 Bits.

Das untere Byte allein kommt in manchen Bildern zweimal vor: 10 ist Zeile 10 und bei PAL auch
Zeile 266. Unter 56 bei PAL (unter 7 bei NTSC) kann ein Warten auf einen Wert deshalb im
unteren Rahmen enden. [`wait_line`] wartet auf die ganze Zahl.

```ignore
while vic::RASTER.read() != 100 {} // wait until the beam is at line 100
vic::BORDER.write(Color::White);
```

<!-- entry: c64_sys::vic::SPRITE_BACKGROUND_COLLISION en:ab95ab2cbda35f23 -->
Sprites, die den Text oder das Bild berührt haben, `$D01F` (nur lesbar): Bit `n` für Sprite `n`.
Nur Vordergrundpunkte zählen: In den Multicolor-Modi ist auch das Paar `01` Hintergrund.
Der VIC setzt außerdem [`Interrupts::SPRITE_BACKGROUND`].

**Lesen löscht es**: Lesen Sie es einmal pro Bild und merken Sie sich den Wert.

```ignore
let hit = vic::SPRITE_BACKGROUND_COLLISION.read();
if hit.contains(Sprite::S0.bit()) {
    println!("Into the wall!");
}
```

<!-- entry: c64_sys::vic::SPRITE_COLOR en:a6b5ec7583867abe -->
Die eigene Farbe jedes Sprites, `$D027`–`$D02E` (Sprite `n` bei `$D027 + n`): die Farbe seiner
`1`-Punkte oder der Paare `10` bei einem Multicolor-Sprite. [`set_sprite_color`] schreibt sie.

```ignore
// Sprite 0 gets the next of the 16 colours.
vic::SPRITE_COLOR.get(Sprite::S0).modify(|c| Color::from_nibble(c as u8 + 1));
```

<!-- entry: c64_sys::vic::SPRITE_ENABLE en:36eaee0f6567d918 -->
Welche Sprites der VIC zeichnet, `$D015`: Bit `n` schaltet Sprite `n` ein. Lesen liefert, was
geschrieben wurde.

Ein Schreibzugriff ändert alle acht; [`show_sprite`] und [`hide_sprite`] ändern eines und lassen die
anderen, wie sie sind. Ein eingeschaltetes Sprite erscheint, sobald der Strahl das nächste Mal seine
Y-Position erreicht: in diesem Bild oder im nächsten.

```ignore
use c64::vic::Sprites;
vic::SPRITE_ENABLE.write(Sprites::S0 | Sprites::S1); // these two, all others off
```

<!-- entry: c64_sys::vic::SPRITE_EXPAND_X en:77097b9d0a7df612 -->
Sprites doppelt so breit gezeichnet, `$D01D`: Bit `n` für Sprite `n`, 48 Punkte statt 24.
X ist weiterhin sein linker Rand. Lesen liefert, was geschrieben wurde. [`SPRITE_EXPAND_Y`] macht
sie höher.

```ignore
vic::SPRITE_EXPAND_X.write(vic::Sprites::S0 | vic::Sprites::S1);
```

<!-- entry: c64_sys::vic::SPRITE_EXPAND_Y en:b69e61fc220911f7 -->
Sprites doppelt so hoch gezeichnet, `$D017`: Bit `n` für Sprite `n`. Jede seiner 21 Zeilen wird
zweimal gezeichnet, insgesamt 42 Zeilen, aus denselben 63 Bytes; Y ist weiterhin sein oberer Rand.
Lesen liefert, was geschrieben wurde. [`SPRITE_EXPAND_X`] macht sie breiter.

```ignore
// Sprite 0 twice as large, in both directions.
vic::SPRITE_EXPAND_X.modify(|s| s | vic::Sprites::S0);
vic::SPRITE_EXPAND_Y.modify(|s| s | vic::Sprites::S0);
```

<!-- entry: c64_sys::vic::SPRITE_MULTICOLOR en:98d289a4563a9ae9 -->
Multicolor-Sprites, `$D01C`: Bit `n` macht Sprite `n` zu einem Multicolor-Sprite. Seine Punkte
sind doppelt so breit, 12 in einer Zeile, und jeder ist ein Bitpaar:

| Paar | Farbe |
|---|---|
| `00` | keine: Was dahinter ist, scheint durch |
| `01` | [`SPRITE_MULTICOLOR0`], gemeinsam für alle Sprites |
| `10` | die eigene des Sprites ([`SPRITE_COLOR`]) |
| `11` | [`SPRITE_MULTICOLOR1`], gemeinsam für alle Sprites |

Lesen liefert, was geschrieben wurde.

```ignore
vic::SPRITE_MULTICOLOR.modify(|s| s | vic::Sprites::S0);
vic::set_sprite_color(Sprite::S0, Color::Green); // a colour of its own
vic::SPRITE_MULTICOLOR0.write(Color::Black); // and two that all sprites share
vic::SPRITE_MULTICOLOR1.write(Color::White);
```

<!-- entry: c64_sys::vic::SPRITE_MULTICOLOR0 en:7ee62c95ddb41d97 -->
Sprite-Multicolor 0, `$D025`: das Paar `01` jedes Multicolor-Sprites
([`SPRITE_MULTICOLOR`]).

```ignore
vic::SPRITE_MULTICOLOR0.write(Color::Black); // the outlines of all multicolour sprites
```

<!-- entry: c64_sys::vic::SPRITE_MULTICOLOR1 en:0b5c74faa40f681f -->
Sprite-Multicolor 1, `$D026`: das Paar `11` jedes Multicolor-Sprites
([`SPRITE_MULTICOLOR`]).

```ignore
vic::SPRITE_MULTICOLOR1.write(Color::LightRed); // and their faces
```

<!-- entry: c64_sys::vic::SPRITE_PRIORITY en:01ade39f914b10c6 -->
Sprites hinter dem Text oder Bild, `$D01B`: Ist Bit `n` gesetzt, liegt Sprite `n` hinter den Punkten
der Zeichen oder der Bitmap, aber immer noch vor der Hintergrundfarbe. Gelöscht:
vor allem. Zwischen zwei Sprites liegt in jedem Fall das mit der niedrigeren Nummer vorn.
Lesen liefert, was geschrieben wurde.

```ignore
// Sprite 1 walks behind the trees.
vic::SPRITE_PRIORITY.modify(|behind| behind | vic::Sprites::S1);
```

<!-- entry: c64_sys::vic::SPRITE_SPRITE_COLLISION en:c9d032f6cd0ad7d0 -->
Sprites, die ein anderes Sprite berührt haben, `$D01E` (nur lesbar): Bit `n` für Sprite `n`.
Nur Punkte zählen, nicht die leeren Stellen der 24 × 21 (bei einem Multicolor-Sprite jedes Paar
außer `00`). Der VIC setzt außerdem [`Interrupts::SPRITE_SPRITE`].

**Lesen löscht es**: Lesen Sie es einmal pro Bild und merken Sie sich den Wert.

```ignore
let hit = vic::SPRITE_SPRITE_COLLISION.read();
if hit.contains(Sprite::S0.bit()) {
    println!("The player has touched another sprite");
}
```

<!-- entry: c64_sys::vic::SPRITE_X en:f16543be274e446a -->
Die X-Position jedes Sprites, untere 8 Bits: `$D000`, `$D002`, ... `$D00E` (Sprite `n` bei
`$D000 + 2 n`). Lesen liefert, was geschrieben wurde.

X ist die Spalte des linken Randes des Sprites und reicht von 0 bis 511: 24 ist der
linke Rand des Bildschirms. Das neunte Bit steht in [`SPRITE_X_MSB`]. [`set_sprite_x`] und
[`set_sprite_pos`] schreiben beide, [`sprite_x`] liest beide.

```ignore
vic::SPRITE_X.get(Sprite::S0).write(100);
```

<!-- entry: c64_sys::vic::SPRITE_X_MSB en:ec221e5e1b1b65a4 -->
Bit 8 der X-Position jedes Sprites, `$D010`: Bit `n` gehört zu Sprite `n` und ist gesetzt
für X von 256 bis 511. Lesen liefert, was geschrieben wurde. [`set_sprite_x`] hält es richtig.

```ignore
// Sprite 0 to X position 300, which is 256 + 44.
vic::SPRITE_X.get(Sprite::S0).write(44);
vic::SPRITE_X_MSB.modify(|high| high | vic::Sprites::S0);
```

<!-- entry: c64_sys::vic::SPRITE_Y en:aa12b410a5c2c110 -->
Die Y-Position jedes Sprites: `$D001`, `$D003`, ... `$D00F` (Sprite `n` bei `$D001 + 2 n`).
Lesen liefert, was geschrieben wurde.

Das Sprite wird in den Zeilen Y + 1 bis Y + 21 gezeichnet: 50 setzt seinen oberen Rand auf die
erste Zeile des Bildschirms, 229 seinen unteren Rand auf die letzte (normale Größe).
[`set_sprite_pos`] setzt X und Y. Ein neues Y, während der VIC das Sprite zeichnet, verschiebt es
nicht: Der VIC zeichnet es fertig, und das neue Y gilt, sobald der Strahl diese Zeile das nächste
Mal erreicht. So zeigt ein Multiplexer ein Sprite mehrmals in einem Bild.

```ignore
// Sprite 0 falls by one line.
vic::SPRITE_Y.get(Sprite::S0).modify(|y| y.wrapping_add(1));
```

<!-- entry: c64_sys::vic::Sprite en:89a4a293fc9bc90e -->
Eines der 8 Sprites. Jedes hat seine eigene Position, Farbe und Form und ein
Bit in den Registern, die Sprites einschalten, vergrößern und so weiter
([`Sprite::bit`]). Wo sich zwei überlappen, liegt das mit der niedrigeren Nummer vorn.

```ignore
// All eight in a row.
let row = [Sprite::S0, Sprite::S1, Sprite::S2, Sprite::S3, Sprite::S4, Sprite::S5, Sprite::S6, Sprite::S7];
for (i, s) in row.into_iter().enumerate() {
    vic::set_sprite_pos(s, 40 + 32 * i as u16, 100);
    vic::show_sprite(s);
}
```

<!-- entry: c64_sys::vic::Sprite::ALL en:656b768c6a2192ba -->
Alle Sprites, 0 bis 7.

```ignore
for s in Sprite::ALL {
    vic::hide_sprite(s);
}
```

<!-- entry: c64_sys::vic::Sprite::S0 en:667799d41fb5be7c -->
Sprite 0, vor allen anderen. Position `$D000`/`$D001`, Farbe `$D027`, Bit 0.

<!-- entry: c64_sys::vic::Sprite::S1 en:f7bf0c28a2c7e71c -->
Sprite 1. Position `$D002`/`$D003`, Farbe `$D028`, Bit 1.

<!-- entry: c64_sys::vic::Sprite::S2 en:ff22bda76e752e8b -->
Sprite 2. Position `$D004`/`$D005`, Farbe `$D029`, Bit 2.

<!-- entry: c64_sys::vic::Sprite::S3 en:23e8d385c7851f65 -->
Sprite 3. Position `$D006`/`$D007`, Farbe `$D02A`, Bit 3.

<!-- entry: c64_sys::vic::Sprite::S4 en:242457efee081a68 -->
Sprite 4. Position `$D008`/`$D009`, Farbe `$D02B`, Bit 4.

<!-- entry: c64_sys::vic::Sprite::S5 en:95c370a714a18bc5 -->
Sprite 5. Position `$D00A`/`$D00B`, Farbe `$D02C`, Bit 5.

<!-- entry: c64_sys::vic::Sprite::S6 en:fa99e445b891e42c -->
Sprite 6. Position `$D00C`/`$D00D`, Farbe `$D02D`, Bit 6.

<!-- entry: c64_sys::vic::Sprite::S7 en:3501a5ab26ef4227 -->
Sprite 7, hinter allen anderen. Position `$D00E`/`$D00F`, Farbe `$D02E`, Bit 7.

<!-- entry: c64_sys::vic::Sprite::bit en:5e1a22b0f211e93c -->
Das Bit dieses Sprites in den Registern, die ein Bit pro Sprite haben
([`SPRITE_ENABLE`], die Kollisionsregister, ...): `Sprite::S3.bit()` ist
[`Sprites::S3`].

```ignore
let hit = vic::SPRITE_SPRITE_COLLISION.read();
if hit.contains(Sprite::S0.bit()) {
    println!("Crash!");
}
```

<!-- entry: c64_sys::vic::Sprite::new en:bca44ff097090bac -->
Sprite Nummer `n` (0 bis 7). Bei höheren Nummern zählen nur die unteren 3 Bits.

```ignore
assert_eq!(Sprite::new(3), Sprite::S3);
```

<!-- entry: c64_sys::vic::Sprites en:14a2128f251ae6f0 -->
Eine Menge von Sprites: Die Register mit einem Bit pro Sprite benutzen sie.
Kombinieren Sie sie mit `|`.

```ignore
use c64::vic::Sprites;
let team = Sprites::S0 | Sprites::S1 | Sprites::S2;
let enemies = Sprites::S3 | Sprites::S4 | Sprites::S5 | Sprites::S6 | Sprites::S7;

vic::SPRITE_ENABLE.write(team | enemies); // all eight are on
vic::SPRITE_EXPAND_X.write(enemies); // these five are twice as wide
vic::SPRITE_ENABLE.modify(|on| on - Sprites::S7); // one enemy less

let hit = vic::SPRITE_SPRITE_COLLISION.read();
if hit.intersects(team) && hit.intersects(enemies) {
    println!("Ouch!");
}
```

<!-- entry: c64_sys::vic::Sprites::S0 en:7ccbb6739f928a7c -->
Sprite 0 (Bit 0).

<!-- entry: c64_sys::vic::Sprites::S1 en:04140e4fc1db4ac6 -->
Sprite 1 (Bit 1).

<!-- entry: c64_sys::vic::Sprites::S2 en:7cada5bd6695611c -->
Sprite 2 (Bit 2).

<!-- entry: c64_sys::vic::Sprites::S3 en:e5c52e560b8fcd6a -->
Sprite 3 (Bit 3).

<!-- entry: c64_sys::vic::Sprites::S4 en:25c8ff9ee741495c -->
Sprite 4 (Bit 4).

<!-- entry: c64_sys::vic::Sprites::S5 en:281f6a8b00cf2e76 -->
Sprite 5 (Bit 5).

<!-- entry: c64_sys::vic::Sprites::S6 en:c555d91a337b51dc -->
Sprite 6 (Bit 6).

<!-- entry: c64_sys::vic::Sprites::S7 en:0f627412d3ad9a92 -->
Sprite 7 (Bit 7).

<!-- entry: c64_sys::vic::Sprites::all en:93416441e9f2d1a8 -->
Ein Flag-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::vic::Sprites::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der zurückgegebene Wert enthält genau die Bits, die in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Sprites::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`; unbekannte Bits im Ergebnis fallen weg.

<!-- entry: c64_sys::vic::Sprites::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::vic::Sprites::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `difference` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Sprites::empty en:e2ca8a983041a578 -->
Ein Flag-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Sprites::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::vic::Sprites::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::vic::Sprites::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::vic::Sprites::from_name en:a94b2a62ef5c519c -->
Ein Flag-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem
benannten Flag gehört.

<!-- entry: c64_sys::vic::Sprites::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Sprites::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Sprites::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::vic::Sprites::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flag-Wert gesetzt sind.

<!-- entry: c64_sys::vic::Sprites::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::vic::Sprites::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flag-Werte nacheinander.

Jeder gelieferte Flag-Wert entspricht einem definierten, benannten Flag. Alle unbekannten Bits
kommen zusammen als letzter Flag-Wert.

<!-- entry: c64_sys::vic::Sprites::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flag-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur Bits von enthaltenen benannten Flags.
Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, liefert sie nicht.

<!-- entry: c64_sys::vic::Sprites::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichbedeutend mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind: `remove` schneidet bei `other` nichts ab, der Operator `!` dagegen schon.

<!-- entry: c64_sys::vic::Sprites::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::vic::Sprites::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Sprites::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::Sprites::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::vic::acknowledge en:918964177a196fd6 -->
Sagt dem VIC, dass ein Interrupt erledigt ist: schreibt die 1-Bits von `which` nach
[`IRQ_STATUS`], was sie dort löscht. Sonst löst der VIC denselben Interrupt sofort
wieder aus. Nur für eigene Interrupt-Routinen: `c64-irq` erledigt das für Sie.

```ignore
vic::acknowledge(vic::Interrupts::RASTER);
```

<!-- entry: c64_sys::vic::bank en:ad6892b96482be02 -->
Die Bank, die der VIC gerade sieht. Sie steht in CIA 2, Port A (`$DD00`), Bits 0–1, invertiert:
3 dort ist Bank 0.

```ignore
assert_eq!(vic::bank(), vic::Bank::B0); // at the start
```

<!-- entry: c64_sys::vic::hide_sprite en:b30ad4e94b30f30e -->
Schaltet ein Sprite aus: löscht sein Bit in [`SPRITE_ENABLE`] und lässt die anderen, wie sie sind.
Es verschwindet spätestens im nächsten Bild; seine Position, Farbe und Punkte bleiben, wie
sie sind, bereit für [`show_sprite`].

```ignore
vic::hide_sprite(Sprite::S0);
```

<!-- entry: c64_sys::vic::raster_line en:ba8cf62c456388c5 -->
Die Zeile, die der Rasterstrahl gerade zeichnet: 0 bis 311 (PAL) oder 0 bis 262 (NTSC).

Die Nummer hat 9 Bits in zwei Registern ([`CONTROL1`] Bit 7, [`RASTER`]). Diese Funktion liest
Bit 8, das untere Byte und noch einmal Bit 8, und sie liest erneut, wenn sich Bit 8 dazwischen
geändert hat. So kann ein Zeilenwechsel keine falsche Nummer liefern (liest man jedes nur einmal,
kann der Schritt von Zeile 255 auf 256 eine 0 ergeben).

Kompiliertes Rust braucht dafür etwas Zeit: Bis Sie die Nummer benutzen, kann der Strahl
schon eine Zeile weiter sein. [`wait_line`] wartet auf eine Zeile.

```ignore
let line = vic::raster_line();
```

<!-- entry: c64_sys::vic::set_bank en:c221cabbb81ccfe3 -->
Lässt den VIC eine andere Bank sehen. Bildschirm, Zeichen und Sprites müssen schon
dort liegen, sonst sehen Sie, was eben in diesem Speicher steht. `VideoLayout` im
Crate `c64-mem` erledigt das zusammen mit den Adressen innerhalb der Bank.

Die Funktion schreibt die Bits 0–1 von Port A der CIA 2 (`$DD00`, siehe [`bank`]) und macht sie zu
Ausgängen. Der VIC liest ab diesem Moment aus der neuen Bank: Rufen Sie sie nach [`wait_frames`]
auf, sonst ändert sich das Bild mittendrin.

```ignore
vic::set_bank(vic::Bank::B3);
```

Sie darf in einem Interrupt laufen, während `c64::loader` lädt: Die anderen Bits des Ports bleiben,
wie sie sind.

<!-- entry: c64_sys::vic::set_mode en:af0ea41a6f2a2462 -->
Schaltet zwischen Text und Bild um und zwischen wenigen und vielen Farben. Was der Bildschirm
dann zeigt, muss schon im Speicher stehen.

Die Funktion ändert die drei Bits des Modus in [`CONTROL2`] und [`CONTROL1`] und lässt die
anderen, wie sie sind. Der VIC zeichnet ab diesem Moment auf die neue Art.

Rufen Sie sie zwischen zwei Bildern auf, nach [`wait_frames`], sonst sehen Sie einen Moment lang
von jedem die Hälfte. Solange Raster-Interrupts laufen, und in ihren Funktionen, nehmen Sie
stattdessen `irq::set_mode`: Diese hier schreibt Bit 7 von `CONTROL1` so zurück, wie sie es liest
(siehe [`CONTROL1`]).

```ignore
const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
mem::fill(0xE000, 8000, 0b1010_1010); // the dots: thin vertical lines
mem::fill(0xC000, 1000, 0x16); // the colours: white on blue
vic::wait_frames(1);
PICTURE.apply();
vic::set_mode(vic::Mode::Bitmap);
```

<!-- entry: c64_sys::vic::set_raster_compare en:94ede2761114f0ff -->
Setzt die Zeile, in der der VIC seinen Raster-Interrupt auslöst: Bit 8 nach [`CONTROL1`],
das untere Byte nach [`RASTER`]. Das Crate `c64-irq` erledigt das für Sie, mit einer Tabelle aus
Zeilen und Funktionen.

Von da an setzt der VIC [`Interrupts::RASTER`] in [`IRQ_STATUS`], jedes Mal wenn der Strahl
diese Zeile erreicht, auch wenn der Interrupt in [`IRQ_ENABLE`] nicht eingeschaltet ist. Eine Zeile,
die es nicht gibt (312 oder mehr bei PAL, 263 oder mehr bei NTSC), kommt nie.

```ignore
vic::set_raster_compare(300); // in the lower border (PAL)
```

<!-- entry: c64_sys::vic::set_scroll_x en:cc7c515e0eacc5bb -->
Verschiebt den ganzen Bildschirm um 0 bis 7 Punkte nach rechts (0 ist die normale Lage). Bei
höheren Zahlen zählen nur die unteren 3 Bits.

Die Funktion ändert die Bits 0–2 von [`CONTROL2`] und lässt die anderen, wie sie sind. Mit 38 Spalten
([`Control2::COLS40`] gelöscht) verdeckt der Rahmen die Spalte, die hereinkommt.

```ignore
vic::set_scroll_x(4);
```

<!-- entry: c64_sys::vic::set_scroll_y en:a96f23755b12cdce -->
Verschiebt den ganzen Bildschirm um 0 bis 7 Punkte nach unten (3 ist die normale Lage). Bei
höheren Zahlen zählen nur die unteren 3 Bits.

Weiches Scrollen über längere Strecken: Gehen Sie 0 bis 7 durch, verschieben Sie dann den Text
selbst um eine Zeile und beginnen Sie wieder bei 0. Mit 24 Zeilen ([`Control1::ROWS25`]
gelöscht) verdeckt der Rahmen die Zeile, die hereinkommt.

Die Funktion ändert die Bits 0–2 von [`CONTROL1`], lässt die Bits 3–6, wie sie sind, und schreibt
Bit 7 als 0. Also nicht, solange Raster-Interrupts laufen: Bit 7 ist Bit 8 ihrer Zeile. Nehmen Sie
dann `c64_irq::modify_control1`.

```ignore
vic::set_scroll_y(3);
```

<!-- entry: c64_sys::vic::set_sprite_color en:cce3aba1dbae41fc -->
Setzt die eigene Farbe eines Sprites: ein Schreibzugriff auf sein Register in [`SPRITE_COLOR`]. Sie
färbt die `1`-Punkte des Sprites oder die Paare `10` eines Multicolor-Sprites ([`SPRITE_MULTICOLOR`]).

```ignore
vic::set_sprite_color(Sprite::S0, Color::Yellow);
```

<!-- entry: c64_sys::vic::set_sprite_pos en:4472c756e1e1ee33 -->
Bewegt ein Sprite: `x` ist die Spalte seines linken Randes, `y` die Zeile seines oberen
Randes.

Die Ecken des Bildschirms, für ein Sprite normaler Größe: oben links (24, 50), oben
rechts (320, 50), unten links (24, 229), unten rechts (320, 229). Außerhalb davon
verdeckt der Rahmen einen Teil des Sprites: So fliegen Sprites von der Seite herein.

Die Funktion schreibt [`SPRITE_X`], [`SPRITE_X_MSB`] ([`set_sprite_x`]) und dann [`SPRITE_Y`].
Bewegen Sie Sprites gleich nach [`wait_frames`], während der Strahl unterhalb des Bildschirms ist,
dann bewegt sich jedes in einem Stück.

```ignore
vic::set_sprite_pos(Sprite::S0, 24, 50); // top left corner
```

<!-- entry: c64_sys::vic::set_sprite_x en:dc9664e93b0b3ccb -->
Setzt die X-Position eines Sprites, die Spalte seines linken Randes.

24 ist der linke Rand des Bildschirms, 320 die letzte Position, an der ein ganzes Sprite
hineinpasst. Unter 24 und über 320 verdeckt der Rahmen einen Teil davon, ab 344 das ganze
Sprite. Bei Zahlen über 511 zählen nur die unteren 9 Bits.

Die Funktion schreibt das untere Byte nach [`SPRITE_X`] und ändert das Bit des Sprites in
[`SPRITE_X_MSB`], das sie vorher liest (siehe [`RW::modify`](crate::reg::RW::modify)).
Der VIC benutzt das neue X für die Zeilen, die er ab dann zeichnet. [`set_sprite_pos`] setzt
auch Y.

```ignore
vic::set_sprite_x(Sprite::S0, 300);
```

<!-- entry: c64_sys::vic::show_sprite en:f0388b8d0b566365 -->
Schaltet ein Sprite ein: setzt sein Bit in [`SPRITE_ENABLE`] und lässt die anderen, wie sie sind.
Es erscheint, sobald der Strahl das nächste Mal seine Y-Position erreicht, in diesem Bild oder im
nächsten.

Setzen Sie vorher seine Punkte, Farbe und Position, sonst blitzt es kurz woanders auf. Acht
Sprites sind alles, was der VIC hat; `c64::fx::Multiplexer` zeigt mehr.

```ignore
vic::show_sprite(Sprite::S0);
```

<!-- entry: c64_sys::vic::sprite_x en:7b3e8c57fea851a9 -->
Die X-Position eines Sprites (0 bis 511), aus [`SPRITE_X`] und seinem Bit in [`SPRITE_X_MSB`].

```ignore
let x = vic::sprite_x(Sprite::S0);
```

<!-- entry: c64_sys::vic::wait_frames en:afc18f618601fecf -->
Wartet, bis der VIC den Bildschirm `n`-mal mehr gezeichnet hat, 50-mal pro Sekunde
(PAL) oder 60-mal (NTSC): `wait_frames(50)` wartet auf einem PAL-C64 eine Sekunde.

Die Funktion kehrt zurück, wenn der Rasterstrahl knapp unterhalb des Bildschirms ist. Was Sie
gleich danach ändern, erscheint im nächsten Bild auf einmal, ohne Flackern. Setzen Sie
`wait_frames(1)` in die Hauptschleife eines Spiels, dann läuft es überall gleich schnell.

Sie wartet `n`-mal auf Zeile 251 ([`wait_line`]), das erste Warten endet also bei der nächsten
Zeile 251, und die kann sehr bald kommen: `wait_frames(1)` dauert zwischen nichts und einem
Bild, `wait_frames(0)` kehrt sofort zurück. Ein Bild sind 19.656 Takte bei PAL,
17.095 bei NTSC. Interrupts laufen weiter, während sie wartet.

```ignore
loop {
    vic::wait_frames(1);
    let x = vic::sprite_x(Sprite::S0);
    vic::set_sprite_x(Sprite::S0, if x < 320 { x + 1 } else { 24 });
}
```

<!-- entry: c64_sys::vic::wait_line en:2350022f2ff3af26 -->
Wartet, bis der Rasterstrahl `line` erreicht; gibt die Zeile zurück, die sie gesehen hat.

Sie kehrt bis zu 2 Zeilen zu spät zurück, denn kompiliertes Rust schaut etwa alle 100
Takte nach, und eine Zeile dauert 63 (gemessen im Test `sys_vic`). Das reicht, um einmal pro
Bild zu warten (wie [`wait_frames`] es tut). Um etwas in einer genauen Zeile zu ändern,
nehmen Sie das Crate `c64-irq`.

Ist der Strahl schon an `line` vorbei, wartet sie auf das nächste Bild: bis zu einem ganzen
Bild. Eine Zeile, die es nicht gibt, kommt nie: `line` muss unter 262 liegen, damit es auf
jedem C64 funktioniert, auf einem PAL-C64 unter 312. Interrupts laufen weiter, während sie wartet.

```ignore
vic::wait_line(251); // just below the screen
```
