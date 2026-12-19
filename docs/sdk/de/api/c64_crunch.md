<!-- entry: c64_crunch en:6c1eab1d522700ba -->
Gepackte Daten: auf dem PC kleiner gemacht, vom C64 entpackt, wenn er sie braucht.

Mit dem Crate `c64` haben Sie es als `c64::crunch`.

Ein Bild, ein Level, ein langer Text: Daten brauchen Platz auf der Diskette, Zeit zum Laden und Speicher, solange
sie warten. Gepackt brauchen sie oft nur die Hälfte davon. `cargo c64 pack` packt eine Datei auf dem PC; Ihr Programm
trägt die gepackten Bytes in sich und entpackt sie in den Speicher, wenn es sie braucht.

# Packen und Entpacken {#packing-and-unpacking}

Auf dem PC, im Ordner Ihres Projekts:

```text
cargo c64 pack level1.dat
level1.dat.packed: 1,422 instead of 4,000 bytes (35%)
```

Im Programm:

```ignore
# static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
# use c64::crunch::Packed;
// In your program: static LEVEL: Packed = Packed::new(include_bytes!("level1.dat.packed"));
static LEVEL: Packed = Packed::new(&FILE);
let mut level = [0u8; 23];
LEVEL.unpack(&mut level);
```

`include_bytes!` legt die Datei beim Kompilieren ins Programm, und mit [`Packed::new`] prüft der Compiler sie.

| Sie möchten | Nehmen Sie |
|---|---|
| gepackte Daten im Programm mitführen | [`Packed::new`] in einem `static` |
| wissen, wie viel Platz sie brauchen | [`Packed::unpacked_len`] |
| sie in ein Array entpacken oder in Speicher, den Sie sich geholt haben | [`Packed::unpack`] |
| sie an eine feste Adresse entpacken: den Bildschirm, eine Bitmap | [`Packed::unpack_to`] |
| gepackte Daten nutzen, die das Programm erst während des Laufs lädt | zuerst [`Packed::check`] |

Das Beispiel `small_sunset` ist ein ganzes Programm: ein Koala-Bild mit 10.003 Bytes, das im Programm 763 braucht.

# Gut zu wissen {#good-to-know}

- Das Entpacken dauert 17 bis 99 Takte für jedes Byte, das herauskommt, gemessen bei abgeschaltetem Bildschirm (Test
  `crunch_unpack`): Lange Wiederholungen gehen am schnellsten, Text mit seinen vielen kurzen Wiederholungen am
  langsamsten. Ein Koala-Bild mit 10 KB ist in einer Fünftelsekunde bis einer Sekunde entpackt. Bei eingeschaltetem
  Bildschirm nimmt sich der VIC einige Takte des Prozessors, und es dauert etwas länger.
- Der 6502-Code zum Entpacken hat 396 Bytes, der zum Prüfen 406.
  Beide arbeiten in den eigenen Registern des Compilers in der Zeropage und brauchen keinen eigenen Speicher.
- Bei großen Dateien braucht das Packen auf dem PC eine Weile: Es probiert jede Art aus, die Daten auszudrücken,
  und behält die kürzeste (28 Sekunden für 48 KB). `cargo c64 pack --quick` sucht Kopien nur 2.176 Bytes weit
  zurück: 1,5 Sekunden, und 4 bis 10 % größer.
- Manche Daten lassen sich nicht packen: was schon gepackt ist, oder Rauschen. Sie werden dann um ein paar Bytes größer.
- Interrupts laufen weiter, während der C64 entpackt: Der Test entpackt auf den Bildschirm, während zwei
  Raster-Interrupts laufen.

Der andere Weg zu packen ist `c64::rle`: gepackt vom Compiler, ohne Werkzeug, und schneller entpackt (11 Takte pro
Byte und etwa 80 für jede Folge), aber nur gut für Daten mit langen Reihen desselben Bytes, etwa Bildschirme und Karten.

# Für Experten {#for-experts}

Das Format ist ZX0 (Version 2, vorwärts) von Einar Saukas, <https://github.com/einar-saukas/ZX0>: eine Reihe von
Blöcken aus Bytes, wie sie sind, und Kopien von Bytes, die schon vorher kamen, aus bis zu 32.640 Bytes Entfernung.
`cargo c64 pack` schreibt die entpackte Länge davor, in 2 Bytes, das niedrige Byte zuerst; andere ZX0-Packer liefern
dieselben Daten ohne sie. Der C64 entpackt mit 6502-Code dieses Crates (`asm/unpack.s`), geschrieben nach der
Beschreibung des Formats. Dieser Code prüft nichts; das ist vorher geschehen, durch den Compiler bei [`Packed::new`]
und durch weiteren 6502-Code bei [`Packed::check`] (`asm/check.s`): dass die Daten nicht zu früh enden, dass jede
Kopie nur Bytes liest, die schon entpackt sind, und dass die Daten genau auf ihre Länge entpacken. So können
beschädigte Daten nicht über den Speicher hinausschreiben, den Sie ihnen geben.

<!-- entry: c64_crunch::Packed en:9d122af69a40c8a6 -->
Gepackte Daten, geprüft: gemacht von `cargo c64 pack`.

Ein `Packed` ist nur ein Blick auf die gepackten Bytes, wo immer sie liegen: im Programm oder in Speicher, in den eine
Datei geladen wurde. Sie bekommen eines auf zwei Wegen, und beide prüfen die Daten, damit das Entpacken nicht über den
Platz hinausschreiben kann, den es braucht: [`new`](Self::new) für Daten im Programm (der Compiler prüft sie),
[`check`](Self::check) für Daten, die das Programm erst während des Laufs bekommt. Dann sagt
[`unpacked_len`](Self::unpacked_len), wie viel Platz nötig ist, und [`unpack`](Self::unpack) oder
[`unpack_to`](Self::unpack_to) füllen ihn.

```ignore
# static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
# use c64::crunch::Packed;
// In your program: static GREETING: Packed = Packed::new(include_bytes!("greeting.txt.packed"));
static GREETING: Packed = Packed::new(&FILE);
let mut text = [0u8; 100];
let text = GREETING.unpack(&mut text);
println!("{} bytes", text.len());
```

<!-- entry: c64_crunch::Packed::check en:ce748af74a702694 -->
Prüft gepackte Daten, die das Programm erst hat, wenn es läuft, zum Beispiel von einer Diskette: `Err` mit dem Grund,
wenn sie nicht stimmen, ein Text für den Bildschirm. (Für eine Datei im Programm nehmen Sie [`new`](Self::new): Dort
prüft der Compiler sie, und das Programm hat nichts zu tun.)

Es prüft dasselbe wie `new`, mit eigenem 6502-Code (`asm/check.s`, 406 Bytes), und schreibt nichts. Es liest alle
Daten: 1 bis 121 Takte für jedes Byte, auf das sie entpacken würden, gemessen (Test `crunch_unpack`). Das ist viel
schneller als das Entpacken bei langen Wiederholungen (1 statt 17) und bei Rauschen (7 statt 22), und etwas langsamer
bei Text (121 statt 99).

```ignore
# use c64::crunch::Packed;
let file = [0x17, 0x00, 0x68, 0x48]; // too short
match Packed::check(&file) {
    Ok(packed) => println!("{} bytes", packed.unpacked_len()),
    Err(why) => println!("{why}"),
}
```

<!-- entry: c64_crunch::Packed::new en:acc712d9b74e0a6e -->
Gepackte Daten aus den Bytes einer Datei, die `cargo c64 pack` gemacht hat. In einem `static` oder einer `const`
prüft der Compiler sie und sagt, was falsch ist: Das Programm kostet das nichts.

```text
static LEVEL: Packed = Packed::new(include_bytes!("level1.dat.packed"));
```

Es prüft, dass die Daten nicht zu früh enden, dass jede Kopie darin nur Bytes liest, die schon entpackt sind, und
dass sie genau auf die Länge entpacken, die in ihren ersten beiden Bytes steht.

Bricht ab, wenn die Daten nicht stimmen, und nennt den Grund (in einem `static` oder einer `const`: Das Programm wird
nicht kompiliert). Wird es aufgerufen, während das Programm läuft, ist die Prüfung Rust-Code, der die Daten Bit für
Bit liest: 1.680 Takte für jedes gepackte Byte und 2,8 KB Programm, gemessen. Für Daten, die das Programm erst
während des Laufs bekommt, nehmen Sie [`check`](Self::check): 6502-Code, und ein `Err` statt eines Abbruchs.

```ignore
# use c64::crunch::Packed;
// "HELLO HELLO HELLO, C64!", packed: 20 bytes instead of 23.
static HELLO: Packed = Packed::new(&[0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80]);
assert!(HELLO.unpacked_len() == 23);
```

<!-- entry: c64_crunch::Packed::unpack en:c2df8dc92288d4f6 -->
Entpackt nach `to` und gibt den Teil davon zurück, der gefüllt wurde: seine ersten
[`unpacked_len`](Self::unpacked_len) Bytes. Der Rest von `to` bleibt, wie er war.

Die Arbeit macht der 6502-Code dieses Crates (`asm/unpack.s`, 396 Bytes): 17 bis 99 Takte für jedes Byte, das
herauskommt, gemessen bei abgeschaltetem Bildschirm (siehe die Übersicht dieses Crates). Interrupts laufen
währenddessen weiter.

Bricht ab, wenn `to` kürzer ist als [`unpacked_len`](Self::unpacked_len). Speicher dieser Größe kommt aus einem
Array oder von `c64::mem::claim` (das Beispiel `small_sunset` macht es so).

```ignore
# static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
# use c64::crunch::Packed;
static TEXT: Packed = Packed::new(&FILE);
let mut buffer = [0u8; 100];
let text = TEXT.unpack(&mut buffer);
assert!(text == b"HELLO HELLO HELLO, C64!");
```

<!-- entry: c64_crunch::Packed::unpack_to en:1de2a1f70de9b151 -->
Entpackt an eine Adresse im Speicher: für die eigenen Plätze des C64, zum Beispiel eine Bitmap bei `$E000`, oder den
Bildschirm. Derselbe 6502-Code wie bei [`unpack`](Self::unpack), genauso schnell, aber nichts prüft den Platz.

# Sicherheit {#safety}

Die [`unpacked_len`](Self::unpacked_len) Bytes ab `to` müssen Speicher sein, den gerade nichts anderes braucht, und
RAM, das der Prozessor sieht, denn eine Kopie liest Bytes, die vorher entpackt wurden. Wo ein ROM eingeblendet ist,
schreibt der C64 ins RAM darunter, liest aber das ROM, und Kopien wären falsch; wo die Ein-/Ausgabe-Chips liegen
(`$D000`–`$DFFF`), schreibt er in deren Register. Um unter das KERNAL bei `$E000` zu entpacken, blenden Sie es
vorher aus (`c64::mem`).

```ignore
# static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
# use c64::crunch::Packed;
static TEXT: Packed = Packed::new(&FILE);
// Straight into the screen at $0400: its first 23 characters. ASCII's capitals, digits and signs have the same
// numbers as the screen codes of the character set with small letters.
unsafe { TEXT.unpack_to(0x0400 as *mut u8) };
```

<!-- entry: c64_crunch::Packed::unpacked_len en:5e54deff53af22ef -->
Auf wie viele Bytes die Daten entpacken: der Platz, den [`unpack`](Self::unpack) und [`unpack_to`](Self::unpack_to)
brauchen. Es liest die ersten beiden Bytes der Daten, wo `cargo c64 pack` die Länge hinschreibt (das niedrige Byte
zuerst), kostet also so gut wie nichts, und in einer `const` steht der Wert schon beim Kompilieren fest.

```ignore
# static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
# use c64::crunch::Packed;
// A `const`, so that the compiler knows the length.
const TEXT: Packed = Packed::new(&FILE);
let mut buffer = [0u8; TEXT.unpacked_len()];
TEXT.unpack(&mut buffer);
```
