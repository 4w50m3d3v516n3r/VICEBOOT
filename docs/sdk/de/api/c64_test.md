<!-- entry: c64_test en:d193625e32f7b9b9 -->
Tests, die auf dem C64 laufen.

`cargo c64 test --new rules` legt den ersten in Ihrem Projekt an, `tests/rules.rs`;
`cargo c64 test` führt sie alle aus. Ein Test ist eine Funktion, die mit einer Meldung
stoppt, wenn etwas nicht stimmt, wie es `assert!` und `assert_eq!` tun:

```ignore
#![no_std]
#![no_main]

fn adds() {
    assert_eq!(2 + 2, 4);
}

fn looks_at_the_screen() {
    c64::screen::clear();
    c64_test::log!("the cursor is at {:?}\n", c64::screen::cursor());
    assert_eq!(c64::screen::cursor(), (0, 0));
}

c64_test::tests!(adds, looks_at_the_screen);
```

Jede Datei in `tests/` ist ein eigenes C64-Programm und startet deshalb auf einer frisch
eingeschalteten Maschine. Innerhalb einer Datei laufen die Tests nacheinander, und der erste,
der fehlschlägt, beendet das Programm. [`log!`] schreibt in die Ausgabe von `cargo c64 test`,
nicht auf den Bildschirm des C64.

**Vergleichen Sie Texte mit `assert!(a == b)`**, nicht mit `assert_eq!`: Um zwei Texte in
Anführungszeichen zu zeigen, bringt Rust Tabellen für alle Alphabete der Welt mit, etwa 20 KB.
Für Zahlen ist `assert_eq!` in Ordnung. Wird ein Testprogramm trotzdem zu groß, machen Sie zwei
Dateien daraus.

Was nur der PC sehen kann, wird dort hinterher geprüft: [`expect_sid_writes`] (ein Programm
kann die Register des SID nicht lesen) und [`expect_file`] (ist die Datei wirklich auf der Diskette?).

Nur für Testprogramme: Dieser Crate hat seine eigene Antwort auf Fehler, und `c64::main!`
ebenso. Beide zusammen funktionieren nicht.

| Sie möchten | Nehmen Sie |
|---|---|
| die Tests einer Datei benennen | [`tests!`], oder [`tests_small!`], wenn der Speicher knapp ist |
| in die Ausgabe von `cargo c64 test` schreiben | [`log!`], [`Log`] |
| prüfen, was das Programm in den SID geschrieben hat | [`expect_sid_writes`] |
| eine Datei auf der Diskette prüfen | [`expect_file`], [`expect_no_file`] |
| ein paar Bilder warten, ohne Interrupts | [`wait_frames`] |
| das Programm vorzeitig beenden | [`exit`] |

# Wie das Ergebnis zum PC kommt {#how-the-result-gets-to-the-pc}

Über zwei Geräte, die VICE in den C64 stecken kann:

- das **Debug-Modul** (`x64sc -debugcart`): Ein Byte, das nach `$D7FF` geschrieben wird, beendet
  VICE mit diesem Byte als Exit-Code. 0 = alle Tests bestanden, `n` = Test Nummer `n` (gezählt ab 1)
  ist fehlgeschlagen, 255 = ein Fehler außerhalb eines Tests;
- die **Aufzeichnung des SID** (`-sounddev dump -soundarg <file>`): VICE schreibt jeden Schreibzugriff
  auf den Soundchip mit. [`log!`] schreibt nach `$D41F`, wo der SID kein Register hat: Sie
  hören nichts, aber das Byte steht in der Datei.

Ein Test, der fehlschlägt, zeigt seine Meldung auch auf dem Bildschirm des C64. Mit
`cargo c64 test --target` kommt das Ergebnis von dort, und von [`exit`], wo der C64
angehalten wird.

<!-- entry: c64_test::Log en:a9f037c02897592b -->
Das Protokoll: Bytes für `$D41F`, die VICE in seine Aufzeichnung des SID schreibt.

Die Register des SID enden bei `$D41C`; bei `$D41F` ist nichts, also macht ein Schreibzugriff dort keinen Ton und
ändert nichts, aber VICEs Aufzeichnung (`-sounddev dump`) enthält ihn, und die Teststeuerung von `cargo c64 test`
liest die Bytes wieder daraus. [`log!`] schreibt auch hierhin. `Log` ist ein [`core::fmt::Write`], für Funktionen,
die einen Ort brauchen, an den sie Text schreiben können.

```ignore
use core::fmt::Write;
// For functions that want to write somewhere: the memory's report goes to the log.
mem::report(mem::current(), &mut c64_test::Log).unwrap();
writeln!(c64_test::Log, "and one more line").unwrap();
```

<!-- entry: c64_test::Log::byte en:60f2c76963ca6a8f -->
Schreibt ein einzelnes Byte: ein Schreibzugriff auf `$D41F`. Die Teststeuerung zeigt die Bytes als Text, schreiben
Sie also ASCII und beenden Sie eine Zeile mit `b'\n'`.

```ignore
for b in b"fast, without format strings\n" {
    c64_test::Log::byte(*b);
}
```

<!-- entry: c64_test::Log::number en:45ab470049aa0694 -->
Schreibt eine Zahl in Dezimalziffern, ohne Leerzeichen oder Nullen davor: 0 bis 65.535. `log!("{}", n)` tut
dasselbe, aber diese Funktion braucht Rusts Formatierung nicht, die 9 KB kostet: für [`tests_small!`].

```ignore
c64_test::log!("bytes free: ");
c64_test::Log::number(mem::free_low());
c64_test::log!("\n");
```

<!-- entry: c64_test::Test en:b502c6693b50a2f8 -->
Ein Test: sein Name (für das Protokoll) und seine Funktion. Ein Test schlägt fehl,
indem er abbricht (`assert!`, `assert_eq!`, `panic!`), und besteht, indem er zurückkehrt.

[`tests!`] und [`tests_small!`] machen diese Werte für Sie, aus den Namen der Funktionen. Den Typ brauchen Sie
nur, um [`run`] selbst aufzurufen.

```ignore
use c64_test::Test;
fn adds() {
    assert_eq!(2 + 2, 4);
}
// What tests!(adds) makes of it.
let test = Test { name: "adds", run: adds };
(test.run)();
c64_test::log!("{} is fine\n", test.name);
```

<!-- entry: c64_test::Test::name en:8806d48e636728ea -->
Wie das Protokoll ihn nennt.

<!-- entry: c64_test::Test::run en:2f68299a5b53bb23 -->
Der Test selbst.

<!-- entry: c64_test::exit en:ca1e10d8dcc37880 -->
Beendet das Programm: VICE endet mit `code` (braucht `-debugcart`). 0 bedeutet für `cargo c64 test` „alle
bestanden“, jede andere Zahl, dass etwas fehlgeschlagen ist.

Es schreibt `code` nach `$D7FF`, ins Register von VICEs Debug-Modul. Auf einem C64 ohne dieses Modul ändert der
Schreibzugriff nichts, und das Programm bleibt in einer Endlosschleife: Mit `cargo c64 test --target` hält die
Teststeuerung den C64 in dieser Funktion an und liest den Code dort. [`run`] ruft sie nach dem letzten Test auf,
und ebenso ein Test, der fehlschlägt.

```ignore
// Leave out the other tests.
c64_test::log!("this is enough for today\n");
c64_test::exit(0);
```

<!-- entry: c64_test::expect_file en:d47de44b88c89738 -->
Bittet die Teststeuerung, nach dem Ende des Programms zu prüfen, dass diese Datei auf der Diskette in
`drive` liegt (8 in Ihren Projekten; die eigenen Tests des SDK haben mehr): der Name, wie er auf der Diskette
steht (PETSCII), das Typ-Byte ($81 SEQ, $82 PRG), der Inhalt.

Die Teststeuerung liest das Disk-Image auf dem PC, nachdem das Programm geendet hat: Was der C64 über seine eigenen
Dateien glaubt, zählt nicht. Der Inhalt muss Byte für Byte gleich und gleich lang sein; der einer PRG-Datei beginnt
mit ihren zwei Bytes Adresse. Ein Unterschied lässt das Testprogramm fehlschlagen, auch wenn der C64 gesagt hat,
dass jeder Test bestanden ist. Die Liste geht als Hexadezimalziffern ins [`Log`]: 2 Bytes Protokoll für jedes Byte
Inhalt. [`expect_no_file`] prüft das Gegenteil.

```ignore
fn saves_the_score() {
    let mut f = File::create("score").unwrap();
    f.write(&[1, 2, 3]).unwrap();
    f.close().unwrap();
    // On the disk, small letters have the codes of our capitals. $81 is the type SEQ.
    c64_test::expect_file(8, "SCORE", 0x81, [1, 2, 3].into_iter());
}
```

<!-- entry: c64_test::expect_no_file en:421d177694434554 -->
Das Gegenteil von [`expect_file`]: Nach dem Ende des Programms darf auf der Diskette in `drive` keine Datei mit diesem
Namen liegen. Der Name, wie er auf der Diskette steht (PETSCII: Kleinbuchstaben haben die Codes von Großbuchstaben).
Geprüft von der Teststeuerung auf dem PC, wie bei `expect_file`.

```ignore
fn deletes_the_score() {
    file::save("score", &[1, 2, 3]).unwrap();
    disk::delete("score").unwrap();
    c64_test::expect_no_file(8, "SCORE");
}
```

<!-- entry: c64_test::expect_sid_writes en:d2474365a97d2ae3 -->
Bittet die Teststeuerung, nach dem Ende des Programms zu prüfen, dass der SID
genau diese Schreibzugriffe bekommen hat (Register-Offset 0–$18, die beschreibbaren Register; Wert), in dieser Reihenfolge und
direkt nacheinander. VICE zeichnet jeden Schreibzugriff auf den SID auf
(`-sounddev dump`); die Register des SID kann man nur beschreiben, nicht lesen, also ist das der
einzige Weg zu sehen, was bei ihnen angekommen ist. Rufen Sie es direkt vor den Schreibzugriffen auf.
Es lässt sich Zeit, etwa 9 ms pro Wert: Wenn im Hintergrund etwas spielt, läuft es währenddessen weiter.

Es schreibt die erwartete Liste ins [`Log`] (eine Zeile `expect-sid: 24=15`); die Teststeuerung sucht diese
Schreibzugriffe dann in der Aufzeichnung. Fehlen sie dort, schlägt das Testprogramm fehl, auch wenn der C64 gesagt
hat, dass jeder Test bestanden ist.

```ignore
fn sets_the_volume() {
    // $D400 + $18 = $D418 is the volume.
    c64_test::expect_sid_writes(&[(0x18, 15)]);
    sid::set_volume(15);
}
```

<!-- entry: c64_test::log! en:983ce084bc09faf6 -->
Schreibt in die Ausgabe von `cargo c64 test`, wie `print!`: Beenden Sie eine Zeile mit `\n`. Auf dem Bildschirm des
C64 erscheint nichts; die Bytes gehen an [`Log`].

Fester Text ohne `{}` wird geschrieben, wie er ist. Mit Werten macht Rusts Formatierung die Arbeit, und die macht das
Programm etwa 9 KB größer: In Programmen mit [`tests_small!`] nehmen Sie feste Texte und [`Log::number`].

```ignore
let speed = 3;
c64_test::log!("the speed is {speed}\n");
```

<!-- entry: c64_test::run en:a0b07d1b94fbdb55 -->
Führt `tests` der Reihe nach aus und beendet das Programm: Exit-Code 0, wenn alle bestehen.
`suite` benennt das Programm im Protokoll.

[`tests!`] ruft es für Sie auf, mit dem Namen des Programms als `suite`. Es schreibt für jeden Test
`test <name> ... ok` ins [`Log`]. Der erste Test, der abbricht, beendet das Programm: Seine Meldung geht ins
Protokoll und auf den Bildschirm, und [`exit`] bekommt die Nummer des Tests, gezählt ab 1.

Bricht vor dem ersten Test ab, wenn zwischen dem Ende des Programms und dem oberen Ende des Stacks weniger als
2.048 Bytes übrig sind: Dann wäre kein Platz für den Stack. Der Exit-Code ist dann 255, und das Protokoll sagt, wie
viele Bytes es sind. [`tests_small!`] macht das Programm 9 KB kleiner.

```ignore
use c64_test::Test;
fn adds() {
    assert_eq!(2 + 2, 4);
}
// tests!(adds) writes this for you.
c64_test::run("calculating", &[Test { name: "adds", run: adds }]);
```

<!-- entry: c64_test::run_small en:01d61a705c8e59c1 -->
[`run`] für [`tests_small!`]: dasselbe, aber die Meldung eines fehlgeschlagenen Tests wird nur gezeigt, wenn keine
Zahlen darin stehen, damit das Programm Rusts Formatierung nicht braucht.

Bricht vor dem ersten Test ab, wenn weniger als 2.048 Bytes für den Stack übrig sind, wie `run` (Exit-Code 255).

```ignore
use c64_test::Test;
fn adds() {
    assert!(2 + 2 == 4);
}
// tests_small!(adds) writes this for you.
c64_test::run_small("calculating", &[Test { name: "adds", run: adds }]);
```

<!-- entry: c64_test::run_with_stack en:0c261af6ced3e66f -->
[`run_small`] für ein Programm, das sagt, wie viel Stack es braucht: [`tests_small!`] mit `stack = n;`. Dann reichen
weniger als die üblichen 2.048 Bytes, aber der Stack wird gemessen: Hat er mehr gebraucht, schlägt das Programm an
seinem Ende fehl.

Vor den Tests füllt es den freien Speicher zwischen dem Ende des Programms und dem Stack mit dem Byte `$A5`. Danach
sucht es das niedrigste Byte, das nicht mehr `$A5` ist, und schreibt `stack used: N bytes (up to 32 more)` ins
[`Log`]: Die 32 Bytes direkt unter der Position des Stacks in diesem Moment werden nicht gefüllt, weil diese Funktion
sie selbst braucht, also kann die Zahl bis zu 32 Bytes größer sein, als die Tests gebraucht haben. Speicher, den die
Tests zwischen Programm und Stack beschreiben, etwa was `c64::mem::claim` ihnen gegeben hat, zählt ebenfalls als
Stack.

Bricht mit Exit-Code 255 ab: vor dem ersten Test, wenn zwischen dem Ende des Programms und dem oberen Ende des Stacks
weniger als `stack` Bytes übrig sind, und nach dem letzten, wenn die Tests mehr als `stack` Bytes gebraucht haben.

```ignore
use c64_test::Test;
fn adds() {
    assert!(2 + 2 == 4);
}
// tests_small!(stack = 600; adds) writes this for you.
c64_test::run_with_stack("calculating", &[Test { name: "adds", run: adds }], 600);
```

<!-- entry: c64_test::tests! en:e9b257ba5b1fb6a5 -->
Legt das `main` des Programms fest: führt die aufgezählten Testfunktionen (`fn()`) aus.

Jeder Name wird zu einem [`Test`], und der Name des Programms (bei einer Datei in `tests/` der der Datei) zum Namen
der Testreihe; dann führt [`run`] sie der Reihe nach aus. Der erste, der abbricht, beendet das Programm. Verwenden Sie
es einmal pro Datei, mit allen Tests der Datei darin.

```ignore
#![no_std]
#![no_main]

fn adds() {
    assert_eq!(2 + 2, 4);
}

fn wraps_around() {
    assert_eq!(255u8.wrapping_add(1), 0);
}

c64_test::tests!(adds, wraps_around);
```

Tests von FLI-Bildern brauchen den ganzen Bereich $C000 bis $DFFF: Mit `stack_top = 0xC000;` beginnt der Stack
darunter, wie bei `c64::main!(start, stack_top = 0xC000)` (das Programm braucht dafür den Crate `c64`). Das obere
Ende muss $C000 bis $D000 sein, am Anfang einer Speicherseite von 256 Bytes; mit jeder anderen Zahl wird das Programm nicht
kompiliert.

```ignore
# #![no_std]
# #![no_main]
fn shows() {
    assert!(c64::mem::stack_top() == 0xC000);
}

c64_test::tests!(stack_top = 0xC000; shows);
```

<!-- entry: c64_test::tests_small! en:d395493096e757b1 -->
[`tests!`] für Programme, die fast den ganzen Speicher brauchen, zum Beispiel mit einer Datenbank: 9 KB kleiner,
weil es Rusts Formatierung nicht verwendet.

Verwenden Sie sie also auch selbst nicht: `log!` mit festen Texten und [`Log::number`], `assert!(a == b)` statt
`assert_eq!`, und `.ok().expect("...")` statt `unwrap()` auf einem `Result` (das würde den Fehler
formatieren). Schlägt ein Test fehl, sehen Sie, wo, und die Meldung, sofern keine Zahlen darin stehen.

```ignore
#![no_std]
#![no_main]

fn adds() {
    assert!(2 + 2 == 4, "this C64 can't add");
}

c64_test::tests_small!(adds);
```

Ein Programm, das noch mehr vom Speicher braucht, sagt, wie viel Stack es braucht: Dann reichen weniger als die
üblichen 2.048 Bytes. Der Stack wird gemessen, und das Programm schlägt an seinem Ende fehl, wenn es mehr gebraucht
hat. Das Protokoll sagt, wie viel es war ([`run_with_stack`] sagt, wie gemessen wird).

`tests_small!(stack_top = 0xC000; ...)` verschiebt das obere Ende des Stacks, wie bei [`tests!`].

```ignore
fn adds() {
    assert!(2 + 2 == 4, "this C64 can't add");
}

c64_test::tests_small!(stack = 1200; adds);
```

<!-- entry: c64_test::wait_frames en:51226469b1ddd852 -->
Wartet, bis der Rasterstrahl `n`-mal ein neues Bild begonnen hat: etwa `n` Fünfzigstelsekunden bei PAL,
Sechzigstelsekunden bei NTSC.

Es liest das höchste Bit der Rasterzeile (Bit 7 von `$D011`, gesetzt ab Zeile 256) immer wieder und zählt jedes
Mal, wenn der Strahl von unten zurück zu Zeile 0 springt. So braucht es keine Interrupts und keine Timer und
funktioniert auch dort, wo sie abgeschaltet sind oder wo der Test gerade sie prüft. Das erste Warten endet an der
nächsten Zeile 0, die schon nah sein kann: Das ganze Warten dauert zwischen `n - 1` und `n` Bildern.
`wait_frames(0)` kehrt sofort zurück.

Verwenden Sie es in Tests; in Programmen kehrt `c64::vic::wait_frames` stattdessen unterhalb des sichtbaren Bildes
zurück, wo Änderungen nicht flackern.

```ignore
fn the_clock_runs() {
    let before = clock::ticks();
    c64_test::wait_frames(10);
    assert!(clock::ticks() > before);
}
```
