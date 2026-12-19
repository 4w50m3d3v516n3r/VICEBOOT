# Die Maschine {#the-machine}

Der C64 ist klein genug, um ihn ganz zu verstehen, und das ist die Hälfte seines Reizes. Vier Chips erledigen fast
alles: ein Prozessor, ein Grafikchip, ein Soundchip und zwei Chips für Timer und Ports. Diese Seite zeigt jeden von
ihnen und wo das SDK Sie an ihn heranlässt. Für Ihr erstes Programm brauchen Sie sie nicht, aber alles danach fällt
mit ihr leichter.

## Der Prozessor {#the-processor}

Ein **MOS 6510**, ein 6502 mit einem kleinen eigenen Port. Er schafft etwa eine Million Schritte in der Sekunde:
985.248 auf einem PAL-C64 (Europa, [`PAL_HZ`]), 1.022.727 auf einem NTSC-C64 (Amerika, [`NTSC_HZ`]). Jeder Befehl
braucht 2 bis 7 dieser **Takte**. Ein PC schafft mehrere Milliarden; darum zählen C64-Programmierer Takte, und darum
sagt dieses SDK, was seine Funktionen kosten.

Der 6502 hat drei Register mit 8 Bit für Zahlen (A, X und Y) und einen Stack mit 256 Bytes bei `$0100`, und er
arbeitet am besten mit den ersten 256 Bytes des Speichers, der **Zeropage**, die er einen Takt schneller erreicht.
Nichts davon schreiben Sie von Hand: Der Compiler (llvm-mos, über Rust) macht aus Ihrem Rust 6502-Befehle, hält seine
eigenen Variablen in der Zeropage und legt die lokalen Variablen Ihrer Funktionen auf einen eigenen Stack, der von
`$D000` nach unten wächst. Wo es darauf ankommt, sind die Funktionen des SDK von Hand in 6502-Assembler geschrieben,
mit gezählten Takten.

Was das für Sie bedeutet: `u8` ist die Größe des Prozessors selbst und schnell, `u16` braucht zwei Schritte, `u32`
vier, und Zahlen mit Nachkommastellen werden in Software gerechnet ([`Float`]).

## Speicher {#memory}

64 KB, und jedes Byte hat eine Adresse von `$0000` bis `$FFFF` (C64-Leute schreiben Adressen hexadezimal, mit einem
`$`). Die 64 KB sind alle RAM, aber an drei Stellen liegt etwas darüber: das ROM des KERNAL, die Chips und das ROM
von BASIC. Wenn Ihr Programm startet, schaltet das SDK BASIC ab, damit Ihr Programm 50 KB am Stück hat:

![Der Speicher des C64, wie Ihr Programm ihn vorfindet](diagram:memory-map)

Die unteren 2 KB gehören der Maschine: die Zeropage, der Stack des Prozessors und bei `$0400` der
**Bildschirmspeicher**: 1.000 Bytes, eines für jedes Zeichen, das Sie sehen. Ihr Programm wird nach `$0801` geladen
und wächst nach oben; der Stack des Compilers wächst von `$D000` nach unten. `cargo c64 build` zeigt, wo alles liegt,
und [Speicher](memory.md), wie Sie auch das RAM unter den ROMs und den Chips bekommen.

Ob der Prozessor RAM, ROM oder Chips sieht, entscheiden drei Bits an der Adresse `$01`. [`mem::Config`] benennt alle
sieben Kombinationen; [`mem::prepare!`] wählt eine für das ganze Programm, [`mem::with`] für die Dauer eines
Funktionsaufrufs.

## Der VIC-II: das Bild {#the-vic-ii-the-picture}

Der VIC-II zeichnet das Bild: einen **Bildschirm** aus 40 × 25 Zeichen oder 320 × 200 Punkten in der Mitte und darum
einen **Rahmen** in einer einzigen Farbe.

![Der Bildschirm](diagram:screen)

Im Textmodus liest der VIC für jede der 1.000 Stellen zwei Dinge: ein Byte aus dem Bildschirmspeicher bei `$0400`, das
sagt, welches Zeichen es ist, und 4 Bits aus dem **Farb-RAM** bei `$D800`, die seine Farbe sagen. [`screen::cell`]
gibt die Nummer einer Stelle; dieselbe Nummer gilt in beiden:

```rust,picture
screen::clear();
// Column 12, row 6: the character's byte, and its colour.
let place = screen::cell(12, 6);
mem::ram_write(0x0400 + place, b'*');
color_ram::write(place, Color::Yellow);
```

Meist tun Sie das nicht selbst: [`println!`](c64::println) und die Funktionen von [`screen`] erledigen es, und
[`gfx`] zeichnet Bilder. Aber jede von ihnen endet in diesen zwei Bytes.

### 16 Farben {#16-colours}

Der C64 hat 16 Farben und keine anderen. [`Color`] benennt sie:

![Die 16 Farben](diagram:palette)

[`vic::BORDER`] ist die des Rahmens, [`vic::BACKGROUND0`] der Hintergrund des Bildschirms, und jedes Zeichen hat seine
eigene im Farb-RAM.

### Zeichen {#characters}

Ein Zeichen ist ein Bild aus 8 × 8 Punkten: 8 Bytes, eines für jede Reihe, der linke Punkt im höchsten Bit. Der C64
hat zwei Zeichensätze mit je 256 in seinem ROM, und Sie können eigene zeichnen ([`Characters`], [`shape`]):

![Wie ein Zeichen aufgebaut ist](diagram:character)

Im **Multicolor**-Modus ergeben zwei Bits einen Punkt, der doppelt so breit ist, und ein Zeichen kann vier Farben
haben.

### Der Rasterstrahl {#the-raster-beam}

Der VIC schickt das Bild Zeile für Zeile an den Fernseher, 50-mal in der Sekunde (60-mal bei NTSC), so wie der Strahl
eines alten Fernsehers es zeichnete. Er weiß immer, in welcher Zeile er ist, und Sie können ihn fragen:
[`vic::raster_line`].

![Ein Bild, Zeile für Zeile](diagram:frame)

Was Sie ändern, während der Strahl mitten im Bild ist, zeigt sich ab dieser Zeile. Dieses Programm wartet auf
Rasterzeile 100, macht den Rahmen weiß, wartet auf Zeile 150 und macht ihn wieder schwarz, immer wieder:

```rust,picture
screen::clear();
vic::BORDER.write(Color::Black);
loop {
    vic::wait_line(100);
    vic::BORDER.write(Color::White);
    vic::wait_line(150);
    vic::BORDER.write(Color::Black);
}
```

Ein weißes Band in einem schwarzen Rahmen: Die Hälfte der Tricks des C64 beginnt so. Ein Programm, das so wartet,
kann währenddessen nichts anderes tun; [Interrupts](interrupts.md) tun dasselbe und lassen das Programm frei.

### Die 63 Takte einer Zeile {#a-lines-63-cycles}

In einer Rasterzeile hat der Prozessor 63 Takte (65 bei NTSC). In den meisten davon läuft er. Aber in jeder 8. Zeile
des Bildschirms braucht der VIC den Bus selbst, um die nächste Reihe Zeichen zu lesen, und hält den Prozessor für 40 bis
43 Takte an (40 zum Lesen, bis zu 3 zum Anhalten): eine **Bad Line**. Sprites kosten je 2 Takte in den Zeilen, in denen sie sind:

![Die Takte einer Rasterzeile](diagram:raster-line)

Darum werden Effekte, die in jeder Zeile etwas ändern, in Assembler geschrieben, mit jedem Takt gezählt, und darum
hat [`fx`] sie fertig.

### Sprites {#sprites}

Acht kleine Bilder aus 24 × 21 Punkten, die der VIC über den Bildschirm zeichnet, überall, sogar in den Rahmen. Einen
zu bewegen heißt, zwei Zahlen zu schreiben: Nichts muss gelöscht oder neu gezeichnet werden. Die Form eines Sprites
ist 63 Bytes groß, 3 für jede Reihe:

![Wie ein Sprite aufgebaut ist](diagram:sprite)

Die Seite [Grafik](graphics.md#sprites) zeigt, wie Sie eines fliegen lassen. [`fx::Multiplexer`] zeigt 32 davon mit
den 8 des VIC.

### Die 16 KB des VIC {#the-vics-16-kb}

Der VIC sieht nur 16 KB auf einmal, eine von vier **Banks**, und der Bildschirmspeicher, die Zeichen und die Formen
der Sprites müssen alle darin liegen, an „runden“ Adressen. [`VideoLayout`] kennt die Regeln: Eine falsche Adresse ist
ein Fehler beim Bauen des Programms, kein Durcheinander auf dem Bildschirm.

![Die vier Banks des VIC](diagram:vic-banks)

## Der SID: Klang {#the-sid-sound}

Drei Stimmen, jede mit ihrem eigenen Ton, ihrer eigenen Wellenform (Dreieck, Sägezahn, Puls oder Rauschen) und ihrer
eigenen **Hüllkurve**: wie schnell ein Ton laut wird, wie viel von ihm bleibt, solange er gehalten wird, und wie
langsam er ausklingt.

![Die Hüllkurve des SID](diagram:sid-envelope)

Ein Filter formt den Klang aller drei, wie in einem Synthesizer: Das lässt den SID wie keinen anderen Chip klingen.
[`sound`] spielt Melodien und Effekte von selbst; [`sid`] ist der Chip selbst, für Ihre eigenen Klänge. Mehr auf der
[Seite über Klang](sound.md).

## Die CIAs: Tastatur, Joystick, Timer, Laufwerke {#the-cias-keyboard-joystick-timers-drives}

Zwei Chips mit Ports und Timern:

- **CIA 1** bei `$DC00` liest die Tastatur und die beiden Joysticks ([`joystick`], [`keyboard`]), und ihr Timer
  unterbricht den Prozessor 60-mal in der Sekunde für den KERNAL, der dann die Tastatur liest.
- **CIA 2** bei `$DD00` spricht über den seriellen Bus mit den Diskettenlaufwerken und wählt die Bank des VIC.

Beide haben zwei Timer und eine Uhr mit Stunden, Minuten, Sekunden und Zehnteln: [`cia`], [`clock`].

## Die ROMs: KERNAL und BASIC {#the-roms-kernal-and-basic}

Der **KERNAL** (8 KB bei `$E000`) ist das Betriebssystem des C64: Er liest die Tastatur, gibt Text aus und lädt und
speichert Dateien. [`file`], [`keyboard`] und [`Float`] verwenden ihn. Ein Programm, das ihn abschaltet, bekommt 8 KB
mehr RAM und verzichtet auf all das ([Speicher](memory.md)).

**BASIC** (8 KB bei `$A000`) ist das, was Sie nach dem Einschalten begrüßt. Eine `.prg` beginnt mit einer winzigen
BASIC-Zeile, die in den Maschinencode springt; das SDK schaltet das ROM von BASIC ab, solange Ihr Programm läuft, und
wieder ein, wenn es endet.

## Diskettenlaufwerke {#disk-drives}

Eine 1541 ist ein eigener Computer: ein 6502, 2 KB RAM und ein ROM, das das Format der Diskette kennt. Der C64 schickt
ihr Befehle über einen langsamen seriellen Bus: ein paar hundert Bytes in der Sekunde. [`file`] lädt und speichert wie
BASIC, [`drive`] erreicht alles andere, was das Laufwerk kann, und [`loader`] schickt ein kleines Programm in das
Laufwerk, das mehr als doppelt so schnell lädt. Mehr auf der [Seite über Disketten](disks.md).

## PAL und NTSC {#pal-and-ntsc}

C64 für Europa (PAL) und Amerika (NTSC) unterscheiden sich: 312 Zeilen mit 63 Takten gegen 263 mit 65, 50 Bilder in
der Sekunde gegen 60, ein langsamerer und ein schnellerer Takt. Die Funktionen des SDK arbeiten auf beiden, und seine
Tests laufen auf beiden. Wo eine Zahl davon abhängt, sagt die Dokumentation es.
