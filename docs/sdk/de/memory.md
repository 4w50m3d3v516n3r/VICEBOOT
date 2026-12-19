# Speicher {#memory}

64 KB klingt heute nach nichts, und es reicht für ein Spiel, eine Demo oder eine Datenbank, wenn Sie wissen, wohin es
geht. Diese Seite zeigt, wie viel Ihr Programm hat, wie Sie sehen, wo es geblieben ist, und wie Sie mehr bekommen.

## Wie viel habe ich? {#how-much-do-i-have}

Ihr Programm, seine Variablen und sein Stack teilen sich 50 KB, von `$0801` bis `$CFFF`
([die Speicherkarte](machine.md#memory)). `cargo c64 build` zeigt, wie sie aufgeteilt sind:

```text
Memory:
  $0801-$4F75  18,293  your program, with its texts and tables
  $4F76-$500A     149  variables
  $500B-$CBFF  31,733  free (mem::claim gives you some of it)
  $CC00-$CFFF   1,024  stack: the local variables of your functions
  $D000-$DFFF   4,096  the chips: picture, sound, keyboard
  $E000-$FFFF   8,192  KERNAL: the C64's built-in routines
  Stack: up to 279 bytes deep; the largest local variables on that way: my_game::start 66, core::fmt::num::imp::fmt_u32 49, core::fmt::write 29
  Zero page (the fastest memory): 0 of 110 bytes used

What takes the space (bytes):
   6,566  ########################  core: Rust's core: printing numbers, error messages
   3,495  #############             my_game: your code, with the small functions it uses
```

Ein kleines Programm hat etwa 10 KB. Das Ausgeben von Zahlen kommt mit 3 bis 7 KB hinzu, nur bei der ersten. Die
zweite Liste zeigt, wohin die Bytes gehen, nach Crate. Das Programm selbst kann auch fragen: [`mem::free_low`] gibt
die freien Bytes, [`mem::report`] gibt die ganze Karte aus.

## Der Stack {#the-stack}

Auf dem Stack halten Ihre Funktionen ihre lokalen Variablen, solange sie laufen. Er beginnt bei `$CFFF` und wächst nach
unten, auf Ihre Variablen zu, und nichts auf dem C64 hält ihn dort auf. Darum sieht `build` das fertige Programm durch,
folgt jedem Aufruf vom Start an und zählt die lokalen Variablen entlang des tiefsten Wegs zusammen: 279 Bytes in der
Liste oben. Könnte dieser Weg Ihre Variablen erreichen oder den Speicher, den [`mem::claim`] gibt, warnt es, bevor
das Programm überhaupt läuft, und nennt die Funktionen mit den größten lokalen Variablen.

Ein großes Array in einer Funktion ist die übliche Ursache. In einem `static` zählt der Linker es mit und sagt es,
wenn es nicht passt:

```rust
static mut LEVEL: [u8; 2000] = [0; 2000]; // counted by the linker, not on the stack
```

1 KB bleibt für den Stack frei ([`mem::STACK_RESERVE`]); ein Programm, das weniger braucht, kann das mit
`c64::main!(start, stack_reserve = 768)` sagen, und eines, das den Platz bei `$C000` braucht, mit
`stack_top = 0xC000` ([`c64::main!`]).

## Große Tabellen und Puffer {#big-tables-and-buffers}

[`mem::claim`] gibt Ihnen ein Stück des freien Speichers, solange das Programm läuft:

```rust
let level: &mut [u8] = mem::claim(2000).into_slice(0); // 2000 bytes, all 0
level[0] = 1;
```

- [`mem::Arena`]: viele kleine Dinge, die alle zusammen weggeworfen werden, zum Beispiel alles eines Levels;
- [`mem::Heap`]: wenn Sie Rusts `Vec`, `Box` und `String` möchten;
- [`zero_page!`]: ein paar Variablen im schnellsten Speicher, den der C64 hat.

[free_memory](../../../c64-rs/c64-mem/examples/free_memory.rs) zeigt, wie viel es gibt, und teilt es auf.

## 8 KB mehr: ohne den KERNAL {#8-kb-more-without-the-kernal}

Der KERNAL, das eingebaute Betriebssystem des C64, ist 8 KB ROM bei `$E000`, und darunter liegt RAM. Ein Spiel, das den
Joystick selbst liest, kommt ohne ihn aus. Dann gehört `$E000` bis `$FFF9` Ihnen: [`mem::claim_under_kernal`] gibt es
Ihnen, und [`mem::under_kernal!`] legt Funktionen und Tabellen dorthin:

```rust
#![no_std]
#![no_main]

use c64::prelude::*;

mem::prepare!(mem::Config::Io); // without the KERNAL, outside of any function
c64::main!(start);

mem::under_kernal! {
    static ROAD: [u8; 8] = *b"--/  \\--";

    fn draw_road() {
        for c in &ROAD {
            print!("{}", *c as char);
        }
    }
}

fn start() {
    draw_road();
}
```

Worauf Sie verzichten: die Tastatur über den KERNAL, Dateien und seine Uhr. Wenn das Programm endet, ist alles wie
vorher. Mit [`kernal`] können Sie beides haben: Es holt den KERNAL für die Dauer eines Aufrufs zurück.
[title_under_kernal](../../../c64-rs/c64-mem/examples/title_under_kernal.rs) hält dort ein Titelbild.

Die 4 KB unter den Chips bei `$D000` sind ebenfalls RAM: [`mem::with`] schaltet die Chips für die Dauer eines
Funktionsaufrufs weg, und [`mem::ram_copy_in`] und [`mem::ram_copy_out`] erreichen sie, und das RAM unter dem KERNAL,
von überall.

## Ein kleineres Programm {#a-smaller-program}

Wenn etwas schiefgeht, sagt Ihnen Ihr Programm, was, und in welcher Zeile ([Fehler finden](debugging.md)). Die Texte
dafür reisen in ihm mit. Sobald es funktioniert, bauen Sie es ohne sie:

```sh
cargo c64 build --small
```

Ein Programm mit einem Formular wird 13 KB kleiner: 24 KB statt 37. `cargo c64` sucht außerdem nach Code-Stücken, die
mehr als einmal vorkommen, und behält von jedem eines, was das Programm ein wenig langsamer macht. Alle Prüfungen
bleiben: Geht doch etwas schief, stoppt das Programm und zeigt die Adresse (`THE PROGRAM STOPPED AT $0889.`). Bauen
Sie es ohne `--small` und tun Sie dasselbe noch einmal, dann lesen Sie den Grund.

Ein Programm, das nur so hineinpasst, sagt das in seiner `Cargo.toml`, und jeder `cargo c64`-Befehl baut es klein:

```toml
[package.metadata.c64]
small = true
```

## Gepackte Daten {#packed-data}

Bilder, Levels und lange Texte brauchen gepackt oft nur halb so viel Platz:

```sh
cargo c64 pack data/title.koa
data/title.koa.packed: 4,812 instead of 10,003 bytes (48%)
```

Das Programm trägt die gepackte Datei mit sich und entpackt sie, wenn es sie braucht, in Speicher, den es sich holt:

```text
static TITLE: Packed = Packed::new(include_bytes!("../data/title.koa.packed"));

let room = mem::claim(TITLE.unpacked_len() as u16).into_slice(0);
Picture::new(TITLE.unpack(room)).show();
```

[small_sunset](../../../c64-rs/c64-crunch/examples/small_sunset.rs) macht es vor: 763 Bytes im Programm statt 10.003.
[`crunch`] hat die Einzelheiten; das Format ist ZX0, das in 17 bis 99 Takten pro Byte entpackt, gemessen. Daten, die
auf der Diskette bleiben, bis sie gebraucht werden, brauchen überhaupt keinen Platz: [Disketten](disks.md).
