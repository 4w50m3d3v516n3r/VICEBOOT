<!-- entry: c64_expansion en:940229fc6c7da537 -->
Mehr Speicher für den C64: eine REU oder eine GeoRAM, gefunden, über Namen geteilt und eingeblendet.

**Neu beim C64?** Ein C64 hat 64 KB, mehr nicht, und Ihr Programm, seine Daten und der Bildschirm teilen sie sich.
Eine **Erweiterung** wird hinten in den Port gesteckt und bringt viel mehr: eine **REU** (RAM Expansion Unit;
Commodores 1700, 1764 und 1750 hatten 128, 256 und 512 KB, Nachbauten und die Ultimate-Module bis zu 16 MB) oder eine
**GeoRAM** (512 KB, Nachbauten bis zu 4 MB). Der Prozessor kann diesen Speicher nicht direkt sehen: Bytes werden
hinein- und herausgebracht, und genau das macht dieses Crate, mit einer API für beide.

```ignore
// Four screens kept in an REU or a GeoRAM, and shown in turn: each one comes back in a blink.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

/// A screen: 1,000 characters at $0400, then its 1,000 colours from $D800, each in 1 KB of the expansion.
const SCREEN: u32 = 2048;
/// Each screen's two colours.
const COLORS: [(Color, Color); 4] = [(Color::Blue, Color::LightBlue), (Color::Brown, Color::Yellow), (Color::Green, Color::LightGreen), (Color::Red, Color::LightRed)];

fn start() {
    let Some(mut found) = expansion::find() else {
        println!("No REU or GeoRAM here.");
        println!("In VICE: -reu -reusize 512");
        return;
    };
    let Ok(screens) = found.claim("screens", 4 * SCREEN) else {
        println!("The expansion is full.");
        return;
    };
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    // Draw each screen once, and put it away.
    for n in 0..4u8 {
        draw(n, &found);
        screens.stash(n as u32 * SCREEN, 0x0400, 1000);
        screens.stash_io(n as u32 * SCREEN + 1024, color_ram::BASE, 1000);
    }
    // Then only bring them back: no drawing any more.
    let mut n = 0;
    loop {
        vic::wait_line(vic::LAST_LINE + 1);
        screens.fetch(n * SCREEN, 0x0400, 1000);
        screens.fetch_io(n * SCREEN + 1024, color_ram::BASE, 1000);
        vic::wait_frames(50);
        n = (n + 1) % 4;
    }
}

/// Screen `n`: diagonal stripes of its colours, and a box with words in the middle.
fn draw(n: u8, found: &expansion::Expansion) {
    screen::clear();
    let (dark, light) = COLORS[n as usize];
    for row in 0..25u8 {
        // Two codes that both look like a block: a space and a shifted space, with their colours turned.
        let mut stripe = [0xA0u8; 40];
        for (column, code) in stripe.iter_mut().enumerate() {
            if (column as u8 + row + 2 * n) % 8 < 4 {
                *code = 0xE0;
            }
        }
        screen::draw_block(0, row, 40, &stripe, |code| if code == 0xE0 { light } else { dark });
    }
    let blank = [0x20u8; 28 * 7];
    screen::draw_block(6, 9, 28, &blank, |_| Color::White);
    screen::set_text_color(Color::White);
    screen::move_to(8, 10);
    println!("Screen {} of 4", n + 1);
    screen::move_to(8, 12);
    let kind = match found.kind() {
        expansion::Kind::Reu => "REU",
        expansion::Kind::GeoRam => "GeoRAM",
    };
    println!("kept in the {kind}");
    screen::move_to(8, 13);
    println!("of {} KB", found.size() / 1024);
}
```

# Wo Sie was finden {#where-to-find-what}

| Sie möchten | Sehen Sie sich an |
|---|---|
| wissen, ob es eine Erweiterung gibt und wie groß sie ist | [`find`], [`Expansion`] |
| einen Teil davon für Ihr Programm bekommen, über einen Namen | [`Expansion::claim`], [`Region`] |
| Speicher hinein- und herauskopieren | [`Region::stash`], [`Region::fetch`], [`Region::swap`] |
| Rust-Daten dort ablegen und zurückholen | [`Region::write`], [`Region::read`] |
| viele Werte eines Typs dort aufbewahren, über ihre Nummer: Zeilen einer Liste, eine Tabelle | [`Records`] |
| eine RAM-Disk: Dateien mit Namen, Laden und Speichern, kopiert von und zu Diskettenlaufwerken | [`RamDisk`], [`ramdisk`] |
| Teile der Erweiterung in ein Fenster im Speicher des C64 einblenden | [`Banks`] |
| die Seite einer GeoRAM direkt benutzen | [`Region::window`] |
| die Chips selbst programmieren | [`reu`], [`georam`] |

# So funktioniert es {#how-it-works}

**Eine REU kopiert von selbst.** Ihr Chip nimmt dem Prozessor den Bus ab und bewegt in jedem Takt ein Byte: Ein ganzer
Textbildschirm mit 1.000 Bytes ist samt dem Start in etwa 2.000 Takten zurück, einem Zehntel eines Bildes. Der
Prozessor wartet einfach. Genau das macht eine REU so gut für eine Benutzeroberfläche: Was ein Fenster verdeckt, wird
im Nu gesichert und zurückgelegt.

**Eine GeoRAM zeigt eine Seite.** 256 Bytes ihres Speichers erscheinen bei `$DE00`–`$DEFF`; zwei Register wählen,
welche. Zum Kopieren liest und schreibt der Prozessor, etwa 16 Takte pro Byte: viel langsamer als eine REU, aber
tausende Male schneller als eine Diskette. Und das Fenster ist echte Bankumschaltung: Was dort liegt, lässt sich direkt
benutzen ([`Region::window`]).

**Der Speicher wird über Namen geteilt.** Ihr Programm, die gesicherten Bildschirme der Oberfläche und eine RAM-Disk
wollen vielleicht alle etwas davon. Die erste Seite der Erweiterung enthält einen kleinen Katalog:
[`Expansion::claim`]`("levels", 64 * 1024)` gibt einen Teil, den sonst niemand bekommt, und denselben Teil wieder jedem,
der mit diesem Namen fragt, auch nach einem Reset. So überlebt eine RAM-Disk von einem Programm zum nächsten: solange
der Strom eingeschaltet bleibt.

# Gut zu wissen {#good-to-know}

- **Das Suchen zerstört nichts.** [`find`] schreibt ein paar Testbytes und legt zurück, was dort war.
- **Interrupts warten**, während Bytes bewegt werden: bei einer REU etwa einen Takt pro Byte; halten Sie einzelne
  Kopien in einem Programm mit Raster-Interrupts also unter ein paar KB. Nichts hier darf aus einem Interrupt-Handler
  aufgerufen werden. Alle Zahlen: [wie lange es dauert](Region#how-long-it-takes).
- **Nur eine auf einmal.** Eine REU und eine GeoRAM können sich den Port nicht teilen; gibt es eine REU, wird nach
  keiner GeoRAM gesucht.
- **VICE** hat beide: `-reu -reusize 512` oder `-georam -georamsize 512` (im Menü: Settings → Cartridge → RAM
  Expansion Module, GEO-RAM). `-reuimage <file>` bewahrt den Inhalt in einer Datei auf.

<!-- entry: c64_expansion::Banks en:267b6f94e9cbe1fb -->
Bankumschaltung: ein Bereich, in gleich große **Bänke** geteilt, und ein **Fenster** im Speicher des C64, das eine
davon zeigt.

Das Programm arbeitet im Fenster wie in jedem anderen Speicher. [`switch`](Banks::switch) bringt die Bank des Fensters
zurück in die Erweiterung (wenn sie geändert wurde) und holt eine andere herein. Mit einer REU bewegt sich eine Bank
von 4 KB in etwa 5.000 Takten in jede Richtung, einem Viertel eines Bildes; mit einer GeoRAM in 66.000, drei Bildern:
für die Level eines Spiels, die Seiten eines langen Textes, die Bildschirme eines Programms.

```ignore
let mut found = expansion::find().expect("an expansion");
let region = found.claim("levels", 16 * 4096)?;
// 16 levels of 4 KB, one at a time at $C000.
let mut levels = expansion::Banks::new(region, 0xC000, 4096);
levels.switch(3);
let first = unsafe { core::ptr::read_volatile(0xC000 as *const u8) };
# Ok::<(), expansion::Error>(())
```

Das Fenster ist Speicher des Programms: Die Adresse darf nicht im Programm selbst oder in seinem Stack liegen
(`mem::claim` gibt freien Speicher). Schreiben ins Fenster teilt `Banks` nichts mit: Rufen Sie danach
[`changed`](Banks::changed) auf, damit `switch` die Bank zurückbringt; ohne das bleibt die Bank in der Erweiterung, wie
sie war, und das ist schneller bei Bänken, die nur gelesen werden.

<!-- entry: c64_expansion::Banks::changed en:b8390a196d1aaa3e -->
Sagt, dass das Programm ins Fenster geschrieben hat: [`switch`](Banks::switch) und [`keep`](Banks::keep) bringen die
Bank dann zurück in die Erweiterung.

```ignore
let mut found = expansion::find().expect("an expansion");
let mut banks = expansion::Banks::new(found.claim("text", 8192)?, 0x8000, 4096);
banks.switch(0);
mem::ram_write(0x8001, 7);
banks.changed();
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Banks::count en:8a9fd6bb9f055114 -->
Wie viele Bänke der Bereich enthält (höchstens 65.535).

```ignore
let mut found = expansion::find().expect("an expansion");
let banks = expansion::Banks::new(found.claim("text", 64 * 1024)?, 0x8000, 4096);
println!("{} banks", banks.count());
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Banks::keep en:9ccd8ad00104669f -->
Bringt die Bank im Fenster jetzt zurück in die Erweiterung, wenn sie geändert wurde, und zeigt sie weiter. Rufen Sie
es auf, bevor das Programm endet oder bevor jemand anderes den Bereich liest.

```ignore
let mut found = expansion::find().expect("an expansion");
let mut banks = expansion::Banks::new(found.claim("text", 8192)?, 0x8000, 4096);
banks.switch(0);
mem::ram_write(0x8000, 1);
banks.changed();
banks.keep();
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Banks::new en:dd8743bcd9ecf8ae -->
Bänke zu je `size` Bytes in `region`, gezeigt bei `window` im Speicher des C64. Noch ist nichts im Fenster:
[`switch`](Banks::switch) holt die erste Bank herein.

```ignore
let mut found = expansion::find().expect("an expansion");
let pages = expansion::Banks::new(found.claim("text", 64 * 1024)?, 0x8000, 8192);
assert_eq!(pages.count(), 8);
# Ok::<(), expansion::Error>(())
```

Bricht ab, wenn `size` 0 ist, wenn der Bereich kürzer ist als eine Bank oder wenn das Fenster über `$FFFF` hinausreicht
oder im Programm, seinem Stack oder den ersten 512 Bytes liegt.

<!-- entry: c64_expansion::Banks::shown en:056fcab83f07b4b0 -->
Die Bank im Fenster, oder `None` vor dem ersten [`switch`](Banks::switch).

```ignore
let mut found = expansion::find().expect("an expansion");
let mut banks = expansion::Banks::new(found.claim("text", 8192)?, 0x8000, 4096);
banks.switch(1);
assert_eq!(banks.shown(), Some(1));
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Banks::switch en:5365f9c5f9294fd6 -->
Zeigt Bank `n` im Fenster. Die Bank, die dort war, geht zuerst zurück in die Erweiterung, wenn für sie
[`changed`](Banks::changed) aufgerufen wurde. Auf die Bank umzuschalten, die schon gezeigt wird, tut nichts.

```ignore
let mut found = expansion::find().expect("an expansion");
let mut banks = expansion::Banks::new(found.claim("text", 64 * 1024)?, 0x8000, 4096);
banks.switch(0);
mem::ram_write(0x8000, b'A');
banks.changed();
banks.switch(1); // bank 0, with its 'A', goes back first
# Ok::<(), expansion::Error>(())
```

Bricht ab, wenn `n` nicht kleiner ist als [`count`](Banks::count).

<!-- entry: c64_expansion::Error en:054d3e4d68510a5c -->
Was beim Beanspruchen von Speicher schiefging.

```ignore
let mut found = expansion::find().expect("an expansion");
match found.claim("levels", 32 * 1024) {
    Ok(levels) => println!("{} bytes for the levels", levels.len()),
    Err(expansion::Error::Full) => println!("not that much"),
    Err(expansion::Error::TooMany) => println!("too many claims: release one"),
    Err(expansion::Error::OtherLength { len }) => println!("claimed before with {len} bytes"),
    Err(expansion::Error::Name) => println!("a name of 1 to 8 characters"),
}
```

<!-- entry: c64_expansion::Error::Full en:2b3a974e49cdb51c -->
Kein freies Stück der Erweiterung ist so lang: [`Expansion::free`] sagt, wie viel es gibt.

<!-- entry: c64_expansion::Error::Name en:917efec2172d51b1 -->
Ein Name muss 1 bis 8 druckbare ASCII-Zeichen haben, ohne Leerzeichen.

<!-- entry: c64_expansion::Error::OtherLength en:7d1e008b8353a50f -->
Der Name wurde schon vorher mit einer anderen Länge beansprucht, `len` Bytes: Nehmen Sie [`Expansion::claimed`], oder
geben Sie ihn zuerst frei.

<!-- entry: c64_expansion::Error::TooMany en:2d036f30ff21177c -->
Schon 15 Teile sind beansprucht: Geben Sie einen frei, mit [`Expansion::release`].

<!-- entry: c64_expansion::Expansion en:026f315947fce45c -->
Eine Erweiterung, die eingesteckt ist: das, was [`find`] liefert.

```ignore
if let Some(found) = expansion::find() {
    println!("{} KB", found.size() / 1024);
}
```

<!-- entry: c64_expansion::Expansion::claim en:eb2bd8189f683e4d -->
Ein Teil von `len` Bytes für Ihr Programm, gefunden über seinen Namen (1 bis 8 Zeichen): derselbe Teil wieder für
jeden, der mit demselben Namen und derselben Länge fragt, auch für ein anderes Programm nach einem Reset. `len` wird auf
ganze Seiten zu 256 Bytes aufgerundet.

```ignore
let mut found = expansion::find().expect("an expansion");
let levels = found.claim("levels", 32 * 1024)?;
# Ok::<(), expansion::Error>(())
```

Fehler: [`Error::Full`], wenn kein freies Stück so lang ist, [`Error::TooMany`], wenn schon 15 Teile beansprucht sind,
[`Error::OtherLength`], wenn der Name mit einer anderen Länge beansprucht wurde (nehmen Sie
[`claimed`](Expansion::claimed), um den Teil so zu bekommen, wie er ist), [`Error::Name`] für einen leeren, zu langen
oder nicht druckbaren Namen.

Wird in einer Erweiterung ohne unseren Katalog zum ersten Mal etwas beansprucht, schreibt das einen neuen in ihre erste
Seite: Was vorher dort war (von einem anderen Programm), wird nicht mehr beachtet.

<!-- entry: c64_expansion::Expansion::claim_number en:cb47088321be73fe -->
Eintrag Nummer `n` (0 bis 14) des Katalogs: sein Name und sein Teil, oder `None` für einen freien Eintrag. Für ein
Programm, das zeigt, was in der Erweiterung liegt.

```ignore
let found = expansion::find().expect("an expansion");
for n in 0..15 {
    if let Some((name, part)) = found.claim_number(n) {
        println!("{:8} {:7} bytes", core::str::from_utf8(&name).unwrap_or("?"), part.len());
    }
}
```

<!-- entry: c64_expansion::Expansion::claimed en:690a7adb8a4dc0dd -->
Der Teil, der mit diesem Namen beansprucht wurde, wie lang er auch ist; `None`, wenn es keinen gibt.

```ignore
let found = expansion::find().expect("an expansion");
if let Some(r) = found.claimed("levels") {
    println!("still there from before: {} bytes", r.len());
}
```

<!-- entry: c64_expansion::Expansion::free en:4acefe3c188ef7bc -->
Der größte Teil, den ein [`claim`](Expansion::claim) noch bekommen könnte, in Bytes.

```ignore
let mut found = expansion::find().expect("an expansion");
let all = found.free();
let disk = found.claim("disk", all)?;
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Expansion::kind en:96b4bb3a4297958f -->
Eine REU oder eine GeoRAM.

```ignore
let fast = expansion::find().is_some_and(|e| e.kind() == expansion::Kind::Reu);
```

<!-- entry: c64_expansion::Expansion::release en:2ecc3477816b9c96 -->
Gibt einen beanspruchten Teil frei: Von jetzt an kann ein anderer, der etwas beansprucht, seinen Speicher bekommen.
`false`, wenn nichts mit diesem Namen beansprucht war. Die Bytes darin bleiben, bis jemand anderes dorthin schreibt.

```ignore
let mut found = expansion::find().expect("an expansion");
found.release("levels");
```

<!-- entry: c64_expansion::Expansion::size en:415a3c7fc7eb0920 -->
Wie viele Bytes Speicher sie hat: 131.072 bei einer 1700, 524.288 bei einer 1750 oder einer GeoRAM, bis zu 16.777.216.

```ignore
if let Some(e) = expansion::find() {
    println!("{} KB", e.size() / 1024);
}
```

<!-- entry: c64_expansion::Kind en:843c00a4e9fddf2a -->
Welche Art von Erweiterung.

```ignore
match expansion::find().map(|e| e.kind()) {
    Some(expansion::Kind::Reu) => println!("an REU: fast copies"),
    Some(expansion::Kind::GeoRam) => println!("a GeoRAM: a window at $DE00"),
    None => println!("no expansion"),
}
```

<!-- entry: c64_expansion::Kind::GeoRam en:4351c600cb46dff4 -->
Eine GeoRAM oder ein Nachbau (NeoRAM, ...): 512 KB bis 4 MB, eine Seite auf einmal bei `$DE00`.

<!-- entry: c64_expansion::Kind::Reu en:a13b9e99c565073e -->
Eine RAM Expansion Unit: Commodore 1700, 1764, 1750 und Nachbauten bis zu 16 MB. Kopiert per DMA.

<!-- entry: c64_expansion::Records en:ad56871c00372421 -->
Eine Liste von Werten eines Typs in einer Erweiterung: angehängt, gelesen und geändert über ihre Nummer, ab 0. Tausende
Zeilen für eine Liste, die Einträge einer Bestenliste, die Wörter eines Wörterbuchs: Nichts davon belegt den eigenen
Speicher des C64.

```ignore
#[derive(Clone, Copy)]
struct Score {
    name: [u8; 8],
    points: u32,
}

let mut found = expansion::find().expect("an expansion");
let mut scores: expansion::Records<Score> = expansion::Records::new(found.claim("scores", 64 * 1024)?);
scores.push(&Score { name: *b"HAL     ", points: 9000 });
let best = scores.get(0);
# Ok::<(), expansion::Error>(())
```

Ein Datensatz sind die Bytes des Werts, `size_of::<T>()` davon, einer nach dem anderen in der Region: Datensatz `n` liegt
bei `n * size_of::<T>()`. Einen zu lesen ist also eine einzige Kopie: mit einer REU etwa 720 Takte plus einen pro Byte,
mit einem GeoRAM 1.460 plus 16 pro Byte ([wie lange es dauert](Region#how-long-it-takes)).

**Die Liste beginnt in jedem Programm leer**, auch wenn die Region noch Datensätze von vor einem Reset enthält: Die
könnten von einem anderen Typ sein, und Rust darf nie einen Wert sehen, der aus Bytes besteht, die keiner sind. Für Daten,
die das Programm überdauern, schreiben Sie sie auf eine Diskette (oder die RAM-Disk).

`T` sind einfache Daten: Zahlen, Arrays, `Copy`-Strukturen daraus. Eine Referenz oder ein Zeiger darin käme als dieselbe
Adresse zurück, und die stimmt nur, solange das Programm läuft.

<!-- entry: c64_expansion::Records::clear en:38bf0ac1ed79ee74 -->
Vergisst alle Datensätze: Die Liste ist wieder leer.

```ignore
# let mut found = expansion::find().expect("an expansion");
let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
numbers.push(&64);
numbers.clear();
assert!(numbers.is_empty());
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Records::get en:15e20c863dee68c2 -->
Datensatz `n`; `None`, wenn es keinen mit dieser Nummer gibt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
numbers.push(&1541);
assert_eq!(numbers.get(0), Some(1541));
assert_eq!(numbers.get(1), None);
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Records::is_empty en:4e13d0caeb10dd3d -->
Ob es keine gibt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
assert!(numbers.is_empty());
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Records::len en:363ef67c4e1e6c80 -->
Wie viele Datensätze es gibt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
numbers.push(&64);
assert_eq!(numbers.len(), 1);
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Records::new en:a7e99b0f25c971ea -->
Eine leere Liste in `region`, mit Platz für `region.len() / size_of::<T>()` Datensätze.

```ignore
let mut found = expansion::find().expect("an expansion");
let words: expansion::Records<[u8; 16]> = expansion::Records::new(found.claim("words", 256 * 1024)?);
assert_eq!(words.room(), 16384);
# Ok::<(), expansion::Error>(())
```

Panik, wenn `T` keine Bytes hat oder mehr als 65.535.

<!-- entry: c64_expansion::Records::push en:2d678ef4c395a404 -->
Hängt einen Datensatz an und gibt seine Nummer zurück. `None`, wenn die Region voll ist.

```ignore
# let mut found = expansion::find().expect("an expansion");
let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
assert_eq!(numbers.push(&1541), Some(0));
assert_eq!(numbers.push(&1571), Some(1));
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Records::room en:cb1afba4d4214c10 -->
Wie viele Datensätze die Region fasst.

```ignore
# let mut found = expansion::find().expect("an expansion");
let numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
assert_eq!(numbers.room(), 512);
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Records::set en:4664eb063ccb2117 -->
Ändert Datensatz `n`. `false`, wenn es keinen mit dieser Nummer gibt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let mut numbers: expansion::Records<u16> = expansion::Records::new(found.claim("numbers", 1024)?);
numbers.push(&1540);
numbers.set(0, &1541);
assert_eq!(numbers.get(0), Some(1541));
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Region en:66536be9522b0527 -->
Ein Teil des Speichers der Erweiterung: von [`Expansion::claim`](crate::Expansion::claim), oder ein Teil eines anderen
Bereichs ([`part`](Region::part)).

Stellen darin zählen ab 0 (`at`), bis [`len`](Region::len). Jede Methode bewegt Bytes zwischen dem Bereich und dem C64:

| aus dem C64 | in die Erweiterung | aus ihr heraus | getauscht | verglichen |
|---|---|---|---|---|
| Speicher, über die Adresse (auch unter den ROMs und den Chips) | [`stash`](Region::stash) | [`fetch`](Region::fetch) | [`swap`](Region::swap) | [`verify`](Region::verify) |
| Rust-Daten | [`write`](Region::write) | [`read`](Region::read) | | |
| Chips und Farb-RAM | [`stash_io`](Region::stash_io) | [`fetch_io`](Region::fetch_io) | | |

```ignore
let mut found = expansion::find().expect("an REU or a GeoRAM");
let screens = found.claim("screens", 8 * 1024)?;
screens.stash(0, 0x0400, 1000);  // the text screen into the expansion
screen::clear();
screens.fetch(0, 0x0400, 1000);  // and back
# Ok::<(), expansion::Error>(())
```

Ein Bereich ist nur eine Beschreibung (wo und wie lang): Ihn zu kopieren kostet nichts, und zwei Kopien meinen
denselben Speicher. Bytes zu bewegen ist nichts für Interrupt-Handler, und Interrupts warten, solange es geschieht.

# Wie lange es dauert {#how-long-it-takes}

Gemessen in den Testprogrammen `expansion_reu` und `expansion_georam`, bei abgeschaltetem Bildschirm (sonst nimmt sich
der VIC einige Takte), mit 4 KB auf einmal:

| | zum Start | stash, fetch | unter den Chips | swap | verify | fill |
|---|---|---|---|---|---|---|
| REU | 720 Takte | 1,1 pro Byte | 1,1 | 2,2 | 1,1 | 1,3 |
| GeoRAM | 1.460 Takte | 15,8 pro Byte | 26 | 29 | 16,8 | 11,2 |

Ein Textbildschirm mit 1.000 Bytes ist also von einer REU in etwa 2.000 Takten zurück, einem Zehntel eines Bildes; von
einer GeoRAM in etwa 17.000, dem größten Teil eines Bildes. Der Start ist vor allem Rust: den Bereich prüfen und die
Stelle berechnen.

<!-- entry: c64_expansion::Region::fetch en:484e8d2c1e536cc8 -->
Kopiert `len` Bytes aus dem Bereich ab `at` in den Speicher des C64 an `address`. Es schreibt immer ins RAM, auch
unter BASIC, dem KERNAL und den Chips (FETCH in BASIC 7).

```ignore
let mut found = expansion::find().expect("an expansion");
let keep = found.claim("screen", 1000)?;
keep.stash(0, 0x0400, 1000);
screen::clear();
keep.fetch(0, 0x0400, 1000);
# Ok::<(), expansion::Error>(())
```

So schnell wie [`stash`](Region::stash). Bricht ab, wo `stash` abbricht, und wenn `address` im Programm selbst, seinem
Stack oder den ersten 512 Bytes des Speichers liegt (wie [`mem::ram_copy_in`](c64_mem::ram_copy_in)).

<!-- entry: c64_expansion::Region::fetch_io en:4c1f6b708b917bd4 -->
Kopiert `len` Bytes aus dem Bereich nach `address`, so wie der Prozessor es jetzt sieht: ins Farb-RAM oder in die
Register der Chips.

```ignore
let mut found = expansion::find().expect("an expansion");
let keep = found.claim("screen", 2048)?;
keep.fetch(0, 0x0400, 1000);
keep.fetch_io(1024, 0xD800, 1000);
# Ok::<(), expansion::Error>(())
```

Bricht ab wie [`fetch`](Region::fetch).

<!-- entry: c64_expansion::Region::fill en:1313f03a97af0b2b -->
Füllt `len` Bytes des Bereichs ab `at` mit `value`. Eine REU braucht 1,3 Takte pro Byte, eine GeoRAM 11.

```ignore
let mut found = expansion::find().expect("an expansion");
let r = found.claim("empty", 64 * 1024)?;
r.fill(0, r.len(), 0);
# Ok::<(), expansion::Error>(())
```

Bricht ab, wenn `at + len` hinter dem Ende des Bereichs liegt.

<!-- entry: c64_expansion::Region::is_empty en:43b2ce8dc893fb2e -->
Nie: Ein Bereich hat mindestens eine Seite. (Clippy möchte es neben [`len`](Region::len) haben.)

```ignore
let mut found = expansion::find().expect("an expansion");
assert!(!found.claim("notes", 1)?.is_empty());
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Region::len en:deafd339ea6245e1 -->
Wie viele Bytes er hat: immer ein Vielfaches von 256.

```ignore
let mut found = expansion::find().expect("an expansion");
let r = found.claim("notes", 1000)?;
assert_eq!(r.len(), 1024); // rounded up to whole pages
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Region::part en:09a9b98dfcc0253a -->
Ein Teil dieses Bereichs: `len` Bytes ab `at`, beides auf Seiten gerundet (`at` ab, das Ende auf). Um einen
beanspruchten Teil auf mehrere Zwecke aufzuteilen.

```ignore
let mut found = expansion::find().expect("an expansion");
let all = found.claim("game", 64 * 1024)?;
let levels = all.part(0, 48 * 1024);
let music = all.part(48 * 1024, 16 * 1024);
# Ok::<(), expansion::Error>(())
```

Bricht ab, wenn der Teil nicht innerhalb des Bereichs liegt.

<!-- entry: c64_expansion::Region::read en:e06978f8d603c1e1 -->
Kopiert Bytes aus dem Bereich ab `at` in Rust-Daten: so viele, wie `into` fasst.

```ignore
let mut found = expansion::find().expect("an expansion");
let names = found.claim("names", 4096)?;
names.write(0, b"Commodore");
let mut back = [0u8; 9];
names.read(0, &mut back);
assert!(&back == b"Commodore");
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Region::start en:f62521d09567fe26 -->
Wo er in der Erweiterung beginnt, in Bytes ab ihrem ersten. Für Experten, die die Register von
[`reu`](crate::reu) oder [`georam`](crate::georam) selbst programmieren.

```ignore
let mut found = expansion::find().expect("an expansion");
let r = found.claim("table", 256)?;
let bank = (r.start() >> 16) as u8;
# Ok::<(), expansion::Error>(())
```

<!-- entry: c64_expansion::Region::stash en:15d1da4c97c409d5 -->
Kopiert `len` Bytes des Speichers des C64 ab `address` in den Bereich an `at`. Was es liest, ist immer das RAM, auch
unter BASIC, dem KERNAL und den Chips (`$A000`, `$D000`, `$E000`), wo `c64-ui` das Bild seines Desktops ablegt. Commodores
BASIC 7 nannte das STASH.

```ignore
let mut found = expansion::find().expect("an expansion");
let keep = found.claim("screen", 1000)?;
keep.stash(0, 0x0400, 1000);
# Ok::<(), expansion::Error>(())
```

**Wie lange:** Eine REU kopiert ein Byte pro Takt, dazu etwa 720 Takte für den Start; eine GeoRAM etwa 16 Takte pro
Byte (26 unter den Chips), dazu 1.460 (siehe [wie lange es dauert](Region#how-long-it-takes)).

Bricht ab, wenn `at + len` hinter dem Ende des Bereichs liegt oder `address + len` hinter `$FFFF`.

<!-- entry: c64_expansion::Region::stash_io en:6dac138f75a1445b -->
Kopiert `len` Bytes ab `address`, so wie der Prozessor es jetzt sieht, Chips und Farb-RAM eingeschlossen, in den
Bereich. Für das Farb-RAM bei `$D800`, das [`stash`](Region::stash) nicht erreicht (es liest das RAM darunter).

```ignore
let mut found = expansion::find().expect("an expansion");
let keep = found.claim("screen", 2048)?;
keep.stash(0, 0x0400, 1000);
keep.stash_io(1024, 0xD800, 1000); // the colours: only the low 4 bits of each byte mean something
# Ok::<(), expansion::Error>(())
```

Bricht ab wie [`stash`](Region::stash).

<!-- entry: c64_expansion::Region::swap en:7e3ab274e2e44ce4 -->
Tauscht `len` Bytes des Bereichs ab `at` mit dem Speicher des C64 an `address` (auch RAM unter den ROMs und den
Chips): Was im C64 war, ist jetzt im Bereich, und umgekehrt. Für zwei Bildschirme, die sich abwechseln.

```ignore
let mut found = expansion::find().expect("an expansion");
let other = found.claim("other", 1000)?;
other.swap(0, 0x0400, 1000); // the other screen in, this one out
# Ok::<(), expansion::Error>(())
```

Eine REU braucht 2,2 Takte pro Byte, eine GeoRAM 29. Bricht ab wie [`fetch`](Region::fetch).

<!-- entry: c64_expansion::Region::verify en:ba82434242d11bad -->
Ob `len` Bytes des Bereichs ab `at` dieselben sind wie im Speicher des C64 (RAM) an `address`.

```ignore
let mut found = expansion::find().expect("an expansion");
let keep = found.claim("screen", 1000)?;
keep.stash(0, 0x0400, 1000);
assert!(keep.verify(0, 0x0400, 1000));
# Ok::<(), expansion::Error>(())
```

Eine REU vergleicht etwa ein Byte pro Takt, eine GeoRAM eines in 17 Takten; beide hören beim ersten Unterschied auf.
Bricht ab wie [`stash`](Region::stash).

<!-- entry: c64_expansion::Region::window en:78b657e4c2152811 -->
Das Fenster einer GeoRAM, das Seite `page` dieses Bereichs zeigt: 256 Bytes zum direkten Lesen und Schreiben, ohne
dass etwas kopiert wird. `None` bei einer REU, die kein Fenster hat.

```ignore
let mut found = expansion::find().expect("an expansion");
let mut r = found.claim("pages", 4096)?;
if let Some(page) = r.window(3) {
    page[0] = 42; // lands in the GeoRAM
}
# Ok::<(), expansion::Error>(())
```

Das Fenster bleibt auf dieser Seite, bis etwas anderes aus diesem Crate die GeoRAM benutzt. Bricht ab, wenn `page` nicht
kleiner ist als die Zahl der Seiten des Bereichs (seine Länge / 256).

<!-- entry: c64_expansion::Region::write en:0151737594bbab6f -->
Kopiert Rust-Daten in den Bereich ab `at`.

```ignore
let mut found = expansion::find().expect("an expansion");
let names = found.claim("names", 4096)?;
names.write(0, b"Commodore");
# Ok::<(), expansion::Error>(())
```

So schnell wie [`stash`](Region::stash). Bricht ab, wenn die Daten ab `at` nicht in den Bereich passen.

<!-- entry: c64_expansion::find en:56c8cd60ab4ea837 -->
Sucht nach einer REU, dann nach einer GeoRAM, und findet heraus, wie viel Speicher sie hat. `None`, wenn keine da ist.

```ignore
match expansion::find() {
    Some(found) => println!("{:?} with {} KB", found.kind(), found.size() / 1024),
    None => println!("no expansion: the program works without"),
}
```

Was in der Erweiterung war, bleibt: Der Test schreibt an ein paar Stellen zwei Bytes und legt zurück, was dort war.
Beim ersten Mal dauert es ein paar tausend Takte; danach wird die Antwort aufbewahrt.

Für Experten: Eine REU ist da, wenn `$DF02`–`$DF05` behalten, was hineingeschrieben wird; eine GeoRAM, wenn zwei Seiten
ihres Fensters zwei Muster behalten. Die Größe: zwei Bytes in die ersten Bytes der Bänke (64 KB) oder Blöcke (16 KB)
255, 127, ..., 3, 1, 0, in dieser Reihenfolge, dann von 0 aufwärts zurückgelesen; die erste Stelle, deren Bytes nicht
zurückkommen, ist das Ende. Kleinere Erweiterungen wiederholen ihren Speicher weiter oben oder haben dort keinen, und
beides zeigt sich so.

<!-- entry: c64_expansion::georam en:681e8fa865b9ca92 -->
Die Register der GeoRAM, für Experten: Der Rest dieses Crates benutzt sie für Sie.

Eine GeoRAM (der Speicher von Berkeley Softworks für GEOS, und seine Nachbauten wie die NeoRAM) hat keinen Chip, der
von selbst kopiert. Stattdessen zeigt sie eine **Seite** von 256 Bytes ihres Speichers bei [`WINDOW`], `$DE00`–`$DEFF`,
wo der Prozessor sie liest und schreibt wie gewöhnlichen Speicher. Zwei Register wählen die Seite: [`BLOCK`], einen
Block von 16 KB, und [`PAGE`], eine der 64 Seiten darin. Das ist Bankumschaltung in ihrer reinsten Form: Nichts wird
kopiert, der Speicher selbst wechselt. Beide Register lassen sich nur schreiben; sie zu lesen liefert nichts
Brauchbares.

```ignore
use c64::expansion::georam;
georam::BLOCK.write(2); // from 32 KB on
georam::PAGE.write(5);  // + 5 × 256 bytes
// SAFETY: the window is memory of the GeoRAM.
unsafe { core::ptr::write_volatile(georam::WINDOW as *mut u8, 64) };
```

<!-- entry: c64_expansion::georam::BLOCK en:64a8eaae248cc25a -->
`$DFFF`, nur zum Schreiben: welcher Block von 16 KB, 0 bis 31 bei einer GeoRAM mit 512 KB, 0 bis 255 bei einer mit
4 MB.

```ignore
c64::expansion::georam::BLOCK.write(0);
```

<!-- entry: c64_expansion::georam::PAGE en:4bd35b799a70f341 -->
`$DFFE`, nur zum Schreiben: welche Seite des Blocks im Fenster erscheint, 0 bis 63.

```ignore
c64::expansion::georam::PAGE.write(63); // the last page of the block
```

<!-- entry: c64_expansion::georam::WINDOW en:14c1f1aca28e3988 -->
`$DE00`: wo die gewählte Seite erscheint, 256 Bytes.

```ignore
let first = unsafe { core::ptr::read_volatile(c64::expansion::georam::WINDOW as *const u8) };
```

<!-- entry: c64_expansion::ramdisk en:4718922f7dbf3aee -->
Eine RAM-Disk in der Erweiterung: Dateien mit Namen wie auf einer Diskette, zweihundertmal so schnell (ADR 0083).

**Neu beim C64?** Ein Diskettenlaufwerk ist langsam: Eine 1541 liest etwa 400 Bytes in der Sekunde. Eine REU oder ein
GeoRAM fasst so viel wie ein Stapel Disketten, und nichts davon geht verloren, wenn ein Programm endet oder der C64
zurückgesetzt wird; nur Ausschalten löscht es. Eine RAM-Disk nutzt diesen Speicher so, wie Programme schon eine Diskette
nutzen: Dateien mit Namen, ein Inhaltsverzeichnis, Laden und Speichern. Kopieren Sie Ihre Arbeit auf eine echte Diskette
([`RamDisk::copy_to_drive`]), bevor der Strom weg ist.

```ignore
let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.save("picture", 0x2000, 8000)?;
ram.load("picture")?;
# Ok::<(), disk::Error>(())
```

# Was Sie wo finden {#where-to-find-what}

| Sie möchten | Schauen Sie hier |
|---|---|
| die RAM-Disk, neu angelegt, wenn es keine gibt | [`RamDisk::open`], [`RamDisk::on`] |
| Speicher speichern und laden, wie mit LOAD und SAVE | [`RamDisk::save`], [`RamDisk::load`], [`RamDisk::load_to`] |
| eine Datei Stück für Stück lesen und schreiben, an jeder Stelle | [`File`] ([`RamDisk::create`], [`RamDisk::open_file`]) |
| sehen, was darauf ist | [`RamDisk::directory`], [`RamDisk::free_blocks`] |
| löschen und umbenennen; eine Datei reparieren, deren Programm beim Schreiben anhielt | [`RamDisk::delete`], [`RamDisk::rename`], [`RamDisk::finish`] |
| Dateien von einem Diskettenlaufwerk und auf eines kopieren | [`RamDisk::copy_from_drive`], [`RamDisk::copy_to_drive`] |
| `LOAD"NAME",12`, `SAVE"NAME",12`, `OPEN 2,12,2`: die RAM-Disk als Laufwerk des KERNAL | [`RamDisk::install_drive`], [`remove_drive`] |

# Wie sie gespeichert ist {#how-it-is-stored}

In Blöcken von 256 Bytes, alle für Daten: Anders als eine 1541, die den Verweis auf den nächsten Block einer Datei im
Block selbst aufbewahrt (und darum 254 Datenbytes in jedem hat), stehen die Verweise in einer eigenen Tabelle.

- **Block 0:** `C64RSRD` und die Version, 1; die Zahl der Blöcke, wie viele frei sind, wo nach einem freien zu suchen
  ist, der erste Block des Inhaltsverzeichnisses; der Name der Disk.
- **Ab Block 1 die Tabelle**, 2 Bytes für jeden Block: der nächste Block der Datei, 0, wenn der Block frei ist, `$FFFF`
  nach dem letzten. 512 Blöcke für eine Disk von 16 MB.
- **Das Inhaltsverzeichnis**, eine Kette von Blöcken wie die einer Datei, mit 8 Einträgen von 32 Bytes in jedem: der Typ
  (wie im Inhaltsverzeichnis einer 1541: `$81` SEQ, `$82` PRG, `$83` USR, Bit 7 gelöscht, solange sie geschrieben
  wird), der erste Block, die Länge in Bytes (3 Bytes) und ab Byte 16 der Name, 16 Zeichen in PETSCII, danach `$A0`.

Namen folgen den Regeln von [`disk`](c64_kernal::disk#file-names) im KERNAL: bis zu 16 Zeichen, kleine und große
Buchstaben gelten gleich, `*` am Ende eines Namens zum Lesen steht für den Rest.

<!-- entry: c64_expansion::ramdisk::Directory en:4a0d8e0bbe49a9ac -->
Die Dateien einer RAM-Disk, eine nach der anderen: das, was [`RamDisk::directory`] liefert.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let files = ram.directory().count();
```

<!-- entry: c64_expansion::ramdisk::Entry en:1b1b9bd3838000c2 -->
Eine Datei im Inhaltsverzeichnis einer RAM-Disk: das, was [`RamDisk::directory`] liefert.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
for entry in ram.directory() {
    println!("{:16} {:?} {}", entry.name(), entry.file_type(), entry.len());
}
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::Entry::file_type en:7c21f3a046e7d54e -->
Ihr Typ: SEQ, PRG oder USR.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let texts = ram.directory().filter(|e| e.file_type() == expansion::ramdisk::FileType::Seq).count();
```

<!-- entry: c64_expansion::ramdisk::Entry::is_empty en:661a9758a0f508c6 -->
Ob sie keine Bytes hat.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let empty = ram.directory().filter(|e| e.is_empty()).count();
```

<!-- entry: c64_expansion::ramdisk::Entry::is_finished en:8bae37f8700d9506 -->
Ob sie fertig ist: `false`, während ein [`File`] sie schreibt, und wenn das Programm anhielt, bevor sie geschlossen war
(eine 1541 zeigt dann ein `*`). [`RamDisk::delete`] entfernt eine solche Datei.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
for e in ram.directory().filter(|e| !e.is_finished()) {
    println!("{} was never finished", e.name());
}
```

<!-- entry: c64_expansion::ramdisk::Entry::len en:1d05f2db49e5475f -->
Wie viele Bytes sie hat: bei einer PRG-Datei die zwei ihrer Adresse mitgezählt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let bytes: u32 = ram.directory().map(|e| e.len()).sum();
```

<!-- entry: c64_expansion::ramdisk::Entry::name en:9c92a6ca9226823d -->
Der Name der Datei, wie er gegeben wurde (kleine Buchstaben für die Buchstaben, die ein C64 als große zeigt).

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let names_with_a = ram.directory().filter(|e| e.name().starts_with('a')).count();
```

<!-- entry: c64_expansion::ramdisk::File en:983c799ec7c928da -->
Eine Datei auf der RAM-Disk, offen zum Lesen und Schreiben Stück für Stück, an jeder Stelle: [`RamDisk::create`],
[`RamDisk::open_file`], [`RamDisk::append`].

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut log = ram.create("log").expect("a new file");
log.write(b"started")?;
log.close();
# Ok::<(), disk::Error>(())
```

Solange eine Datei geschrieben wird und wächst, zeigt das Inhaltsverzeichnis sie als unfertig, wie eine 1541 mit
einem `*`; [`close`](File::close) (oder das Ende der Variablen) macht sie fertig. Wer Bytes innerhalb einer Datei
überschreibt, lässt sie fertig: Ihre Länge im Inhaltsverzeichnis stimmt ja noch, auch wenn das Programm endet, bevor es
die Datei schließt. Öffnen Sie jede Datei nur einmal zur Zeit: Zwei
`File`s, die dieselbe Datei schreiben, wissen nichts voneinander.

<!-- entry: c64_expansion::ramdisk::File::close en:ff090f82368ca288 -->
Macht die Datei fertig: Ihre Länge kommt ins Inhaltsverzeichnis, und das Inhaltsverzeichnis zeigt sie als fertig. Das
Ende der Variablen tut dasselbe; dies sagt es dort, wo man es sieht.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut f = ram.create("numbers").expect("a new file");
f.write(&[1, 2, 3])?;
f.close();
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::File::flush en:f5b1c4d65391f361 -->
Schreibt die Länge der Datei jetzt ins Inhaltsverzeichnis, wie [`close`](File::close) es tut, und lässt sie offen:
Hält das Programm später an, ist die Datei bis hierher ganz, und fertig.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut log = ram.append("log")?;
log.write(b"started\r")?;
log.flush();
# Ok::<(), disk::Error>(())
```

Nur eine Datei, die gewachsen ist, braucht das: Wer Bytes in ihr überschreibt, lässt sie ohnehin fertig.

<!-- entry: c64_expansion::ramdisk::File::is_empty en:db96ee3177f10a48 -->
Ob die Datei keine Bytes hat.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
assert!(ram.create("new").expect("a new file").is_empty());
```

<!-- entry: c64_expansion::ramdisk::File::len en:9e71661ff72b7ac4 -->
Wie viele Bytes die Datei hat.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let f = ram.open_file("notes")?;
println!("{} bytes", f.len());
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::File::position en:c69d44910b3ede69 -->
Wo die Datei gerade steht: die Stelle des nächsten Bytes, das gelesen oder geschrieben wird.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut f = ram.open_file("notes")?;
let mut b = [0u8; 10];
f.read(&mut b)?;
assert_eq!(f.position(), 10);
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::File::read en:74e26bd0419c84ce -->
Liest die nächsten Bytes nach `buffer` und gibt ihre Zahl zurück: so viele, wie hineinpassen, weniger am Ende der Datei,
0 danach.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut f = ram.open_file("notes")?;
let mut buffer = [0u8; 64];
while f.read(&mut buffer)? > 0 {}
# Ok::<(), disk::Error>(())
```

64 Bytes dauern 1.800 Takte mit einer REU, 3.000 mit einem GeoRAM; weiter in den nächsten Block der Datei etwa 420
oder 670 mehr (siehe [`RamDisk`]). Ein `Err` kommt nur von einer beschädigten Disk ([`Error::ReadError`]).

<!-- entry: c64_expansion::ramdisk::File::seek en:1cc1b18642aa302a -->
Geht zu Byte `at` der Datei, für das nächste [`read`](File::read) oder [`write`](File::write); an ihr Ende, wenn `at`
dahinter liegt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut scores = ram.open_file("scores")?;
scores.seek(10 * 4);
scores.write(&9000u32.to_le_bytes())?;
# Ok::<(), disk::Error>(())
```

Zurück oder um mehr als einen Block vorwärts folgt es den Blöcken der Datei von ihrem ersten an (oder von dort, wo sie
steht): etwa 420 Takte für jeden mit einer REU, 670 mit einem GeoRAM (gemessen über 27 Blöcke).

<!-- entry: c64_expansion::ramdisk::File::write en:7fb7c08b26dcd442 -->
Schreibt `data` dort, wo die Datei gerade steht (siehe [`seek`](File::seek)): über das, was dort ist, und weiter an ihrem
Ende.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut f = ram.create("numbers").expect("a new file");
f.write(&[1, 2, 3])?;
# Ok::<(), disk::Error>(())
```

[`Error::DiskFull`], wenn kein Block dafür frei ist; was passte, ist geschrieben, und die Datei bleibt benutzbar. So
schnell wie [`read`](File::read).

<!-- entry: c64_expansion::ramdisk::FileType en:d6e6d771d52777f0 -->
Der Typ einer Datei, wie ihn das Inhaltsverzeichnis einer 1541 zeigt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
use expansion::ramdisk::FileType;
for e in ram.directory() {
    let kind = match e.file_type() {
        FileType::Seq => "SEQ",
        FileType::Prg => "PRG",
        FileType::Usr => "USR",
    };
    println!("{:16} {kind}", e.name());
}
```

<!-- entry: c64_expansion::ramdisk::FileType::Prg en:c632cbda4bce96cf -->
Ein Programm, oder Daten mit der Adresse, an die sie gehören, in ihren ersten zwei Bytes: das, was [`RamDisk::save`]
anlegt.

<!-- entry: c64_expansion::ramdisk::FileType::Seq en:d2891e94bc34d171 -->
Daten, ein Byte nach dem anderen: das, was [`RamDisk::create`] anlegt.

<!-- entry: c64_expansion::ramdisk::FileType::Usr en:8aac76ca3be646e1 -->
Ein Typ, den Programme für ihre eigenen Dateien verwenden.

<!-- entry: c64_expansion::ramdisk::RamDisk en:410140c1e77dc0dc -->
Eine RAM-Disk in einer Region der Erweiterung: das, was [`RamDisk::open`] liefert.

```ignore
let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
println!("{} blocks free", ram.free_blocks());
```

Wie eine [`Region`] ist sie nur eine Beschreibung: Kopien davon sind dieselbe Disk. Alles, was zählt, steht in der
Erweiterung, und darum ist es für das nächste Programm noch da.

**Wie schnell** (gemessen bei ausgeschaltetem Bild in den Testprogrammen `ramdisk_reu16m` und `ramdisk_georam`):

| | REU | GeoRAM | eine 1541 zum Vergleich |
|---|---|---|---|
| 8.000 Bytes speichern | 105.100 Takte (0,11 s) | 309.200 (0,31 s) | etwa 49 s |
| 8.000 Bytes laden | 48.000 Takte (0,05 s) | 168.400 (0,17 s) | etwa 22 s |
| 64 Bytes einer Datei lesen | 1.800 Takte | 3.000 | |
| jeder Eintrag des Inhaltsverzeichnisses, in dem ein Name gesucht wird | 372 Takte | 1.074 | |

Das meiste davon ist nicht das Kopieren, sondern die Schritte darum herum: Ein neuer Block braucht sechs Zugriffe auf
die Erweiterung (der Kopf, die Tabelle), jeder mit seinem eigenen Anlauf. Die Arbeit macht von Hand geschriebener
6502-Code, derselbe, den das KERNAL-Laufwerk benutzt (ADR 0083).

<!-- entry: c64_expansion::ramdisk::RamDisk::append en:3d369353395625d6 -->
Öffnet eine Datei, um an ihrem Ende mehr zu schreiben. Was dort steht, bleibt. Fehler wie bei
[`open_file`](RamDisk::open_file).

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut log = ram.append("log")?;
log.write(b"one more line\r")?;
log.close();
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::RamDisk::copy_from_drive en:c31ebe015911f5c0 -->
Kopiert eine Datei von einem Diskettenlaufwerk (8 bis 30) auf die RAM-Disk, mit ihrem Namen und Typ. Von dort lädt sie
zweihundertmal so schnell.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.copy_from_drive(8, "level 1")?;
# Ok::<(), disk::Error>(())
```

Die Fehler des Laufwerks wie bei [`file::load`](c64_kernal::file::load); [`Error::FileExists`], wenn die RAM-Disk eine
Datei mit diesem Namen hat, [`Error::Unfinished`] für eine mit `*` auf dem Laufwerk, [`Error::WrongType`] für eine
REL-Datei. Geht mittendrin etwas schief, behält die RAM-Disk nichts davon. Das gewählte Laufwerk
([`disk::select`]) bleibt, wie es war.

Es liest zuerst das Inhaltsverzeichnis des Laufwerks, für den Typ der Datei, dann die Datei: 302 Bytes dauerten von
einer 1541 4,1 Sekunden (gemessen in `kernal_disk_ramdisk_reu`), danach etwa 365 Bytes in der Sekunde, wie
[`file::load`](c64_kernal::file::load).

<!-- entry: c64_expansion::ramdisk::RamDisk::copy_to_drive en:0a98209ef5c13092 -->
Kopiert eine Datei der RAM-Disk auf eine Diskette in einem Laufwerk (8 bis 30), mit ihrem Namen und Typ: damit sie noch
da ist, wenn der C64 ausgeschaltet wird.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.copy_to_drive("level 1", 8)?;
# Ok::<(), disk::Error>(())
```

[`Error::NotFound`], wenn die RAM-Disk keine solche Datei hat; [`Error::DiskFull`], bevor etwas geschrieben ist, wenn
die Diskette keinen Platz dafür hat; die Fehler des Laufwerks wie bei [`file::save`](c64_kernal::file::save)
([`Error::FileExists`], [`Error::WriteProtected`], ...). Es fragt das Laufwerk, wie viele Blöcke frei sind, dann
schreibt es: 302 Bytes dauerten zu einer 1541 4,4 Sekunden (gemessen in `kernal_disk_ramdisk_reu`);
[`file::save`](c64_kernal::file::save) schreibt 1.000 in 6,1.

Eine 1541 kann eine Datei von 0 oder 1 Byte nicht so behalten, wie sie ist: Eine leere gibt sie mit einem RETURN darin
zurück, eine mit einem einzigen Byte mit vieren.

<!-- entry: c64_expansion::ramdisk::RamDisk::create en:d1046f8783804b98 -->
Legt eine neue Datei vom Typ SEQ zum Schreiben an. [`Error::FileExists`], wenn es eine mit diesem Namen gibt,
[`Error::BadName`] für einen Namen, der nicht erlaubt ist (hier kein `*`), [`Error::DiskFull`], wenn das
Inhaltsverzeichnis einen neuen Block braucht und keiner frei ist.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut notes = ram.create("notes").expect("a new file");
notes.write(b"Buy milk")?;
notes.close();
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::RamDisk::delete en:ecb36717fbbb71c1 -->
Löscht eine Datei und gibt ihre Blöcke frei: auch eine, die nie fertig wurde. [`Error::NotFound`], wenn es keine gibt;
ein Name, eine Datei (kein `*`).

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.delete("old notes")?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::RamDisk::finish en:b8ca601ee3291759 -->
Macht eine Datei fertig, die unfertig blieb, weil ihr Programm anhielt, während es schrieb: Die Datei behält, was sie
hatte, als sie zuletzt fertig war (nichts, wenn sie das nie war), und lässt sich wieder öffnen. [`Error::NotFound`],
wenn es keine gibt; ein Name, eine Datei (kein `*`). Eine fertige Datei bleibt, wie sie ist.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let log = match ram.open_file("log") {
    Err(disk::Error::Unfinished) => {
        ram.finish("log")?;
        ram.open_file("log")?
    }
    other => other?,
};
# Ok::<(), disk::Error>(())
```

Was danach geschrieben wurde, ist fort, seine Blöcke aber nicht: Sie bleiben bei der Datei, und Schreiben an ihrem Ende
verwendet sie wieder. [`delete`](RamDisk::delete) gibt sie alle frei.

<!-- entry: c64_expansion::ramdisk::RamDisk::directory en:7aa84f24751eccac -->
Die Dateien auf der Disk, in der Reihenfolge des Inhaltsverzeichnisses.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
for entry in ram.directory() {
    println!("{:16} {} bytes", entry.name(), entry.len());
}
```

<!-- entry: c64_expansion::ramdisk::RamDisk::format en:9434116bac0eb043 -->
Leert die Disk: Alle Dateien sind verloren.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.format();
assert_eq!(ram.directory().count(), 0);
```

Es schreibt den Kopf, die Tabelle und einen leeren Block für das Inhaltsverzeichnis, eine Seite nach der anderen:
293.000 Takte für 16 MB mit einer REU, eine Drittelsekunde (gemessen in `ramdisk_reu16m`).

<!-- entry: c64_expansion::ramdisk::RamDisk::free_blocks en:ddb1191ffd10e8b4 -->
Wie viele Blöcke von 256 Bytes frei sind.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
if ram.free_blocks() < 32 {
    println!("Less than 8 KB left");
}
```

<!-- entry: c64_expansion::ramdisk::RamDisk::install_drive en:22f62f3570c2046e -->
Macht die RAM-Disk zu einem Laufwerk des KERNAL mit der Nummer `device`: `LOAD"GAME",12` und `SAVE"GAME",12` laden und
speichern dann aus BASIC auf ihr, `OPEN`, `PRINT#` und `GET#` schreiben und lesen ihre Dateien, und ebenso jedes
Programm, das für seine Dateien den KERNAL benutzt.

```ignore
# #![no_std]
# #![no_main]
# use c64::prelude::*;
// The drive's 512 bytes at $CE00-$CFFF must stay free: the program's stack begins below them.
c64::main!(start, stack_top = 0xCE00);

fn start() {
    let mut found = expansion::find().expect("an expansion");
    let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    ram.install_drive(&mut found, 12).expect("room for the drive");
}
```

Das Laufwerk bleibt, wenn das Programm geendet hat, bis der C64 zurückgesetzt oder [`remove_drive`] aufgerufen wird;
ein zweites Installieren ersetzt es. Es braucht `$CE00`–`$CFFF` für sich (ein Programm, das dorthin schreibt, bringt den
C64 zum Absturz, sobald es das Laufwerk das nächste Mal benutzt) und 13 KB der Erweiterung (unter dem Namen `ramdrive`
beansprucht). Jedes LOAD, SAVE, OPEN und CLOSE und jedes 256. Byte einer Datei tauscht die 3,9 KB Code des Laufwerks bei
`$8800` mit dem, was dort steht, und danach zurück; LOAD, SAVE, OPEN einer Datei und der Fehlerkanal holen 2 KB mehr
dahinter, bis `$9FFF`. Interrupts warten so lange. Die anderen Bytes gehen direkt zwischen der Erweiterung und dem
Programm hin und her.

Das Laufwerk lädt und speichert, was eine 1541 kann: `LOAD"NAME",12,1` an die eigene Adresse der Datei, `,12` (oder
`,12,0`) an die von BASIC, VERIFY, `@:` vor einem Namen, um eine Datei zu ersetzen, `*` und `?` in Namen. Ein LOAD, das
`$CE00`–`$CFFF` überschreiben würde, hält mit ?OUT OF MEMORY an. Seine Dateien öffnen sich wie die einer 1541:
Sekundäradresse 0 liest ein Programm, 1 schreibt eines, 2 bis 14 eine Datei mit dem Typ und der Art nach dem Namen
(`,S,W` eine neue sequentielle Datei, `,A` schreibt an ihrem Ende weiter, `,P,R` liest ein Programm); vier zugleich. Der
Status ist 64 mit dem letzten Byte einer Datei.

Der Fehlerkanal 15 sagt, was schiefging, mit den Worten einer 1541: zuerst `73,C64-RS RAM DRIVE,00,00`, dann
`00, OK,00,00`, `62, FILE NOT FOUND,00,00` und die anderen. Befehle, die man in ihn schreibt (`PRINT#15,"S:OLD*"` oder
als Namen von `OPEN 15,12,15`), wirken wie bei einer 1541: `S:` löscht Dateien, `R:NEU=ALT` benennt eine um,
`C:NEU=A,B` kopiert Dateien in eine neue, `N:NAME` leert die Disk, `I`, `V` und `UJ` gibt es auch. Wer den Kanal 15
schließt, schließt alle Dateien des Laufwerks. `LOAD"$",12` lädt das Inhaltsverzeichnis, wie eine 1541 es zeigt
(`$:A*` nur die Dateien, die passen), und `OPEN 1,12,0,"$"` liest es, ein Verzeichnis zur Zeit (auf jeder
Sekundäradresse: eine 1541 gibt auf den anderen ihre rohen Blöcke des Verzeichnisses). CLALL (und CLR und RUN von BASIC)
lässt die Dateien des Laufwerks offen: Schließen Sie sie mit CLOSE, oder öffnen Sie ihre Sekundäradresse noch einmal.
Die eigenen [`file`](c64_kernal::file) und [`disk`](c64_kernal::disk) des SDK gehen auch mit ihm, nach
`disk::select(12)`.

Ein Programm, das danach startet und `$CE00`–`$CFFF` nicht frei lässt (sein Stack beginnt bei `$D000`, wie ohne
`stack_top`), nimmt das Laufwerk bei seinem Start weg, denn `c64::main!` gibt die Vektoren des KERNAL dem ROM zurück:
Installieren Sie es dann noch einmal. Die RAM-Disk und ihre Dateien bleiben.

RUN/STOP+RESTORE nimmt das Laufwerk ebenfalls weg: Der KERNAL gibt sich seine eigenen Routinen zurück, wie bei jedem
Laufwerk, das in ihnen lebt. Installieren Sie es noch einmal; die Dateien sind da. Mitten in der Arbeit des Laufwerks
gedrückt (eine halbe Sekunde für ein LOAD mit einer GeoRAM), lässt es außerdem den Code des Laufwerks in
`$8800`–`$9FFF` statt der Bytes des Programms zurück.

Ein LOAD von 8.000 Bytes dauert mit einer REU 64.700 Takte (eine fünfzehntel Sekunde) und mit einer GeoRAM 512.400,
das meiste davon für das Hinein- und Hinaustauschen des Codes des Laufwerks; ein SAVE 117.800 und 623.000. Ein Byte durch
CHROUT und CHRIN braucht mit einer REU 427 und 517 Takte, mit einer GeoRAM 1.337 und 1.398, davon 211 für den Aufruf
selbst (gemessen in `ramdrive_reu`, `ramdrive_georam`, `ramdrive_speed_reu` und `ramdrive_speed_georam`).

Bricht ab, wenn `device` nicht 8 bis 30 ist oder wenn der Stack oder der Code dieses Programms über `$CE00` hinausreicht.
[`crate::Error::Full`], wenn die Erweiterung keinen Platz für das Laufwerk hat.

<!-- entry: c64_expansion::ramdisk::RamDisk::load en:0b4c9960890b6f7b -->
Lädt eine Datei vom Typ PRG an die Adresse in ihren ersten zwei Bytes, wie es `LOAD "name",8,1` tut, und gibt diese
Adresse und die Zahl der Bytes zurück. Es schreibt ins RAM, auch unter BASIC, dem KERNAL und den Chips.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let (address, len) = ram.load("screen")?;
# Ok::<(), disk::Error>(())
```

[`Error::NotFound`]; [`Error::TooBig`], wenn sie über `$FFFF` hinauslaufen würde; [`Error::WrongType`] für eine Datei,
die kürzer als eine Adresse ist. Panik, wenn sie im Programm selbst, seinem Stack oder den ersten 512 Bytes des Speichers
landen würde (wie [`Region::fetch`]).

<!-- entry: c64_expansion::ramdisk::RamDisk::load_to en:74e072d222007706 -->
Lädt eine Datei vom Typ PRG nach `address`, welche Adresse sie selbst auch hat, wie es `LOAD "name",8` für Programme tut,
und gibt die Zahl der Bytes zurück. Fehler und Panik wie bei [`load`](RamDisk::load).

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let buffer = mem::claim(1000);
let len = ram.load_to("screen", buffer.region().start)?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::RamDisk::on en:26b7a4b970466681 -->
Eine RAM-Disk in einer beliebigen Region: die, die dort ist, oder eine neue, leere, wenn die Region keine dieser Größe
enthält.

```ignore
let mut found = expansion::find().expect("an expansion");
let small = expansion::RamDisk::on(found.claim("scratch", 64 * 1024)?);
# Ok::<(), expansion::Error>(())
```

Panik, wenn die Region weniger als 4 Blöcke (1 KB) hat: den Kopf, die Tabelle, das Inhaltsverzeichnis und einen für
Daten.

<!-- entry: c64_expansion::ramdisk::RamDisk::open en:165e482cc0959e1e -->
Die RAM-Disk dieser Erweiterung: der Teil, der mit dem Namen `ramdisk` beansprucht ist, oder, wenn es noch keinen gibt,
eine neue in allem, was frei ist.

```ignore
let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found)?;
println!("{} blocks free", ram.free_blocks());
# Ok::<(), expansion::Error>(())
```

Für eine kleinere Disk beanspruchen Sie vorher selbst einen kleineren Teil: `found.claim("ramdisk", 256 * 1024)`. Fehler
wie bei [`Expansion::claim`]; [`Error::Full`](crate::Error::Full) auch, wenn weniger als 1 KB frei ist.

<!-- entry: c64_expansion::ramdisk::RamDisk::open_file en:121fe773bfea72fe -->
Öffnet eine Datei zum Lesen, und zum Hineinschreiben, wenn Sie wollen: ab ihrem Anfang, auch über das, was dort steht.
[`Error::NotFound`], wenn es keine gibt; `*` am Ende des Namens steht für den Rest. [`Error::Unfinished`] für eine Datei,
die gerade wächst oder deren Programm anhielt, während sie wuchs: [`finish`](RamDisk::finish) behebt das.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
let mut notes = ram.open_file("notes")?;
let mut text = [0u8; 80];
let n = notes.read(&mut text)?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::RamDisk::rename en:8f079f9f38bb1346 -->
Gibt einer Datei einen neuen Namen. [`Error::NotFound`], wenn es keine Datei `old` gibt, [`Error::FileExists`], wenn
schon eine `new` heißt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.rename("notes", "old notes")?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::RamDisk::replace en:59d6ad6da3a5ee47 -->
Speichert wie [`save`](RamDisk::save) und löscht vorher eine ältere Datei mit diesem Namen, wenn die neue passt.
Andernfalls bekommen Sie [`Error::DiskFull`], und die alte Datei bleibt.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.replace("screen", 0x0400, 1000)?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_expansion::ramdisk::RamDisk::save en:36cd312c66ecadd5 -->
Speichert `len` Bytes Speicher ab `address` in eine neue Datei vom Typ PRG, mit der Adresse in ihren ersten zwei Bytes,
wie es SAVE in BASIC tut. Es liest das RAM, auch unter BASIC, dem KERNAL und den Chips.

```ignore
# let mut found = expansion::find().expect("an expansion");
let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
ram.save("screen", 0x0400, 1000)?;
# Ok::<(), disk::Error>(())
```

[`Error::FileExists`], wenn es eine Datei mit diesem Namen gibt ([`replace`](RamDisk::replace) überschreibt);
[`Error::DiskFull`], bevor etwas geschrieben ist, wenn sie nicht passt. Panik, wenn `address + len` über `$FFFF`
hinausläuft.

<!-- entry: c64_expansion::ramdisk::remove_drive en:461831813c902b8d -->
Nimmt das Laufwerk von [`RamDisk::install_drive`] wieder aus den Vektoren des KERNAL: wieder die eigenen Routinen des
KERNAL, und die Gerätenummer gehört einem echten Laufwerk, wenn es eines gibt. `false`, wenn kein Laufwerk installiert
war.

```ignore
if expansion::ramdisk::remove_drive() {
    println!("drive 12 is a 1541 again");
}
```

Die RAM-Disk und ihre Dateien bleiben.

<!-- entry: c64_expansion::reu en:b0ae736936087b4f -->
Die Register der REU, für Experten: Der Rest dieses Crates benutzt sie für Sie.

Eine REU (RAM Expansion Unit: Commodores 1700, 1764 und 1750, und ihre Nachbauten) hat einen DMA-Controller, einen
Chip, der selbst kopiert: Der Prozessor schreibt, woher, wohin und wie viel, dann den Befehl, und hält an, während die
REU in jedem Takt ein Byte bewegt. Die Register liegen bei `$DF00`–`$DF0A` und erscheinen alle 32 Bytes wieder, bis
`$DFFF`.

```ignore
use c64::expansion::reu;
// Copy 40 bytes from the C64's $0400 to the REU's address $000000, at once.
reu::C64_LOW.write(0x00);
reu::C64_HIGH.write(0x04);
reu::REU_LOW.write(0);
reu::REU_HIGH.write(0);
reu::BANK.write(0);
reu::LENGTH_LOW.write(40);
reu::LENGTH_HIGH.write(0);
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::TO_REU);
```

Der DMA liest und schreibt den Speicher des C64 so, wie der Prozessor ihn in diesem Moment sieht: Um das RAM unter dem
KERNAL oder den Chips zu erreichen, müssen diese ausgeblendet sein, und dann sind auch diese Register weg. Darum wird der Befehl
*ohne* [`NOW`] geschrieben: Dann wartet die REU auf einen Schreibzugriff auf `$FF00`, den der Prozessor auch mit
ausgeblendeten Chips machen kann. [`Region::stash`](crate::Region::stash) erledigt all das.

<!-- entry: c64_expansion::reu::ADDRESS_CONTROL en:429b956cd5dab109 -->
`$DF0A`: Bit 7 hält die Adresse im C64 fest, Bit 6 die in der REU. Mit fester C64-Adresse füllt ein Byte einen ganzen
Bereich der REU (beim Stash), oder eine Tabelle aus der REU fließt in ein einzelnes Register des VIC, ein Wert pro Takt
(beim Fetch); mit fester REU-Adresse füllt ein Byte der REU einen Bereich des C64.

```ignore
c64::expansion::reu::ADDRESS_CONTROL.write(0x80); // the C64 address stays
```

<!-- entry: c64_expansion::reu::BANK en:173074e03ea473bd -->
`$DF06`: die Bank, die Adresse in der REU geteilt durch 65.536. Eine 1750 hat die Bänke 0 bis 7, eine REU mit 16 MB
0 bis 255.

```ignore
c64::expansion::reu::BANK.write(1); // from 64 KB on
```

<!-- entry: c64_expansion::reu::C64_HIGH en:24804481ac8710d5 -->
`$DF03`: die Adresse im C64, hohes Byte.

```ignore
c64::expansion::reu::C64_HIGH.write(0x04); // $0400, the text screen
```

<!-- entry: c64_expansion::reu::C64_LOW en:83d8c25d19054f22 -->
`$DF02`: die Adresse im C64, niedriges Byte.

```ignore
c64::expansion::reu::C64_LOW.write(0x00);
```

<!-- entry: c64_expansion::reu::COMMAND en:61e66f876882ae0e -->
`$DF01`: was zu tun ist, und los. Siehe [`EXECUTE`], [`NOW`], [`TO_REU`], [`FROM_REU`], [`SWAP`], [`VERIFY`].

```ignore
use c64::expansion::reu;
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::FROM_REU);
```

<!-- entry: c64_expansion::reu::DONE en:d653f1e5dd577577 -->
Bit 6 von [`STATUS`]: Eine Kopie ist fertig.

```ignore
let finished = c64::expansion::reu::STATUS.read() & c64::expansion::reu::DONE != 0;
```

<!-- entry: c64_expansion::reu::EXECUTE en:f367ff31e9a6198e -->
Bit 7 von [`COMMAND`]: Ausführen.

```ignore
use c64::expansion::reu;
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::TO_REU);
```

<!-- entry: c64_expansion::reu::FAULT en:f5ff3d16f8699298 -->
Bit 5 von [`STATUS`]: Ein [`VERIFY`] hat einen Unterschied gefunden.

```ignore
let same = c64::expansion::reu::STATUS.read() & c64::expansion::reu::FAULT == 0;
```

<!-- entry: c64_expansion::reu::FROM_REU en:f2578b3651d0b947 -->
Aus der REU in den C64 (FETCH).

```ignore
use c64::expansion::reu;
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::FROM_REU);
```

<!-- entry: c64_expansion::reu::INTERRUPTS en:c15c2c3330e31255 -->
`$DF09`: ob die REU einen Interrupt auslöst, wenn sie fertig ist. Nicht nötig: Der Prozessor wartet ohnehin, die Kopie
ist also beim nächsten Befehl immer fertig. Lassen Sie es auf 0.

```ignore
c64::expansion::reu::INTERRUPTS.write(0);
```

<!-- entry: c64_expansion::reu::LENGTH_HIGH en:e0ed7460fd838360 -->
`$DF08`: wie viele Bytes, hohes Byte.

```ignore
c64::expansion::reu::LENGTH_HIGH.write(0x03); // $03E8: 1,000 bytes
```

<!-- entry: c64_expansion::reu::LENGTH_LOW en:2beaeee99e4758c3 -->
`$DF07`: wie viele Bytes, niedriges Byte. 0 in beiden Bytes bedeutet 65.536.

```ignore
c64::expansion::reu::LENGTH_LOW.write(0xE8);
```

<!-- entry: c64_expansion::reu::NOW en:4c2ebd2460d60de0 -->
Bit 4 von [`COMMAND`]: sofort starten. Ohne es wartet die REU auf einen Schreibzugriff auf `$FF00`.

```ignore
use c64::expansion::reu;
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::FROM_REU);
```

<!-- entry: c64_expansion::reu::REU_HIGH en:f7d223bab7a3788c -->
`$DF05`: die Adresse in der REU, hohes Byte.

```ignore
c64::expansion::reu::REU_HIGH.write(0x10);
```

<!-- entry: c64_expansion::reu::REU_LOW en:fb9bc746e312a6de -->
`$DF04`: die Adresse in der REU, niedriges Byte.

```ignore
c64::expansion::reu::REU_LOW.write(0);
```

<!-- entry: c64_expansion::reu::STATUS en:299c96972a915abd -->
`$DF00`, nur zum Lesen: was geschehen ist. Die Bits 7–5 gehen beim Lesen auf 0 zurück. Bit 4 ist bei einer REU mit
256-K-Chips gesetzt (1764, 1750 und größer), bei einer 1700 gelöscht; die Größe verrät es nicht (siehe
[`crate::find`]).

```ignore
let s = c64::expansion::reu::STATUS.read();
let same = s & c64::expansion::reu::FAULT == 0; // after a VERIFY
```

<!-- entry: c64_expansion::reu::SWAP en:41d6c183b870003a -->
Die beiden tauschen (SWAP), halb so schnell.

```ignore
use c64::expansion::reu;
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::SWAP);
```

<!-- entry: c64_expansion::reu::TO_REU en:4f3b74385c976b4d -->
Bits 1–0 von [`COMMAND`]: aus dem C64 in die REU (Commodores BASIC 7 nannte es STASH).

```ignore
use c64::expansion::reu;
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::TO_REU);
```

<!-- entry: c64_expansion::reu::VERIFY en:487a05183ead71f3 -->
Die beiden vergleichen (VERIFY): [`FAULT`] in [`STATUS`], wenn sie sich unterscheiden.

```ignore
use c64::expansion::reu;
reu::COMMAND.write(reu::EXECUTE | reu::NOW | reu::VERIFY);
let same = reu::STATUS.read() & reu::FAULT == 0;
```
