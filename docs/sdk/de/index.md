# Programme für den Commodore 64 in Rust schreiben {#write-programs-for-the-commodore-64-in-rust}

Der C64 ist der Computer mit dem blauen Bildschirm, auf dem eine ganze Generation programmieren gelernt hat: 64 KB
Speicher, ein Prozessor, der etwa eine Million Schritte in der Sekunde schafft, ein Grafikchip mit Sprites in
Hardware und ein Soundchip, für den Musiker bis heute komponieren. Mit diesem SDK erreichen Sie all das aus Rust, und
Sie müssen die Maschine nicht kennen, um anzufangen:

```rust,picture
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Black);
    screen::clear();
    println!("Hello, C64!");
    loop {}
}
```

Das ist ein ganzes Programm. `#![no_std]` und `#![no_main]` sagen, dass kein Betriebssystem darunter liegt,
[`c64::main!`] nennt die Funktion, mit der es beginnt, und der Rest liest sich wie jedes andere Rust. Das Bild daneben
ist nicht von Hand gezeichnet: Beim Bauen der Dokumentation läuft jedes als Bild markierte Programm in einem
C64-Emulator, und was es zeichnet, wird mit dem verglichen, was Sie hier sehen.

## Wo Sie anfangen {#where-to-begin}

1. **[Ihr erstes Programm](start.md)**: das SDK installieren, ein Spiel aus einer Vorlage machen und starten. Fünf
   Minuten.
2. **[Die Maschine](machine.md)**: was im C64 steckt, mit Bildern. Alles andere baut darauf auf.
3. Dann das, was Sie machen möchten:
   - **[Grafik](graphics.md)**: Text, Farben, eigene Zeichen, Sprites, Bilder;
   - **[Joystick und Tastatur](input.md)**;
   - **[Klang und Musik](sound.md)**;
   - **[Interrupts und der Rasterstrahl](interrupts.md)**: der Trick hinter fast jedem Spiel und jeder Demo;
   - **[Speicher](memory.md)**: wie viel es gibt und wie Sie mehr bekommen;
   - **[Disketten und Dateien](disks.md)**: Laden, Speichern, Datenbanken, schnelles Laden;
   - **[Demo-Effekte](effects/index.md)**: was der VIC jenseits seines Handbuchs kann, mit jedem Takt gezählt;
   - **[Fehler finden](debugging.md)**: der Fehlerbildschirm, der Monitor und Tests, die auf dem C64 laufen.
4. **[Die Beispiele](@/examples/index.html)**: 54 ganze Programme, jedes mit seinem Bild, von „hello“ bis zu einem
   Rotozoomer. Lesen Sie sie, ändern Sie sie.
5. **Die API-Referenz**, links: jede Funktion, jeder Typ und jede Konstante, jeweils mit dem, was sie tut, wie, und
   einem Beispiel.

## Was Sie machen können {#what-you-can-make}

| | |
|---|---|
| ![meteors](../../../c64-rs/c64-gfx/examples/meteors.png) | **Spiele**: Sprites, scrollende Welten aus Kacheln, Soundeffekte, Joystick und Tastatur. [meteors](../../../c64-rs/c64-gfx/examples/meteors.rs) ist ein kleines, ganzes Spiel; `cargo c64 new --template game` gibt Ihnen ein weiteres zum Ändern. |
| ![tech_tech](../../../c64-rs/c64-fx/examples/tech_tech.png) | **Demos**: Rasterbalken, offene Rahmen, 32 Sprites, FLI-Bilder, Scroller, Plasma, Vektoren und ein Gerüst aus Teilen, die der Musik folgen ([`demo`](../../../c64-rs/c64/src/demo.rs)). |
| ![shop](../../../c64-rs/c64-ui/examples/shop.png) | **Programme für ernsthafte Arbeit**: ein Desktop mit Menüs, Formularen und Listen oder ein Textterminal mit 40 oder 80 Spalten ([`ui`](../../../c64-rs/c64-ui/src/lib.rs)) und Datenbanken auf einer bis vier Disketten, die einen Stromausfall überstehen, oder auf einer RAM-Disk ([`data`](../../../c64-rs/c64-data/src/lib.rs)). |

## Was wo ist {#what-is-where}

Sie verwenden ein Crate, `c64`, und `use c64::prelude::*;` gibt Ihnen den Rest unter kurzen Namen:

| Name | Crate | Was es tut |
|---|---|---|
| [`screen`], [`println!`](c64::println), [`demo`] | [`c64`](../../../c64-rs/c64/src/lib.rs) | Der Start des Programms, Text auf dem Bildschirm, der Fehlerbildschirm, Demos aus mehreren Teilen. |
| [`vic`], [`sid`], [`cia`] | [`c64_sys`](../../../c64-rs/c64-sys/src/lib.rs) | Die Chips: Grafik, Klang, Timer und Ports, der Prozessor. |
| [`mem`] | [`c64_mem`](../../../c64-rs/c64-mem/src/lib.rs) | Speicher: was frei ist, wohin die Daten des Bildes kommen, die ROMs abschalten. |
| [`irq`] | [`c64_irq`](../../../c64-rs/c64-irq/src/lib.rs) | Interrupts: Funktionen, die der C64 an einer Zeile des Bildes aufruft oder viele Male in der Sekunde. |
| [`file`], [`keyboard`], [`clock`], [`Float`] | [`c64_kernal`](../../../c64-rs/c64-kernal/src/lib.rs) | Was das ROM des C64 kann: Dateien, die Tastatur, die Uhr, Zahlen mit Nachkommastellen. |
| [`gfx`] | [`c64_gfx`](../../../c64-rs/c64-gfx/src/lib.rs) | Bilder aus Malprogrammen, Zeichnen, Sprites als Spielfiguren, eigene Zeichen. |
| [`sound`] | [`c64_sound`](../../../c64-rs/c64-sound/src/lib.rs) | Melodien, als Noten geschrieben, `.sid`-Dateien, Soundeffekte; sie spielen von selbst. |
| [`shape`], [`rle`] | [`c64lib_common`](../../../c64-rs/c64lib-common/src/lib.rs) | Zeichen und Sprites, als Text in Ihrem Programm gezeichnet; Bilder, die weniger Speicher brauchen. |
| [`copper`] | [`c64lib_copper64`](../../../c64-rs/c64lib-copper64/src/lib.rs) | Farben, Balken und Scrollen an gewählten Zeilen des Bildes, aus einer Liste. |
| [`tiles`] | [`c64lib_text`](../../../c64-rs/c64lib-text/src/lib.rs) | Welten, viel größer als der Bildschirm, aus kleinen Bildern gebaut, die in jede Richtung scrollen. |
| [`fx`] | [`c64_fx`](../../../c64-rs/c64-fx/src/lib.rs) | Demo-Effekte, genau auf den Takt. |
| [`crunch`] | [`c64_crunch`](../../../c64-rs/c64-crunch/src/lib.rs) | Daten, auf dem PC gepackt (`cargo c64 pack`) und entpackt, wenn das Programm sie braucht. |
| [`loader`] | [`c64_loader`](../../../c64-rs/c64-loader/src/lib.rs) | Dateien von einer 1541, mehr als doppelt so schnell, wie das ROM sie lädt, während Interrupts weiterlaufen. |
| [`drive`] | [`c64_iec`](../../../c64-rs/c64-iec/src/lib.rs) | Mehr aus Diskettenlaufwerken: Verzeichnisse, relative Dateien, einzelne Blöcke, Programme im Laufwerk. |
| [`data`] | [`c64_data`](../../../c64-rs/c64-data/src/lib.rs) | Datenbanken: Datensätze, Indizes, sicher gegen Stromausfälle, Import und Export. |
| [`ui`] | [`c64_ui`](../../../c64-rs/c64-ui/src/lib.rs) | Ein Desktop oder ein Textterminal mit 40 oder 80 Spalten: Menüs, Fragen, Formulare, Listen; Tastatur, Joystick und Maus. |
| [`expansion`] | [`c64_expansion`](../../../c64-rs/c64-expansion/src/lib.rs) | Eine REU oder eine GeoRAM: bis zu 16 MB mehr, nach Namen geteilt, in Bänken eingeblendet; eine RAM-Disk, auch als Laufwerk für BASIC. |

Auf Ihrem PC erstellt, baut, startet, debuggt, testet und packt das Werkzeug [`cargo c64`](start.md).

## Gut zu wissen {#good-to-know}

- Alles in dieser Dokumentation ist getestet: Jeder Codeblock kompiliert, jedes Beispiel und jede Vorlage läuft im
  Emulator, und jedes Bild ist das, was das Programm heute zeichnet. Auf einem echten C64 ist noch nichts ausprobiert.
- Wenn ein Programm mit einem roten Rahmen stoppt, lesen Sie den Text: Er sagt, was falsch war, und in welcher Zeile.
- Wenn `start` zurückkehrt, geht der C64 zurück zu BASIC. Ein Spiel endet mit `loop {}` oder verlässt seine
  Hauptschleife nie.
- `u8` ist schnell, `u16` ist in Ordnung, `u32` ist langsam. Zahlen mit Nachkommastellen sind noch langsamer: `f32`
  zum Addieren und Multiplizieren, [`Float`] für Wurzeln, Sinus und Ausgabe.

Lizenz: MIT oder Apache-2.0, wie Sie möchten. Ihre Programme gehören Ihnen. Der Packer in `cargo-c64` ist eine
Kompilierung von Einar Saukas' Kompressor ZX0 und behält dessen BSD-3-Lizenz; `c64-crunch` entpackt das ZX0-Format.
