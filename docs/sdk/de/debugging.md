# Fehler finden {#finding-mistakes}

Auf einem C64 von 1985 bedeutete ein Fehler einen eingefrorenen Bildschirm und Ausschalten. Mit diesem SDK sagt Ihnen
das Programm, was schiefging und wo; Sie können es anhalten und in seinen Speicher schauen; und Tests laufen auf einem
C64, während Sie sich mit etwas anderem beschäftigen.

## Wenn ein Programm stoppt {#when-a-program-stops}

Rust prüft, was C-Programme nicht prüfen: einen Array-Index, der zu hoch ist, eine Zahl, die überläuft, ein `None`,
wo etwas erwartet wurde. Statt Speicher zu überschreiben, der zu etwas anderem gehört, stoppt das Programm und sagt,
was geschehen ist, und in welcher Zeile:

![Der Fehlerbildschirm](../../../c64-rs/c64/examples/error_screen.png)

```rust
let scores = [100, 250, 75];
let mut sum = 0u16;
// The mistake: there are scores 0, 1 and 2, but no score 3.
for i in 0..=3 {
    sum += scores[i];
}
```

[error_screen](../../../c64-rs/c64/examples/error_screen.rs) macht diesen Fehler mit Absicht. Die Texte für die
Meldungen reisen im Programm mit; `cargo c64 build --small` lässt sie weg, und das Programm nennt dann stattdessen die
Adresse ([Speicher](memory.md#a-smaller-program)).

## Anhalten und nachsehen {#stop-and-look}

[`breakpoint`] markiert eine Stelle:

```rust
let score = 41 + 1;
breakpoint(); // what is in the memory now?
println!("{score}");
```

`cargo c64 debug` startet das Programm in VICE und hält dort an, im **Monitor** von VICE: einem Fenster, in dem Sie
die Register des Prozessors und den Speicher sehen und Befehl für Befehl weitergehen können. Auf jede andere Art
gestartet, läuft das Programm einfach weiter; der Breakpoint kostet 12 Takte.

Auf einer VICEBOOT-Maschine holt `cargo c64 debug --target <address>` den Monitor in Ihr Terminal und kennt die
Namen Ihrer Funktionen und Variablen:

```text
  c               go on, until the next stop (the Return key stops at once)
  s [n]           one instruction, or n of them
  n               one instruction; a called function counts as one
  f               go on until this function returns
  b <where>       stop there: a function's name or an address ($C000)
  w <where>       stop when the program writes to this variable or address
  r               the processor's registers
  l [where]       show instructions
  m <where> [n]   show n bytes of the memory, or a variable
  set <where> <byte>...    write bytes
  screen          the text on the C64's screen
  q               leave; the program goes on
```

Der Compiler hält viele Variablen nur in den Registern des Prozessors oder rechnet sie im Voraus aus. Um eine im
Speicher zu finden, machen Sie sie zu einem `static` oder geben Sie sie aus.

## Tests, die auf dem C64 laufen {#tests-that-run-on-the-c64}

Ein Test ist eine Funktion, die mit einer Meldung stoppt, wenn etwas falsch ist, so wie `assert!` und `assert_eq!` es
tun. `cargo c64 test --new rules` macht die erste Datei, `tests/rules.rs`:

```rust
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

`cargo c64 test` führt jede Datei in `tests/` in VICE aus, mit voller Geschwindigkeit und ohne Fenster, und sagt,
welche bestanden haben. Jede Datei ist ein eigenes C64-Programm, also startet sie auf einer frisch eingeschalteten
Maschine; innerhalb einer Datei laufen die Tests nacheinander. [`c64_test::log!`] schreibt in die Ausgabe von
`cargo c64 test`, nicht auf den Bildschirm des C64. Ein Test, der nie endet, wird nach 60 Sekunden C64-Zeit gestoppt
(`--seconds`, um das zu ändern).

Legen Sie die Funktionen, die Sie testen möchten, in `src/lib.rs` und machen Sie sie `pub`: Dann verwenden sowohl
`src/main.rs` als auch die Tests sie. Zwei weitere Dinge kann nur der PC sehen: [`c64_test::expect_sid_writes`]
(welche Töne gingen an den SID) und [`c64_test::expect_file`] (ist die Datei wirklich auf der Diskette?). Das SDK
selbst wird so getestet, mit 144 Testprogrammen, viele davon auf PAL- und NTSC-Maschinen.

## Gut zu wissen {#good-to-know}

- **Vergleichen Sie Texte mit `assert!(a == b)`** in Tests, nicht mit `assert_eq!`: Um zwei Texte in
  Anführungszeichen zu zeigen, bringt Rust Tabellen für alle Alphabete der Welt mit, etwa 20 KB.
- **Ein Programm, das hängt**, wartet meist auf etwas, das nie kommt: eine Rasterzeile, die die Maschine nicht hat
  (über 262 bei NTSC), oder einen Interrupt-Handler, der länger braucht als ein Bild ([Interrupts](interrupts.md)).
  `cargo c64 debug`, dann Return im Terminal oder Alt+H in VICE, zeigt, wo es ist.
- **Ein Programm, das seltsame Dinge tut**, nachdem es funktioniert hat: Sehen Sie sich die Liste von
  `cargo c64 build` an. Ein Stack, der in die Variablen hineinwächst, ist die übliche Ursache, und der Build warnt
  davor ([Speicher](memory.md#the-stack)).
- **PAL und NTSC**: VICE startet als PAL-C64. Probieren Sie Ihr Programm auch als NTSC-C64 aus: *Settings*, *Model*
  oder `x64sc -ntsc`.
