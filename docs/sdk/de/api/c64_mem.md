<!-- c64_mem: deutsch -->
<!-- entry: c64_mem en:563bb8bb10f5a102 -->
Speicher auf dem C64: wie viel es gibt, wie Sie mehr bekommen und wohin die Daten
des Bildes kommen.

Die Seite „Speicher“ im Leitfaden erzählt die ganze Geschichte; diese Seite ist das
Nachschlagewerk.

# Wie viel Speicher habe ich? {#how-much-memory-do-i-have}

Ihr Programm, seine Variablen und sein Stack teilen sich 50 KB, `$0801` bis `$CFFF`.
Für ein erstes Programm ist das reichlich, und Sie brauchen nichts aus diesem Crate.
Fragen Sie mit [`free_low`] nach, oder geben Sie mit [`report`] die ganze
Speicherkarte aus:

```ignore
println!("{} bytes free", mem::free_low());
mem::report(mem::current(), &mut screen::Screen).unwrap();
```

# Große Tabellen und Puffer {#big-tables-and-buffers}

Lokale Variablen liegen auf dem **Stack**, und dort ist der Platz knapp: Ein Array von
mehr als ein paar hundert Bytes gehört nicht dorthin. [`claim`] gibt Ihnen stattdessen
ein Stück des freien Speichers:

```ignore
let level: &mut [u8] = mem::claim(2000).into_slice(0); // 2000 bytes, all 0
level[0] = 1;
```

- [`Arena`]: viele kleine Dinge, die alle zusammen weggeworfen werden, zum Beispiel
  alles, was zu einem Level eines Spiels gehört;
- [`Heap`]: wenn Sie Rusts `Vec`, `Box` und `String` möchten;
- [`zero_page!`]: ein paar Variablen im schnellsten Speicher, den der C64 hat.

# Speicher verschieben {#moving-memory}

- [`copy`] und [`fill`] arbeiten mit Adressen: dem Bildschirm, den Farben, einer Bitmap;
- [`rotate_left`] und [`rotate_right`] drehen eine Reihe von Bytes im Kreis;
- [`copy_fast`] und [`rotate_left_fast`] sind für die Momente, in denen jeder Takt zählt;
- [`ram_copy_in`] und [`ram_copy_out`] erreichen auch den Speicher unter den Chips und
  unter dem KERNAL.

Für Ihre eigenen Arrays nehmen Sie, was Rust hat: `copy_from_slice`, `copy_within` und
`fill` sind genauso schnell.

# Bilder, Zeichen, Sprites {#pictures-characters-sprites}

Der VIC, der Chip, der das Bild zeichnet, sieht immer nur 16 KB auf einmal und will
alles an „runden“ Adressen. [`VideoLayout`] kennt die Regeln: Eine falsche Adresse ist
ein Fehler beim Bauen des Programms, kein Durcheinander auf dem Bildschirm. Das
Beispiel `own_characters` ist ein vollständiges Programm:

```ignore
// Characters of your own: '#' becomes a heart and '$' a little rocket.
#![no_std]
#![no_main]

use c64::mem::CharSet;
use c64::prelude::*;

// No KERNAL: the 8 KB at 0xE000 are free for the screen and the characters.
mem::prepare!(mem::Config::Io);
c64::main!(start);

// The compiler checks that the VIC can see these addresses.
const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);

// A character has 8 rows of 8 dots. The compiler makes 8 bytes of them.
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
static ROCKET: [u8; 8] = shape::character([
    "...##...",
    "..####..",
    "..#..#..",
    "..####..",
    "..####..",
    ".######.",
    "##.##.##",
    "..#..#..",
]);

fn start() {
    // Begin with the built-in characters, then replace two of them.
    mem::copy_char_rom(CharSet::LowerUpper, GAME.chars());
    mem::ram_copy_in(GAME.chars() + 8 * b'#' as u16, &HEART);
    mem::ram_copy_in(GAME.chars() + 8 * b'$' as u16, &ROCKET);
    GAME.apply();

    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::LightRed);
    screen::clear();
    print!("\n    I # my C64\n\n");

    screen::set_text_color(Color::Yellow);
    for row in 0..4 {
        screen::move_to(8 + row * 3, 6 + row * 2);
        print!("$    $    $");
    }

    // This program has no KERNAL and its own screen, so it doesn't end.
    loop {}
}
```

# 8 KB mehr: ohne den KERNAL {#8-kb-more-without-the-kernal}

Der **KERNAL** ist das eingebaute Betriebssystem des C64, 8 KB ROM bei `$E000`. Er liest
die Tastatur und spricht mit dem Diskettenlaufwerk. Darunter liegt RAM. Ein Spiel, das
den Joystick selbst liest, kommt ohne den KERNAL aus:

```ignore
mem::prepare!(mem::Config::Io); // outside of any function
```

Von da an gehört `$E000`–`$FFF9` Ihnen ([`claim_under_kernal`]). Was Sie aufgeben:
Tastatur, Diskette und die Uhr des KERNAL. Wenn Ihr Programm endet, ist alles wie
vorher. (Mit dem Crate `c64-kernal` können Sie beides haben: Es holt den KERNAL für die
Dauer eines Aufrufs zurück.)

Wird Ihr Programm selbst zu groß, legen Sie einen Teil davon dorthin. [`under_kernal!`]
erledigt das, für Funktionen und Tabellen. Das Beispiel `title_under_kernal` ist ein
vollständiges Programm:

```ignore
// A title picture that takes no room from the program: it lies under the KERNAL.
#![no_std]
#![no_main]

use c64::prelude::*;

// No KERNAL: there are 8 KB of memory under it.
mem::prepare!(mem::Config::Io);
c64::main!(start);

mem::under_kernal! {
    // Seven rows with 40 characters each. The b makes bytes of the text.
    static TITLE: [[u8; 40]; 7] = [
        *b"####    ###    ####  #   #  #####  #####",
        *b"#   #  #   #  #      #  #   #        #  ",
        *b"#   #  #   #  #      # #    #        #  ",
        *b"####   #   #  #      ##     ####     #  ",
        *b"# #    #   #  #      # #    #        #  ",
        *b"#  #   #   #  #      #  #   #        #  ",
        *b"#   #   ###    ####  #   #  #####    #  ",
    ];
    static COLORS: [Color; 7] = [
        Color::Red, Color::Orange, Color::Yellow, Color::White,
        Color::Yellow, Color::Orange, Color::Red,
    ];

    // This function lies there, too.
    fn draw_title() {
        for (row, text) in TITLE.iter().enumerate() {
            screen::set_text_color(COLORS[row]);
            for (column, c) in text.iter().enumerate() {
                if *c == b'#' {
                    screen::move_to(column as u8, 3 + row as u8);
                    print!("*");
                }
            }
        }
    }
}

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();
    draw_title();

    screen::set_text_color(Color::LightBlue);
    screen::move_to(1, 13);
    println!("The title is at ${:04X}", &raw const TITLE as usize);
    println!(" and the program ends at ${:04X}.", mem::program_end());
    println!("\n {} bytes are free, and", mem::free_low());
    println!(" {} more under the KERNAL.", mem::claim_under_kernal().region().len);

    // The title should stay on the screen.
    loop {}
}
```

# Für Experten {#for-experts}

Der Prozessor sieht bei `$A000`, `$D000` und `$E000` entweder RAM, ROM oder die Chips;
die Bits 0 bis 2 der Adresse `$01` entscheiden ([`Config`] hat alle sieben
Kombinationen).

- [`with`] schaltet für die Dauer eines Funktionsaufrufs um, mit gesperrten IRQs:

```ignore
// The RAM under the chips, 4 KB more:
let b = mem::with(mem::Config::AllRam, || unsafe { core::ptr::read_volatile(0xD000 as *const u8) });
```

- [`prepare!`](macro@prepare) schaltet für das ganze Programm um, vor `main`.
  Ohne den KERNAL schaltet es die Interrupts von CIA 1 ab und richtet die IRQ- und
  NMI-Vektoren des Prozessors (RAM bei $FFFA–$FFFF, reserviert) auf kleine Handler,
  die quittieren und zurückkehren. Eigene Interrupts gibt es mit `c64-irq`.
- Ein Programm, das mit diesem SDK gemacht ist, startet in [`Config::IoKernal`]:
  BASIC ist schon ausgeblendet.
- Was ein Programm nicht benutzt, wird nicht hineingelinkt.

<!-- entry: c64_mem::Area en:453a6a6678befcde -->
Was der Prozessor in einem der umschaltbaren Bereiche sieht: `$A000`–`$BFFF`,
`$D000`–`$DFFF` und `$E000`–`$FFFF`. Unter jedem ROM und unter den Chips liegt
ebenfalls RAM; welches von beiden der Prozessor liest, hängt von der [`Config`] ab.
Die Antwort von [`Config::a000`], [`Config::d000`] und [`Config::e000`].

```ignore
use c64::mem::Area;
fn name(area: Area) -> &'static str {
    match area {
        Area::Ram => "memory",
        Area::BasicRom => "BASIC",
        Area::KernalRom => "the KERNAL",
        Area::Io => "the chips",
        Area::CharRom => "the characters",
    }
}
let now = mem::current();
println!("$A000: {}", name(now.a000()));
println!("$D000: {}", name(now.d000()));
println!("$E000: {}", name(now.e000()));
```

<!-- entry: c64_mem::Area::BasicRom en:31c1750577d4ca8c -->
Der BASIC-Interpreter, 8 KB ROM bei `$A000`.

<!-- entry: c64_mem::Area::CharRom en:617b66d37b721491 -->
Die Formen der eingebauten Zeichen, 4 KB ROM bei `$D000`.

<!-- entry: c64_mem::Area::Io en:1c7604aa0c46b0c9 -->
Die Register der Chips bei `$D000`–`$DFFF`: VIC, SID, die beiden CIAs und das Farb-RAM.

<!-- entry: c64_mem::Area::KernalRom en:46723bc33b050183 -->
Der KERNAL, das eingebaute Betriebssystem des C64, 8 KB ROM bei `$E000`.

<!-- entry: c64_mem::Area::Ram en:f204e8cf1f98aff4 -->
Speicher: RAM, das das Programm lesen und schreiben kann.

<!-- entry: c64_mem::Arena en:c975c103f090c1ee -->
Speicher für viele Dinge, die alle zusammen weggeworfen werden, zum Beispiel alles, was
zu einem Level eines Spiels gehört.

```ignore
#[derive(Clone, Copy)]
struct Enemy { x: u16, y: u8 }

let mut arena = mem::Arena::new(mem::claim(1000));
for level in 1..=3 {
    let enemies = arena.alloc_slice(level * 4, Enemy { x: 0, y: 100 });
    enemies[0].x = 160;
    // ... play the level ...
    arena.reset(); // everything is free again
}
```

Rust stellt sicher, dass nichts von vor dem [`reset`](Arena::reset) danach noch benutzt
wird. Schneller geht es nicht: Speicher zu holen schiebt nur einen Zeiger nach oben (ein
„Bump Allocator“), über die einzelnen Stücke wird nichts gemerkt. Für Werte darin wird
`drop` nicht aufgerufen.

Die Arena selbst ist 6 Bytes groß (wo sie beginnt, wo sie endet und wie weit sie belegt
ist); ihr Speicher ist der [`Block`], den Sie ihr geben. Für `Vec`, `Box` und `String`,
die einzelne Stücke zurückgeben, nehmen Sie einen [`Heap`](crate::Heap).

<!-- entry: c64_mem::Arena::alloc en:d1b36ff38d6708bf -->
Legt einen Wert in die Arena und gibt ihn Ihnen zur Benutzung zurück: `size_of::<T>()`
Bytes der Arena, an der nächsten Stelle, die zur Ausrichtung von `T` passt. Er bleibt
bis zum [`reset`](Arena::reset).

Bricht ab, wenn die Arena voll ist; [`try_alloc`](Arena::try_alloc) gibt stattdessen
`None` zurück.

```ignore
let arena = mem::Arena::new(mem::claim(100));
let score: &mut u16 = arena.alloc(0);
*score += 10;
```

<!-- entry: c64_mem::Arena::alloc_aligned en:b8a01ef15f29d0b8 -->
`len` Bytes, alle 0, an einer Adresse, die ein Vielfaches von `align` ist. Der VIC
braucht das: Sprites bei einem Vielfachen von 64, Bildschirme 1.024, Zeichensätze
2.048, Bitmaps 8.192. (Er muss diesen Teil des Speichers außerdem sehen:
[`VideoLayout`](crate::VideoLayout).)

Die Bytes, die dafür übersprungen werden, sind bis zum nächsten Reset verloren: Legen
Sie die ausgerichteten Dinge zuerst an. Das Füllen mit 0 kostet 9 bis 11 Takte pro Byte.

Bricht ab, wenn die Arena voll ist oder wenn `align` nicht 1, 2, 4, 8, ... ist.

```ignore
let arena = mem::Arena::new(mem::claim(1000));
let sprite = arena.alloc_aligned(63, 64);
```

<!-- entry: c64_mem::Arena::alloc_slice en:9ecaca6494ac807e -->
Ein Array aus `n` Werten, anfangs alle gleich `v`: `n * size_of::<T>()` Bytes der
Arena. Jeder Wert wird in einer Schleife geschrieben.

Bricht ab, wenn die Arena voll ist; [`try_alloc_slice`](Arena::try_alloc_slice) gibt
stattdessen `None` zurück.

```ignore
let arena = mem::Arena::new(mem::claim(1000));
let row: &mut [u8] = arena.alloc_slice(40, b' ');
```

<!-- entry: c64_mem::Arena::new en:10f2c18796c8c43d -->
Eine leere Arena in `block`: Der ganze Block ist frei.

Bricht ab, wenn der Block bis zur letzten Adresse, `$FFFF`, reicht. Blöcke von
[`claim`] und [`claim_under_kernal`] tun das nie; nur einer von [`Block::from_region`]
kann es.

```ignore
let arena = mem::Arena::new(mem::claim(1024));
```

<!-- entry: c64_mem::Arena::remaining en:c55453394dae13b3 -->
Die übrigen Bytes. Ein Stück dieser Größe passt, wenn es keine Ausrichtung braucht; ein
[`alloc_aligned`](Arena::alloc_aligned) muss vielleicht erst einige überspringen.

```ignore
let arena = mem::Arena::new(mem::claim(100));
assert_eq!(arena.remaining(), 100);
```

<!-- entry: c64_mem::Arena::reset en:ad1d5b59cabdae3d -->
Gibt alles auf einmal frei: Das nächste Stück beginnt wieder am Anfang des Blocks. Der
Compiler lehnt den Aufruf ab, solange später noch etwas aus der Arena benutzt wird.
Nichts wird gelöscht, `drop` wird nicht aufgerufen, und es dauert immer dieselben
wenigen Takte, egal wie viel darin war.

```ignore
let mut arena = mem::Arena::new(mem::claim(100));
arena.alloc(42u8);
arena.reset();
assert_eq!(arena.remaining(), 100);
```

<!-- entry: c64_mem::Arena::try_alloc en:fe73a054d1824434 -->
Wie [`alloc`](Arena::alloc), gibt aber `None` zurück, wenn die Arena voll ist; die
Arena ist dann wie vorher.

```ignore
let arena = mem::Arena::new(mem::claim(3)); // room for one u16, and a byte
assert!(arena.try_alloc(1u16).is_some());
assert!(arena.try_alloc(2u16).is_none());
```

<!-- entry: c64_mem::Arena::try_alloc_aligned en:7b95386c2f7d697f -->
Wie [`alloc_aligned`](Arena::alloc_aligned), gibt aber `None` zurück, wenn die Arena
voll ist; die Arena ist dann wie vorher.

Bricht ab, wenn `align` nicht 1, 2, 4, 8, ... ist: Das ist ein Fehler im Programm, kein
Mangel an Speicher.

```ignore
let arena = mem::Arena::new(mem::claim(1000));
assert!(arena.try_alloc_aligned(2048, 2048).is_none());
```

<!-- entry: c64_mem::Arena::try_alloc_slice en:673c2afb6870e3ef -->
Wie [`alloc_slice`](Arena::alloc_slice), gibt aber `None` zurück, wenn die Arena voll
ist; die Arena ist dann wie vorher.

```ignore
let arena = mem::Arena::new(mem::claim(1000));
assert!(arena.try_alloc_slice(2000, 0u8).is_none());
```

<!-- entry: c64_mem::Arena::used en:4b8ac6608d1499af -->
Die bisher belegten Bytes, einschließlich derer, die
[`alloc_aligned`](Arena::alloc_aligned) übersprungen hat. `used() + remaining()` ist die
Größe des Blocks.

```ignore
let arena = mem::Arena::new(mem::claim(100));
assert_eq!(arena.used(), 0);
arena.alloc_slice(10, 0u8);
assert_eq!(arena.used(), 10);
```

<!-- entry: c64_mem::Block en:554485b2b4392b8e -->
Ein Stück Speicher, das Ihnen allein gehört, von [`claim`] oder
[`claim_under_kernal`]. Machen Sie daraus Bytes ([`into_slice`](Block::into_slice)),
eine [`Arena`] oder einen [`Heap`](crate::Heap).

Ein Block lässt sich weder kopieren noch klonen: Wer ihn hat, besitzt den Speicher, und
wer ihn in eines davon verwandelt, verbraucht ihn. Nichts gibt einen Block zurück; er
bleibt Ihrer, bis das Programm endet.

```ignore
let level = mem::claim(1000).into_slice(0); // bytes
let things = mem::Arena::new(mem::claim(500)); // room for things of all kinds
let score = things.alloc(0u16);
*score += level.len() as u16;
```

<!-- entry: c64_mem::Block::from_region en:09ce1f133858a3ff -->
Ein Block an einer Adresse Ihrer Wahl.

# Sicherheit {#safety}
Der Bereich muss RAM sein, das die CPU in der Konfiguration des Programms sieht,
solange der Block benutzt wird. Er muss innerhalb der 64 KB liegen, nicht bei Adresse 0,
und darf von nichts anderem benutzt werden (Programm, Stacks, Bildschirm, andere Blöcke).

```ignore
// The tape buffer: 192 bytes nobody uses while there is no tape.
let block = unsafe { mem::Block::from_region(mem::Region { start: 0x033C, len: 192 }) };
```

<!-- entry: c64_mem::Block::into_slice en:ddc0766055f13106 -->
Der Block als Bytes, alle zuerst auf `fill` gesetzt (9 bis 11 Takte pro Byte). Der Slice
lebt so lange wie das Programm, `'static`.

```ignore
let table: &'static mut [u8] = mem::claim(256).into_slice(0);
table[17] = 42;
```

<!-- entry: c64_mem::Block::region en:bfbbd5d0481e45a6 -->
Wo der Block liegt.

```ignore
let block = mem::claim(256);
println!("at ${:04X}", block.region().start);
```

<!-- entry: c64_mem::CharSet en:2a08012ea8c12684 -->
Die beiden eingebauten Zeichensätze des C64, für [`copy_char_rom`]. Jeder Wert ist die
Adresse, an der der Prozessor diesen Satz im Zeichen-ROM findet ($D000 und $D800, mit
[`Config::Char`]); der VIC sieht dieselben Formen bei $1000 und $1800 (und bei $9000,
$9800).

```ignore
use c64::mem::CharSet;
// Both sets, one after the other, at $3000 and $3800.
mem::copy_char_rom(CharSet::UpperGraphics, 0x3000);
mem::copy_char_rom(CharSet::LowerUpper, 0x3800);
VideoLayout::text(0x0400, 0x3000).apply();
```

<!-- entry: c64_mem::CharSet::LowerUpper en:76e1e530f8108d8a -->
Kleinbuchstaben und Großbuchstaben: Damit startet ein Programm, das mit diesem SDK
gemacht ist.

<!-- entry: c64_mem::CharSet::UpperGraphics en:3c885f9eeb8388aa -->
Großbuchstaben und Grafikzeichen: Das sehen Sie, wenn Sie einen C64 einschalten.

<!-- entry: c64_mem::Config en:49e4a6ef3c92b02e -->
Was der Prozessor bei `$A000`, `$D000` und `$E000` sieht.

Zwei davon sind für die meisten Programme wichtig: [`IoKernal`](Config::IoKernal), mit
der jedes Programm startet, und [`Io`](Config::Io), ohne den KERNAL und mit 8 KB mehr
Speicher.

Schreiben erreicht immer das RAM, auch unter einem ROM; nur die Chips fangen
Schreibzugriffe ab, dort, wo sie sichtbar sind. (Die Werte sind die Bits 0 bis 2 der
Adresse `$01`: LORAM, HIRAM, CHAREN.)

Fragen Sie mit [`current`] nach; schalten Sie mit [`with`] für einen Funktionsaufruf um,
mit [`prepare!`](macro@prepare) für das ganze Programm.

```ignore
use c64::mem::Config;
let what_for = match mem::current() {
    Config::IoKernal => "a program of this SDK: keyboard, disk and the chips",
    Config::Io => "games and demos: more memory, no KERNAL",
    Config::BasicIoKernal => "BASIC programs",
    Config::AllRam => "reaching the memory under the chips",
    Config::Char => "looking at the shapes of the characters",
    Config::CharKernal | Config::BasicCharKernal => "nothing: take Char",
};
println!("{what_for}");
```

<!-- entry: c64_mem::Config::ALL en:af3a37b9966228f3 -->
Alle sieben Konfigurationen ($30 verhält sich wie $34 und wird als AllRam gelesen).

```ignore
for c in mem::Config::ALL {
    println!("{}: {} bytes free", c.bits(), mem::free_ram(c));
}
```

<!-- entry: c64_mem::Config::AllRam en:f30e7806ae8c80ad -->
$34: überall RAM, kein I/O (kein Zugriff auf VIC, SID, CIA, Farb-RAM).

<!-- entry: c64_mem::Config::BasicCharKernal en:8c267d216271399a -->
$33: BASIC-ROM, Zeichen-ROM bei $D000, KERNAL-ROM.

<!-- entry: c64_mem::Config::BasicIoKernal en:a1533b443a758883 -->
$37, der Zustand des C64 nach dem Einschalten: BASIC-ROM, I/O, KERNAL-ROM.

<!-- entry: c64_mem::Config::Char en:7b0fefe1f32eb7ff -->
$31: RAM bei $A000 und $E000, Zeichen-ROM bei $D000.

<!-- entry: c64_mem::Config::CharKernal en:6b204cc1b1eeae49 -->
$32: RAM bei $A000, Zeichen-ROM bei $D000, KERNAL-ROM. Ein NMI führt hier den Handler
des KERNAL aus, der CIA 2 ohne I/O nicht quittieren kann: Nehmen Sie lieber
[`Config::Char`], um das Zeichen-ROM zu lesen.

<!-- entry: c64_mem::Config::Io en:156cf2eb792c066b -->
$35: RAM bei $A000–$BFFF und $E000–$FFFF, I/O. Die übliche Wahl für Spiele und Demos:
8 KB mehr als beim Start, kein KERNAL.

<!-- entry: c64_mem::Config::IoKernal en:6bb0e2d92bb1a810 -->
$36, der Startzustand von c64-rs: RAM bei $A000–$BFFF, I/O, KERNAL.

<!-- entry: c64_mem::Config::a000 en:77234108662d62a9 -->
Was die CPU bei $A000–$BFFF sieht.

```ignore
assert_eq!(mem::Config::IoKernal.a000(), mem::Area::Ram);
```

<!-- entry: c64_mem::Config::bits en:1f2d8ecafa7c3a9f -->
Die Bits 0 bis 2 von `$01` für diese Konfiguration.

```ignore
assert_eq!(mem::Config::Io.bits(), 5);
```

<!-- entry: c64_mem::Config::d000 en:253f019a707a09ec -->
Was die CPU bei $D000–$DFFF sieht.

```ignore
assert_eq!(mem::Config::Io.d000(), mem::Area::Io);
```

<!-- entry: c64_mem::Config::e000 en:1615f595ba7b14a2 -->
Was die CPU bei $E000–$FFFF sieht.

```ignore
assert_eq!(mem::Config::Io.e000(), mem::Area::Ram);
```

<!-- entry: c64_mem::Config::from_bits en:dcfb5dd41b615c4d -->
Die Konfiguration zu den Bits 0 bis 2 von `$01` (höhere Bits werden ignoriert).

```ignore
assert_eq!(mem::Config::from_bits(0x35), mem::Config::Io);
```

<!-- entry: c64_mem::Config::high_ram en:5d46241dbfc7000b -->
Bytes RAM, die die CPU in dieser Konfiguration bei $A000–$FFFF lesen kann
(in der Startkonfiguration: 8.192, bei $A000).

```ignore
assert_eq!(mem::Config::Io.high_ram(), 16384);
```

<!-- entry: c64_mem::Heap en:1cf70b8e732824fe -->
Speicher für Rusts `Vec`, `Box` und `String`.

Melden Sie ihn als Allocator des Programms an und geben Sie ihm beim Start Speicher:

```ignore
#![no_std]
#![no_main]
extern crate alloc;

use alloc::vec::Vec;
use c64::prelude::*;

#[global_allocator]
static HEAP: mem::Heap = mem::Heap::new();

c64::main!(start);

fn start() {
    HEAP.init(mem::claim(4096)); // before the first Vec
    let mut squares = Vec::new();
    for n in 1..=10u16 {
        squares.push(n * n);
    }
    println!("{:?}", squares);
}
```

Brauchen Sie ihn? Auf einem C64 sind Arrays fester Größe oder eine
[`Arena`](crate::Arena) meist besser: Ein Heap von ein paar KB zerfällt leicht in viele
kleine Lücken ohne eine große, und er ist langsamer. Ist kein Platz mehr, stoppt das
Programm mit Rusts Meldung "memory allocation of ... bytes failed".

Für Experten: First Fit, eine nach Adressen sortierte Liste der Lücken; benachbarte
Lücken werden beim Freigeben zusammengelegt. Kein Header pro Allokation; Größen werden
auf 4 Bytes aufgerundet. Nicht für Interrupt-Handler.

<!-- entry: c64_mem::Heap::allocated en:57aefe0b6b833b12 -->
Belegte Bytes: die Größe von allem, was in Gebrauch ist, jeweils auf ein Vielfaches von 4
aufgerundet. Wieder 0, sobald jeder `Vec` und jede `Box` weg ist. Zusammen mit
[`free`](Heap::free) ergibt es die Größe, die der Heap in [`init`](Heap::init) bekommen
hat.

```ignore
static HEAP: mem::Heap = mem::Heap::new();
assert_eq!(HEAP.allocated(), 0);
```

<!-- entry: c64_mem::Heap::free en:15adb67ec38f7b7f -->
Freie Bytes, in allen Lücken zusammen. Ein Stück dieser Größe passt vielleicht trotzdem
nicht: [`largest`](Heap::largest) nennt das größte. Dafür geht es die Liste der Lücken
durch.

```ignore
static HEAP: mem::Heap = mem::Heap::new();
println!("{} bytes free", HEAP.free());
```

<!-- entry: c64_mem::Heap::init en:f0dda1e14d1b9c9a -->
Gibt dem Heap seinen Speicher: einmal, vor dem ersten `Vec` oder `Box`. Der Block wird
eine große Lücke; ein paar Bytes an seinen Enden können wegfallen, weil der Heap in
Schritten von 4 Bytes arbeitet, ab einer Adresse, die ein Vielfaches von 4 ist.

Bricht ab, wenn er schon Speicher hat oder wenn der Block zu klein ist: Er braucht
4 Bytes unterhalb von `$FFFC`, die bei einem Vielfachen von 4 beginnen (8 Bytes
unterhalb von `$FFF8` reichen immer).

```ignore
static HEAP: mem::Heap = mem::Heap::new();
HEAP.init(mem::claim(4096));
```

<!-- entry: c64_mem::Heap::largest en:e89abe76a0782021 -->
Das größte Stück, das Sie jetzt bekommen könnten, in Bytes (bei einer Ausrichtung von
mehr als 4 etwas weniger). Ist es viel kleiner als [`free`](Heap::free), dann ist der
Heap in viele kleine Lücken zerfallen.

```ignore
static HEAP: mem::Heap = mem::Heap::new();
println!("{} bytes in one piece", HEAP.largest());
```

<!-- entry: c64_mem::Heap::new en:07b58137cbdd539b -->
Ein Heap ohne Speicher: Jede Allokation schlägt fehl bis zu [`init`](Heap::init). Eine
`const fn`, für das `static`, das `#[global_allocator]` braucht; der Heap selbst ist
4 Bytes groß.

```ignore
static HEAP: mem::Heap = mem::Heap::new(); // with #[global_allocator] above it
```

<!-- entry: c64_mem::RAM_UNDER_BASIC en:e9b82a209ce8c34f -->
RAM unter dem BASIC-ROM. In jeder Konfiguration außer denen mit BASIC ist es ganz
normales RAM (und das Programm benutzt es vielleicht schon).

```ignore
let r = mem::RAM_UNDER_BASIC;
println!("${:04X}: {} bytes", r.start, r.len); // $A000: 8192 bytes
```

<!-- entry: c64_mem::RAM_UNDER_IO en:9f5fa5b3c5751b51 -->
RAM unter I/O und Zeichen-ROM: Lesen und Schreiben brauchen [`Config::AllRam`]
(nehmen Sie [`ram_read`] / [`ram_write`] oder [`with`]).

```ignore
// 4 KB that few programs use: a good place for a level you need later.
static LEVEL: [u8; 100] = [1; 100];
mem::ram_copy_in(mem::RAM_UNDER_IO.start, &LEVEL);

let mut level = [0; 100];
mem::ram_copy_out(mem::RAM_UNDER_IO.start, &mut level);
```

<!-- entry: c64_mem::RAM_UNDER_KERNAL en:500eb7624b501b14 -->
RAM unter dem KERNAL, ohne die 6 Vektor-Bytes $FFFA–$FFFF. In [`Config::Io`] ganz
normales RAM; sonst beschreibbar und mit [`ram_read`] lesbar. Es beginnt mit dem, was
Sie in [`under_kernal!`] gesteckt haben.

```ignore
let r = mem::RAM_UNDER_KERNAL;
mem::ram_write(r.start, 7);
assert_eq!(mem::ram_read(r.start), 7);
```

<!-- entry: c64_mem::Region en:b1eddd6aa866b821 -->
Ein Teil des Speichers: wo er beginnt und wie lang er ist. [`Block::region`] sagt, wo
ein angeforderter Block liegt; [`RAM_UNDER_BASIC`], [`RAM_UNDER_IO`] und
[`RAM_UNDER_KERNAL`] sind ebenfalls Regionen.

```ignore
let mine = mem::claim(256).region();
println!("{} bytes from ${:04X} on", mine.len, mine.start);
```

<!-- entry: c64_mem::Region::end en:29c4501372b7bdc2 -->
Die erste Adresse nach der Region, als `u32`: Eine Region, die mit der letzten Adresse,
$FFFF, endet, ergibt $10000, und das passt nicht in einen `u16`.

```ignore
assert_eq!(mem::RAM_UNDER_BASIC.end(), 0xC000);
```

<!-- entry: c64_mem::Region::len en:1d25a49caec665ef -->
Wie viele Bytes.

<!-- entry: c64_mem::Region::start en:0bde9f8e138cbb28 -->
Die erste Adresse.

<!-- entry: c64_mem::STACK_RESERVE en:2487da0c9a80a4a9 -->
Bytes, die [`claim`] für den Stack übrig lässt, auf dem das Programm seine lokalen
Variablen hält, sofern das Programm nichts anderes sagt ([`stack_reserve`]): 1.024.
Zahlen auszugeben braucht ein paar hundert Bytes davon.

Das ist ein Versprechen von [`claim`], keine Mauer: Nichts hält einen Stack auf, der
tiefer wächst. `cargo c64 build` rechnet zusammen, wie tief er werden kann, und warnt;
[`paint_stack`] und [`stack_used`] messen ihn, während das Programm läuft.

```ignore
// Nearly all memory there is: the stack keeps 2 KB, the 1 KB claim() leaves anyway and 1 KB more.
let bytes = mem::claim(mem::free_low() - mem::STACK_RESERVE).into_slice(0);
```

<!-- entry: c64_mem::VideoLayout en:1975d0d22be202c1 -->
Wo der VIC den Bildschirm, die Zeichen (oder die Bitmap) und die Sprites findet.

Der **Bildschirmspeicher** hat ein Byte für jedes der 1.000 Zeichen auf dem Bildschirm;
der **Zeichensatz** hat die Punkte jedes Zeichens, 8 Bytes pro Zeichen; eine **Bitmap**
hat stattdessen 8.000 Bytes mit Punkten. Ein Layout machen Sie mit
[`text`](VideoLayout::text) oder [`bitmap`](VideoLayout::bitmap), und mit
[`apply`](VideoLayout::apply) schalten Sie darauf um.

Ein Programm startet mit [`VideoLayout::START`]: Bildschirm bei $0400, die eingebauten
Zeichen. Ein anderes brauchen Sie für eigene Zeichen, für ein Bitmap-Bild oder für mehr
als drei Sprite-Formen.

Die Regeln des VIC: alles in einer von vier **Bänken** zu 16 KB ($0000, $4000, $8000,
$C000), der Bildschirm bei einem Vielfachen von $400, Zeichen bei einem Vielfachen von
$800, eine Bitmap bei einem Vielfachen von $2000, Sprites bei einem Vielfachen von 64.
Schreiben Sie das Layout als `const`, dann prüft der Compiler sie.

```ignore
// For a game without the KERNAL: everything in the 8 KB at $E000.
const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);
GAME.apply();
```

**Welche Adressen sind frei?** Ihr Programm beginnt bei $0801 und wächst nach oben,
durch die ersten Bänke. Zwei Stellen sind immer gut: die 8 KB bei $E000, nach
`mem::prepare!(mem::Config::Io)`, und, für drei Sprites, der Kassettenpuffer bei $0340,
$0380 und $03C0.

<!-- entry: c64_mem::VideoLayout::START en:696963d786de0638 -->
Das Layout, mit dem jedes Programm startet: Bildschirm bei $0400, die eingebauten Zeichen
mit Kleinbuchstaben und Großbuchstaben ($1800).

```ignore
VideoLayout::START.apply(); // back to normal
```

<!-- entry: c64_mem::VideoLayout::apply en:736642f4ebaf23fd -->
Lässt den VIC von jetzt an dieses Layout benutzen. Bringen Sie zuerst die Zeichen dorthin
([`copy_char_rom`], [`ram_copy_in`](crate::ram_copy_in)) und rufen Sie dann
`screen::clear()` auf: Im neuen Bildschirmspeicher kann alles Mögliche stehen.

`println!` folgt auf den neuen Bildschirm; BASIC und der KERNAL schreiben weiterhin bei
$0400.

Es schreibt das VIC-Register $D018 ([`pointers`](VideoLayout::pointers)) und die Bank in
den Port von CIA 2 bei $DD00 ([`bank`](VideoLayout::bank)). Der VIC liest sofort von den
neuen Stellen, auch mitten in einem Bild: Rufen Sie es nach `vic::wait_frames(1)` auf,
dann ist der Wechsel sauber.

```ignore
const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);
vic::wait_frames(1); // between two pictures: no flicker
GAME.apply();
```

<!-- entry: c64_mem::VideoLayout::bank en:1d94c15f6df47ca4 -->
Die Bank, in der alles liegt: die 16 KB Speicher, die der VIC sieht, $0000, $4000, $8000
oder $C000.

```ignore
assert_eq!(VideoLayout::START.bank(), vic::Bank::B0);
```

<!-- entry: c64_mem::VideoLayout::bitmap en:19b27d8ed7ff6356 -->
Für ein Bild aus einzelnen Punkten: der Bildschirmspeicher, der hier die Farben enthält,
und die Bitmap mit den Punkten (8.000 Bytes).

Bricht ab, wenn die Regeln des VIC es nicht erlauben; in einem `const` wird das Programm
dann nicht kompiliert. Die Regeln: der Bildschirm bei einem Vielfachen von $400, die
Bitmap bei einem Vielfachen von $2000, beide in derselben Bank zu 16 KB, der Bildschirm
nicht innerhalb der Bitmap, keine Bitmap bei $0000 oder $8000 (der VIC sieht in ihrer
Mitte die eingebauten Zeichen) und kein Bildschirm bei $1000–$1FFF oder $9000–$9FFF.

Die Bitmap schaltet es nicht ein; das tun Sie selbst:

```ignore
const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
PICTURE.apply();
vic::CONTROL1.modify(|c| c | vic::Control1::BITMAP);
```

<!-- entry: c64_mem::VideoLayout::chars en:cd65a5a25889b859 -->
Die Adresse des Zeichensatzes (2.048 Bytes, 8 für jedes der 256 Zeichen) oder die der
Bitmap (8.000 Bytes) bei einem Layout von [`bitmap`](VideoLayout::bitmap).

```ignore
assert_eq!(VideoLayout::START.chars(), 0x1800);
```

<!-- entry: c64_mem::VideoLayout::current en:33be9551fa520178 -->
Das Layout, das der VIC jetzt benutzt: gelesen aus dem VIC-Register $D018 und aus dem
Port von CIA 2 bei $DD00, der die Bank wählt.

```ignore
assert_eq!(VideoLayout::current(), VideoLayout::START);
```

<!-- entry: c64_mem::VideoLayout::load_sprite en:8db4ec8f36d5b74d -->
Legt die Punkte eines Sprites in den Speicher an Adresse `data` und zeigt sie in
Sprite `s`.

Die Form besteht aus 21 Zeilen zu 3 Bytes, 8 Punkte in einem Byte: 1 ist ein Punkt, 0 ist
durchsichtig. Binär geschrieben sehen Sie das Bild im Quelltext.

Wohin? Mit [`VideoLayout::START`] gibt es drei freie Stellen: $0340, $0380 und $03C0
(der Kassettenpuffer). Sprites mit derselben Form können sich eine teilen, siehe
[`set_sprite_data`](VideoLayout::set_sprite_data).

Bricht ab, wenn die Regeln des VIC die Adresse nicht erlauben
([`sprite_pointer`](VideoLayout::sprite_pointer)) oder wenn dort das Programm liegt. Die
63 Bytes werden mit [`ram_copy_in`](crate::ram_copy_in) kopiert, sie dürfen also unter
dem KERNAL oder den Chips liegen.

```ignore
let mut arrow = [0u8; 63];
arrow[0..9].copy_from_slice(&[
    0b00000001, 0b10000000, 0b00000000,
    0b11111111, 0b11000000, 0b00000000,
    0b00000001, 0b10000000, 0b00000000,
]);
VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &arrow);
```

<!-- entry: c64_mem::VideoLayout::pointers en:20f5780037f73c0d -->
Was in das VIC-Register $D018 gehört: die Stellen des Bildschirms und der Zeichen,
gezählt vom Anfang der [`bank`](VideoLayout::bank).

```ignore
assert_eq!(VideoLayout::START.pointers().screen(), 0x0400); // counted from the bank
```

<!-- entry: c64_mem::VideoLayout::screen en:6050fcea940ce547 -->
Die Adresse des Bildschirms: 1.000 Bytes, eines für jedes Zeichen, und dahinter, ab
`screen + $3F8`, die acht Sprite-Zeiger.

```ignore
assert_eq!(VideoLayout::START.screen(), 0x0400);
```

<!-- entry: c64_mem::VideoLayout::set_sprite_data en:769ce0644334df50 -->
Lässt Sprite `s` die Punkte zeigen, die schon im Speicher an Adresse `data` stehen: für
mehrere Sprites mit derselben Form oder um zwischen den Bildern einer Animation zu
wechseln.

Es schreibt den Zeiger des Sprites ([`sprite_pointer`](VideoLayout::sprite_pointer)) in
die letzten Bytes des Bildschirmspeichers, nach `screen + $3F8 + s`, wo der VIC in jeder
Zeile, die er zeichnet, nach ihm sucht. Dieses Layout muss das sein, das der VIC benutzt
([`apply`](VideoLayout::apply)), sonst landet der Zeiger auf einem anderen Bildschirm.

Bricht ab, wenn die Regeln des VIC die Adresse nicht erlauben oder wenn der Bildschirm
dort liegt, wo das Programm ist.

```ignore
static SHAPE: [u8; 63] = [0xFF; 63];
VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &SHAPE);
VideoLayout::START.set_sprite_data(Sprite::S1, 0x0340); // the same shape
```

<!-- entry: c64_mem::VideoLayout::sprite_pointer en:7d84367e45e674fc -->
Die Zahl, die dem VIC sagt, dass die Punkte eines Sprites an Adresse `data` liegen.
[`load_sprite`](VideoLayout::load_sprite) und
[`set_sprite_data`](VideoLayout::set_sprite_data) benutzen sie; Sie selbst brauchen sie
nur für Animationstabellen.

Die Zahl ist die Stelle von `data` in der Bank, geteilt durch 64. Bricht ab (in einem
`const`: wird nicht kompiliert), wenn die Regeln des VIC die Adresse nicht erlauben: ein
Vielfaches von 64, in der Bank des Bildschirms, nicht bei $1000–$1FFF oder $9000–$9FFF.

```ignore
const BALL: u8 = VideoLayout::START.sprite_pointer(0x0340);
```

<!-- entry: c64_mem::VideoLayout::text en:05c008a3867d07c3 -->
Für Text: die Adresse des Bildschirms und die des Zeichensatzes. Die eingebauten Zeichen
liegen bei $1000 (Großbuchstaben und Grafikzeichen) und $1800 (Kleinbuchstaben und
Großbuchstaben), und noch einmal bei $9000 und $9800.

Bricht ab, wenn die Regeln des VIC es nicht erlauben; in einem `const` wird das Programm
dann nicht kompiliert. Die Regeln: der Bildschirm bei einem Vielfachen von $400, die
Zeichen bei einem Vielfachen von $800, beide in derselben Bank zu 16 KB, und kein
Bildschirm bei $1000–$1FFF oder $9000–$9FFF, wo der VIC die eingebauten Zeichen sieht.

```ignore
// Capitals and graphics, as at power-on.
const CAPITALS: VideoLayout = VideoLayout::text(0x0400, 0x1000);
```

<!-- entry: c64_mem::ZeroPage en:b1a4466878cac45f -->
Eine Variable in der Zeropage, definiert mit [`zero_page!`](crate::zero_page).

Lesen und ändern Sie sie mit [`get`](ZeroPage::get) und [`set`](ZeroPage::set), von überall im
Programm, ohne `unsafe`. Außerdem ist sie die richtige Art Variable, um einen Wert mit
einem Interrupt-Handler zu teilen: Der Compiler liest und schreibt sie wirklich jedes Mal.

Ein Wert von mehr als einem Byte wird nicht in einem Zug gelesen. Wenn ein
Interrupt-Handler ihn ändert, setzen Sie im Hauptprogramm
[`without_irqs`](crate::without_irqs) darum herum.

(Ein `lda $zp` oder `sta $zp` pro Byte: 3 Takte, 2 Bytes Code.)

```ignore
zero_page! { static LIVES: u8 = 3; }

LIVES.set(LIVES.get() - 1);
if LIVES.get() == 0 {
    println!("Game over");
}
```

<!-- entry: c64_mem::ZeroPage::addr en:4b3409d7985e4884 -->
Die Zeropage-Adresse der Variablen, für Assembler-Code (`lda (ptr),y`).
Bricht ab, wenn die Variable nicht in der Zeropage liegt: Eine, die nur mit
[`ZeroPage::new`] gemacht wurde, liegt im gewöhnlichen Speicher.

```ignore
zero_page! { static COUNTER: u8 = 0; }
assert!(COUNTER.addr() >= 0x22);
```

<!-- entry: c64_mem::ZeroPage::get en:08458f0e1e43ab82 -->
Der Wert, jedes Mal aus dem Speicher gelesen (der Compiler kann keine alte Kopie davon
behalten).

```ignore
zero_page! { static COUNTER: u8 = 0; }
let n = COUNTER.get();
```

<!-- entry: c64_mem::ZeroPage::new en:900d9dbc722be8db -->
Für [`zero_page!`](crate::zero_page), das die Variable in die Zeropage legt. Mit `new`
allein geht es auch, aber im gewöhnlichen Speicher: eine gute Wahl für eine Variable,
die nicht schnell sein muss.

```ignore
static LIVES: mem::ZeroPage<u8> = mem::ZeroPage::new(3);
LIVES.set(LIVES.get() - 1);
```

<!-- entry: c64_mem::ZeroPage::set en:7ee58763d0f31077 -->
Setzt den Wert: Er wird sofort in den Speicher geschrieben, ein Interrupt-Handler, der
ihn als Nächstes liest, sieht ihn also.

```ignore
zero_page! { static COUNTER: u8 = 0; }
COUNTER.set(COUNTER.get() + 1);
```

<!-- entry: c64_mem::claim en:fd3a87b254056e54 -->
Gibt Ihnen `len` Bytes des freien Speichers. Sie gehören Ihnen, bis das Programm endet.

Der erste Block beginnt direkt nach dem Programm ([`program_end`](crate::program_end)),
jeder weitere nach dem vorigen. Noch wird nichts geschrieben:
[`into_slice`](Block::into_slice) füllt ihn, eine [`Arena`] oder ein
[`Heap`](crate::Heap) nimmt ihn, wie er ist.

Bricht ab, wenn nicht genug da ist, wenn `len` 0 ist oder solange BASIC eingeblendet
ist: [`free_low`] sagt, wie viel es gibt, mit [`try_claim`] entscheiden Sie selbst, was
dann geschieht. Nicht für Interrupt-Handler.

```ignore
let level = mem::claim(2048).into_slice(0);
```

<!-- entry: c64_mem::claim_under_kernal en:a3665131d9ad79af -->
Gibt Ihnen die 8.186 Bytes unter dem KERNAL, `$E000`–`$FFF9`, oder das, was
[`under_kernal!`](macro@crate::under_kernal) davon übrig gelassen hat. Nur in Programmen,
die den KERNAL abgeschaltet haben, und nur einmal.

Bricht ab, wenn der KERNAL noch da ist, wenn dieser Speicher schon angefordert wurde oder
wenn `under_kernal!` nichts übrig gelassen hat; [`try_claim_under_kernal`] gibt
stattdessen `None` zurück. Die letzten 6 Bytes, `$FFFA`–`$FFFF`, gehören nicht dazu: Dort
findet der Prozessor seine Interrupt-Vektoren.

```ignore
mem::prepare!(mem::Config::Io); // outside of any function

fn start() {
    let arena = mem::Arena::new(mem::claim_under_kernal());
}
```

<!-- entry: c64_mem::copy en:e84fd1b17a94729e -->
Kopiert `len` Bytes von Adresse `from` nach Adresse `to`: für den Bildschirm, die Farben
und alles andere, was einen festen Platz hat. Die beiden Bereiche dürfen sich überlappen.

Kostet 17 bis 18 Takte pro Byte, ein Bildschirm (1.000 Bytes) braucht also den größten
Teil eines Bildes.

Es kopiert, was der Prozessor dort sieht: ab `$D000` sind das die Chips und ab `$E000`
das ROM des KERNAL, sofern das Programm ihn nicht abgeschaltet hat. Für den Speicher
darunter nehmen Sie [`ram_copy_in`](crate::ram_copy_in) und
[`ram_copy_out`](crate::ram_copy_out). Für Ihre eigenen Arrays hat Rust
`copy_from_slice` und `copy_within`, die genauso schnell sind.

Bricht ab, wenn es über die letzte Adresse, $FFFF, hinauslaufen oder das Programm selbst
überschreiben würde (auch das, was [`under_kernal!`](macro@crate::under_kernal) dort
hingelegt hat), seinen Stack oder die ersten 512 Bytes des Speichers. 0 Bytes zu
kopieren tut nichts.

```ignore
// Scroll the screen up by one row: rows 1 to 24 move to rows 0 to 23.
mem::copy(0x0400 + 40, 0x0400, 24 * 40);
mem::copy(0xD800 + 40, 0xD800, 24 * 40); // and their colours
```

<!-- entry: c64_mem::copy_char_rom en:8ec6bc1179eae2a2 -->
Kopiert einen eingebauten Zeichensatz (2.048 Bytes) in den Speicher bei `dst`, damit Sie
einzelne Zeichen ändern können. Jedes hat 8 Bytes, eines pro Punktzeile, und das Zeichen
mit dem Bildschirmcode `n` beginnt bei `dst + 8 * n`. Das Beispiel `own_characters` ist
ein vollständiges Programm.

Dauert etwa zwei Bilder (2.048 Bytes zu je 16 Takten, dazu das, was der VIC dem
Prozessor an Zeit nimmt; der Test `mem_video` prüft es), und Interrupts warten so lange:
Es blendet für das Kopieren das Zeichen-ROM ein ([`with`]). Schreibzugriffe erreichen das
RAM, auch unter dem KERNAL. Bricht ab, wenn `dst` über $F800 liegt oder wenn es das
Programm selbst, seinen Stack oder die ersten 512 Bytes überschreiben würde. (Ein Satz
bei $F800 bedeckt die Interrupt-Vektoren bei $FFFA: nicht, solange der KERNAL
ausgeblendet ist.)

```ignore
const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);
mem::copy_char_rom(mem::CharSet::LowerUpper, GAME.chars());
```

<!-- entry: c64_mem::copy_fast en:4769cb6af67f021a -->
Kopiert ein Array so schnell, wie der Prozessor kann: 8 Takte pro Byte, wenn beide
`static` sind, halb so viel, wie eine Schleife braucht. Für die wenigen Momente, in denen
jeder Takt zählt, etwa für Sprites oder Farben, die sich ändern müssen, während das Bild
gezeichnet wird.

Der Preis ist Speicher: 6 Bytes Programm für jedes Byte, an jeder Stelle, an der Sie es
aufrufen. Bis zu 256 Bytes; überall sonst nehmen Sie `copy_from_slice` oder [`copy`].

So funktioniert es: ein `lda` und ein `sta` für jedes Byte, mit den Adressen in den
Befehlen, und keine Schleife: 4 + 4 Takte bei Arrays an festen Adressen (`static`), mehr
bei Arrays, die der Compiler über einen Zeiger erreicht.

Bei mehr als 256 Bytes wird das Programm nicht kompiliert.

```ignore
static NEXT: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
let mut now = [0; 8];
mem::copy_fast(&NEXT, &mut now);
```

<!-- entry: c64_mem::current en:660f7dfbf063b886 -->
Was der Prozessor jetzt sieht: die Bits 0 bis 2 des Prozessorports bei `$01`, als
[`Config`].

```ignore
assert_eq!(mem::current(), mem::Config::IoKernal); // when a program starts
```

<!-- entry: c64_mem::fill en:f660dde2c495df06 -->
Füllt `len` Bytes ab Adresse `to` mit `value`: für den Bildschirm, die Farben, eine
Bitmap.

Kostet 9 bis 11 Takte pro Byte. Für Ihre eigenen Arrays hat Rust `fill`, das genauso
schnell ist.

Bricht in denselben Fällen ab wie [`copy`].

```ignore
mem::fill(0x0400, 1000, b'*'); // stars everywhere
mem::fill(0x2000, mem::kb(8), 0); // an empty bitmap
```

<!-- entry: c64_mem::finish en:e572b5dc1ab2154b -->
Macht [`prepare()`] rückgängig: schaltet auf die Konfiguration von davor zurück und
schaltet, wenn diese den KERNAL hat, den 60-Hz-Interrupt des KERNAL (Timer A von CIA 1)
wieder ein. Nach [`prepare!`](macro@prepare) geschieht das von selbst, wenn das Programm
endet. Ohne ein [`prepare()`] davor tut es nichts.

```ignore
mem::finish();
```

<!-- entry: c64_mem::free_low en:7ab863c0f90f334c -->
Wie viele Bytes [`claim`] Ihnen noch geben kann (was für den Stack übrig bleibt,
[`stack_reserve`], ist schon abgezogen).

Es zählt vom Ende des Programms oder der letzten Anforderung bis zum oberen Ende des
Stacks ([`stack_top`](crate::stack_top)), minus die Reserve. Die 8 KB unter dem KERNAL
zählen nicht mit: Die kommen von [`claim_under_kernal`]. Solange BASIC eingeblendet ist,
gibt [`claim`] nichts, egal was diese Funktion sagt.

```ignore
println!("{} bytes free", mem::free_low());
```

<!-- entry: c64_mem::free_ram en:9d62698646913c95 -->
Wie viel Speicher für dieses Programm in Konfiguration `c` frei ist, einschließlich des
Teils, den der Stack braucht, und ohne darauf zu schauen, was angefordert wurde.
[`free_low`] sagt, wie viel Sie jetzt noch anfordern können.

(Vom Ende des Programms bis zum oberen Ende des Stacks ([`stack_top`], meist $D000), und das
RAM unter dem KERNAL, wenn dieser ausgeblendet ist. Mit eingeblendetem BASIC zählt
$A000–$BFFF nicht; ein Programm, das dort hineinreicht, passt dann gar nicht, und sein
freier Speicher wird wie ohne BASIC gezählt.)

```ignore
println!("{} bytes without the KERNAL", mem::free_ram(mem::Config::Io));
```

<!-- entry: c64_mem::kb en:7268976a946c8de6 -->
`n` Kilobyte in Bytes: `kb(4)` ist 4.096.

Bricht ab bei mehr als 63: Der C64 hat 64 KB, und ein `u16` endet ein Byte früher. In
einem `const` wird das Programm dann nicht kompiliert.

```ignore
let level = mem::claim(mem::kb(2)).into_slice(0); // 2048 bytes
```

<!-- entry: c64_mem::paint_stack en:3b248d9b68991fee -->
Beginnt zu messen, wie viel Stack das Programm braucht; [`stack_used`] liefert das
Ergebnis.

Der Stack wächst von $D000 ([`stack_top`](crate::stack_top)) nach unten, auf Ihr
Programm und das, was Sie angefordert haben, zu, und nichts auf dem C64 hält ihn dort
auf: Wenn sich ein Programm seltsam verhält, prüfen Sie das. Rufen Sie es nach Ihren
Anforderungen auf, und nicht, solange BASIC eingeblendet ist.

```ignore
mem::paint_stack();
println!("The answer is {}", 42);
println!("{} bytes of stack", mem::stack_used());
```

(Es füllt den freien Speicher mit einem Muster, und [`stack_used`] schaut nach, wie viel
davon übrig ist. Es schreibt jedes freie Byte bis zum Stack, 9 bis 11 Takte pro Byte: Bei
30.000 freien Bytes ist das etwa eine Drittelsekunde.)

<!-- entry: c64_mem::prepare en:fd56154a0465738a -->
Schaltet für den Rest des Programms auf `c` um: das, was [`prepare!`](macro@prepare)
vor dem Start Ihres Programms tut. Nehmen Sie das Makro; dies hier ist für Programme,
die erst während des Laufs entscheiden.

Ohne den KERNAL werden die Interrupts von CIA 1 abgeschaltet, und die Vektoren für IRQ
und NMI bei $FFFA–$FFFF zeigen auf Routinen, die den Interrupt bestätigen und
zurückkehren. Bricht ab, wenn `c` BASIC einblendet und das Programm in dessen Bereich
reicht.

```ignore
mem::prepare(mem::Config::Io);
```

<!-- entry: c64_mem::prepare! en:82daadc8126b8239 -->
Wählt die Speicherkonfiguration für das ganze Programm. Schreiben Sie es einmal,
außerhalb jeder Funktion.

```ignore
#![no_std]
#![no_main]
use c64::prelude::*;

mem::prepare!(mem::Config::Io); // no KERNAL: 8 KB more memory at $E000
c64::main!(start);

fn start() {
    let more = mem::claim_under_kernal().into_slice(0);
    println!("{} bytes more", more.len());
}
```

Wenn das Programm endet, kommt der KERNAL von selbst zurück. Ohne diese Zeile läuft ein
Programm in [`Config::IoKernal`]. [`Config::Io`] ist die übliche Wahl: Was Sie aufgeben
und was Sie bekommen, steht auf der Seite des Crates unter „8 KB mehr: ohne den KERNAL“.

Mit einer Konfiguration, die BASIC zeigt, bricht ein Programm, das bis `$A000` reicht,
ab, bevor `start` beginnt: Das ROM von BASIC würde es verdecken ([`prepare()`]).

Für Experten: Es führt [`prepare()`] vor `main` aus (llvm-mos `.init_array`) und
[`finish`] danach (`.fini_array`).

<!-- entry: c64_mem::program_end en:c1d3cc4e8910b64f -->
Die erste Adresse nach Ihrem Programm und seinen `static`-Variablen. Von hier bis zum
Stack ist der Speicher frei: [`claim`] gibt ihn von hier an aufwärts aus, [`free_low`]
sagt, wie viel übrig ist.

Der Linker kennt sie, wenn er das Programm baut (llvm-mos nennt sie `__heap_start`);
während das Programm läuft, wird nichts gezählt.

```ignore
println!("The program ends at ${:04X}", mem::program_end());
```

<!-- entry: c64_mem::ram_copy_in en:714e7a52cbd7db98 -->
Kopiert `src` in den Speicher an Adresse `dst`, auch unter ein ROM oder die Chips: für
ein Bild oder einen Zeichensatz, der an einer bestimmten Adresse liegen muss.

Es schaltet beim Kopieren auf [`Config::AllRam`] um ([`with`]): Was es schreibt, landet
immer im RAM, auch bei `$D000`–`$DFFF`, wo es die Chips nicht erreicht. Schnell
(Assembler, 16 Takte pro Byte, 19 in einem letzten Stück von weniger als 256 Bytes),
aber Interrupts warten so lange: 1 KB dauert den größten Teil eines Bildes.

Bricht ab, wenn es über die letzte Adresse, $FFFF, hinauslaufen oder das Programm
selbst, seinen Stack oder die ersten 512 Bytes des Speichers überschreiben würde.

```ignore
static TABLE: [u8; 4] = [1, 2, 3, 4];
mem::ram_copy_in(0xD000, &TABLE);
```

<!-- entry: c64_mem::ram_copy_out en:1e18fac2bc4924ee -->
Kopiert Speicher ab Adresse `src` nach `dst`, auch unter einem ROM oder den Chips
hervor.

Es schaltet beim Kopieren auf [`Config::AllRam`] um ([`with`]): Was es liest, ist immer
das RAM, auch bei `$A000`, `$D000` und `$E000`. Schnell (Assembler, 16 Takte pro Byte, 19
in einem letzten Stück von weniger als 256 Bytes), aber Interrupts warten so lange: 1 KB
dauert den größten Teil eines Bildes. Bricht ab, wenn es über die letzte Adresse, $FFFF,
hinauslaufen würde.

```ignore
let mut buf = [0u8; 100];
mem::ram_copy_out(0xE000, &mut buf);
```

<!-- entry: c64_mem::ram_read en:dde570b02e25972b -->
Liest ein Byte Speicher, auch dort, wo ein ROM oder die Chips es verdecken.

Wo der Prozessor bei `addr` ohnehin RAM sieht, ist es ein gewöhnlicher Lesezugriff. Wo
ein ROM oder die Chips im Weg sind, schaltet es für diesen einen Lesezugriff auf
[`Config::AllRam`] um ([`with`]: Interrupts warten diesen Moment ab). Für viele Bytes
nehmen Sie [`ram_copy_out`].

```ignore
let b = mem::ram_read(0xE000); // the RAM under the KERNAL, not the KERNAL
```

<!-- entry: c64_mem::ram_write en:58638684f3c95a03 -->
Schreibt ein Byte Speicher, auch unter einem ROM oder den Chips.

Ein Schreibzugriff unter einem ROM erreicht das RAM ohnehin. Nur bei `$D000`–`$DFFF` mit
sichtbaren Chips schaltet es für diesen einen Schreibzugriff auf [`Config::AllRam`] um
([`with`]), damit das Byte ins RAM geht und nicht in ein Register. Für viele Bytes nehmen
Sie [`ram_copy_in`].

Bricht ab, wenn die Adresse zum Programm selbst gehört (auch zu dem, was
[`under_kernal!`](macro@crate::under_kernal) dort hingelegt hat), zu seinem Stack oder zu
den ersten 512 Bytes des Speichers (die gehören dem Prozessor und dem Compiler).

```ignore
mem::ram_write(0xD000, 0x42); // the RAM under the VIC, not the VIC
```

<!-- entry: c64_mem::report en:5835ba3d26f90479 -->
Gibt die Speicherkarte dieses Programms in Konfiguration `c` aus: was wo liegt und was
frei ist. `w` ist das Ziel der Ausgabe, meist `screen::Screen` aus dem Crate `c64`. Ein
Fehler kann nur von `w` kommen.

Eine Zeile für jeden Teil: das Programm, der freie Speicher bis zum Stack, was die Chips
oder ein ROM verdecken, das RAM unter dem KERNAL (und was [`under_kernal!`] dort
hingelegt hat) und die Summe von [`free_ram`]. Was [`claim`] schon vergeben hat, zeigt es
nicht: Fragen Sie dafür [`free_low`].

```ignore
mem::report(mem::current(), &mut screen::Screen).unwrap();
```

<!-- entry: c64_mem::rotate_left en:381e7c76183a81d4 -->
Schiebt jedes Byte um eine Stelle zum Anfang hin; das erste kommt ans Ende. Drehen Sie
eine Zeile des Bildschirms oder die Bytes eines Zeichens, und sie laufen im Kreis.

Dasselbe wie Rusts `bytes.rotate_left(1)`, aber 4-mal so schnell: 18 Takte pro Byte, bei
Rust 84. Ein leerer Slice bleibt, wie er ist. Für ein Array von bis zu 256 Bytes, das
noch schneller sein muss: [`rotate_left_fast`].

```ignore
let mut text = *b"HELLO ";
mem::rotate_left(&mut text);
assert!(text == *b"ELLO H");
```

<!-- entry: c64_mem::rotate_left_fast en:503198248f58ee9f -->
[`rotate_left`] so schnell, wie der Prozessor kann: 8 Takte pro Byte bei einem `static`
und 6 Bytes Programm für jedes Byte, an jeder Stelle, an der Sie es aufrufen. Siehe
[`copy_fast`]. Für Farben, die in jedem Bild an einer Textzeile entlanglaufen.

Bei einem leeren Array oder einem mit mehr als 256 Bytes wird das Programm nicht
kompiliert.

```ignore
let mut colors = [2, 8, 7, 5, 6, 4];
mem::rotate_left_fast(&mut colors); // the rainbow moves
```

<!-- entry: c64_mem::rotate_right en:3f7ee6583973457d -->
Schiebt jedes Byte um eine Stelle zum Ende hin; das letzte kommt an den Anfang.

Dasselbe wie Rusts `bytes.rotate_right(1)`, aber 3-mal so schnell: 18 Takte pro Byte,
bei Rust 62. Ein leerer Slice bleibt, wie er ist. In die andere Richtung:
[`rotate_left`].

```ignore
let mut text = *b"HELLO ";
mem::rotate_right(&mut text);
assert!(text == *b" HELLO");
```

<!-- entry: c64_mem::stack_reserve en:4b493cd7b82b6d2f -->
Was dieses Programm für seinen Stack freihält: [`STACK_RESERVE`] oder das, was es mit
`c64::main!(start, stack_reserve = ..)` angibt. So weit unterhalb des oberen Endes des
Stacks ([`stack_top`](crate::stack_top)) muss das Programm enden, und [`claim`] lässt
diesen Platz frei.

Ein Programm, das wenig Stack braucht, schreibt `stack_reserve = 768` oder weniger und
kann entsprechend mehr anfordern; `cargo c64 build` zeigt, wie tief der Stack werden
kann.

```ignore
println!("{} bytes for the stack", mem::stack_reserve());
```

<!-- entry: c64_mem::stack_top en:f55ac6056d51d08e -->
Wo der Soft-Stack beginnt, der Platz des Compilers für lokale Variablen: Er wächst von
hier nach unten, auf das Programm zu. Meist $D000; ein Programm, das mit
`c64::main!(start, stack_top = 0xC000)` gestartet wird, hält $C000–$CFFF für sich frei
(für ein FLI-Bild, das ganz $C000–$DFFF braucht).

(Der eigene Stack des Prozessors, $0100–$01FF, hat 256 Bytes für Rücksprungadressen und
gesicherte Register; kompiliertes Rust hält seine lokalen Variablen auf diesem zweiten,
„weichen“ Stack.) Das erste benutzte Byte ist das unterhalb dieser Adresse. [`free_low`],
[`free_ram`] und [`report`] zählen bis hierher; [`stack_reserve`] Bytes darunter bleiben
für den Stack frei.

```ignore
println!("the stack from ${:04X} down", mem::stack_top());
```

<!-- entry: c64_mem::stack_used en:576f1849cc957ac4 -->
Wie viel Stack das Programm seit [`paint_stack`] höchstens auf einmal benutzt hat, in
Bytes. Liegt das nahe an [`STACK_RESERVE`], fordern Sie weniger Speicher an oder
verlegen Sie große lokale Arrays in angeforderten Speicher.

Ohne [`paint_stack`] vorher bedeutet das Ergebnis nichts. Es kann um 64 Bytes zu hoch
sein: So viel lässt sich nicht messen.

Es sucht das erste Byte, das das Muster verloren hat, vom Ende des Programms und des
angeforderten Speichers aufwärts; von dort bis [`stack_top`](crate::stack_top) ist der
Stack gewesen.

```ignore
assert!(mem::stack_used() < mem::STACK_RESERVE);
```

<!-- entry: c64_mem::switch en:f256bbc4cfd63691 -->
Schaltet auf `c` um, ganz ohne Vorsichtsmaßnahmen (die Kassetten-Bits von `$01` bleiben
erhalten). [`with`] und [`prepare!`](macro@prepare) tun dasselbe sicher: Nehmen Sie
diese.

# Sicherheit {#safety}
Der laufende Code, seine Daten und Stacks und jeder Interrupt-Handler, der laufen kann
(samt seinem Vektor), müssen sichtbar bleiben.

```ignore
mem::without_irqs(|| unsafe {
    mem::switch(mem::Config::AllRam);
    // ... the RAM under the chips ...
    mem::switch(mem::Config::IoKernal);
});
```

<!-- entry: c64_mem::try_claim en:5b1f405004c1f214 -->
Wie [`claim`], gibt aber `None` zurück, wenn nicht genug Speicher da ist (oder wenn `len`
0 ist oder BASIC eingeblendet ist und einen Teil davon verdeckt). Dann wird nichts
angefordert.

```ignore
if let Some(block) = mem::try_claim(8000) {
    let picture = block.into_slice(0);
    println!("{} bytes for a picture", picture.len());
} else {
    println!("No room for a picture.");
}
```

<!-- entry: c64_mem::try_claim_under_kernal en:5b4d3a33dc3609db -->
Wie [`claim_under_kernal`], gibt aber `None` zurück, wenn der KERNAL da ist, der
Speicher schon angefordert ist oder [`under_kernal!`](macro@crate::under_kernal) nichts
davon übrig gelassen hat.

```ignore
let more = mem::try_claim_under_kernal();
println!("{}", if more.is_some() { "8 KB more" } else { "The KERNAL is there" });
```

<!-- entry: c64_mem::under_kernal! en:934350f9c6d1c93c -->
Legt Funktionen und Tabellen in die 8 KB unter dem KERNAL, `$E000`–`$FFF9`. Dann bleibt
mehr Platz für den Rest Ihres Programms.

```ignore
mem::prepare!(mem::Config::Io); // without the KERNAL

mem::under_kernal! {
    static HEIGHTS: [u8; 8] = [0, 3, 5, 6, 6, 5, 3, 0];

    /// How high the ball is.
    fn height(step: u8) -> u8 {
        HEIGHTS[step as usize % HEIGHTS.len()]
    }
}
```

Sie benutzen sie wie alle anderen. Gut für große Dinge: die Level eines Spiels, sein
Titelbild. Interrupt-Handler (`extern "C" fn`) können ebenfalls dort liegen. Das Makro
kann an mehreren Stellen eines Programms stehen.

Vier Regeln:
- Das Programm braucht `mem::prepare!(mem::Config::Io)`; ohne das hält es beim Start an
  und sagt das auch.
- Funktionen dort können über `c64-kernal` die Tastatur und die Diskette benutzen. Aber
  was Sie `kernal::with_kernal` oder [`with`](crate::with) übergeben, darf keine Funktion
  von hier aufrufen und keine Tabelle von hier lesen: Das ROM des KERNAL verdeckt sie,
  bis es fertig ist.
- Schreiben Sie Texte als Bytes: `static NAME: [u8; 6] = *b"CASTLE";` mit der richtigen
  Anzahl. Bei einem `&str` läge hier nur die Adresse; die Buchstaben blieben im anderen
  Speicher. Das gilt auch für Texte innerhalb von Funktionen.
- Für eine leere Tabelle, die Ihr Programm füllt, nehmen Sie stattdessen
  [`claim_under_kernal`](crate::claim_under_kernal): Es gibt Ihnen, was hier übrig ist,
  und braucht keinen Platz in der Datei.

Ist es zu viel, lässt sich das Programm nicht bauen: `section '.c64_high' will not fit in region
'c64_high'`. Alles zusammen, samt dem, was hier liegt, muss außerdem beim Laden in
`$0801`–`$CFFF` passen; danach ist dieser Speicher frei. Für mehr als das laden Sie den
Rest von der Diskette.

(So funktioniert es: Was hier liegt, wird hinter Ihren Variablen geladen und vor `main`
nach oben kopiert, in 0,14 Sekunden für alle 8 KB. Die Funktionen werden nie inline
eingesetzt.)

<!-- entry: c64_mem::vic_sees en:adaf0664919b1f65 -->
Was der VIC bei `addr` sieht: immer RAM, auch dort, wo der Prozessor BASIC, die Chips oder
den KERNAL sieht; nur bei $1000–$1FFF und $9000–$9FFF sieht er die Formen der
eingebauten Zeichen.

Der VIC hat seine eigene Sicht auf den Speicher, fest im C64 verdrahtet: Die
Konfiguration von `$01` ([`Config`]) ändert sie nicht. Ein Bildschirm oder ein Sprite
kann also unter dem KERNAL liegen, aber nicht bei $1000–$1FFF oder $9000–$9FFF. Eine
`const fn`: [`VideoLayout`] prüft damit seine Adressen, wenn das Programm gebaut wird.

```ignore
assert_eq!(mem::vic_sees(0x1000), mem::Area::CharRom);
assert_eq!(mem::vic_sees(0xD000), mem::Area::Ram);
```

<!-- entry: c64_mem::with en:aaf7a2ca723bb8f5 -->
Führt `f` aus, während der Prozessor die Konfiguration `c` sieht, und schaltet dann
zurück. Um etwas zu lesen, das sonst verdeckt ist, etwa das RAM unter den Chips.

Benutzen Sie in `f` nur, was `c` zeigt: Ohne [`Area::Io`] landet ein Schreibzugriff auf
den VIC oder das Farb-RAM im gewöhnlichen Speicher, und auf dem Bildschirm erscheint
nichts. Halten Sie `f` kurz: Interrupts warten, bis es fertig ist.

Bricht ab, wenn `c` BASIC zeigt und das Programm so groß ist, dass es in den Bereich von
BASIC hineinreicht (ab `$A000`).

```ignore
// The first byte of the RAM under the chips.
let first = mem::with(mem::Config::AllRam, || unsafe { core::ptr::read_volatile(0xD000 as *const u8) });
```

Für Experten: IRQs werden gesperrt, NMIs lassen sich nicht sperren. Wenn dieser Aufruf den
KERNAL ausblendet, gehen sie an einen Handler, der CIA 2 quittiert und zurückkehrt. War
der KERNAL schon vorher ausgeblendet, bleiben die Vektoren bei $FFFA–$FFFF, wie sie sind
(ein eigener Handler des Programms muss dann damit zurechtkommen, dass I/O ausgeblendet
ist).

Siehe auch [`ram_read`], [`ram_write`], [`ram_copy_in`] und [`ram_copy_out`], die es für
Sie benutzen.

<!-- entry: c64_mem::without_irqs en:f348ba94db6c0ceb -->
Führt `f` aus, ohne unterbrochen zu werden.

Nötig, wenn das Hauptprogramm und ein Interrupt-Handler sich einen Wert von mehr als
einem Byte teilen: Der Prozessor liest ihn in zwei Schritten, und der Handler könnte ihn
dazwischen ändern. Legen Sie den Wert in eine [`zero_page!`]-Variable.

Interrupts, die währenddessen kommen, warten und gehen nicht verloren; halten Sie `f`
kurz. Das Crate `c64-irq` hat dieselbe Funktion als `irq::critical`.

```ignore
zero_page! {
    static SCORE: u16 = 0; // also changed by an interrupt handler
}
let score = mem::without_irqs(|| SCORE.get());
```

Für Experten: Sperrt IRQs und stellt das Flag danach wieder her, wie es war, Aufrufe
lassen sich also verschachteln. NMIs kommen weiterhin. Gewöhnliche Zugriffe auf ein
`static` darf der Compiler aus `f` herausziehen (rust-mos kann keinen
`compiler_fence` kompilieren, auch 1.100.1-mos.5 noch nicht); die von [`ZeroPage`] sind volatile und bleiben.

<!-- entry: c64_mem::zero_page! en:5b0d238b03d60c41 -->
Definiert Variablen in der **Zeropage**, den ersten 256 Bytes des Speichers. Der
Prozessor erreicht sie mit kürzeren und schnelleren Befehlen: gut für das, was ständig
benutzt wird. Sie lassen sich von überall ändern, auch aus Interrupt-Handlern.

```ignore
zero_page! {
    /// Frames since the start.
    pub static FRAMES: u8 = 0;
    static SCORE: u16 = 0;
}

FRAMES.set(FRAMES.get().wrapping_add(1));
SCORE.set(SCORE.get() + 100);
```

Jede Variable ist ein [`ZeroPage`]: Lesen Sie sie mit [`get`](ZeroPage::get), ändern Sie
sie mit [`set`](ZeroPage::set). Ihr Wert wird beim Programmstart dort hineingelegt.

Platz ist für etwa 100 Bytes: einzelne Zahlen, keine Tabellen. Ist sie voll, lässt sich
das Programm nicht bauen: `section '.zp.data' will not fit in region 'zp': overflowed
by ... bytes`. Dann nehmen Sie [`ZeroPage::new`](crate::ZeroPage::new) für die weniger
wichtigen.

(Der Linker legt sie nach $22–$8F: in die Zeropage von BASIC, hinter die 32 eigenen
Bytes des Compilers. Die des KERNAL, $90–$FF, bleibt unberührt.)
