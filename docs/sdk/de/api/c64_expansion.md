<!-- entry: c64_expansion en:64ff249b859b872e -->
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
