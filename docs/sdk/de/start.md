# Ihr erstes Programm {#your-first-program}

Fünf Minuten von nichts bis zu einem eigenen Spiel auf dem Bildschirm des C64.

## Was Sie brauchen {#what-you-need}

- Linux oder Windows (64 Bit) oder **WSL2** unter Windows (Linux in Windows);
- **Rust** von [rustup.rs](https://rustup.rs). Unter Windows bietet sein Installationsprogramm auch Microsofts
  C++-Build-Tools an, die Rust dort braucht: Sagen Sie ja;
- **VICE**, den C64-Emulator, von [vice-emu.sourceforge.io](https://vice-emu.sourceforge.io), um Ihr Programm laufen
  zu sehen. VICE für Windows ist in Ordnung, auch aus WSL2;
- **das SDK**: das Installationsprogramm aus einem VICEBOOT-Release, `c64-sdk-<version>-windows-setup.exe` oder
  `c64-sdk-<version>-linux-setup`. Es legt alles nur für Sie in einen Ordner (Windows
  `%LOCALAPPDATA%\Programs\c64-sdk`, Linux `~/.local/share/c64-sdk`), macht `cargo c64` nutzbar und entfernt alles
  wieder mit `uninstall` in diesem Ordner. Oder installieren Sie das Werkzeug selbst aus diesem Repository:

```sh
cargo install --path cargo-c64
```

## Ein Programm machen und starten {#make-a-program-and-start-it}

Wo immer Sie möchten:

```sh
cargo c64 new my-game --template game
cd my-game
cargo c64 run
```

Beim ersten Mal lädt `cargo c64` den Compiler für den Prozessor des C64 herunter, etwa 700 MB:
[rust-mos-sync](https://github.com/4w50m3d3v516n3r/rust-mos-sync) (Rust 1.100 für den 6502) und das
[llvm-mos SDK](https://github.com/llvm-mos/llvm-mos-sdk). Das dauert ein paar Minuten, einmal. Dann baut es Ihr Spiel
nach `target/c64/my-game.prg` und startet es in VICE.

Findet es VICE nicht, sagen Sie ihm, wo es liegt: in PowerShell `$env:C64_VICE="C:\vice\bin\x64sc.exe"`, unter Linux
oder WSL2 `export C64_VICE=/mnt/c/vice/bin/x64sc.exe`.

Eine `.prg`-Datei ist ein C64-Programm. Sie können sie auf das Fenster von VICE ziehen oder an Freunde weitergeben; auf
einem echten C64 laden Sie sie von einer Diskette oder einem SD-Karten-Adapter und tippen `RUN`.

## Vier Vorlagen {#four-templates}

Jede ist ein vollständiges Programm in einer Datei, `src/main.rs`, gemacht, um geändert zu werden:

| | |
|---|---|
| ![hello](../../../cargo-c64/templates/hello/picture.png) | **[hello](../../../cargo-c64/templates/hello/main.rs)**: Text, Farben und die Tastatur. Das bekommen Sie ohne `--template`. |
| ![demo](../../../cargo-c64/templates/demo/picture.png) | **[demo](../../../cargo-c64/templates/demo/main.rs)**: Farbbalken, Sprites, ein Lauftext und eine Melodie. Setzen Sie zuerst Ihren eigenen Text ein. |
| ![game](../../../cargo-c64/templates/game/picture.png) | **[game](../../../cargo-c64/templates/game/main.rs)**: Fangen Sie die Äpfel, mit dem Joystick oder den Cursortasten. |
| ![app](../../../cargo-c64/templates/app/picture.png) | **[app](../../../cargo-c64/templates/app/main.rs)**: eine Liste von Notizen, die auf der Diskette bleibt. |

Ändern Sie zuerst etwas Kleines: eine Farbe, eine Geschwindigkeit, einen Text. Dann wieder `cargo c64 run`.

## Was `build` Ihnen zeigt {#what-build-shows-you}

`cargo c64 build` macht das Programm, ohne es zu starten, und zeigt, wo es im Speicher des C64 liegt:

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

Das ist der ganze C64, alle 64 KB, und Ihr Platz darin. Die [Seite über den Speicher](memory.md) erklärt jede Zeile
und was zu tun ist, wenn ein Programm zu groß wird.

## Alles, was `cargo c64` tut {#everything-cargo-c64-does}

| Befehl | Was er tut |
|---|---|
| `cargo c64 new <name>` | Ein neues Programm in einem Ordner dieses Namens; `--template hello`, `demo`, `game` oder `app`. |
| `cargo c64 build` | Kompiliert es: `target/c64/<name>.prg`, und zeigt seinen Speicher. `--d64` macht auch eine Diskette mit ihm und seinen Dateien ([Disketten](disks.md)); `--small` macht es so klein wie möglich ([Speicher](memory.md#a-smaller-program)). |
| `cargo c64 run` | Baut es und startet es in VICE; mit `--target <address>` auf einer VICEBOOT-Maschine (unten). |
| `cargo c64 debug` | Startet es und hält in VICEs Monitor an, wo es [`breakpoint`] aufruft ([Fehler finden](debugging.md)). |
| `cargo c64 test` | Führt die Tests in `tests/` auf einem C64 aus ([Fehler finden](debugging.md#tests-that-run-on-the-c64)). |
| `cargo c64 pack <file>` | Packt eine Datei mit Daten für [`crunch`] ([Speicher](memory.md#packed-data)). |

`--example <name>` baut oder startet ein Beispiel des Pakets statt seines Programms, `-p <package>` wählt das Paket,
wo es mehrere gibt.

## Die Beispiele dieses SDK {#the-examples-of-this-sdk}

Im Ordner dieses Repositorys:

```sh
cargo xtask c64            # all 54 examples, as .prg files in out/c64/
cargo xtask c64 hello      # only this one
cargo xtask c64 --site     # this documentation: out/c64/site/index.html
```

Jedes Beispiel hat hier eine Seite, mit seinem Bild und seinem ganzen Quelltext: [die Beispiele](@/examples/index.html).
Drei größere Projekte, wie `cargo c64 new` sie macht, liegen im Ordner `acceptance/` des Repositorys: eine Demo in drei
Teilen, das Gerüst eines Actionspiels und ein Laden mit seiner Datenbank auf zwei Disketten. Gehen Sie in eines davon
und tippen Sie `cargo c64 run`.

## Auf einer VICEBOOT-Maschine {#on-a-viceboot-machine}

Haben Sie einen PC, der als C64 startet, mit VICEBOOT? Schicken Sie Ihr Programm dorthin:

```sh
cargo c64 run --target 192.168.1.50
```

Die Maschine zeigt ihre Adresse in ihrem Menü (F12) unter Network. Der C64 wird aus- und wieder eingeschaltet, und
Ihr Programm startet ein paar Sekunden später. Nennt `Cargo.toml` Dateien für die Diskette, geht die ganze Diskette
hinüber und landet in Laufwerk 8, während das Programm direkt in den Speicher geht: Ein echter C64 bräuchte
anderthalb Minuten, um 40 KB zu laden. Mit `--d64` wird es stattdessen von der Diskette geladen, wie auf einem C64.
Was Ihr Programm auf einer Diskette speichert, lebt nur im Speicher des PCs: Es ist weg, wenn die nächste Diskette
kommt oder der PC ausgeschaltet wird.

Dazu dient VICEs „Binär-Monitor“, eine Fernsteuerung **ohne Passwort**: Wer in Ihrem Netzwerk ist, kann ihn benutzen.
Sie können ihn im selben Menü ausschalten.
