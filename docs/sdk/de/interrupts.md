# Interrupts und der Rasterstrahl {#interrupts-and-the-raster-beam}

Musik, die spielt, während das Spiel läuft, zwei Hintergrundfarben auf einem Bildschirm, oben ein Bild und unten
Text, mehr als acht Sprites: Fast jeder Trick des C64 ist ein **Interrupt**. Er hält Ihr Programm für einen Moment
an, ruft eine Funktion von Ihnen auf (den **Handler**) und lässt das Programm weiterlaufen, als wäre nichts
geschehen.

## Eine Farbe an einer Zeile {#a-colour-at-a-line}

Der VIC zeichnet das Bild Zeile für Zeile ([die Maschine](machine.md#the-raster-beam)). Ein **Raster-Interrupt**
kommt, wenn er eine Rasterzeile Ihrer Wahl erreicht: Ändern Sie dort eine Farbe, und der Rest des Bildes hat die
neue. Das ist ein ganzes Programm:

```rust,picture
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// The C64 calls these in every picture, at the lines of TABLE.
extern "C" fn sky() {
    vic::BORDER.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::LightBlue);
}

extern "C" fn grass() {
    vic::BORDER.write(Color::Green);
    vic::BACKGROUND0.write(Color::Green);
}

// Line 5 is above the picture, 180 in the lower half of the screen.
static TABLE: [Raster; 2] = [Raster::new(5, sky), Raster::new(180, grass)];

fn start() {
    screen::clear();
    irq::set_rasters(&TABLE);
    loop {} // the program could do anything here
}
```

[`Raster::new`] macht einen Eintrag der Tabelle, [`irq::set_rasters`] startet sie, und das Programm läuft weiter.
Zeile 51 ist die erste des Bildschirms, 250 seine letzte ([`vic::FIRST_LINE`], [`vic::LAST_LINE`]); darüber und
darunter ist der Rahmen. [two_colors](../../../c64-rs/c64-irq/examples/two_colors.rs) zählt währenddessen die
Sekunden.

![Ein Bild, Zeile für Zeile](diagram:frame)

## Eine Liste statt Funktionen {#a-list-instead-of-functions}

Die meisten Handler ändern an einer Zeile eine Farbe, einen Modus oder das Scrollen. [`copper`] hat sie fertig, als
Einträge einer Liste, benannt nach dem Chip des Amiga, der das in Hardware tat:

```rust
static LIST: Copper<3> = Copper::new([
    copper::border_and_background(51, Color::Black, Color::Blue),
    copper::bar(120, &[Color::Red, Color::Orange, Color::Yellow, Color::White, Color::Yellow, Color::Orange, Color::Red]),
    copper::border_and_background(200, Color::Brown, Color::Black),
]);
LIST.start();
```

Ein Bild oben und Text unten sind drei Einträge
([title_screen](../../../c64-rs/c64lib-copper64/examples/title_screen.rs)); schwingende Balken
([color_bars](../../../c64-rs/c64lib-copper64/examples/color_bars.rs)) ändern in jedem Bild einen Eintrag mit
[`Copper::set`].

## Einmal pro Bild oder in jedem Tempo {#once-per-picture-or-at-any-speed}

- **Einmal pro Bild** (50-mal in der Sekunde, 60-mal bei NTSC): eine Tabelle mit einem Eintrag, zum Beispiel an
  Zeile 251, unter dem Bildschirm. Das ist der Ort für bewegte Dinge und für Musik: Was Sie dort ändern, zeigt sich im
  nächsten Bild ganz, nie halb alt und halb neu.
- **In jedem anderen Tempo**: ein [`irq::Timer`] und [`irq::set_cia1_handler`].
  [stopwatch](../../../c64-rs/c64-irq/examples/stopwatch.rs) zählt Hundertstelsekunden.

[`sound`] verwendet einen eigenen Interrupt: Melodien spielen neben Ihrem, ohne dass Sie etwas tun müssen.

## Die Regeln für Handler {#the-rules-for-handlers}

1. **Schreiben Sie `extern "C" fn name()`.** Der Code des Interrupts ist Assembler und ruft Funktionen so auf, wie C
   es tut.
2. **Seien Sie schnell.** Ein Bild hat etwa 19.000 Takte für alles. Während ein Handler läuft, steht das Programm still,
   und andere Interrupts warten. Wenn der Bildschirm flimmert oder das Programm hängt, braucht meist ein Handler zu
   lange.
3. **Teilen Sie Variablen über [`zero_page!`]** oder [`mem::ZeroPage`]. Hat ein geteilter Wert mehr als ein Byte,
   liest und schreibt das Programm ihn innerhalb von [`irq::critical`].
4. **Geben Sie nichts aus und belegen Sie keinen Speicher** in einem Handler: Das Programm könnte gerade mitten in
   derselben Sache sein.
5. **Ändern Sie `$D011`** (Bildschirm an oder aus, senkrechtes Scrollen) **mit [`irq::modify_control1`]**, solange
   Raster-Interrupts laufen, auch im Programm: Sein Bit 7 ist beim Lesen und beim Schreiben zweierlei.

## Genau auf den Takt {#exact-to-the-cycle}

Ein Handler startet 4 bis 5 Zeilen, nachdem seine Zeile beginnt (allein der Eintrittscode braucht etwa 300 Takte), und
nicht immer nach derselben Zeit: Es schwankt um etwa eine Zeile, weil der Prozessor zuerst den Befehl beendet, in dem
er gerade ist, und der VIC vielleicht gerade eine [Bad Line](machine.md#a-lines-63-cycles) liest. Für eine Farbe, die
genau zwischen zwei Zeichen wechselt, oder um den Rahmen zu öffnen, startet [`Raster::stable`] seinen Handler in jedem
Bild auf demselben Takt. Dafür braucht es [`irq::start_stable_timer`] einmal vor [`irq::set_rasters`]:

```rust
extern "C" fn split() {
    vic::BACKGROUND0.write(Color::Red);
}
static TABLE: [Raster; 1] = [Raster::stable(100, split)];
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

![Die Takte einer Rasterzeile](diagram:raster-line)

[stable_split](../../../c64-rs/c64-irq/examples/stable_split.rs) zeigt den Unterschied;
[die Demo-Effekte](effects/index.md) bauen darauf auf.

## Für Experten {#for-experts}

- Es funktioniert mit eingeblendetem KERNAL (sein 60-Hz-Interrupt läuft weiter, also funktionieren Tastatur und Uhr)
  und ohne ihn (nach [`mem::prepare!`]).
- Handler laufen mit gesperrten Interrupts, auf einem eigenen Stack von 256 Bytes ([`irq::irq_stack_used`]). Der
  Eintrittscode ist Assembler, mit seinen Takten gezählt in `asm/entry.s`; er programmiert die nächste Zeile, bevor
  er den Handler aufruft, so dass ein langsamer Handler den nächsten verzögert, aber keinen verliert.
- Keine KERNAL-Aufrufe in Handlern. NMIs: [`irq::set_nmi_handler`].
