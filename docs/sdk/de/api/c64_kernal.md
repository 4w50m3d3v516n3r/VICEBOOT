<!-- c64_kernal: deutsch -->
<!-- entry: c64_kernal en:788883643cf7dcd2 -->
Die eingebauten Routinen des C64: die Tastatur, Dateien auf Diskette, die Uhr und
Zahlen mit Nachkommastellen.

Der C64 hat ein Betriebssystem im ROM, 8 KB groß: den **KERNAL** (so geschrieben seit
einem Tippfehler im Jahr 1980). Er lässt den Cursor blinken, liest die Tastatur und
spricht mit dem Diskettenlaufwerk. Daneben sitzt BASIC, mit einer kompletten Mathematik.
All das wurde von Hand in Assembler geschrieben, passt in 16 KB und steht Ihrem Programm
noch immer zur Verfügung.

# Was Sie tun möchten {#what-you-want-to-do}

| Sie möchten | Sehen Sie nach bei |
|---|---|
| wissen, welche Taste gedrückt wurde | [`keyboard::key`], [`keyboard::wait_key`] |
| jemanden einen Namen oder eine Zahl eintippen lassen | `screen::read_line` im Crate `c64` |
| einen Highscore speichern, einen Level oder ein Bild laden | [`file::save`], [`file::load`] |
| eine lange Datei Stück für Stück lesen oder schreiben | [`file::File`] |
| eine Datei löschen, ein zweites Laufwerk benutzen | [`disk`] |
| Zeit messen | [`clock`] |
| mit Nachkommastellen, Sinus und Kosinus rechnen | [`Float`] |
| Text im eigenen Zeichencode des C64 lesen oder schreiben | [`petscii`] |
| eine der Routinen des KERNAL selbst aufrufen | [`raw`] |
| eigenen Code in den KERNAL einhängen | [`vectors`] |
| wissen, ob dies ein PAL- oder ein NTSC-C64 ist | [`is_pal`], [`clock_hz`] |

# Die Tastatur {#the-keyboard}

```ignore
println!("Another game? (y/n)");
loop {
    match keyboard::wait_key() {
        Key::Char('y') => break,
        Key::Char('n') => return,
        _ => {}
    }
}
```

# Dateien {#files}

Dieses Programm zählt auf der Diskette im Laufwerk, wie oft es gestartet wurde:

```ignore
// A file on disk: how often was this program started?
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    screen::set_text_color(Color::White);
    screen::clear();
    println!("Looking at drive {} ...", disk::selected());

    let mut count = [0];
    match file::load("counter", &mut count) {
        Ok(_) => {}
        Err(file::Error::NotFound) => println!("No file yet: this is the first time."),
        Err(e) => {
            println!("This didn't work: {e}.");
            return;
        }
    }

    count[0] += 1;
    match file::replace("counter", &count) {
        Ok(()) => println!("Start number {}. Saved.", count[0]),
        Err(e) => println!("Not saved: {e}."),
    }
}
```

# Ohne den KERNAL {#without-the-kernal}

Ein Programm kann den KERNAL abschalten, um 8 KB mehr Speicher zu bekommen
(`mem::prepare!(mem::Config::Io)`). Alles hier funktioniert dann trotzdem: Der KERNAL
wird für den Moment eingeblendet, in dem er gebraucht wird (jedes Mal etwa 600 Takte),
und Ihre Interrupt-Handler laufen währenddessen weiter. Nur die Uhr steht still, weil
niemand den Interrupt des KERNAL aufruft: [`clock::wait`] bricht dann ab. Experten finden
mehr bei [`with_kernal`].

Rufen Sie nichts aus diesem Crate in einem Interrupt-Handler auf: Das Hauptprogramm
könnte gerade mitten in derselben Routine stecken.

<!-- entry: c64_kernal::Float en:073b117992b835b5 -->
Eine Zahl mit Nachkommastellen, etwa 3,14159: 9 Stellen, von etwa 10⁻³⁸ bis 10³⁸. Mit
Quadratwurzel, Sinus, Kosinus und allem Übrigen.

BASIC im ROM des C64 hat all das, in den Siebzigern von Microsoft geschrieben. `Float`
macht es Ihrem Programm zugänglich, deshalb kostet es kaum Speicher. Ein `Float` ist
5 Bytes groß, in BASICs eigener Form: ein Byte für den Exponenten, vier für die Ziffern
(binäre: 32 Bits, das ergibt die 9 Dezimalstellen). Jede ganze Zahl bis 4.294.967.295
passt genau hinein.

```ignore
let radius = Float::from(2.5);
let area = radius * radius * Float::PI;
println!("{area}"); // 19.6349541
println!("{area:.2}"); // 19.63
```

Rechnen Sie mit anderen `Float`s und direkt mit Zahlen: `x * 2`, `x + 0.5`. Dieses
Programm zeichnet eine Sinuswelle:

```ignore
// Decimals: a sine wave, calculated by the C64's BASIC ROM.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Black);
    vic::BACKGROUND0.write(Color::Black);
    screen::set_text_color(Color::DarkGray);
    screen::clear();
    screen::move_to(0, 12);
    print!("----------------------------------------");

    // Two waves side by side: 40 columns are two full turns.
    for column in 0..40 {
        let angle = Float::PI * 4 * column / 40;
        // Row 12 is the middle, 10 rows up and down. Rows count downwards.
        let row = Float::from(12.5) - angle.sin() * 10;
        screen::set_text_color(Color::Yellow);
        screen::move_to(column as u8, row.to_i32() as u8);
        print!("*");
    }

    screen::set_text_color(Color::White);
    screen::move_to(22, 1);
    print!("sin(1) = {:.4}", Float::ONE.sin());

    // The picture stays until somebody presses a key.
    keyboard::wait_key();
}
```

# Wie schnell {#how-fast}

Langsam: Eine Addition dauert etwa 3.600 Takte, eine Multiplikation 5.700, eine Division
6.500 (mehr, wenn währenddessen ein Interrupt kommt), ein Sinus etwa 30.000, eine
Quadratwurzel oder ein Tangens etwa 54.000 (gemessen: ADR 0043 und das Testprogramm
`kernal_float`, das sie protokolliert). Auf einem PAL-C64 sind das etwa 230 Additionen
oder 33 Sinuswerte pro Sekunde. Berechnen Sie in einem Spiel einmal am Anfang eine
Tabelle und arbeiten Sie danach mit ganzen Zahlen. Vergleichen, [`abs`](Float::abs),
Negieren und [`is_negative`](Float::is_negative) brauchen BASIC nicht und sind schnell.

Rusts eigenes `f32` ist bei `+ - * /` viel schneller (530 Takte für
Addieren oder Subtrahieren, 1.750 für Multiplizieren, 2.170 für Dividieren), mit 7 Stellen. Auf dem C64 hat es aber keine
Wurzeln und keinen Sinus, und es lässt sich nicht ausgeben: `println!("{}", 2.5f32)`
bringt den heutigen Compiler zum Absturz. Nutzen Sie deshalb beide, mit `Float::from(x)`
und [`to_f32`](Float::to_f32):

```ignore
let mut height = 100.0f32;
let mut speed = 0.0f32;
for _ in 0..10 {
    speed += 0.2;
    height -= speed;
}
println!("{:.1}", Float::from(height)); // 89.0
```

Interrupts warten während jeder Rechnung, denn BASIC braucht den schnellsten Teil des
Speichers, die Zeropage, wo die Variablen der Interrupt-Handler liegen. Raster-Effekte
flackern währenddessen. (Ein NMI-Handler lässt sich nicht aufhalten: Er darf keine
[`zero_page!`](c64_mem::zero_page)-Variablen benutzen, während das Hauptprogramm rechnet.)
Ist der KERNAL abgeschaltet, wird er für jede Rechnung eingeblendet, wie bei
[`with_kernal`](crate::with_kernal).

# Wenn sich etwas nicht berechnen lässt {#when-something-cant-be-calculated}

Dann bricht das Programm ab, wie es auch bei ganzen Zahlen geschieht: Es stoppt mit einer
Meldung. Das sind die Fälle:

- ein Ergebnis über 1,7E38 (`Float::from(1e30) * 1e30`),
- eine Division durch null,
- die Quadratwurzel einer negativen Zahl, der Logarithmus ([`ln`](Float::ln)) von null
  oder einer negativen Zahl, eine negative Zahl hoch einer Zahl mit Nachkommastellen
  ([`pow`](Float::pow)),
- ein NMI-Handler bei `$A000` oder darüber, während BASICs ROM diesen Speicher verdeckt
  (jede Rechnung, [`parse`](Float::parse) und die Ausgabe prüfen das): Das Programm ist
  zu groß für beides.

Ergebnisse unter etwa 2,9E-39 werden 0, ohne Abbruch.

<!-- entry: c64_kernal::Float::ONE en:8027882a5943dfe0 -->
1.

```ignore
let third = Float::ONE / Float::from(3u8);
```

<!-- entry: c64_kernal::Float::PI en:91752bf4d32a58b5 -->
π, der Umfang eines Kreises mit dem Durchmesser 1. Eine halbe Umdrehung im Bogenmaß.
(Der Wert aus BASICs ROM: Der nächstgrößere `Float` liegt etwas näher, wird aber als
3,14159266 ausgegeben.)

```ignore
let radius = Float::from(5u8);
println!("The area of this circle is {}", Float::PI * radius * radius);
```

<!-- entry: c64_kernal::Float::ZERO en:7fcf2d8550356f12 -->
0. Ergebnisse, die für einen `Float` zu klein sind, werden ebenfalls zu diesem Wert.

```ignore
let mut sum = Float::ZERO;
for n in 1..=10u8 {
    sum = sum + Float::ONE / Float::from(n); // 1 + 1/2 + 1/3 ...
}
println!("{sum}");
```

<!-- entry: c64_kernal::Float::abs en:2201c4246d590bee -->
Die Zahl ohne ihr Vorzeichen. Es löscht ein Bit, ohne BASIC: schnell, und auch in einer
`const`.

```ignore
assert_eq!(Float::from(-2.5).abs(), Float::from(2.5));
```

<!-- entry: c64_kernal::Float::atan en:ee7d7bb6a9f68726 -->
Der Winkel (im Bogenmaß, von -π/2 bis π/2) mit diesem Tangens, aus BASICs ATN: das
Gegenstück zu [`tan`](Float::tan). `Float::ONE.atan() * 4` ist π.

```ignore
println!("{}", Float::ONE.atan() * 4); // 3.14159265
```

<!-- entry: c64_kernal::Float::cos en:76ad9d6edf284b99 -->
Der Kosinus eines Winkels im Bogenmaß, aus BASICs COS: der Sinus des Winkels plus π/2,
er kostet also eine Addition mehr als [`sin`](Float::sin).

```ignore
# let angle = Float::ZERO;
let x = Float::from(160) + angle.cos() * 50; // on a circle around 160
```

<!-- entry: c64_kernal::Float::exp en:67e645f5b95c74ac -->
e (2,71828183) hoch diese Zahl, aus BASICs EXP. Das Gegenstück zu [`ln`](Float::ln).

Bricht ab, wenn das Ergebnis über 1,7E38 liegt: bei Zahlen über etwa 88.

```ignore
println!("{}", Float::ONE.exp());
```

<!-- entry: c64_kernal::Float::floor en:917b0baff8f2f5c7 -->
Die nächste ganze Zahl darunter (oder die Zahl selbst), weiterhin als `Float`. BASICs
`INT`. Bei negativen Zahlen liegt sie weiter von 0 entfernt: -2,5 ergibt -3.
[`to_i32`](Float::to_i32) schneidet stattdessen die Nachkommastellen ab und liefert ein
`i32`.

```ignore
assert_eq!(Float::from(-2.5).floor(), Float::from(-3));
```

<!-- entry: c64_kernal::Float::is_negative en:2826771474e4e609 -->
Unter 0? Es sieht sich ein Bit an, ohne BASIC: schnell, und auch in einer `const`.

```ignore
assert!(Float::from(-1).is_negative());
```

<!-- entry: c64_kernal::Float::ln en:483c67bc627b2fbd -->
Der natürliche Logarithmus (zur Basis e), aus BASICs LOG. Das Gegenstück zu
[`exp`](Float::exp). Für den Logarithmus zu einer anderen Basis teilen Sie:
`x.ln() / Float::from(10).ln()`.

Bricht ab, wenn die Zahl null oder negativ ist.

```ignore
// How many binary digits has a million?
let digits = Float::from(1_000_000).ln() / Float::from(2).ln();
```

<!-- entry: c64_kernal::Float::new en:aa398dc852fefc00 -->
Ein `Float` für eine Konstante, vom Compiler ausgerechnet: In einer `const` kostet es
während des Programmlaufs nichts, und BASIC wird nicht gefragt. Das `f64` wird auf die
32 Bits eines `Float` gerundet; Zahlen, die dafür zu klein sind, werden zu
[`ZERO`](Float::ZERO).

Außerhalb einer `const` ist es einfache Arithmetik mit ganzen Zahlen, die Ihr Programm
ausführt. `Float::from(2.5)` ist dasselbe.

```ignore
const GRAVITY: Float = Float::new(9.81);
```

Bricht ab, wenn die Zahl 1,7E38 oder größer ist (oder kleiner als -1,7E38), unendlich
oder "keine Zahl"; in einer `const`: wird nicht kompiliert.

<!-- entry: c64_kernal::Float::parse en:43899b2150f3c2ea -->
Liest eine Zahl aus Text, etwa `"3.5"`, `"-12"` oder `"1E6"`. `None`, wenn es keine ist.

Erlaubt sind: Leerzeichen davor und dahinter, ein Vorzeichen, Ziffern mit höchstens einem
Punkt und ein Exponent aus einer oder zwei Ziffern hinter `E` oder `e`, mit eigenem
Vorzeichen. `None` auch bei mehr als 30 Zeichen und bei einer Zahl über 1,7E38. BASICs
eigene Routine (FIN) liest die Ziffern, das Ergebnis ist also das, was BASIC daraus
machen würde.

Bricht nur im NMI-Fall aus "Wenn sich etwas nicht berechnen lässt" bei [`Float`] ab.

```ignore
let mut buffer = [0; 12];
match Float::parse(screen::read_line(&mut buffer)) {
    Some(x) => println!("Twice that is {}", x * 2),
    None => println!("That is not a number"),
}
```

<!-- entry: c64_kernal::Float::pow en:62e42b537dc79289 -->
Diese Zahl hoch `exponent`, aus BASICs `↑`. `exponent` kann ein `Float` sein oder jede
Zahl, die sich in einen umwandeln lässt.

BASIC rechnet es mit einem Logarithmus ([`ln`](Float::ln)) und [`exp`](Float::exp) aus.
Alles hoch 0 ist 1, 0 hoch jede andere Zahl ist 0.

Bricht ab, wenn diese Zahl negativ und `exponent` keine ganze Zahl ist oder wenn das
Ergebnis über 1,7E38 liegt.

```ignore
let cube = Float::from(1.5).pow(3); // 3.375
```

<!-- entry: c64_kernal::Float::sin en:42b076ab33410ae8 -->
Der Sinus eines Winkels im Bogenmaß: Eine volle Umdrehung ist 2π. Aus BASICs SIN: etwa
30.000 Takte. Für Winkel in Grad multiplizieren Sie zuerst mit `Float::PI / 180`.

Für eine Sinuswelle in einem Spiel oder einer Demo berechnen Sie damit einmal am Anfang
eine Tabelle.

```ignore
let degrees = 30;
let height = (Float::PI * degrees / 180).sin(); // 0.5
```

<!-- entry: c64_kernal::Float::sqrt en:aaf060c19d590167 -->
Die Quadratwurzel, aus BASICs SQR: etwa 54.000 Takte.

Bricht ab, wenn die Zahl negativ ist.

```ignore
println!("{}", Float::from(2).sqrt()); // 1.41421356
```

<!-- entry: c64_kernal::Float::tan en:4a25d3f33e2a59b0 -->
Der Tangens eines Winkels im Bogenmaß, aus BASICs TAN: der Sinus geteilt durch den
Kosinus, etwa 54.000 Takte.

Bricht ab, wenn der Kosinus 0 ergibt oder das Ergebnis über 1,7E38 liegt. Beides kann nur
sehr nahe an einer Vierteldrehung (π/2) und ihren ungeraden Vielfachen geschehen.

```ignore
let slope = (Float::PI / 8).tan();
```

<!-- entry: c64_kernal::Float::to_f32 en:1d1057fa89e0fdd0 -->
Als `f32`, um schneller zu rechnen: etwa 7 Stellen statt 9, gerundet. Ohne BASIC, und
auch in einer `const`. Zahlen unter etwa 1,2E-38 werden zu 0,0. `Float::from(x)` mit
einem `f32` führt zurück (`From<f32>`).

```ignore
# let angle = Float::ONE;
let speed: f32 = angle.sin().to_f32() * 2.5;
```

<!-- entry: c64_kernal::Float::to_i32 en:b4fb62b904cb58d9 -->
Die ganze Zahl ohne das, was hinter dem Komma steht: 2,9 ergibt 2, -2,9 ergibt -2.
Addieren Sie vorher 0,5, um eine positive Zahl zu runden.

Es verschiebt die Bits des `Float`, ohne BASIC: schnell, und auch in einer `const`.

Bricht ab, wenn das Ergebnis nicht passt: 2.147.483.648 oder mehr, oder -2.147.483.649
oder weniger. In einer `const`: wird nicht kompiliert.

```ignore
# let angle = Float::ZERO;
let row = (Float::from(12) + angle.sin() * 10).to_i32() as u8;
```

<!-- entry: c64_kernal::Registers en:b607acb2091d5238 -->
Die Register des Prozessors vor und nach einer ROM-Routine, für [`call`].

Der 6502 hat drei Register mit 8 Bits für Zahlen, A, X und Y, und ein Statusregister,
dessen Bits Flags sind: Bit 0 ist das Carry, Bit 1 "das Ergebnis war null", Bit 7 "das
Ergebnis war negativ". KERNAL-Routinen nehmen ihre Argumente in A, X, Y und im Carry
entgegen und geben ihre Ergebnisse auf demselben Weg zurück. Die Funktionen in [`raw`]
erledigen das für Sie; diese Struktur ist für [`call`] da.

```ignore
use c64::kernal::Registers;
// The KERNAL's PLOT at $FFF0: with the carry flag (bit 0 of status) set it tells where its
// cursor is, the row in X and the column in Y. (The module raw has it ready to use.)
let before = Registers { status: 1, ..Default::default() };
// SAFETY: PLOT only reads two variables.
let after = unsafe { kernal::call(0xFFF0, before) };
println!("row {}, column {}", after.x, after.y);
println!("the other registers: {} {}", after.a, after.status);
```

<!-- entry: c64_kernal::Registers::a en:e1c62e9a8aa5dcfc -->
Der Akkumulator.

<!-- entry: c64_kernal::Registers::carry en:08665795c86e655f -->
Das Carry-Flag, Bit 0 von [`status`](Self::status). Die meisten KERNAL-Routinen, die
fehlschlagen können, setzen es in diesem Fall, mit der Nummer des Fehlers in `a` (siehe
[`raw::Error`]).

```ignore
let r = kernal::Registers { status: 1, ..Default::default() };
assert!(r.carry());
```

<!-- entry: c64_kernal::Registers::status en:43e67746bc6cad84 -->
Das Statusregister. Vor dem Aufruf zählt nur das Carry (Bit 0); danach enthält es alle
acht Flags so, wie die Routine sie hinterlassen hat. [`carry`](Self::carry) und
[`zero`](Self::zero) lesen die beiden, mit denen KERNAL-Routinen antworten.

<!-- entry: c64_kernal::Registers::x en:111b3b4650581c31 -->
Das X-Register.

<!-- entry: c64_kernal::Registers::y en:3c312b8b2ddb929a -->
Das Y-Register.

<!-- entry: c64_kernal::Registers::zero en:2785b24c92884bb0 -->
Das Zero-Flag, Bit 1 von [`status`](Self::status). [`raw::stop`] antwortet zum Beispiel
damit: gesetzt heißt, RUN/STOP ist gedrückt.

```ignore
let r = kernal::Registers { status: 2, ..Default::default() };
assert!(r.zero());
```

<!-- entry: c64_kernal::call en:dfa69c6d032cf88e -->
Ruft eine ROM-Routine über ihre Adresse auf. Für alle KERNAL-Routinen, die Commodore
dokumentiert hat, gibt es Funktionen in [`raw`]; diese hier ist für die übrigen.

Sie lädt A, X, Y und das Carry aus `r`, springt nach `address` wie ein `JSR` und gibt
Ihnen alle vier Register so zurück, wie die Routine sie hinterlassen hat. Das
Interrupt-Flag ist danach so wie vorher (viele KERNAL-Routinen erlauben Interrupts an
ihrem Ende). Läuft Ihr Programm ohne den KERNAL, wird er für den Aufruf eingeblendet, wie
es [`with_kernal`] tut.

Sie kostet 165 Takte mehr als die Routine selbst, solange der KERNAL eingeblendet ist,
und etwa 600 mehr, wenn er erst eingeblendet werden muss (gemessen, ADR 0043).

# Sicherheit {#safety}
Die Routine muss zurückkehren, die Zeropage von `$02` bis `$8F` in Ruhe lassen (BASICs
Routinen tun das nicht: Nehmen Sie [`Float`]) und darf nicht in den Speicher des
Programms schreiben.

```ignore
use c64::kernal::Registers;
// $E544: the KERNAL's "clear the screen".
unsafe { kernal::call(0xE544, Registers::default()) };
```

<!-- entry: c64_kernal::clock en:9b16b26101a14290 -->
Die Uhr des KERNAL: 60 Ticks pro Sekunde, auf jedem C64.

```ignore
let start = clock::ticks();
// ... something that takes a while ...
println!("{} seconds", clock::since(start) / 60);
```

# Wofür sie gut ist und wofür nicht {#what-it-is-good-for-and-what-not}

Sie ist richtig für "warte zwei Sekunden" und "wie lange hat das gedauert". Aber sie
zählt im Interrupt des KERNAL, deshalb steht sie still,

- während ein Programm ohne den KERNAL läuft (`mem::prepare!(mem::Config::Io)`),
- meistens, während das Diskettenlaufwerk arbeitet: Der KERNAL sperrt dann die Interrupts.

Um diese Zeiten zu messen, nehmen Sie einen CIA-Timer (`irq::Timer`). Für Bewegungen auf
dem Bildschirm zählen Sie Bilder: `vic::wait_frames`.

# So funktioniert es {#how-it-works}

Der KERNAL stellt Timer A von CIA 1 so ein, dass er 60-mal pro Sekunde einen Interrupt
auslöst, auf PAL und NTSC gleichermaßen. Jedes Mal zählt sein Interrupt einen Zähler aus
drei Bytes bei `$A0`–`$A2` um eins hoch (UDTIM des KERNAL, [`raw::udtim`]). [`ticks`]
liest ihn mit RDTIM des KERNAL, [`raw::settim`] setzt ihn.

<!-- entry: c64_kernal::clock::TICKS_PER_SECOND en:a0fe62ea7445b7c0 -->
Ticks pro Sekunde: 60, auf PAL und NTSC gleichermaßen. (Die Bilder pro Sekunde
unterscheiden sich: 50 und 60.)

```ignore
println!("The C64 has been on for {} seconds", clock::ticks() / clock::TICKS_PER_SECOND);
```

<!-- entry: c64_kernal::clock::since en:507147bfb8c04cc4 -->
Die Ticks, die seit einem früheren [`ticks`] vergangen sind. Auch dann richtig, wenn die
Uhr zwischendurch nach 24 Stunden wieder bei 0 begonnen hat.

```ignore
let start = clock::ticks();
keyboard::wait_key();
println!("You needed {} ticks", clock::since(start));
```

<!-- entry: c64_kernal::clock::ticks en:7f710b636502c931 -->
Die Ticks seit dem Einschalten des C64, 60 pro Sekunde. Nach 24 Stunden beginnt die
Zählung wieder bei 0.

Sie liest den Zähler des KERNAL ([`raw::rdtim`]), steht also still, während der KERNAL
abgeschaltet ist, und meistens, während ein Diskettenlaufwerk arbeitet (siehe das
[Modul](self)). Nehmen Sie [`since`] für die Zeit zwischen zwei Werten.

```ignore
let now = clock::ticks();
println!("{} minutes since the C64 was switched on", now / (60 * clock::TICKS_PER_SECOND));
```

<!-- entry: c64_kernal::clock::wait en:f21ae02675218180 -->
Wartet so viele Ticks: 60 sind eine Sekunde. Währenddessen tut es nichts anderes, aber
Interrupts laufen weiter. Es zählt ab dem Tick, der beim Aufruf gerade läuft, kann also
bis zu einer sechzigstel Sekunde zu früh enden.

Bricht ab, wenn das Programm ohne den KERNAL läuft: Die Uhr steht dann still, und das
Warten würde nie enden. Nehmen Sie dann `vic::wait_frames`. Bei gesperrten Interrupts
(`mem::without_irqs`) endet es ebenfalls nie.

```ignore
clock::wait(2 * clock::TICKS_PER_SECOND);
```

<!-- entry: c64_kernal::clock_hz en:f22f29b7acb7f922 -->
Die Takte pro Sekunde dieses C64: [`PAL_HZ`] (985.248) oder [`NTSC_HZ`] (1.022.727), je
nachdem, was [`is_pal`] sagt. Für CIA-Timer und SID-Töne, die auf beiden stimmen.

```ignore
let tone = sid::frequency(440, kernal::clock_hz()); // an A everywhere
```

<!-- entry: c64_kernal::disk en:b651d8908ec05e28 -->
Das Diskettenlaufwerk: welches benutzt wird, was schiefging, Dateien löschen und
umbenennen.

Ein C64-Laufwerk (die 1541 und ihre Verwandten) ist ein eigener Computer, mit derselben
Art Prozessor wie der C64. Es findet die Dateien, und es weiß, was schiefging: Nach einem
Problem blinkt es und wartet, bis jemand nachfragt. Die Funktionen in
[`file`](crate::file) und hier fragen immer nach und geben Ihnen einen [`Error`], der es
in Worten sagt.

Bis zu vier Laufwerke lassen sich anschließen, mit den Nummern 8 bis 11. Programme
benutzen meist das Laufwerk, von dem sie geladen wurden, und genau das geschieht hier, bis
Sie mit [`select`] ein anderes wählen.

| Sie möchten | Nehmen Sie |
|---|---|
| ein anderes Laufwerk benutzen | [`select`], [`selected`], [`is_there`] |
| eine Datei löschen oder umbenennen | [`delete`], [`rename`] |
| wissen, wie viel Platz noch frei ist | [`free_blocks`] |
| dem Laufwerk einen eigenen Befehl schicken | [`command`] |
| die Meldung des Laufwerks lesen, nachdem Sie [`raw`] benutzt haben | [`status`], [`message`] |

Jede davon spricht über den seriellen Bus mit dem Laufwerk, und das dauert, vor allem
ein Blick ins Inhaltsverzeichnis ([`free_blocks`], [`delete`]). Interrupts setzen
währenddessen immer wieder aus, wie bei Dateien: siehe "Gut zu wissen" in
[`file`](crate::file).

Ein Laufwerk im C64 selbst geht genauso: ein RAM-Laufwerk, das sich in die Routinen des
KERNAL eingehängt hat, wie das, welches `c64::expansion::RamDisk::install_drive` macht. Am
Bus antwortet niemand für seine Nummer, also sprechen die Funktionen hier stattdessen über
den KERNAL mit ihm, so wie `OPEN 15,12,15` in BASIC.

```ignore
disk::select(9);
disk::delete("old level")?;
disk::rename("new level", "old level")?;
# Ok::<(), disk::Error>(())
```

# Dateinamen {#file-names}

Bis zu 16 Zeichen. Klein- und Großbuchstaben sind hier dasselbe: Beide werden zu den
Buchstaben, die Sie sehen, wenn Sie sich eine Diskette auf einem frisch eingeschalteten
C64 ansehen. Zeichen mit einer Bedeutung für das Laufwerk sind nicht erlaubt:
`* ? , : = " $ @ #`. Nur beim Lesen steht `*` am Ende eines Namens für "beliebig".

<!-- entry: c64_kernal::disk::Error en:3f04ccd510f1f915 -->
Warum etwas mit einer Datei oder einer Diskette nicht geklappt hat: der Fehler von allem
in [`file`](crate::file) und hier, vom Crate `c64-iec` (`c64::drive`) und von
`c64::loader`.

Geben Sie ihn mit `{}` aus, um es dem Spieler zu sagen, zum Beispiel `println!("{e}")`:
Jeder hat einen kurzen Satz. `{:?}` und `unwrap()` zeigen denselben Satz.

```ignore
use c64::disk::Error;
match file::save("score", &[1, 2, 3]) {
    Ok(()) => println!("Saved!"),
    // What the player can change:
    Err(Error::NoDrive) => println!("Please switch the disk drive on"),
    Err(Error::NoDisk) => println!("Please put a disk into the drive"),
    Err(Error::WriteProtected) => println!("Please take the sticker off the disk"),
    Err(Error::DiskFull) => println!("Please take another disk"),
    Err(Error::FileExists) => println!("There is a score already"),
    // A mistake in the program:
    Err(Error::BadName | Error::TooManyFiles | Error::WrongType) => println!("That can't work"),
    // These can happen when you load:
    Err(Error::NotFound | Error::TooBig | Error::Unfinished) => println!("This isn't our file"),
    // And the rest:
    Err(Error::ReadError) => println!("The disk is damaged"),
    // Only with the module `drive`:
    Err(Error::RecordSize | Error::NoSuchBlock) => println!("Not our disk"),
    // Only with `c64::loader`:
    Err(Error::WrongDrive) => println!("This drive can't load fast"),
    Err(Error::Drive(number)) => println!("The drive says: error {number}"),
}
```

<!-- entry: c64_kernal::disk::Error::BadName en:5c1c0c709c8b8353 -->
Ein Dateiname, der leer ist, länger als 16 Zeichen, oder ein Zeichen mit besonderer
Bedeutung enthält (siehe "Dateinamen" im [Modul](self)).

<!-- entry: c64_kernal::disk::Error::DiskFull en:7ece55f339b6cfa7 -->
Die Diskette ist voll, oder ihr Inhaltsverzeichnis ist es (144 Dateien). Siehe
[`free_blocks`].

<!-- entry: c64_kernal::disk::Error::Drive en:566e65f7e859f16a -->
Jede andere Meldung des Laufwerks: ihre Nummer, wie im Handbuch des Laufwerks. 31 zum
Beispiel ist ein [`command`], den das Laufwerk nicht kennt.

<!-- entry: c64_kernal::disk::Error::FileExists en:4b1bf6ca6aafc474 -->
Es gibt schon eine Datei mit diesem Namen. [`file::replace`](crate::file::replace)
überschreibt sie.

<!-- entry: c64_kernal::disk::Error::NoDisk en:95b360068d1d40a1 -->
Keine Diskette im Laufwerk, oder eine, die nicht formatiert ist (Fehler 74 des
Laufwerks).

<!-- entry: c64_kernal::disk::Error::NoDrive en:060a89de1dc30f4a -->
Kein Laufwerk mit dieser Nummer, oder es ist ausgeschaltet. Auch, wenn das Laufwerk
mittendrin nicht mehr geantwortet hat (ein herausgezogenes Kabel).

<!-- entry: c64_kernal::disk::Error::NoSuchBlock en:fa671f149824198b -->
Die Diskette hat keine solche Spur oder keinen solchen Sektor (`drive::Sectors`).

<!-- entry: c64_kernal::disk::Error::NotFound en:7c48da2295bb0880 -->
Es gibt keine Datei mit diesem Namen (Fehler 62 des Laufwerks). Auch von [`delete`] für
eine Datei, die offen ist.

<!-- entry: c64_kernal::disk::Error::ReadError en:0bf0cdeff140d688 -->
Das Laufwerk konnte einen Block nicht lesen (Fehler 20 bis 29 des Laufwerks, außer 26),
oder die Bytes kamen nicht über das Kabel. Die Diskette kann beschädigt sein, oder das
Kabel.

<!-- entry: c64_kernal::disk::Error::RecordSize en:8f1e31e6c3a3d26e -->
Eine Kartei, deren Karten eine andere Größe haben (`drive::Records`).

<!-- entry: c64_kernal::disk::Error::TooBig en:bbe71500a0626ddd -->
Die Datei ist größer als der Speicher dafür, von [`file::load`](crate::file::load).

<!-- entry: c64_kernal::disk::Error::TooManyFiles en:51c8fd49c81678b8 -->
Es sind mehr Dateien offen, als das Laufwerk verkraftet: Eine 1541 hat Platz für drei.
Oder mehr als die 10 des KERNAL sind in allen Laufwerken zusammen offen.

<!-- entry: c64_kernal::disk::Error::Unfinished en:2f95b84238c72c8d -->
Die Datei wurde nie fertig, weil die Diskette voll war oder das Programm mittendrin
anhielt: Das Inhaltsverzeichnis zeigt sie mit einem `*`. Eine solche Datei zu löschen
könnte andere zerstören! `disk::command("v")` ("validate") repariert die Diskette und
entfernt sie.

<!-- entry: c64_kernal::disk::Error::WriteProtected en:4f2f88cf020cd770 -->
Die Schreibschutzkerbe der Diskette ist zugeklebt (Fehler 26 des Laufwerks).

<!-- entry: c64_kernal::disk::Error::WrongDrive en:152341d6d3d4912b -->
Das Laufwerk ist von einer anderen Art, als hier gebraucht wird: `c64::loader` lässt sein
eigenes Programm in einer 1541, 1570 oder 1571 laufen.

<!-- entry: c64_kernal::disk::Error::WrongType en:e6c292339e16c5e4 -->
Die Datei hat einen anderen Typ, als hier gebraucht wird: Anhängen an eine Datei, die
keine Textdatei (SEQ) ist, oder eine Kartei (`drive::Records`) mit dem Namen einer
anderen Datei.

<!-- entry: c64_kernal::disk::command en:71dd9b95c844a8e0 -->
Schickt dem Laufwerk einen Befehl in seiner eigenen Sprache und sagt, ob er geklappt hat:
die Antwort des Laufwerks als [`Error`]. Das Handbuch des Laufwerks listet sie auf; ein
paar nützliche:

| Befehl | Was das Laufwerk tut |
|---|---|
| `"i"` | initialize: liest die Diskette neu ein (ihre ID und die Liste der freien Blöcke), nachdem eine Diskette gewechselt wurde |
| `"v"` | validate: legt die Liste der freien Blöcke neu an, entfernt unfertige Dateien |
| `"n:name,id"` | formatiert die Diskette: Alles darauf geht verloren |

Die Buchstaben dürfen klein oder groß sein: Beide werden zu dem, was das Laufwerk
erwartet. Der Befehl geht über Kanal 15, ohne ihn zu öffnen, offene Dateien bleiben also
offen.

Bricht ab, wenn der Befehl länger als 40 Zeichen ist: Mehr passt nicht in den Speicher,
den das Laufwerk dafür hat.

```ignore
disk::command("v")?; // "validate": repairs the list of free blocks
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_kernal::disk::delete en:160091cab45d7586 -->
Löscht eine Datei und gibt ihre Blöcke frei. Schließen Sie sie vorher, wenn sie offen
ist: Das Laufwerk löscht keine offenen Dateien, und Sie bekommen [`Error::NotFound`].

Es sieht zuerst ins Inhaltsverzeichnis: Eine Datei, die nie fertig wurde (ein `*` im
Inhaltsverzeichnis), ergibt [`Error::Unfinished`] und bleibt, weil ihr Löschen andere
Dateien beschädigen könnte. Ein Name mit `*` oder `?` ist [`Error::BadName`]: Dies
löscht eine Datei, nie mehrere.

```ignore
match disk::delete("high score") {
    Ok(()) => println!("Gone."),
    Err(e) => println!("{e}"),
}
```

<!-- entry: c64_kernal::disk::free_blocks en:c23c1bc87e0b8b6b -->
Wie viel Platz auf der Diskette noch frei ist, in Blöcken zu 254 Bytes. Eine leere
Diskette einer 1541 hat 664.

Es liest die letzte Zeile des Inhaltsverzeichnisses, "BLOCKS FREE.", und lässt das
Laufwerk die Dateien weglassen. [`Error::ReadError`], wenn sich das Inhaltsverzeichnis
nicht lesen lässt.

```ignore
println!("{} KB free", disk::free_blocks()? / 4);
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_kernal::disk::is_there en:42250ba14da2b7c2 -->
Gibt es ein Laufwerk mit dieser Nummer, und ist es eingeschaltet? Das gewählte Laufwerk
([`selected`]) ändert sich dadurch nicht.

Der KERNAL allein kann das nicht erkennen, wenn mehrere Laufwerke am Bus hängen. Dies
schickt dem Laufwerk ein "listen" und sieht nach, ob das Laufwerk 2 Millisekunden später
die DATA-Leitung des Busses hält: Das tut nur das gemeinte Laufwerk. Danach liest es die
Meldung des Laufwerks, eine wartende Meldung ist hinterher also weg ([`status`]).

Bricht ab, wenn `device` unter 8 oder über 30 liegt, wie bei [`select`].

```ignore
if disk::is_there(9) {
    println!("You can use a second drive");
}
```

<!-- entry: c64_kernal::disk::message en:0f68e5783a38e65d -->
Wie [`status`], aber in den eigenen Worten des Laufwerks, etwa `00, OK,00,00`: Nummer,
Text, Spur und Sektor. Durch die Nachfrage vergisst das Laufwerk die Meldung.

Der Text landet in `buffer`, in Großbuchstaben, ohne das RETURN am Ende; was keinen Platz
hat, fällt weg (40 Bytes reichen für jede Meldung einer 1541). [`Error::NoDrive`], wenn
das Laufwerk nicht da ist.

```ignore
let mut buffer = [0; 40];
println!("{}", disk::message(&mut buffer)?);
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_kernal::disk::rename en:1d8ca75935392e9a -->
Gibt einer Datei einen neuen Namen. Ihr Inhalt und ihr Platz auf der Diskette bleiben.

[`Error::NotFound`], wenn es keine Datei `old` gibt, [`Error::FileExists`], wenn es schon
eine namens `new` gibt, [`Error::BadName`] für einen Namen, der nicht erlaubt ist (siehe
"Dateinamen" im [Modul](self)).

```ignore
disk::rename("level", "level old")?;
# Ok::<(), disk::Error>(())
```

<!-- entry: c64_kernal::disk::select en:71e2726be7649796 -->
Wählt das Laufwerk für alles Folgende: 8 bis 11 (Festplatten und andere Geräte: bis 30).
Offene Dateien bleiben bei ihrem Laufwerk.

Es merkt sich nur die Nummer: Ob das Laufwerk da ist, erfahren Sie beim nächsten Zugriff
darauf ([`Error::NoDrive`]), oder Sie fragen vorher [`is_there`]. Bis zum ersten `select`
ist es das Laufwerk, von dem Ihr Programm geladen wurde ([`selected`]).

Bricht ab, wenn `device` unter 8 oder über 30 liegt.

```ignore
disk::select(9);
println!("Saving on drive {}", disk::selected());
```

<!-- entry: c64_kernal::disk::selected en:f02b1fdd35e6a335 -->
Die Nummer des Laufwerks, das gerade benutzt wird: die des letzten [`select`], sonst die
des Laufwerks, von dem Ihr Programm geladen wurde (der KERNAL merkt sie sich bei `$BA`),
sonst 8.

```ignore
println!("Please put the disk into drive {}", disk::selected());
```

<!-- entry: c64_kernal::disk::status en:b2d4f28b1c7a06b3 -->
Was das Laufwerk zum letzten Vorgang zu sagen hat. Die Funktionen dieses SDK fragen von
selbst nach: Sie brauchen dies, nachdem Sie [`raw`] benutzt haben.

Es fragt das gewählte Laufwerk auf Kanal 15 nach seiner Meldung, wie [`message`], und
macht aus ihrer Nummer einen [`Error`]: `Ok` für 0 bis 19 und 73 (die Meldung nach dem
Einschalten). Durch die Nachfrage vergisst das Laufwerk die Meldung, und seine Lampe hört
auf zu blinken.

```ignore
if let Err(e) = disk::status() {
    println!("{e}");
}
```

<!-- entry: c64_kernal::file en:873c92ed075654f6 -->
Dateien auf Diskette: Highscores, Level, Bilder, Texte.

# Alles auf einmal {#all-at-once}

Die meisten Programme brauchen nur diese drei: [`save`] schreibt ein Stück Speicher in
eine Datei, [`load`] holt es zurück, [`replace`] überschreibt eine ältere.

```ignore
let scores = [10, 25, 99];
if let Err(e) = file::replace("scores", &scores) {
    println!("Not saved: {e}");
}

let mut again = [0; 3];
file::load("scores", &mut again)?;
# Ok::<(), file::Error>(())
```

# Stück für Stück {#piece-by-piece}

Ein Text von 20 KB muss nicht in den Speicher passen: [`File`] liest und schreibt ihn
in Teilen.

```ignore
use core::fmt::Write;

let mut diary = File::create("diary")?;
writeln!(diary, "Dear diary, today I wrote {} bytes", 42).unwrap();
diary.close()?;

let mut diary = File::open("diary")?;
let mut buffer = [0; 80];
while let Some(line) = diary.read_line(&mut buffer)? {
    println!("{line}");
}
# Ok::<(), file::Error>(())
```

# Gut zu wissen {#good-to-know}

- **Es dauert.** Ein C64 mit einer 1541 liest etwa 400 Bytes pro Sekunde, und eine Datei
  zu öffnen dauert ein, zwei Sekunden. Geben Sie vorher "Loading" aus. Gemessen in VICE
  mit echter 1541-Emulation: [`load`] 365 Bytes pro Sekunde (PAL; NTSC 351), 1.000 Bytes
  gespeichert in 6,1 Sekunden. `c64::loader` (der Crate `c64-loader`) lädt 790 Bytes pro
  Sekunde von einer 1541 und lässt die Interrupts weiterlaufen.
- **Interrupts setzen aus**, während der KERNAL auf das Laufwerk wartet, jedes Mal bis zu
  anderthalb Sekunden lang, und etwa die Hälfte von ihnen findet gar nicht statt. Die
  Musik stolpert, Farblinien verschwinden, und die [`clock`](crate::clock) verliert Zeit.
  Laden Sie, während sonst nichts geschehen muss, und schalten Sie Raster-Effekte vorher
  ab.
- **Keine NMIs!** Halten Sie zuerst Ihre Timer für [NMI-Handler](crate::vectors::Vector::Nmi)
  an (`irq::Timer::A2.stop()`). Das Laufwerk schickt seine Bits in seinem eigenen Tempo,
  und der KERNAL kann einen NMI nicht sperren: Während Ihr Handler läuft, gehen Bits
  verloren, und der KERNAL wartet ewig auf sie.
- **Timer B von CIA 1 gehört währenddessen dem KERNAL** (`irq::Timer::B1`): Er bleibt
  stehen. Starten Sie ihn danach neu, oder nehmen Sie einen anderen.
- **Mindestens zwei Bytes.** Eine 1541 schreibt ein RETURN in eine Datei, die Sie leer
  lassen, und gibt eine Datei mit einem einzigen Byte als vier zurück (ein Fehler in ihrem
  ROM). [`save`] schreibt immer zwei Bytes mehr und ist deshalb nicht betroffen.
- Namen, Laufwerke und Fehler: siehe [`disk`]. Jede Funktion hier benutzt das
  [gewählte](crate::disk::select) Laufwerk, anfangs das, von dem Ihr Programm kam.

<!-- entry: c64_kernal::file::File en:5b1eec48c6644d4a -->
Eine offene Datei, um sie Stück für Stück zu lesen oder zu schreiben. [`File::open`]
liest, [`File::create`] schreibt eine neue, [`File::append`] schreibt am Ende weiter. Für
eine ganze Datei auf einmal sind [`load`] und [`save`] kürzer.

Schließen Sie eine Datei, in die Sie geschrieben haben, mit [`close`](File::close): Erst
dann wissen Sie, dass alles auf der Diskette steht. Sonst wird sie geschlossen, wenn die
Variable verschwindet, und Sie erfahren nichts von Problemen.

Auf einer 1541 können bis zu drei Dateien gleichzeitig offen sein; eine vierte ergibt
[`Error::TooManyFiles`]. Das Laufwerk hält die Daten der Datei in seinem eigenen
Speicher, nicht in Ihrem.

```ignore
// Write two lines, then read them again.
use core::fmt::Write;
let mut f = File::create("notes")?;
let _ = writeln!(f, "buy milk");
let _ = writeln!(f, "call grandma");
f.close()?; // also tells whether the lines were written

let mut f = File::open("notes")?;
let mut line = [0; 80];
while let Some(text) = f.read_line(&mut line)? {
    println!("{text}");
}
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::File::append en:c867d6a7e8d4fe6b -->
Öffnet eine mit [`create`](File::create) angelegte Datei, um an ihrem Ende weiterzuschreiben.
Was darin stand, bleibt.

[`Error::NotFound`], wenn es keine solche Datei gibt, [`Error::WrongType`], wenn sie keine
SEQ-Datei ist (zum Beispiel eine von [`save`]).

```ignore
let mut f = File::append("story")?;
f.write(&[4])?;
f.close()?;
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::File::close en:4b6048025cac4269 -->
Schließt die Datei und sagt, ob seit dem Öffnen alles gut gegangen ist: ein Fehler eines
früheren [`write`](File::write) oder das, was das Laufwerk nach dem Schließen sagt. Erst
jetzt ist eine geschriebene Datei vollständig auf der Diskette.

Ohne `close` wird die Datei geschlossen, wenn die Variable verschwindet, und ein Fehler
geht verloren.

```ignore
let mut f = File::create("story")?;
f.write(b"THE END")?;
f.close()?;
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::File::create en:b996e9cdb6e2e07c -->
Legt eine neue Datei zum Schreiben an (Typ SEQ, der Typ des C64 für Texte und Daten).
Gibt es schon eine mit diesem Namen: [`Error::FileExists`]; löschen Sie sie vorher mit
[`disk::delete`].

Schreiben Sie mit [`write`](File::write) oder `write!` und schließen Sie mit
[`close`](File::close) ab. Bis dahin zeigt das Inhaltsverzeichnis die Datei mit einem
`*`: unfertig. Andere Fehler: [`Error::BadName`] (hier kein `*`),
[`Error::WriteProtected`], [`Error::TooManyFiles`], [`Error::NoDrive`].

```ignore
let mut f = File::create("story")?;
f.write(&[1, 2, 3])?;
f.close()?;
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::File::open en:cd415800342e87a0 -->
Öffnet eine Datei vom Typ PRG oder SEQ zum Lesen. Lesen Sie sie mit [`read`](File::read)
oder [`read_line`](File::read_line). Eine PRG-Datei beginnt mit zwei Bytes für ihre
Adresse; `read` liefert Ihnen auch diese ([`load`] lässt sie weg).

`*` am Ende des Namens steht für den Rest: `"level*"` öffnet die erste Datei, deren Name
mit "level" beginnt.

Das Laufwerk sucht die Datei jetzt und sagt, ob sie da ist: [`Error::NotFound`]. Andere
Fehler: [`Error::BadName`], [`Error::TooManyFiles`], [`Error::NoDrive`],
[`Error::NoDisk`].

```ignore
let mut f = File::open("story")?;
let mut first = [0; 16];
let n = f.read(&mut first)?;
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::File::read en:d2a2a3aac65c3ba8 -->
Liest die nächsten Bytes nach `buffer` und gibt ihre Anzahl zurück: so viele, wie
hineinpassen, weniger am Ende der Datei, 0 danach. Die Bytes kommen so, wie sie auf der
Diskette stehen, ohne Kompilierung ([`read_line`](File::read_line) kompiliert).

Jedes Byte kommt über den seriellen Bus vom Laufwerk, etwa 400 pro Sekunde; Interrupts
setzen währenddessen immer wieder aus (siehe das [Modul](self)). [`Error::ReadError`],
wenn sich die Diskette nicht lesen lässt, [`Error::NoDrive`], wenn das Laufwerk nicht
mehr antwortet.

```ignore
let mut f = File::open("story")?;
let mut buffer = [0; 64];
let mut sum = 0u32;
loop {
    let n = f.read(&mut buffer)?;
    if n == 0 {
        break;
    }
    for b in &buffer[..n] {
        sum += *b as u32;
    }
}
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::File::read_line en:e45b33ac592d78b6 -->
Liest die nächste Zeile eines Textes, ohne das RETURN an ihrem Ende. `None` nach der
letzten.

Sie wird aus den Zeichencodes des C64 übersetzt ([`petscii::to_ascii`]); Zeichen, die
Rusts ASCII nicht hat (Farben, Grafikzeichen), werden zu `?`. Eine Zeile, die länger als
`buffer` ist, kommt in Stücken. Eine leere Zeile ist `Some("")`.

Der Text steht in `buffer`: Der `&str` lebt so lange wie dieser. Fehler wie bei
[`read`](File::read).

```ignore
let mut f = File::open("story")?;
let mut buffer = [0; 80];
while let Some(line) = f.read_line(&mut buffer)? {
    println!("{line}");
}
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::File::write en:f3462a2883373da9 -->
Schreibt Bytes so, wie sie sind, ohne Kompilierung. Für Texte nehmen Sie
`write!(file, ...)`, das sie in die Zeichencodes des C64 übersetzt. `data` kann überall
liegen, auch im Speicher unter dem KERNAL.

Nach [`Error::DiskFull`] fehlt der Rest, und die Datei lässt sich nicht fertigstellen
([`Error::Unfinished`]). Wenn sie zu groß werden könnte, sehen Sie vorher bei
[`disk::free_blocks`] nach, wie es [`save`] tut. Nach einem Fehler liefert jedes weitere
`write` denselben Fehler, und ebenso [`close`](File::close).

```ignore
let mut f = File::create("numbers")?;
f.write(&[1, 2, 3])?;
f.close()?;
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::load en:34807a136e113b2e -->
Lädt eine Datei nach `buffer` und gibt die Anzahl der Bytes zurück. Bei Dateien, die
[`save`] geschrieben hat, und bei allen anderen vom Typ PRG werden die ersten zwei Bytes,
eine Adresse, weggelassen. Die Datei landet in `buffer`, wo auch immer das liegt, nicht
an ihrer Adresse.

[`Error::TooBig`], wenn sie nicht hineinpasst; `buffer` enthält dann ihren Anfang.
[`Error::NotFound`], wenn es keine solche Datei gibt; `*` am Ende des Namens steht für
den Rest.

Es liest 365 Bytes pro Sekunde (gemessen in VICE mit echter 1541-Emulation, PAL; NTSC
351), und Interrupts setzen währenddessen immer wieder aus. `c64::loader` ist mehr als
doppelt so schnell und lässt sie weiterlaufen.

```ignore
let level = mem::claim(2000).into_slice(0);
let length = file::load("level 1", level)?;
# Ok::<(), file::Error>(())
```

<!-- entry: c64_kernal::file::replace en:e021867eb8654d9a -->
Speichert `data` in einer Datei. Eine ältere Datei mit diesem Namen wird vorher gelöscht,
wenn die neue Platz hat: Sonst bekommen Sie [`Error::DiskFull`], und die alte bleibt.
Die Datei hat den Typ PRG, wie bei [`save`].

Wurde die alte Datei nie fertig (ein `*` im Inhaltsverzeichnis), bekommen Sie
[`Error::Unfinished`], und nichts ändert sich: Sie zu löschen könnte andere Dateien
beschädigen.

```ignore
file::replace("high score", &[99])?;
# Ok::<(), file::Error>(())
```

(Das eigene "Speichern und Ersetzen" des Laufwerks, `@:`, wird nicht benutzt: Es ist
berüchtigt dafür, in manchen Versionen der 1541 andere Dateien zu zerstören.)

<!-- entry: c64_kernal::file::save en:753521ae6d030673 -->
Speichert `data` in einer neuen Datei. Gibt es schon eine mit diesem Namen, geschieht ihr
nichts, und Sie bekommen [`Error::FileExists`]: [`replace`] überschreibt.

Die Datei hat den Typ PRG, wie Programme und fast alle Datendateien auf C64-Disketten:
Sie beginnt mit zwei Bytes für die Adresse, an der die Daten lagen. [`load`] lässt sie
wieder weg.

Es sieht zuerst ins Inhaltsverzeichnis und schreibt dann: 1.000 Bytes dauerten in VICE
mit echter 1541-Emulation 6,1 Sekunden. Jeder Block der Diskette fasst 254 Bytes.

```ignore
let level = [1, 2, 3, 4];
file::save("level 1", &level)?;
# Ok::<(), file::Error>(())
```

Ist nicht genug Platz, bekommen Sie [`Error::DiskFull`], bevor irgendetwas geschrieben
wird. Andere Fehler: [`Error::BadName`] (hier kein `*`), [`Error::WriteProtected`],
[`Error::NoDisk`], [`Error::NoDrive`].

<!-- entry: c64_kernal::is_pal en:5cceda4a6b592b3a -->
Ist dies ein PAL-C64 (Europa, 50 Bilder pro Sekunde) oder ein NTSC-C64 (Amerika, 60)?
Der KERNAL findet das beim Einschalten heraus, an den Zeilen, die der VIC zeichnet, und
hält die Antwort bei `$02A6` fest (nicht 0: PAL). Dies liest dieses Byte: Das ist schnell
und stimmt auch, während der KERNAL abgeschaltet ist.

Die beiden unterscheiden sich in mehr als der Geschwindigkeit: Ein PAL-Bild hat 312
Zeilen zu 63 Takten, ein NTSC-Bild 263 Zeilen zu 65 (die ältesten NTSC-C64: 262 zu 64).
Fragen Sie nach, wenn das Timing auf beiden stimmen muss, oder nehmen Sie [`clock_hz`].

```ignore
let frames_per_second = if kernal::is_pal() { 50 } else { 60 };
```

<!-- entry: c64_kernal::keyboard en:3920d4f48dde0e35 -->
Welche Tasten jemand drückt.

```ignore
println!("Press any key");
keyboard::wait_key();
```

# Wie der C64 seine Tastatur liest {#how-the-c64-reads-its-keyboard}

Die Tasten sitzen in einem Raster aus 8 Zeilen und 8 Spalten, verdrahtet mit CIA 1
(`$DC00` und `$DC01`). 60-mal pro Sekunde, auf PAL und NTSC gleichermaßen, steuert der
Interrupt des KERNAL jede Zeile der Reihe nach an, sieht nach, welche Spalten antworten,
und legt eine neu gedrückte Taste als PETSCII-Code (siehe [`petscii`]) in einen kleinen
Puffer bei `$0277` (Platz für 10 Tasten; `$C6` sagt, wie viele darin sind). [`key`]
nimmt die nächste heraus und macht daraus einen [`Key`]. So geht keine Taste verloren,
während Ihr Programm beschäftigt ist, aber alte Tasten können dort warten: [`clear`]
vergisst sie, zum Beispiel vor einer Frage, die jemand versehentlich beantworten könnte.

| Sie möchten | Nehmen Sie |
|---|---|
| auf eine Taste reagieren und sofort weitermachen (Spiele) | [`key`] |
| auf eine Taste warten (Menüs, "Taste drücken") | [`wait_key`] |
| wissen, ob SHIFT, C= oder CTRL gehalten wird | [`modifiers`] |
| jemanden etwas Langes abbrechen lassen | [`stop_pressed`] |
| vorher getippte Tasten vergessen | [`clear`] |
| alle Tasten wiederholen lassen, oder keine | [`set_repeat`] |
| eine ganze Textzeile, mit Cursor | `screen::read_line` im Crate `c64` |

Zum Steuern in einem Spiel geht es so:

```ignore
let mut x = 160;
loop {
    vic::wait_frames(1);
    match keyboard::key() {
        Some(Key::Left) => x -= 2,
        Some(Key::Right) => x += 2,
        _ => {}
    }
    vic::set_sprite_pos(Sprite::S0, x, 120);
}
```

# Gut zu wissen {#good-to-know}

- Nur die Cursortasten, die Leertaste und INST/DEL wiederholen sich, während Sie sie
  halten. [`set_repeat`] ändert das.
- Ein Joystick in Port 1 teilt sich seine Leitungen mit der Tastatur und tippt Unsinn.
  Spieler nehmen Port 2.
- In VICE liegen manche C64-Tasten woanders auf der Tastatur Ihres PCs: RUN/STOP ist
  Escape, die C=-Taste ist die linke Strg-Taste, CTRL ist Tab.
- Ohne den KERNAL (`mem::prepare!(mem::Config::Io)`) sieht niemand 60-mal pro Sekunde
  nach. [`key`] sieht dann selbst nach (SCNKEY des KERNAL, [`raw::scnkey`]): Rufen Sie es
  einmal pro Bild auf.

<!-- entry: c64_kernal::keyboard::Key en:63c3cf978db5f916 -->
Eine Taste, oder eine Taste zusammen mit SHIFT: das, was die Person gemeint hat. [`key`]
und [`wait_key`] liefern eine; [`Key::from_petscii`] macht eine aus einem Code des
KERNAL.

Für manche davon hat der C64 keine eigenen Tasten: SHIFT und INST/DEL ist
[`Insert`](Key::Insert), SHIFT und CLR/HOME ist [`Clear`](Key::Clear), SHIFT und RUN/STOP
ist [`Run`](Key::Run), und SHIFT mit F1 ist F2.

```ignore
match keyboard::wait_key() {
    // Steering
    Key::Up | Key::Down | Key::Left | Key::Right => println!("One step"),
    Key::Char(' ') => println!("Fire!"),
    Key::F(1) => println!("Help"),
    Key::F(n) => println!("Function key {n}"),
    // Typing
    Key::Char(c) => println!("The character {c}"),
    Key::Return => println!("Done"),
    Key::Delete | Key::Insert => println!("Change the text"),
    Key::Home | Key::Clear => println!("Back to the beginning"),
    // The rest
    Key::Stop | Key::Run => println!("The end"),
    Key::Other(code) => println!("PETSCII code {code}"),
}
```

<!-- entry: c64_kernal::keyboard::Key::Char en:c4b9aa87727bc922 -->
Ein Buchstabe, eine Ziffer, ein Zeichen oder das Leerzeichen. Buchstaben kommen als
Kleinbuchstaben (`'a'`), mit SHIFT als Großbuchstaben (`'A'`). Die eigenen Tasten des
C64 £, ↑ und ← kommen als `'£'`, `'↑'` und `'←'`.

<!-- entry: c64_kernal::keyboard::Key::Clear en:d8638cc799bb1ec9 -->
SHIFT und CLR/HOME: den Bildschirm leeren.

<!-- entry: c64_kernal::keyboard::Key::Delete en:a22246779bc5d952 -->
INST/DEL: das Zeichen vor dem Cursor löschen.

<!-- entry: c64_kernal::keyboard::Key::Down en:90b2319d3dcc8179 -->
Cursor nach unten.

<!-- entry: c64_kernal::keyboard::Key::F en:c3c1cc2066541709 -->
Die Funktionstasten, nach ihrer Nummer: 1 bis 8. Der C64 hat rechts vier Tasten, F1, F3,
F5 und F7; mit SHIFT sind es F2, F4, F6 und F8.

<!-- entry: c64_kernal::keyboard::Key::Home en:f65d2b6f198b34ab -->
CLR/HOME: in die linke obere Ecke.

<!-- entry: c64_kernal::keyboard::Key::Insert en:211953d880120500 -->
SHIFT und INST/DEL: ein Leerzeichen einfügen.

<!-- entry: c64_kernal::keyboard::Key::Left en:ba68ad9a9a4092a2 -->
Cursor nach links.

<!-- entry: c64_kernal::keyboard::Key::Other en:9fa1770ca8ce5250 -->
Alles andere, als PETSCII-Code: Farben (CTRL oder C= und eine Ziffer), Grafikzeichen (C=
und ein Buchstabe).

<!-- entry: c64_kernal::keyboard::Key::Return en:5fbe26c57dd312e8 -->
RETURN, auch zusammen mit SHIFT.

<!-- entry: c64_kernal::keyboard::Key::Right en:13303f65753f5719 -->
Cursor nach rechts.

<!-- entry: c64_kernal::keyboard::Key::Run en:ddf93b11fee7a4d6 -->
SHIFT und RUN/STOP.

<!-- entry: c64_kernal::keyboard::Key::Stop en:a160e971ce662e2b -->
RUN/STOP.

<!-- entry: c64_kernal::keyboard::Key::Up en:b205185c74f36a02 -->
Cursor nach oben.

<!-- entry: c64_kernal::keyboard::Key::from_petscii en:090e1cf60a519c8d -->
Die Taste zu einem PETSCII-Code des KERNAL, wie [`raw::getin`] und der Tastaturpuffer
sie liefern. Jeder Code ergibt eine Taste: Was keinen eigenen Namen hat, wird zu
[`Key::Other`]. Auch in einer `const`.

```ignore
assert_eq!(Key::from_petscii(0x11), Key::Down);
assert_eq!(Key::from_petscii(0x41), Key::Char('a'));
assert_eq!(Key::from_petscii(0x85), Key::F(1));
assert_eq!(Key::from_petscii(0x1C), Key::Other(0x1C)); // CTRL and 3: red
```

<!-- entry: c64_kernal::keyboard::Modifiers en:83c6550d8cc99572 -->
Die Tasten, die zusammen mit einer anderen gehalten werden, von [`modifiers`].

```ignore
let held = keyboard::modifiers();
if held.shift {
    println!("SHIFT: faster");
}
if held.commodore || held.control {
    println!("C= or CTRL: a special move");
}
```

<!-- entry: c64_kernal::keyboard::Modifiers::commodore en:dc720e1426c491a2 -->
Die Taste mit dem Commodore-Zeichen.

<!-- entry: c64_kernal::keyboard::Modifiers::control en:2e2f732a40ed64de -->
CTRL.

<!-- entry: c64_kernal::keyboard::Modifiers::shift en:79506db0628f0143 -->
Eine der SHIFT-Tasten, oder SHIFT LOCK.

<!-- entry: c64_kernal::keyboard::Repeat en:660432ee31821a8a -->
Welche Tasten sich wiederholen, während jemand sie hält, für [`set_repeat`]. Die Werte
sind das, was der KERNAL bei `$028A` ablegt.

```ignore
use c64::keyboard::Repeat;
keyboard::set_repeat(Repeat::All); // a game: steering with letters
keyboard::set_repeat(Repeat::None); // a menu: one step for each press
keyboard::set_repeat(Repeat::CursorKeys); // as at the start
```

<!-- entry: c64_kernal::keyboard::Repeat::All en:5cab75322e103d9f -->
Alle: gut zum Steuern mit Buchstaben wie W, A, S, D.

<!-- entry: c64_kernal::keyboard::Repeat::CursorKeys en:8cb5970b3dbdf5f9 -->
Die Cursortasten, die Leertaste und INST/DEL, wie nach dem Einschalten des C64.

<!-- entry: c64_kernal::keyboard::Repeat::None en:a0cf7cfd3d3d7c9a -->
Keine: Jeder Druck ergibt eine Taste, egal wie lange sie gehalten wird.

<!-- entry: c64_kernal::keyboard::clear en:fe45e606cabe504f -->
Vergisst die bisher getippten Tasten: Der Puffer des KERNAL ist danach leer
(`$C6` = 0). Nehmen Sie es vor einer Frage, damit eine früher gedrückte Taste sie nicht
beantwortet.

```ignore
keyboard::clear();
println!("Really delete everything? (y/n)");
let sure = keyboard::wait_key() == Key::Char('y');
```

<!-- entry: c64_kernal::keyboard::key en:d666fdbb7f219e3b -->
Die nächste Taste, die jemand getippt hat, oder `None`. Wartet nicht: richtig für die
Hauptschleife eines Spiels. [`wait_key`] wartet.

Es nimmt die älteste Taste aus dem Puffer des KERNAL (`$0277`, bis zu 10 Tasten) und
rückt die anderen nach, mit gesperrten Interrupts für diesen Moment. Ohne den KERNAL
sieht es zuerst selbst auf der Tastatur nach ([`raw::scnkey`]), rufen Sie es dann also
einmal pro Bild auf.

Eine gedrückt gehaltene Taste kommt einmal und dann wieder, wenn sie sich wiederholt:
siehe [`set_repeat`].

```ignore
if let Some(Key::F(1)) = keyboard::key() {
    println!("Help!");
}
```

<!-- entry: c64_kernal::keyboard::modifiers en:f57460a6494efd26 -->
Welche von SHIFT, C= und CTRL gerade gehalten werden.

Es liest, was der KERNAL beim letzten Blick auf die Tastatur gefunden hat (`$028D`), vor
höchstens einer sechzigstel Sekunde. Ohne den KERNAL ist das nur so neu wie der letzte
Aufruf von [`key`].

```ignore
let fast = keyboard::modifiers().shift;
```

<!-- entry: c64_kernal::keyboard::set_repeat en:25e3125874d13f5e -->
Wählt, welche Tasten sich wiederholen, während jemand sie hält: schreibt `$028A`, ab
sofort.

Der KERNAL legt eine wiederholte Taste nur nach, solange sein Puffer leer ist, ein
Programm, das Tasten langsam abholt, bekommt also keine lange Schlange davon.

```ignore
use c64::keyboard::Repeat;
keyboard::set_repeat(Repeat::All); // steering with letters
```

<!-- entry: c64_kernal::keyboard::stop_pressed en:04fb8426783baf19 -->
Wird RUN/STOP gerade gehalten? Ein guter Ausweg aus etwas, das lange dauert. Es nimmt
keine Taste aus dem Puffer und wartet nicht.

Es liest, was der Interrupt des KERNAL auf der Tastaturzeile mit RUN/STOP gesehen hat
(`$91`), die Antwort kann also bis zu einer sechzigstel Sekunde alt sein. Ohne den KERNAL
ruft es selbst UDTIM des KERNAL auf ([`raw::udtim`]), um frisch nachzusehen, und lässt
die Uhr, wie sie war.

```ignore
while !keyboard::stop_pressed() {
    // ... draw one more star ...
}
```

<!-- entry: c64_kernal::keyboard::wait_key en:11e32488908fcc22 -->
Wartet, bis jemand eine Taste drückt, und liefert sie. Richtig für Menüs und "Taste
drücken"; ein Spiel, das währenddessen weiterlaufen muss, fragt stattdessen [`key`].

Eine Taste, die vorher getippt wurde und noch im Puffer liegt, zählt: Rufen Sie vorher
[`clear`] auf, wenn nur eine neue zählen soll. Interrupts laufen weiter, während es
wartet.

```ignore
match keyboard::wait_key() {
    Key::Char(c) => println!("You pressed {c}"),
    Key::Return => println!("RETURN"),
    other => println!("{other:?}"),
}
```

<!-- entry: c64_kernal::petscii en:a7bb2b1ea67cb560 -->
PETSCII, der eigene Zeichencode des C64, und wie er sich auf die Zeichen in Rust-Texten
abbildet.

In den Sechzigern einigten sich die Computer auf ASCII; Commodore hatte eine eigene Idee.
In **PETSCII** sind Klein- und Großbuchstaben vertauscht, und es gibt Codes für Farben und
Cursorbewegungen. Sie begegnen ihm in Dateien, die andere C64-Programme geschrieben haben,
und in den Routinen des KERNAL, etwa [`raw::chrout`](crate::raw::chrout) und
[`raw::getin`](crate::raw::getin). Der Rest dieses SDK übersetzt von selbst: `println!`,
`write!` und `read_line` von [`File`](crate::file::File), [`keyboard`](crate::keyboard).

| Zeichen | in Rust (ASCII) | in PETSCII |
|---|---|---|
| `a` bis `z` | `$61`–`$7A` | `$41`–`$5A` |
| `A` bis `Z` | `$41`–`$5A` | `$C1`–`$DA` |
| Ziffern, Leerzeichen, `! " # $ % & ' ( ) * + , - . / : ; < = > ? @ [ ]` | dieselben | dieselben |
| Zeilenende | `$0A` (`\n`) | `$0D` |
| `£` `↑` `←` | nicht in ASCII; hier `\` `^` `_` | `$5C` `$5E` `$5F` |

<!-- entry: c64_kernal::petscii::from_ascii en:5ed0511b99cc2d76 -->
Der PETSCII-Code eines ASCII-Zeichens, für die Routinen des KERNAL oder eine Datei, die
andere C64-Programme lesen. Es sind ein paar Vergleiche, keine Tabelle, und es
funktioniert auch in einer `const`.

Kleinbuchstaben werden zu `$41`–`$5A`, Großbuchstaben zu `$C1`–`$DA`, `\n` wird zu
RETURN (`$0D`). `\`, `^` und `_` werden zu £, ↑ und ← des C64 (siehe die Tabelle
[oben](self)). Zeichen, die der C64 nicht hat (`` ` ``, `{`, `|`, `}`, `~`,
Steuerzeichen außer `\n` und Bytes ab 128), werden zu `?`.

```ignore
use c64::kernal::petscii;
assert_eq!(petscii::from_ascii(b'a'), 0x41);
assert_eq!(petscii::from_ascii(b'A'), 0xC1);
assert_eq!(petscii::from_ascii(b'\n'), 0x0D);
```

<!-- entry: c64_kernal::petscii::to_ascii en:1e7d18c681050b82 -->
Das ASCII-Zeichen zu einem PETSCII-Code, oder `None` für Farben, Cursorbewegungen und die
Grafikzeichen. In einer `const` verwendbar.

Beide Arten von RETURN (`$0D`, und `$8D` mit SHIFT) werden zu `\n`, das mit SHIFT
getippte Leerzeichen (`$A0`) zu einem Leerzeichen. Großbuchstaben haben in PETSCII zwei
Codes, `$C1`–`$DA` und `$61`–`$7A`: Beide werden zu `A` bis `Z`. £, ↑ und ← des C64
(`$5C`, `$5E`, `$5F`) werden zu `\`, `^` und `_`.

```ignore
use c64::kernal::petscii;
assert_eq!(petscii::to_ascii(0x41), Some(b'a'));
assert_eq!(petscii::to_ascii(0x93), None); // "clear the screen"
```

<!-- entry: c64_kernal::raw en:d03955e375604e25 -->
Die eigenen Routinen des KERNAL, je eine Funktion: für alles, was die freundlicheren
Module ([`keyboard`](crate::keyboard), [`file`](crate::file), [`disk`](crate::disk),
[`clock`](crate::clock)) nicht tun, und für alle, die den KERNAL aus Assembler oder aus
einem Buch kennen.

Die 39 Routinen werden über eine Tabelle am Ende des ROM (`$FF81`–`$FFF3`) aufgerufen:
je drei Bytes, ein `JMP` zum eigentlichen Code (manche davon über einen
[Vektor](crate::vectors), damit Programme sich einhängen können). Commodore hat diese
Adressen vom VIC-20 bis zum C128 gleich gelassen, während sich der Code dahinter
änderte. Jede Funktion hier lädt die Register, ruft die Adresse auf und gibt das Ergebnis
zurück, über [`call`]: [`readst`], eine der kürzesten, braucht insgesamt 151 Takte
(gemessen, ADR 0043).

```ignore
// The classic: print with the KERNAL. It has its own cursor and colour, and it
// speaks PETSCII (see petscii).
for c in b"HELLO" {
    raw::chrout(*c);
}
```

# Logische Dateien {#logical-files}

Ein- und Ausgabe laufen über nummerierte Dateien. Die Reihenfolge ist immer dieselbe:
[`setlfs`], [`setnam`], [`open`], dann [`chkin`] oder [`chkout`], um die Datei zu wählen,
dann [`chrin`] oder [`chrout`] für jedes Byte, [`clrchn`], [`close`].

```ignore
raw::setlfs(2, 8, 2);        // file number 2, device 8 (the drive), channel 2
raw::setnam(b"SCORES,S,R");  // PETSCII; S: a sequential file, R: read
raw::open().unwrap();
raw::chkin(2).unwrap();
let first = raw::chrin().unwrap();
raw::clrchn();
raw::close(2).unwrap();
```

| Gerät | |
|---|---|
| 0 | Tastatur |
| 1 | Datasette |
| 2 | RS-232. Beim Öffnen nimmt es 512 Bytes unter [`memtop`] für seine Puffer: Setzen Sie das vorher mit [`set_memtop`] auf Speicher, der Ihnen gehört |
| 3 | Bildschirm |
| 4, 5 | Drucker |
| 8 bis 11 | Diskettenlaufwerke |

Der KERNAL sagt nicht, wenn eine Datei auf einer Diskette fehlt: [`open`] sagt nur, ob
es ein Laufwerk gibt. Das Laufwerk selbst weiß es, siehe
[`disk::status`](crate::disk::status).

# Der serielle Bus {#the-serial-bus}

[`listen`], [`second`], [`ciout`], [`unlsn`] senden an ein Gerät; [`talk`], [`tksa`],
[`acptr`], [`untlk`] empfangen von ihm, ganz ohne Datei. Fehler stehen in [`readst`].

Jede Funktion funktioniert auch bei abgeschaltetem KERNAL. Interrupts sind danach so
gesperrt oder erlaubt wie vorher, obwohl viele KERNAL-Routinen sie erlauben, während sie
laufen.

<!-- entry: c64_kernal::raw::Error en:9e06300a010acfd3 -->
Warum eine KERNAL-Routine fehlgeschlagen ist: die Zahl aus ihrem Akkumulator. 0 heißt,
dass jemand RUN/STOP gedrückt hat.

Geben Sie ihn mit `{}` aus, um einen Satz zu erhalten; `.0` ist die Nummer, wie im
Handbuch des KERNAL. Diese Fehler sind die eigenen des KERNAL; was in einem
Diskettenlaufwerk schiefging, sagt das Laufwerk
([`disk::status`](crate::disk::status)).

```ignore
if let Err(e) = raw::chkin(5) {
    println!("KERNAL error {}: {e}", e.0);
}
```

<!-- entry: c64_kernal::raw::Error::0 en:ea82a0def06e686c -->
Die Nummer, die der KERNAL dafür hat, 0 bis 9.

<!-- entry: c64_kernal::raw::acptr en:240bce40fbdf2ab2 -->
ACPTR, `$FFA5`: empfängt ein Byte vom seriellen Bus, nach [`talk`] und [`tksa`]. War es
das letzte? Fragen Sie [`readst`] (Bit 6). Interrupts warten, während das Byte kommt; das
Laufwerk entscheidet, wie lange das dauert.

```ignore
let byte = raw::acptr();
```

<!-- entry: c64_kernal::raw::chkin en:48e7d9204c137bfc -->
CHKIN, `$FFC6`: Ab jetzt lesen [`chrin`] und [`getin`] aus dieser offenen Datei, bis
[`clrchn`]. Fehler: 3, wenn die Datei nicht offen ist, 5, wenn ihr Gerät nicht antwortet,
6, wenn sie nicht zum Lesen ist.

```ignore
raw::chkin(2).unwrap();
```

<!-- entry: c64_kernal::raw::chkout en:424469b447f6816e -->
CHKOUT, `$FFC9`: Ab jetzt schreibt [`chrout`] in diese offene Datei, bis [`clrchn`].
Fehler: 3, wenn die Datei nicht offen ist, 5, wenn ihr Gerät nicht antwortet, 7, wenn
sie nicht zum Schreiben ist (zum Beispiel die Tastatur).

```ignore
raw::chkout(4).unwrap();
```

<!-- entry: c64_kernal::raw::chrin en:078fa85f5d5734ba -->
CHRIN, `$FFCF`: das nächste Byte der Eingabe.

Mit der Tastatur als Eingabe lässt der KERNAL den Benutzer eine ganze Zeile mit seinem
eigenen Cursor bearbeiten, bis RETURN; danach liefert jeder Aufruf ein Zeichen der Zeile
und zuletzt `$0D`. (`screen::read_line` im Crate `c64` ist einfacher.) Nach dem Ende
einer Datei liefert es für immer `$0D`: Sehen Sie bei [`readst`] nach.

```ignore
let byte = raw::chrin().unwrap();
```

<!-- entry: c64_kernal::raw::chrout en:3c4a10364ac7a90a -->
CHROUT, `$FFD2`: schreibt ein Byte: auf den Bildschirm, an den Cursor des KERNAL, oder in
die Datei von [`chkout`]. Auf dem Bildschirm sind manche Codes Befehle: `$93` leert ihn,
`$0D` beginnt eine neue Zeile, `$12` schaltet auf inverse Zeichen um.

Probleme mit einer Datei zeigen sich in [`readst`].

```ignore
raw::chrout(0x93); // clear the screen
raw::chrout(b'A');
```

<!-- entry: c64_kernal::raw::cint en:369fe284413a88cb -->
CINT, `$FF81`: richtet den Bildschirm ein wie nach dem Einschalten (Großbuchstaben,
Hellblau auf Blau, Bildschirmspeicher bei `$0400`) und leert ihn. Findet außerdem heraus,
ob dies ein PAL- oder ein NTSC-C64 ist (für [`is_pal`](crate::is_pal)).

Alle 47 Register des VIC werden neu geschrieben: Sprites, Raster-Interrupts oder ein
anderer Bildschirm, den Ihr Programm eingerichtet hatte, sind weg. Ein- und Ausgabe sind
wieder Tastatur und Bildschirm.

```ignore
raw::cint();
```

<!-- entry: c64_kernal::raw::ciout en:cb9dd295d35bd1bf -->
CIOUT, `$FFA8`: sendet ein Byte auf den seriellen Bus, nach [`listen`] und [`second`].

Wirklich gesendet wird es erst beim nächsten Aufruf: Der KERNAL hält ein Byte zurück, um
dem Empfänger das letzte zu kennzeichnen.

```ignore
raw::ciout(65);
```

<!-- entry: c64_kernal::raw::clall en:04d24c9f06c75bda -->
CLALL, `$FFE7`: vergisst alle offenen Dateien und führt [`clrchn`] aus. Das Laufwerk
erfährt davon nichts: Nehmen Sie [`close`] für Dateien, in die Sie geschrieben haben,
sonst sind sie kaputt.

```ignore
raw::clall();
```

<!-- entry: c64_kernal::raw::close en:3963e0fe9e058c4b -->
CLOSE, `$FFC3`: schließt eine Datei und sagt es dem Gerät. Auch in Ordnung, wenn sie
nicht offen ist. Eine Datei auf einer Diskette ist erst danach vollständig.

```ignore
raw::close(4).unwrap();
```

<!-- entry: c64_kernal::raw::clrchn en:abed37eb6f9d0003 -->
CLRCHN, `$FFCC`: Die Eingabe ist wieder die Tastatur, die Ausgabe der Bildschirm, nach
[`chkin`] oder [`chkout`]. Offene Dateien bleiben offen; ein Gerät am seriellen Bus wird
aufgefordert, mit dem Senden oder Empfangen aufzuhören.

```ignore
raw::clrchn();
```

<!-- entry: c64_kernal::raw::getin en:ef3e6f930c91a9c6 -->
GETIN, `$FFE4`: das nächste Byte der Eingabe, ohne zu warten. Von der Tastatur: die
nächste getippte Taste (PETSCII), oder 0. Nach [`chkin`] einer Datei: ihr nächstes Byte,
wie bei [`chrin`]. [`keyboard::key`](crate::keyboard::key) liefert Tasten mit Namen.

```ignore
let key = raw::getin();
```

<!-- entry: c64_kernal::raw::iobase en:2228c9d04d17291e -->
IOBASE, `$FFF3`: die Adresse von CIA 1. Auf jedem C64: `$DC00`.

```ignore
assert_eq!(raw::iobase(), 0xDC00);
```

<!-- entry: c64_kernal::raw::ioinit en:24918081d2f7eaa4 -->
IOINIT, `$FF84`: richtet die beiden CIAs ein wie nach dem Einschalten: alle Timer aus
außer dem eigenen des KERNAL, dessen Interrupts beginnen. Der Ton ist aus, und der VIC
sucht seine Daten in den ersten 16 KB (Bank 0).

Die Speicherkonfiguration bleibt, wie sie ist (die Routine selbst würde BASIC
einschalten).

```ignore
raw::ioinit();
```

<!-- entry: c64_kernal::raw::listen en:c993596cf0d24be4 -->
LISTEN, `$FFB1`: sagt dem Gerät (4 bis 30) am seriellen Bus, dass Daten für es folgen.
Danach sagt [`second`], für welchen Kanal, [`ciout`] sendet die Bytes, und [`unlsn`]
beendet es. Fehler zeigen sich in [`readst`].

```ignore
raw::listen(4); // a printer
raw::ciout(b'A');
raw::unlsn();
```

<!-- entry: c64_kernal::raw::load en:07006306dc4d2dc2 -->
LOAD, `$FFD5`: lädt die mit [`setlfs`] und [`setnam`] gewählte Datei in den Speicher und
gibt die Adresse hinter ihrem letzten Byte zurück.

Mit Sekundäradresse 0 landet sie bei `address`, mit 1 an der Adresse, von der aus die
Datei gespeichert wurde (ihre ersten zwei Bytes). Rufen Sie vor jedem `load` erneut
[`setlfs`] auf: Der KERNAL ändert die Sekundäradresse, und die nächste Datei würde an
ihrer eigenen Adresse landen. Mit `verify` wird nichts geschrieben: Bit 4 von [`readst`]
sagt, ob sich Datei und Speicher unterscheiden.

```ignore
raw::setlfs(1, 8, 0);
raw::setnam(b"MUSIC");
// SAFETY: there is nothing else from $9000 on, and the file is shorter than 4 KB.
let end = unsafe { raw::load(false, 0x9000) }.unwrap();
```

Eine Datei, die nicht da ist, kann es hin und wieder ewig warten lassen (einmal in 48
Läufen eines Tests): Das Laufwerk antwortet mit einem kurzen Impuls, und der KERNAL sieht
ihn nicht, wenn der VIC gerade in diesem Moment den Prozessor anhält
(docs/c64-notes.md). Mit einem seit dem letzten Bild abgeschalteten Bildschirm
(`vic::Control1::DISPLAY_ON`, dann `vic::wait_frames(1)`) kann das nicht passieren.
[`file::load`](crate::file::load) fragt zuerst das Laufwerk und wartet nie auf diese
Weise.

# Sicherheit {#safety}
Der KERNAL schreibt, was in der Datei steht, egal wie lang sie ist, über alles, was im
Weg liegt. [`file::load`](crate::file::load) ist der sichere Weg.

<!-- entry: c64_kernal::raw::membot en:56c94d4ebd1ed4b9 -->
MEMBOT, `$FF9C`: wo der Speicher für BASIC-Programme beginnt: `$0800` nach dem
Einschalten. Wie [`memtop`] bedeutet es nichts für Ihr Programm.

```ignore
assert_eq!(raw::membot(), 0x0800);
```

<!-- entry: c64_kernal::raw::memtop en:717dc36713b684c8 -->
MEMTOP, `$FF99`: wo der Speicher für BASIC-Programme endet (die RS-232-Puffer liegen
darunter). Es bedeutet nichts für Ihr Programm: Fragen Sie [`c64_mem::free_low`].

```ignore
assert_eq!(raw::memtop(), 0xA000);
```

<!-- entry: c64_kernal::raw::open en:c08016ee0e91024a -->
OPEN, `$FFC0`: öffnet die mit [`setlfs`] und [`setnam`] gewählte Datei. Der KERNAL hat
Platz für 10 offene Dateien.

Fehler: 1, wenn schon 10 offen sind, 2, wenn diese Dateinummer schon offen ist, 5, wenn
das Gerät nicht antwortet, 6 für Dateinummer 0. Ob eine Datei auf einer Diskette
existiert, weiß es nicht: Fragen Sie danach [`disk::status`](crate::disk::status).

```ignore
raw::setlfs(4, 4, 0);
raw::setnam(b"");
raw::open().unwrap(); // file 4: the printer
```

<!-- entry: c64_kernal::raw::plot en:af9303fefa7af2a3 -->
PLOT, `$FFF0`, mit gesetztem Carry: Spalte (0 bis 39) und Zeile (0 bis 24) des Cursors
des KERNAL, wo [`chrout`] als Nächstes schreibt (nicht der von `println!`).

```ignore
let (column, row) = raw::plot();
```

<!-- entry: c64_kernal::raw::ramtas en:9b0574ef946d735d -->
RAMTAS, `$FF87`: was der KERNAL beim Einschalten des C64 mit dem Speicher macht. Löscht
`$0200`–`$03FF` und den größten Teil der Zeropage, testet den Rest (sein Inhalt bleibt)
und merkt sich das Ergebnis für [`membot`] und [`memtop`]. Dauert mehr als zwei Sekunden.

Die Zeropage Ihres Programms (`$02`–`$8F`) bleibt erhalten.

# Sicherheit {#safety}
Die Variablen und Interrupt-Vektoren des KERNAL sind danach weg. Sperren Sie die
Interrupts und rufen Sie [`restor`] und [`cint`] auf, bevor Sie sie wieder erlauben.
Währenddessen darf kein NMI kommen. `memtop` ist Unsinn, wenn BASIC abgeschaltet ist: Der
Test hält erst in den Registern des VIC an.

```ignore
mem::without_irqs(|| {
    unsafe { raw::ramtas() };
    raw::restor();
    raw::cint();
});
```

<!-- entry: c64_kernal::raw::rdtim en:d9a37bfacc126412 -->
RDTIM, `$FFDE`: die Uhr des KERNAL, in Sechzigstelsekunden seit dem Einschalten des C64.
Beginnt nach 24 Stunden wieder bei 0. [`clock`](crate::clock) hat die freundlicheren
Funktionen.

```ignore
let seconds = raw::rdtim() / 60;
```

<!-- entry: c64_kernal::raw::readst en:b05d6dbb3d0a0e8b -->
READST, `$FFB7`: wie die letzte Ein- oder Ausgabe gelaufen ist. 0: alles in Ordnung.

Der KERNAL setzt nur Bits hinzu: Sie bleiben bis zum nächsten [`open`], [`load`] oder
[`save`].

| Bit | Serieller Bus | Datasette |
|---|---|---|
| 0 | niemand hat das Byte rechtzeitig abgenommen | |
| 1 | niemand hat rechtzeitig ein Byte gesendet | |
| 2, 3 | | Block zu kurz, zu lang |
| 4 | verify: die Datei ist anders | ein Lesefehler, oder dasselbe |
| 5 | | falsche Prüfsumme |
| 6 | das war das letzte Byte | Ende der Datei |
| 7 | kein solches Gerät | Ende des Bandes |

```ignore
let byte = raw::acptr();
let last = raw::readst() & 0x40 != 0;
```

<!-- entry: c64_kernal::raw::restor en:2d209327735c64a7 -->
RESTOR, `$FF8A`: schreibt die eigenen Adressen des KERNAL zurück in alle 16
[Vektoren](crate::vectors) bei `$0314`–`$0333`, wie nach dem Einschalten. Was ein
Schnelllader oder Ihr eigener Code dort eingehängt hatte, ist weg.

Es schreibt seine Tabelle auch ins RAM unter dem KERNAL, bei `$FD30`–`$FD4F` (dieselben
Bytes wie im ROM): Ein Programm, das dort mit `mem::under_kernal!` etwas aufbewahrt,
verliert diese 32 Bytes.

```ignore
raw::restor();
```

<!-- entry: c64_kernal::raw::revision en:999928bafa70cb7e -->
Die Version des KERNAL: 3 in fast jedem C64 (0 im zweiten, `$AA` im allerersten). Es ist
das Byte bei `$FF80` im ROM; der KERNAL wird zum Lesen eingeblendet, wenn nötig.

```ignore
println!("KERNAL version {}", raw::revision());
```

<!-- entry: c64_kernal::raw::save en:a0df4a0b05394997 -->
SAVE, `$FFD8`: speichert den Speicher von `start` bis zum Byte vor `end` in der mit
[`setlfs`] und [`setnam`] gewählten Datei. Die Datei beginnt mit `start`, zwei Bytes, wie
jede PRG-Datei. Wo ein ROM eingeblendet ist, werden dessen Bytes gespeichert, nicht das RAM darunter.

Es benutzt kurz die Zeropage-Bytes `$FB`–`$FC` und stellt sie danach wieder her. Ein
Fehler des Laufwerks, etwa "Diskette voll", kommt von
[`disk::status`](crate::disk::status), nicht von hier. [`file::save`](crate::file::save)
ist der sichere Weg: Es sieht zuerst nach, ob Platz ist.

```ignore
raw::setlfs(1, 8, 1);
raw::setnam(b"SCREEN");
raw::save(0x0400, 0x07E8).unwrap();
```

<!-- entry: c64_kernal::raw::scnkey en:4aa9d01effee5615 -->
SCNKEY, `$FF9F`: sieht auf der Tastatur nach und legt eine neu gedrückte Taste in den
Tastaturpuffer, für [`getin`]. Der Interrupt des KERNAL tut das 60-mal pro Sekunde; rufen
Sie es nur selbst auf, solange dieser Interrupt nicht läuft (ohne den KERNAL oder bei
gesperrten Interrupts). [`keyboard::key`](crate::keyboard::key) erledigt das von selbst.
Interrupts warten, während es läuft.

```ignore
raw::scnkey();
```

<!-- entry: c64_kernal::raw::screen en:540ce1be79732e61 -->
SCREEN, `$FFED`: Spalten und Zeilen des Bildschirms. Auf jedem C64: (40, 25).

```ignore
let (columns, rows) = raw::screen();
```

<!-- entry: c64_kernal::raw::second en:a0da6846545cd23a -->
SECOND, `$FF93`: sendet eine Sekundäradresse nach [`listen`]. `$60` + Kanal: Daten für
einen offenen Kanal; `$E0` + Kanal: ihn schließen; `$F0` + Kanal: ihn öffnen, der Name
folgt.

```ignore
raw::listen(8);
raw::second(0x6F); // channel 15: commands for the drive
raw::ciout(b'I');  // I: look at the disk again
raw::unlsn();
```

<!-- entry: c64_kernal::raw::set_membot en:d4f3091229c740ca -->
MEMBOT, `$FF9C`, mit gelöschtem Carry: setzt diese Adresse. Nur BASIC benutzt sie.

```ignore
raw::set_membot(0x0800);
```

<!-- entry: c64_kernal::raw::set_memtop en:ab63627cc1027072 -->
MEMTOP, `$FF99`, mit gelöschtem Carry: setzt diese Adresse. Nötig, bevor Sie RS-232
(Gerät 2) öffnen, das seine zwei Puffer zu 256 Bytes darunter legt.

```ignore
// 512 bytes for RS-232:
let block = mem::claim(512).region();
raw::set_memtop(block.start + 512);
```

<!-- entry: c64_kernal::raw::set_plot en:01f91333f5d1dc97 -->
PLOT, `$FFF0`, mit gelöschtem Carry: setzt den Cursor des KERNAL auf eine Spalte (0 bis
39) und Zeile (0 bis 24).

Bricht ab, wenn das außerhalb des Bildschirms liegt: Der KERNAL würde sonst irgendwo
anders in den Speicher schreiben.

```ignore
raw::set_plot(10, 12);
raw::chrout(b'*');
```

<!-- entry: c64_kernal::raw::set_vector en:b9aba5c8f6bbd2e1 -->
VECTOR, `$FF8D`, mit gelöschtem Carry: setzt alle 16 [Vektoren](crate::vectors), in der
Reihenfolge von [`Vector`](crate::vectors::Vector), währenddessen mit gesperrten
Interrupts.

# Sicherheit {#safety}
Jede Adresse muss Code sein, der tut, was der KERNAL dort erwartet.

```ignore
let before = raw::vector();
// ...
unsafe { raw::set_vector(&before) };
```

<!-- entry: c64_kernal::raw::setlfs en:70e54c709a034cef -->
SETLFS, `$FFBA`: um welche Datei es bei [`open`], [`load`] oder [`save`] geht. `file`:
eine Nummer Ihrer Wahl, 1 bis 127; `device`: siehe [oben](self); `secondary`: bei einem
Laufwerk der Kanal: 0 zum Laden, 1 zum Speichern, 2 bis 14 für andere Dateien, 15 für
Befehle.

```ignore
raw::setlfs(2, 8, 2);
```

<!-- entry: c64_kernal::raw::setmsg en:22e6295aea4aaf19 -->
SETMSG, `$FF90`: welche Meldungen der KERNAL von selbst ausgibt. Bit 7: `SEARCHING`,
`LOADING` und dergleichen; Bit 6: `I/O ERROR` mit einer Nummer. 0: keine, wie beim Start
Ihres Programms.

```ignore
raw::setmsg(0x80);
```

<!-- entry: c64_kernal::raw::setnam en:46caba2c8c6cfb42 -->
SETNAM, `$FFBD`: der Name für [`open`], [`load`] oder [`save`], in PETSCII. Der KERNAL
merkt sich nur, wo er steht: Er muss noch da sein, wenn Sie diese aufrufen, und darf
nicht unter einem ROM liegen.

Bricht ab, wenn der Name länger als 255 Zeichen ist.

```ignore
raw::setnam(b"LEVEL1");
```

<!-- entry: c64_kernal::raw::settim en:0d3ab16fa32cd721 -->
SETTIM, `$FFDB`: stellt die Uhr des KERNAL, in Sechzigstelsekunden (die untersten 24 Bits
von `ticks`). [`clock::ticks`](crate::clock::ticks) liest sie.

```ignore
raw::settim(0);
```

<!-- entry: c64_kernal::raw::settmo en:bc5b5b471818a9ce -->
SETTMO, `$FFA2`: eine Zeitgrenze für das IEEE-488-Modul. Ohne dieses tut es nichts.

```ignore
raw::settmo(0);
```

<!-- entry: c64_kernal::raw::stop en:b79d819a3926538f -->
STOP, `$FFE1`: Ist RUN/STOP gedrückt? Wenn ja, führt der KERNAL außerdem [`clrchn`] aus
und vergisst die bisher getippten Tasten. Es sieht nach, was der Interrupt des KERNAL
zuletzt gesehen hat ([`udtim`]).
[`keyboard::stop_pressed`](crate::keyboard::stop_pressed) fragt ohne diese
Nebenwirkungen.

```ignore
if raw::stop() {
    return;
}
```

<!-- entry: c64_kernal::raw::talk en:25f6f6b4413b84b3 -->
TALK, `$FFB4`: fordert das Gerät (4 bis 30) am seriellen Bus auf zu senden. Danach sagt
[`tksa`], von welchem Kanal, [`acptr`] empfängt die Bytes, und [`untlk`] beendet es.

```ignore
// The drive's message, such as "00, OK,00,00", up to its RETURN.
raw::talk(8);
raw::tksa(0x6F); // channel 15
for _ in 0..40 {
    let c = raw::acptr();
    if c == 0x0D {
        break;
    }
    raw::chrout(c);
}
raw::untlk();
```

<!-- entry: c64_kernal::raw::tksa en:cb6398eed2c7ff88 -->
TKSA, `$FF96`: sendet eine Sekundäradresse nach [`talk`]: `$60` + den Kanal, von dem das
Gerät senden soll. Danach empfängt [`acptr`] die Bytes.

Mit mehreren Laufwerken am Bus wartet es ewig auf eines, das nicht da ist:
[`disk::is_there`](crate::disk::is_there) fragt gefahrlos nach.

```ignore
raw::talk(8);
raw::tksa(0x6F);
let first_digit = raw::acptr();
raw::untlk();
```

<!-- entry: c64_kernal::raw::udtim en:77f9d7c599d36aea -->
UDTIM, `$FFEA`: stellt die Uhr des KERNAL um eine sechzigstel Sekunde weiter und sieht
nach der RUN/STOP-Taste. Der Interrupt des KERNAL tut das 60-mal pro Sekunde; rufen Sie
es nur selbst auf, solange dieser Interrupt nicht läuft. Interrupts warten, während es
läuft.

```ignore
raw::udtim();
```

<!-- entry: c64_kernal::raw::unlsn en:6164a5f93f9fa355 -->
UNLSN, `$FFAE`: beendet [`listen`], nachdem es das Byte gesendet hat, das [`ciout`] noch
zurückhält: Alle Geräte am seriellen Bus hören auf zu empfangen, und der Bus ist frei.

```ignore
raw::unlsn();
```

<!-- entry: c64_kernal::raw::untlk en:5a6340a05ddd5578 -->
UNTLK, `$FFAB`: beendet [`talk`]: Alle Geräte am seriellen Bus hören auf zu senden, und
der Bus ist frei.

```ignore
raw::untlk();
```

<!-- entry: c64_kernal::raw::vector en:902cdb7f5df529e5 -->
VECTOR, `$FF8D`, mit gesetztem Carry: kopiert die 16 [Vektoren](crate::vectors) heraus,
in der Reihenfolge von [`Vector`](crate::vectors::Vector). Bewahren Sie sie auf, um sie
später mit [`set_vector`] zurückzuschreiben; [`vectors::get`](crate::vectors::get) liest
einen einzelnen.

```ignore
let before = raw::vector();
println!("CHROUT goes to ${:04X}", before[9]);
```

<!-- entry: c64_kernal::vectors en:ec07d0a0d8bed9f4 -->
Die Vektoren des KERNAL: Adressen im RAM, über die er seine eigenen Routinen aufruft,
damit Programme ihre dazwischenschalten können.

Wenn ein Programm CHROUT bei `$FFD2` aufruft, führt das ROM CHROUT nicht direkt aus: Es
springt zu der Adresse, die bei `$0326`–`$0327` steht. Nach dem Einschalten zeigt jeder
solche Vektor auf die eigene Routine des KERNAL. Schreiben Sie eine andere Adresse
hinein, und jeder Aufruf landet zuerst in Ihrem Code. So hängen sich Schnelllader,
Druckertreiber und BASIC-Erweiterungen in den C64 ein.

Für Interrupts brauchen Sie das nicht: Das erledigt der Crate `c64-irq`, und er sichert
die Register so, wie Rust es braucht.

Ein Programm, das mit `c64::main!` gemacht ist, sieht sich vor allem anderen die Vektoren an:
Einer, der in den Speicher zeigt, den das Programm gleich füllt (von `$0800` bis zur Spitze
seines Stacks), ist von einem Programm davor übrig, etwa ein RAM-Laufwerk bei `$CE00` unter
einem Programm, dessen Stack bei `$D000` beginnt. Dann bekommen alle die Routinen des ROM
zurück ([`rom`] sagt, welche), damit der nächste Aufruf des KERNAL nicht in die Bytes des
neuen Programms springt.

```ignore
use c64::kernal::vectors::{self, Vector};
println!("CHROUT goes to ${:04X}", vectors::get(Vector::Chrout));
```

<!-- entry: c64_kernal::vectors::rom en:cdf0e1b909b29559 -->
Die Adresse der eigenen Routine des ROM für einen Vektor: was der Vektor beim Einschalten
des C64 enthielt und was [`raw::restor`](crate::raw::restor) zurückschreibt. Sie wird aus
dem ROM gelesen, aus der Tabelle, die RESTOR kopiert (bei `$FD30` im KERNAL von Commodore;
ein anderer KERNAL hat sie vielleicht woanders, und der Code von RESTOR sagt, wo).

```ignore
use c64::kernal::vectors::{self, Vector};
if vectors::get(Vector::Open) != vectors::rom(Vector::Open) {
    println!("Something has hooked OPEN: a fast loader, a RAM drive, a printer driver?");
}
```

<!-- entry: c64_kernal::vectors::Vector en:1aba4abe33019c6e -->
Einer der 16 Vektoren bei `$0314`–`$0333`, je zwei Bytes, für [`get`] und [`set`]. Der
Wert jeder Variante ist die Adresse des Vektors (`Vector::Chrout as u16` ist `$0326`).

[`raw::vector`](crate::raw::vector) und [`raw::set_vector`](crate::raw::set_vector)
lesen und schreiben alle 16 auf einmal, in dieser Reihenfolge.

```ignore
use c64::kernal::vectors::{self, Vector};
const ALL: [(&str, Vector); 16] = [
    ("IRQ", Vector::Irq),
    ("BRK", Vector::Brk),
    ("NMI", Vector::Nmi),
    ("OPEN", Vector::Open),
    ("CLOSE", Vector::Close),
    ("CHKIN", Vector::Chkin),
    ("CHKOUT", Vector::Chkout),
    ("CLRCHN", Vector::Clrchn),
    ("CHRIN", Vector::Chrin),
    ("CHROUT", Vector::Chrout),
    ("STOP", Vector::Stop),
    ("GETIN", Vector::Getin),
    ("CLALL", Vector::Clall),
    ("USER", Vector::User),
    ("LOAD", Vector::Load),
    ("SAVE", Vector::Save),
];
// Has a fast loader or another extension changed one? Then it isn't in the ROM.
for (name, v) in ALL {
    let address = vectors::get(v);
    if address < 0xE000 {
        println!("{name} goes to ${address:04X}");
    }
}
```

<!-- entry: c64_kernal::vectors::Vector::Brk en:bfd53882018efdef -->
Der BRK-Befehl des Prozessors.

<!-- entry: c64_kernal::vectors::Vector::Chkin en:5517792e6f1b6b01 -->
[`raw::chkin`](crate::raw::chkin).

<!-- entry: c64_kernal::vectors::Vector::Chkout en:7406dad7e0bf71f1 -->
[`raw::chkout`](crate::raw::chkout).

<!-- entry: c64_kernal::vectors::Vector::Chrin en:6ff204eef5c167ad -->
[`raw::chrin`](crate::raw::chrin).

<!-- entry: c64_kernal::vectors::Vector::Chrout en:ede5c4ccda312173 -->
[`raw::chrout`](crate::raw::chrout).

<!-- entry: c64_kernal::vectors::Vector::Clall en:815858ed0aa7819d -->
[`raw::clall`](crate::raw::clall).

<!-- entry: c64_kernal::vectors::Vector::Close en:d22611119bc2fd6d -->
[`raw::close`](crate::raw::close).

<!-- entry: c64_kernal::vectors::Vector::Clrchn en:74dcbcd32dd86ddd -->
[`raw::clrchn`](crate::raw::clrchn).

<!-- entry: c64_kernal::vectors::Vector::Getin en:629dc08fe09bd049 -->
[`raw::getin`](crate::raw::getin).

<!-- entry: c64_kernal::vectors::Vector::Irq en:87b2182c4fb8bbc8 -->
Interrupts (Timer, Raster): nachdem der KERNAL A, X und Y auf dem Stack gesichert hat.

<!-- entry: c64_kernal::vectors::Vector::Load en:fb495c94f5d94159 -->
[`raw::load`](crate::raw::load).

<!-- entry: c64_kernal::vectors::Vector::Nmi en:5623a3592c084451 -->
NMI: die RESTORE-Taste und CIA 2. Noch ist nichts gesichert.

<!-- entry: c64_kernal::vectors::Vector::Open en:95d66e61afbae86d -->
[`raw::open`](crate::raw::open).

<!-- entry: c64_kernal::vectors::Vector::Save en:ca37f508e311ea6b -->
[`raw::save`](crate::raw::save).

<!-- entry: c64_kernal::vectors::Vector::Stop en:aaf32b0e876e4095 -->
[`raw::stop`](crate::raw::stop).

<!-- entry: c64_kernal::vectors::Vector::User en:a3f96643ae947f1a -->
Wird vom C64 nicht benutzt.

<!-- entry: c64_kernal::vectors::get en:ab230408b7dacba8 -->
Die Adresse, die ein Vektor gerade enthält: wohin der KERNAL für diese Routine springt.
Unter `$E000` ist es nicht mehr die eigene Routine des ROM, sondern die irgendeines
Programms.

Interrupts warten in dem Moment, in dem es die zwei Bytes liest, ein Interrupt-Handler,
der den Vektor ändert, kann Ihnen also nicht eine Hälfte der alten und eine Hälfte der
neuen Adresse hinterlassen.

```ignore
use c64::kernal::vectors::{self, Vector};
let old = vectors::get(Vector::Load);
```

<!-- entry: c64_kernal::vectors::set en:010bf86e8184b160 -->
Setzt einen Vektor: Ab jetzt springt der KERNAL für diese Routine nach `address`, auch
wenn BASIC oder ein anderes Programm sie aufruft. Interrupts warten, während die zwei
Bytes geschrieben werden, kein Interrupt sieht also eine halbe neue Adresse.
[`raw::restor`](crate::raw::restor) setzt sie alle auf die eigenen Routinen des ROM
zurück; bewahren Sie die alte Adresse auf ([`get`]), wenn Ihr Code sie aufrufen soll.

# Sicherheit {#safety}
`address` muss 6502-Code sein, der die Register so entgegennimmt und zurückgibt wie die
Routine des KERNAL. Es kann keine Rust-Funktion sein, nicht einmal eine `extern "C"`:
Diese verändern Zeropage-Register, die der Aufrufer des KERNAL vielleicht benutzt.

```ignore
use c64::kernal::vectors::{self, Vector};
// RUN/STOP does nothing any more: the STOP routine's code without its first
// instruction, the look at the key. (An old trick: POKE 808,239.)
unsafe { vectors::set(Vector::Stop, 0xF6EF) };
```

<!-- entry: c64_kernal::with_kernal en:24368a182566cfaf -->
Führt `f` mit eingeblendetem KERNAL aus. Alles in diesem Crate tut das von selbst: Sie
brauchen es für viele Aufrufe hintereinander, weil das Ein- und Ausblenden jedes Mal etwa
600 Takte kostet (611 gemessen), oder für Aufrufe in eigenem Assembler-Code.

Ist der KERNAL schon da, ruft es `f` auf und sonst nichts (10 Takte, gemessen).
Andernfalls ändert es den Prozessorport `$01` so, dass das ROM bei `$E000`–`$FFFF` liegt,
und `f` liest dort ROM, nicht Ihren Speicher (Schreiben erreicht weiterhin Ihren
Speicher). Interrupts laufen weiter: Die Vektoren des KERNAL bei `$0314` und `$0318`
führen zu zwei kleinen Routinen, die auf Ihre Speicherkonfiguration zurückschalten und
Ihre Handler aufrufen, nur 64 Takte später als sonst (gemessen). Danach sind Ihre
Konfiguration und die beiden Vektoren wieder so wie vorher (es sei denn, `f` hat die
Vektoren selbst gesetzt, mit [`raw::restor`] oder [`vectors::set`]).

Siehe [`call`] für eine einzelne Routine Ihrer Wahl.

```ignore
kernal::with_kernal(|| {
    for c in b"FAST" {
        raw::chrout(*c);
    }
});
```

`f` darf nicht benutzen, was Sie in [`mem::under_kernal!`](c64_mem::under_kernal)
abgelegt haben: Das ROM verdeckt es währenddessen.
