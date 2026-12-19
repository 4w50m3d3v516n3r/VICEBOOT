<!-- c64_sys: deutsch -->

<!-- entry: c64_sys en:f9ddc27700054288 -->
Die Chips des C64 für Rust: Bild (VIC-II), Klang (SID), Tastaturleitungen und
Timer (CIA 1 und 2), Farb-RAM und der Speicherschalter des Prozessors.

**Neu beim C64?** Beginnen Sie mit dem Crate `c64`: Dort steht das erste Programm, und
alles von hier gibt es dort unter kürzeren Namen (`vic`, `sid`, `cia`, `color_ram`).

# Ein Sprite in wenigen Zeilen {#a-sprite-in-a-few-lines}

Ein **Sprite** ist ein kleines Bild, das der VIC über den Bildschirm zeichnet, wo immer
Sie es haben wollen. Dieses vollständige Programm lässt einen Ball über den Bildschirm hüpfen:

```ignore
// A sprite: a ball that bounces around the screen.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// A sprite has 21 rows of 24 dots.
static BALL: [u8; 63] = shape::sprite([
    "........................",
    ".........######.........",
    ".......##########.......",
    ".....##############.....",
    "....################....",
    "...#####..###########...",
    "...####....##########...",
    "..####.....###########..",
    "..####....############..",
    "..#####..#############..",
    "..####################..",
    "..####################..",
    "..####################..",
    "...##################...",
    "...##################...",
    "....################....",
    ".....##############.....",
    ".......##########.......",
    ".........######.........",
    "........................",
    "........................",
]);

fn start() {
    vic::BORDER.write(Color::DarkGray);
    vic::BACKGROUND0.write(Color::Black);
    screen::clear();

    // 0x0340 is free memory where the VIC can see it.
    VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &BALL);
    vic::set_sprite_color(Sprite::S0, Color::Yellow);

    let (mut x, mut y) = (100u16, 80u8);
    let (mut right, mut down) = (true, true);
    vic::set_sprite_pos(Sprite::S0, x, y);
    vic::show_sprite(Sprite::S0);

    loop {
        vic::wait_frames(1);
        vic::set_sprite_pos(Sprite::S0, x, y);

        // The next position. At the edges of the screen, turn around.
        x = if right { x + 2 } else { x - 2 };
        y = if down { y + 1 } else { y - 1 };
        if x <= 24 || x >= 320 {
            right = !right;
        }
        if y <= 50 || y >= 229 {
            down = !down;
        }
    }
}
```

# Was wo ist {#what-is-where}

| Modul | Der Chip oder Speicher | Wofür |
|---|---|---|
| [`vic`] | VIC-II, `$D000` | Farben, Sprites, Scrollen, Text oder Bitmap, der Rasterstrahl |
| [`sid`] | SID, `$D400` | drei Stimmen, der Filter, Paddles |
| [`color_ram`] | Farb-RAM, `$D800` | die Farbe jedes Zeichens |
| [`cia`] | CIA 1 `$DC00`, CIA 2 `$DD00` | Timer, die Uhrzeit, Tastatur- und Joystickleitungen, die Bank des VIC |
| [`cpu`] | der Port des Prozessors, `$00` und `$01` | welche ROMs der Prozessor sieht; die Taktfrequenzen |
| [`map`] | alles | die Adressen der Speicherbelegung |
| [`reg`] | jedes Register | die Typen der Register: lesen, schreiben oder beides |

# So sehen Register hier aus {#how-registers-look-here}

Die Chips werden über **Register** gesteuert: Adressen, die kein Speicher sind,
sondern Schalter. Jedes ist eine Konstante mit einem Namen, und Sie lesen es mit `read()` und
schreiben es mit `write()`:

```ignore
vic::BORDER.write(Color::Black);        // the same as POKE 53280,0 in BASIC
let color = vic::BACKGROUND0.read();
vic::SPRITE_ENABLE.write(vic::Sprites::S0 | vic::Sprites::S1);
```

- Der Compiler prüft die Werte: Ein Farbregister nimmt eine
  [`Color`](vic::Color), nicht irgendeine Zahl, und ein Sprite 8 gibt es nicht.
- Für alles, was mehrere Register braucht, gibt es Funktionen, etwa
  [`vic::set_sprite_pos`] und [`sid::start_note`]. Suchen Sie zuerst nach diesen.
- Es kostet nichts: `vic::BORDER.write(Color::Black)` wird zu den zwei
  Befehlen, die Sie auch in Assembler schreiben würden, `lda #0` und `sta $d020`.
- Alles lässt sich gefahrlos aufrufen, außer dem Speicherschalter
  ([`cpu::set_port`]): Er kann den Speicher wegnehmen, in dem Ihr Programm steht. Das
  Crate `c64-mem` erledigt das sicher.

Die kurzen Beispiele in dieser Dokumentation gehören in ein Programm, das so beginnt
wie das obige. Die Tests des SDK kompilieren sie alle; die vollständigen
Programme in `examples/` werden außerdem ausgeführt und ihre Bilder verglichen.

<!-- entry: c64_sys::cia en:f4fbd17379777050 -->
Die beiden CIAs: Timer, eine Uhr und die Leitungen zu Tastatur, Joysticks,
Laufwerk und Userport.

Beide Chips sind gleich; sie unterscheiden sich nur darin, woran sie angeschlossen sind:

- [`CIA1`] (`$DC00`): Tastatur und Joysticks. Sein Timer A erzeugt 60-mal pro Sekunde den
  Interrupt des KERNAL, der die Tastatur abfragt; wer diesen Timer anhält, hält die Tastatur an,
  wer ihn ändert, bringt die Uhr des KERNAL aus dem Takt.
- [`CIA2`] (`$DD00`): Laufwerk, Userport, und welchen Speicher der VIC sieht.

# Zeit messen {#measuring-time}

Ein **Timer** zählt Takte abwärts, etwa eine Million pro Sekunde. Die Timer von CIA 2 sind
frei:

```ignore
use c64::cia::{CIA2, ControlA};
CIA2.set_timer_a(0xFFFF);
CIA2.control_a().write(ControlA::START | ControlA::LOAD | ControlA::ONE_SHOT);
print!("Hello"); // what we want to measure (at most 65535 cycles)
let cycles = 0xFFFF - CIA2.timer_a();
println!("{cycles} cycles");
```

Um eine Funktion viele Male pro Sekunde aufzurufen, nehmen Sie die Timer des Crates
`c64-irq`. Zum Warten nehmen Sie [`wait_frames`](crate::vic::wait_frames).

# Die Uhr {#the-clock}

Jeder CIA hat eine **Uhr** für die Tageszeit, mit Stunden, Minuten, Sekunden und Zehnteln.
Sie kennt die echte Uhrzeit nicht: Sie stellen sie selbst ([`Cia::set_tod`]).

# Für Experten {#for-experts}

MOS 6526 (und 8521), je 16 Register. Die Interrupts von CIA 1 gehen an den IRQ des
Prozessors, die von CIA 2 an den NMI.

| Register | Funktionen | Was es enthält |
|---|---|---|
| `$x0`, `$x1` | [`Cia::pra`], [`Cia::prb`] | die Ports A und B: je 8 Leitungen |
| `$x2`, `$x3` | [`Cia::ddra`], [`Cia::ddrb`] | welche Leitungen Ausgänge sind |
| `$x4`, `$x5` | [`Cia::timer_a`], [`Cia::set_timer_a`] | Timer A, Low- und High-Byte |
| `$x6`, `$x7` | [`Cia::timer_b`], [`Cia::set_timer_b`] | Timer B, Low- und High-Byte |
| `$x8`–`$xB` | [`Cia::tod`], [`Cia::set_tod`], [`Cia::set_alarm`] | Uhrzeit: Zehntel, Sekunden, Minuten, Stunden |
| `$xC` | [`Cia::sdr`] | das Byte des seriellen Ports |
| `$xD` | [`Cia::interrupts`], [`Cia::enable_interrupts`], [`Cia::disable_interrupts`] | Interrupts |
| `$xE`, `$xF` | [`Cia::control_a`], [`Cia::control_b`] | die Schalter der Timer |

<!-- entry: c64_sys::cia::CIA1 en:fd6c1d8d76bd8ebd -->
CIA 1 bei `$DC00`: Tastatur und Joysticks. Seine Interrupts gehen an den IRQ des Prozessors.

- Port A, `$DC00`: die 8 Spalten der Tastatur (Ausgänge) und Joystick 2 in den Bits 0 bis 4:
  oben, unten, links, rechts, Feuer, jeweils 0, solange gedrückt. Die Bits 6 und 7 wählen den
  Control-Port, dessen Paddles der SID misst ([`POTX`](crate::sid::POTX)).
- Port B, `$DC01`: die 8 Zeilen der Tastatur (Eingänge) und Joystick 1 in den Bits 0 bis 4, auf
  die gleiche Weise. Bit 4 ist auch die Leitung des Lichtgriffels.
- Timer A: der Interrupt des KERNAL, 60-mal pro Sekunde, auf PAL und NTSC.

Das Crate `c64` liest sie für Sie: `joystick::port1()`, `joystick::port2()`, `keyboard`.

```ignore
use c64::cia::CIA1;
// Joystick 2 pulls a line of port A to 0 (joystick::port2() is easier).
let fire = CIA1.pra().read() & 0b0001_0000 == 0;
```

<!-- entry: c64_sys::cia::CIA2 en:9cf367778fb2939b -->
CIA 2 bei `$DD00`: der serielle Bus zu den Laufwerken, der Userport und die Bank des VIC.
Seine Interrupts gehen an den NMI des Prozessors.

- Port A, `$DD00`: Bits 0 und 1 die Bank des VIC, invertiert ([`vic::bank`](crate::vic::bank));
  Bit 2 die Leitung PA2 des Userports; Bits 3 bis 5 ATN, CLK und DATA des seriellen Busses,
  ausgehend; Bits 6 und 7 CLK und DATA, eingehend. Der KERNAL macht die Bits 0 bis 5 zu
  Ausgängen (`$DD02` = `$3F`).
- Port B, `$DD01`: die 8 Leitungen des Userports.
- Timer A und B: Der KERNAL nutzt sie nur für seine RS-232-Schnittstelle.

```ignore
use c64::cia::CIA2;
let vic_bank = 3 - (CIA2.pra().read() & 3); // what vic::bank() does
```

<!-- entry: c64_sys::cia::Cia en:ec7d380cabbde07c -->
Einer der beiden CIAs: Nehmen Sie [`CIA1`] oder [`CIA2`]. Seine Methoden benennen die 16
Register, so kann eine Funktion mit beiden Chips arbeiten.

```ignore
use c64::cia::{CIA1, CIA2, Cia};

// A function for both of them.
fn print_time(cia: Cia) {
    let t = cia.tod();
    println!("{}:{:02}:{:02}", t.hours, t.minutes, t.seconds);
}
print_time(CIA1);
print_time(CIA2);
```

<!-- entry: c64_sys::cia::Cia::base en:2cde5e41da0e8e57 -->
Die Basisadresse des CIA: `$DC00` oder `$DD00`. Seine 16 Register folgen darauf.

```ignore
use c64::cia::CIA2;
assert_eq!(CIA2.base(), 0xDD00);
```

<!-- entry: c64_sys::cia::Cia::control_a en:3265264a6f7450ea -->
Steuerregister A, `$DC0E` / `$DD0E`: startet und stoppt Timer A und wählt, was er
zählt. Die Bits sind [`ControlA`].

```ignore
use c64::cia::{CIA2, ControlA};
CIA2.control_a().write(ControlA::START | ControlA::ONE_SHOT);
```

<!-- entry: c64_sys::cia::Cia::control_b en:53514f33a01f154c -->
Steuerregister B, `$DC0F` / `$DD0F`: startet und stoppt Timer B, wählt, was er
zählt, und ob die Uhrzeit gestellt wird oder der Alarm. Die Bits sind [`ControlB`].

```ignore
use c64::cia::{CIA2, ControlB};
CIA2.control_b().write(ControlB::START | ControlB::COUNT_TIMER_A);
```

<!-- entry: c64_sys::cia::Cia::ddra en:11fa712e7b8f0fc5 -->
Die Richtung von Port A, `$DC02` / `$DD02`: Jedes 1-Bit macht diese Leitung von [`Cia::pra`]
zu einem Ausgang, jedes 0-Bit zu einem Eingang. Der KERNAL setzt das Register von CIA 1 auf
`$FF` und das von CIA 2 auf `$3F`.

```ignore
use c64::cia::CIA1;
assert_eq!(CIA1.ddra().read(), 0xFF);
```

<!-- entry: c64_sys::cia::Cia::ddrb en:c599331cf5b9f831 -->
Die Richtung von Port B, `$DC03` / `$DD03`: Jedes 1-Bit macht diese Leitung von [`Cia::prb`]
zu einem Ausgang. Bei CIA 1 ist es 0, während ein Programm läuft: lauter Eingänge, für die
Zeilen der Tastatur.

```ignore
use c64::cia::CIA2;
CIA2.ddrb().write(0xFF); // userport all outputs
```

<!-- entry: c64_sys::cia::Cia::disable_interrupts en:51efd99c3795886c -->
Diese Ereignisse unterbrechen das Programm nicht mehr; die anderen bleiben, wie sie sind.
Der Chip merkt sie sich trotzdem für [`Cia::interrupts`].

Die Funktion schreibt die Bits mit gelöschtem Bit 7 in das Interrupt-Kontrollregister
(`$DC0D` / `$DD0D`). Wer Timer A von CIA 1 abschaltet, hält den Interrupt des KERNAL an:
keine Tastatur und keine KERNAL-Uhr, bis er wieder eingeschaltet wird.

```ignore
use c64::cia::{CIA1, CiaInterrupts};
CIA1.disable_interrupts(CiaInterrupts::all()); // no KERNAL IRQ
```

<!-- entry: c64_sys::cia::Cia::enable_interrupts en:261ba1abf998fb3e -->
Lässt diese Ereignisse das Programm unterbrechen (CIA 1: IRQ, CIA 2: NMI); die
anderen bleiben, wie sie sind. Ein Interrupt ohne eine Funktion, die ihn behandelt,
kann das Programm anhalten: `c64-irq` richtet beides zusammen ein.

Die Funktion schreibt die Bits mit gesetztem Bit 7 in das Interrupt-Kontrollregister
(`$DC0D` / `$DD0D`). Den NMI von CIA 2 kann man nicht sperren, und er kommt nur bei einer
Änderung: Einer, den die Behandlungsroutine nicht mit [`Cia::interrupts`] quittiert,
blockiert alle späteren.

```ignore
use c64::cia::{CIA1, CiaInterrupts};
CIA1.enable_interrupts(CiaInterrupts::TIMER_A); // the KERNAL's jiffy IRQ
```

<!-- entry: c64_sys::cia::Cia::interrupts en:9315d69478ef7b5c -->
Was seit der letzten Frage passiert ist: Ein Timer hat 0 erreicht, die
Alarmzeit ist gekommen, ... **Die Frage löscht es**, also heben Sie die Antwort auf.

Die Funktion liest das Interrupt-Kontrollregister (`$DC0D` / `$DD0D`, siehe
[`CiaInterrupts`]). Das Lesen gibt auch die Interrupt-Leitung des Chips wieder frei. Die
Interrupt-Routine des KERNAL liest das Register von CIA 1 60-mal pro Sekunde: Solange sie
läuft, fragen Sie CIA 2.

```ignore
use c64::cia::{CIA2, CiaInterrupts};
if CIA2.interrupts().contains(CiaInterrupts::TIMER_A) {
    println!("The timer has reached 0.");
}
```

<!-- entry: c64_sys::cia::Cia::pra en:78628c3f6e380416 -->
Das Datenregister von Port A, `$DC00` / `$DD00`: 8 Leitungen; woran sie angeschlossen sind,
steht bei [`CIA1`] und [`CIA2`].

Schreiben setzt die Leitungen, die Ausgänge sind ([`Cia::ddra`]). Lesen liefert die
Leitungen, wie sie gerade sind, nicht das Geschriebene: Ein Eingang, den nichts herunterzieht,
liest sich als 1, eine gedrückte Taste oder ein Joystick zieht seine Leitung auf 0. Deshalb
lässt sich Port A von CIA 1 nicht sichern und wiederherstellen.

```ignore
use c64::cia::CIA1;
CIA1.pra().write(0x00); // select all keyboard columns
```

<!-- entry: c64_sys::cia::Cia::prb en:1a83693ae1fb6183 -->
Das Datenregister von Port B, `$DC01` / `$DD01`: 8 Leitungen, wie bei [`Cia::pra`]. Bei
CIA 1 die Zeilen der Tastatur und Joystick 1, bei CIA 2 der Userport.

```ignore
use c64::cia::CIA1;
let rows = CIA1.prb().read(); // $FF: no key in the selected columns
```

<!-- entry: c64_sys::cia::Cia::sdr en:b9272b5d464955e1 -->
Das Datenregister des seriellen Ports, `$DC0C` / `$DD0C`: das Byte zum Senden oder das
empfangene Byte, 8 Bits nacheinander auf der Leitung SP des Userports.

Zum Senden setzen Sie [`ControlA::SERIAL_OUT`], während Timer A läuft: Er gibt das Tempo
vor. Dann sendet jedes Schreiben ein Byte, und [`CiaInterrupts::SERIAL`] meldet, wann es
hinaus ist.

```ignore
use c64::cia::CIA2;
CIA2.sdr().write(0x5A); // starts sending when SERIAL_OUT and timer A run
```

<!-- entry: c64_sys::cia::Cia::set_alarm en:369ce521f33fcab2 -->
Stellt den Alarm: Wenn die Uhr diese Zeit erreicht, meldet [`Cia::interrupts`]
[`CiaInterrupts::TOD_ALARM`].

Die Funktion setzt [`ControlB::ALARM`], schreibt die Zeit in dieselben Register wie
[`Cia::set_tod`] und löscht `ALARM` wieder. Die Uhr läuft unverändert weiter. Der Alarm
lässt sich nicht zurücklesen.

```ignore
use c64::cia::{CIA1, Tod};
CIA1.set_alarm(Tod { hours: 9, pm: false, minutes: 31, seconds: 0, tenths: 0 });
```

<!-- entry: c64_sys::cia::Cia::set_timer_a en:f1d14812c177c7b2 -->
Setzt die Zahl, von der Timer A an abwärts zählt und mit der er jedes Mal neu beginnt, wenn
er 0 erreicht hat. Ein stehender Timer übernimmt sie sofort, ein laufender bei seinem
nächsten Neubeginn, oder sofort mit [`ControlA::LOAD`].

Die Funktion schreibt das Low-Byte, dann das High-Byte (`$DC04`/`$DC05`, `$DD04`/`$DD05`).
Mit N erreicht der Timer alle N + 1 Takte die 0. Die Startzahl lässt sich nicht zurücklesen:
[`Cia::timer_a`] liefert den Zählerstand.

```ignore
use c64::cia::CIA2;
CIA2.set_timer_a(19655); // one frame on PAL: 19656 cycles, one is for starting again
```

<!-- entry: c64_sys::cia::Cia::set_timer_b en:000ee9987435b0bd -->
Setzt die Zahl, von der Timer B an abwärts zählt (`$DC06`/`$DC07`, `$DD06`/`$DD07`), wie
[`Cia::set_timer_a`].

```ignore
use c64::cia::CIA2;
CIA2.set_timer_b(10);
```

<!-- entry: c64_sys::cia::Cia::set_tod en:793967fd2c8853c6 -->
Stellt die Uhrzeit und startet die Uhr.

Die Uhr zählt die Wellen der Netzspannung. Setzen Sie [`ControlA::TOD_50HZ`], wo diese
50 Hz hat (Europa), sonst geht die Uhr falsch. Eine Eigenheit des Chips: 12 als Stunde zu
schreiben vertauscht Vormittag und Nachmittag; nehmen Sie 1 bis 11, oder rechnen Sie damit.

Die Funktion löscht [`ControlB::ALARM`] und schreibt dann Stunden, Minuten, Sekunden und
Zehntel. Vom Schreiben der Stunden bis zu dem der Zehntel steht die Uhr still, danach läuft sie.

```ignore
use c64::cia::{CIA1, Tod};
CIA1.set_tod(Tod { hours: 9, pm: false, minutes: 30, seconds: 0, tenths: 0 });
```

<!-- entry: c64_sys::cia::Cia::timer_a en:79717a0610d22cad -->
Der Zählerstand von Timer A in diesem Moment (`$DC04`/`$DC05`, `$DD04`/`$DD05`). Er zählt
abwärts, einmal pro Takt (oder wie [`ControlA`] es bestimmt), von der Zahl aus
[`Cia::set_timer_a`] bis 0, und beginnt dann wieder bei dieser Zahl. Er zeigt nie 0: Mit N
gestartet, zeigt er zwei Takte lang N und ist alle N + 1 Takte wieder am Anfang.

(Die 16 Bits stehen in zwei Registern. Die Funktion liest das High-Byte, das Low-Byte und
noch einmal das High-Byte, und das Low-Byte ein weiteres Mal, falls sich das High-Byte
geändert hat. So kann eine Änderung dazwischen keine Zahl liefern, die um 256 danebenliegt.)

```ignore
use c64::cia::CIA2;
let t = CIA2.timer_a();
```

<!-- entry: c64_sys::cia::Cia::timer_b en:eacfcef73af495c8 -->
Der Zählerstand von Timer B in diesem Moment (`$DC06`/`$DC07`, `$DD06`/`$DD07`), wie bei
[`Cia::timer_a`]. Timer B kann auch die Unterläufe von Timer A zählen
([`ControlB::COUNT_TIMER_A`]).

```ignore
use c64::cia::CIA2;
let t = CIA2.timer_b();
```

<!-- entry: c64_sys::cia::Cia::tod en:a5a3d08a92c27232 -->
Die Uhrzeit. (Alle vier Werte stammen aus demselben Moment.)

Die Funktion liest die Stunden (`$xB`), Minuten, Sekunden und Zehntel (`$x8`). Das Lesen der
Stunden hält die anderen drei fest, bis die Zehntel gelesen sind; die Uhr selbst läuft
währenddessen weiter. Die Register zählen in Dezimalziffern (BCD); die Funktion macht daraus
Zahlen.

```ignore
use c64::cia::CIA1;
let now = CIA1.tod();
```

<!-- entry: c64_sys::cia::CiaInterrupts en:3653c3e7226911b9 -->
Das Interrupt-Kontrollregister (ICR, Register $0D): was passiert ist und was das Programm
unterbrechen darf.

- Gelesen ([`Cia::interrupts`]): Bits 0 bis 4 für jedes Ereignis seit dem letzten Lesen,
  Bit 7, wenn eines davon unterbrechen darf. **Lesen löscht es.**
- Geschrieben ([`Cia::enable_interrupts`], [`Cia::disable_interrupts`]): Die 1-Bits werden
  eingeschaltet, wenn Bit 7 gesetzt ist, und ausgeschaltet, wenn es gelöscht ist.

```ignore
use c64::cia::{CIA2, CiaInterrupts};
// Asking clears the answer: ask once, then look for everything.
let what = CIA2.interrupts();
if what.intersects(CiaInterrupts::TIMER_A | CiaInterrupts::TIMER_B) {
    println!("A timer has reached 0");
}
if what.contains(CiaInterrupts::TOD_ALARM) {
    println!("Time to get up!");
}
if what.contains(CiaInterrupts::SERIAL) {
    println!("A byte has been sent or received (sdr)");
}
if what.contains(CiaInterrupts::FLAG) {
    println!("A signal on the userport's FLAG2 line");
}
if what.contains(CiaInterrupts::IRQ) {
    println!("One of them was allowed to interrupt (enable_interrupts)");
}
```

<!-- entry: c64_sys::cia::CiaInterrupts::FLAG en:169eaa3755e3ffac -->
Bit 4: Der FLAG-Pin ist auf Low gegangen (CIA 1: Lesen von der Datasette / SRQ des seriellen
Busses; CIA 2: FLAG2 des Userports).

<!-- entry: c64_sys::cia::CiaInterrupts::IRQ en:a2a9774026599693 -->
Bit 7, gelesen: Eines der Ereignisse, die unterbrechen dürfen, ist eingetreten, und der Chip
hält seine Interrupt-Leitung auf Low, bis das Register gelesen wird.

<!-- entry: c64_sys::cia::CiaInterrupts::SERIAL en:d90c925e9ded43f8 -->
Bit 3: Der serielle Port hat ein ganzes Byte gesendet oder empfangen ([`Cia::sdr`]).

<!-- entry: c64_sys::cia::CiaInterrupts::TIMER_A en:caee99908b4fb8db -->
Bit 0: Timer A hat über 0 hinaus abwärts gezählt („Unterlauf“).

<!-- entry: c64_sys::cia::CiaInterrupts::TIMER_B en:7813924fef5672f0 -->
Bit 1: Timer B hat über 0 hinaus abwärts gezählt.

<!-- entry: c64_sys::cia::CiaInterrupts::TOD_ALARM en:dfe3a0d205f04a0b -->
Bit 2: Die Uhrzeit hat den Alarm erreicht ([`Cia::set_alarm`]).

<!-- entry: c64_sys::cia::CiaInterrupts::all en:93416441e9f2d1a8 -->
Ein Flags-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::cia::CiaInterrupts::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der Rückgabewert enthält genau die Bits, die in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cia::CiaInterrupts::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`, mit beschnittenem Ergebnis.

<!-- entry: c64_sys::cia::CiaInterrupts::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::cia::CiaInterrupts::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `difference` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cia::CiaInterrupts::empty en:e2ca8a983041a578 -->
Ein Flags-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::cia::CiaInterrupts::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::cia::CiaInterrupts::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::cia::CiaInterrupts::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::cia::CiaInterrupts::from_name en:a94b2a62ef5c519c -->
Ein Flags-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem benannten Flag
gehört.

<!-- entry: c64_sys::cia::CiaInterrupts::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::CiaInterrupts::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::CiaInterrupts::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::cia::CiaInterrupts::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cia::CiaInterrupts::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::cia::CiaInterrupts::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flags-Werte nacheinander.

Jeder gelieferte Flags-Wert entspricht einem definierten, benannten Flag. Alle unbekannten
Bits werden zusammen als letzter Flags-Wert geliefert.

<!-- entry: c64_sys::cia::CiaInterrupts::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flags-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur die Bits enthaltener benannter
Flags. Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, werden nicht
geliefert.

<!-- entry: c64_sys::cia::CiaInterrupts::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `remove` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cia::CiaInterrupts::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::cia::CiaInterrupts::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::CiaInterrupts::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::CiaInterrupts::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlA en:c255df804876d8cd -->
Steuerregister A (Register $0E): die Schalter von Timer A. Lesen liefert sie, wie sie
stehen; `LOAD` liest sich immer als 0.

```ignore
use c64::cia::{CIA2, ControlA};
let a = CIA2.control_a();
CIA2.set_timer_a(9_999);
a.write(ControlA::LOAD | ControlA::START); // 10,000 cycles, again and again
a.write(ControlA::LOAD | ControlA::START | ControlA::ONE_SHOT); // only once
a.write(ControlA::empty()); // stop

// The timer shows itself on line PB6 of the userport: a square wave.
a.write(ControlA::LOAD | ControlA::START | ControlA::PB6_ON | ControlA::TOGGLE);
// It counts signals from outside, on the line CNT2, instead of clock cycles.
a.write(ControlA::LOAD | ControlA::START | ControlA::COUNT_CNT);
// It sets the pace for sending bytes (sdr).
a.write(ControlA::LOAD | ControlA::START | ControlA::SERIAL_OUT);
// The time of day is right in countries with 50 Hz mains.
a.modify(|c| c | ControlA::TOD_50HZ);
```

<!-- entry: c64_sys::cia::ControlA::COUNT_CNT en:8605eb7b37030450 -->
Bit 5: Flanken am CNT-Pin zählen (gelöscht: Takte zählen).

<!-- entry: c64_sys::cia::ControlA::LOAD en:0a691bc9c76e27eb -->
Bit 4, beim Schreiben: den Startwert ([`Cia::set_timer_a`]) sofort in den Timer laden
(ein Impuls, liest sich als 0).

<!-- entry: c64_sys::cia::ControlA::ONE_SHOT en:6a2b4b961029987e -->
Bit 3: nach einem Unterlauf anhalten (gelöscht: wieder beim gespeicherten Startwert beginnen
und weiterlaufen).

<!-- entry: c64_sys::cia::ControlA::PB6_ON en:d6cf90099b2eefe6 -->
Bit 1: Die Unterläufe von Timer A erscheinen an Port B, Bit 6.

<!-- entry: c64_sys::cia::ControlA::SERIAL_OUT en:f06b6f2c476020d3 -->
Bit 6: Der serielle Port sendet (gelöscht: er empfängt).

<!-- entry: c64_sys::cia::ControlA::START en:2fc0db25a2b132ca -->
Bit 0: Timer A läuft. Mit `ONE_SHOT` löscht der Timer dieses Bit, wenn er 0 erreicht.

<!-- entry: c64_sys::cia::ControlA::TOD_50HZ en:52aef040be91a199 -->
Bit 7: Der Takteingang der Uhr hat 50 Hz (gelöscht: 60 Hz).

<!-- entry: c64_sys::cia::ControlA::TOGGLE en:534f0847fb0edefc -->
Bit 2: PB6 wechselt bei jedem Unterlauf (gelöscht: ein Impuls von einem Takt).

<!-- entry: c64_sys::cia::ControlA::all en:93416441e9f2d1a8 -->
Ein Flags-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::cia::ControlA::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der Rückgabewert enthält genau die Bits, die in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cia::ControlA::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`, mit beschnittenem Ergebnis.

<!-- entry: c64_sys::cia::ControlA::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::cia::ControlA::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `difference` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cia::ControlA::empty en:e2ca8a983041a578 -->
Ein Flags-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::cia::ControlA::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::cia::ControlA::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::cia::ControlA::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::cia::ControlA::from_name en:a94b2a62ef5c519c -->
Ein Flags-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem benannten Flag
gehört.

<!-- entry: c64_sys::cia::ControlA::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlA::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlA::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::cia::ControlA::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cia::ControlA::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::cia::ControlA::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flags-Werte nacheinander.

Jeder gelieferte Flags-Wert entspricht einem definierten, benannten Flag. Alle unbekannten
Bits werden zusammen als letzter Flags-Wert geliefert.

<!-- entry: c64_sys::cia::ControlA::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flags-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur die Bits enthaltener benannter
Flags. Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, werden nicht
geliefert.

<!-- entry: c64_sys::cia::ControlA::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `remove` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cia::ControlA::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::cia::ControlA::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlA::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlA::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlB en:b68eafffbea4e9a7 -->
Steuerregister B (Register $0F): die Schalter von Timer B, und ob die Uhrzeit-Register die
Uhr stellen oder den Alarm. Lesen liefert sie, wie sie stehen; `LOAD` liest sich immer als 0.

```ignore
use c64::cia::{CIA2, ControlA, ControlB};
let b = CIA2.control_b();
// Both timers as one with 32 bits: B counts how often A has reached 0.
CIA2.set_timer_a(0xFFFF);
CIA2.set_timer_b(0xFFFF);
b.write(ControlB::LOAD | ControlB::START | ControlB::COUNT_TIMER_A);
CIA2.control_a().write(ControlA::LOAD | ControlA::START);

b.write(ControlB::LOAD | ControlB::START | ControlB::ONE_SHOT); // alone, and only once
b.write(ControlB::LOAD | ControlB::START | ControlB::PB7_ON | ControlB::TOGGLE); // a square wave on PB7
b.write(ControlB::LOAD | ControlB::START | ControlB::COUNT_CNT); // signals on CNT2
b.write(ControlB::ALARM); // set_alarm does this: the time written next is the alarm
b.write(ControlB::empty()); // stop
```

<!-- entry: c64_sys::cia::ControlB::ALARM en:63cad76b2fb2b16e -->
Bit 7: Schreiben in die Uhrzeit-Register stellt den Alarm (gelöscht: die Uhr).

<!-- entry: c64_sys::cia::ControlB::COUNT_CNT en:84e3df0a86208529 -->
Bit 5: Flanken am CNT-Pin zählen (mit `COUNT_TIMER_A`: die Unterläufe von Timer A, solange
CNT auf High ist). Keins von beiden: Takte.

<!-- entry: c64_sys::cia::ControlB::COUNT_TIMER_A en:558de05f111a2c94 -->
Bit 6: die Unterläufe von Timer A zählen.

<!-- entry: c64_sys::cia::ControlB::LOAD en:6ff90823ec320160 -->
Bit 4, beim Schreiben: den Startwert ([`Cia::set_timer_b`]) sofort in den Timer laden
(ein Impuls, liest sich als 0).

<!-- entry: c64_sys::cia::ControlB::ONE_SHOT en:cd57c39d1bf8612b -->
Bit 3: nach einem Unterlauf anhalten.

<!-- entry: c64_sys::cia::ControlB::PB7_ON en:d37604f7ecb63b80 -->
Bit 1: Die Unterläufe von Timer B erscheinen an Port B, Bit 7.

<!-- entry: c64_sys::cia::ControlB::START en:b7ccba99260db7e5 -->
Bit 0: Timer B läuft. Mit `ONE_SHOT` löscht der Timer dieses Bit, wenn er 0 erreicht.

<!-- entry: c64_sys::cia::ControlB::TOGGLE en:a8f4c675309c325d -->
Bit 2: PB7 wechselt bei jedem Unterlauf (gelöscht: ein Impuls von einem Takt).

<!-- entry: c64_sys::cia::ControlB::all en:93416441e9f2d1a8 -->
Ein Flags-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::cia::ControlB::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der Rückgabewert enthält genau die Bits, die in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cia::ControlB::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`, mit beschnittenem Ergebnis.

<!-- entry: c64_sys::cia::ControlB::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::cia::ControlB::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `difference` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cia::ControlB::empty en:e2ca8a983041a578 -->
Ein Flags-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::cia::ControlB::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::cia::ControlB::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::cia::ControlB::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::cia::ControlB::from_name en:a94b2a62ef5c519c -->
Ein Flags-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem benannten Flag
gehört.

<!-- entry: c64_sys::cia::ControlB::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlB::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlB::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::cia::ControlB::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cia::ControlB::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::cia::ControlB::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flags-Werte nacheinander.

Jeder gelieferte Flags-Wert entspricht einem definierten, benannten Flag. Alle unbekannten
Bits werden zusammen als letzter Flags-Wert geliefert.

<!-- entry: c64_sys::cia::ControlB::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flags-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur die Bits enthaltener benannter
Flags. Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, werden nicht
geliefert.

<!-- entry: c64_sys::cia::ControlB::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `remove` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cia::ControlB::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::cia::ControlB::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlB::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::ControlB::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cia::Tod en:52d752489a44281b -->
Eine Uhrzeit, so wie die Uhr des CIA sie zählt: 12 Stunden und ein Flag für den Nachmittag.
[`Cia::tod`] liest sie, [`Cia::set_tod`] und [`Cia::set_alarm`] schreiben sie; diese prüfen
die Zahlen nicht, und Zahlen außerhalb der Bereiche ergeben eine falsche Uhrzeit.

```ignore
use c64::cia::{CIA1, Tod};
CIA1.set_tod(Tod { hours: 8, pm: true, minutes: 15, seconds: 0, tenths: 0 }); // a quarter past eight
let t = CIA1.tod();
println!("{}:{:02}:{:02}.{} {}", t.hours, t.minutes, t.seconds, t.tenths, if t.pm { "pm" } else { "am" });
```

<!-- entry: c64_sys::cia::Tod::hours en:71817f63dd73af58 -->
Die Stunde, 1 bis 12; [`pm`](Tod::pm) sagt, welche Hälfte des Tages.

<!-- entry: c64_sys::cia::Tod::minutes en:87c33f08dff1520e -->
0 bis 59.

<!-- entry: c64_sys::cia::Tod::pm en:aae46b136ce3e5eb -->
Die Nachmittagshälfte des Tages (PM): Bit 7 des Stundenregisters.

<!-- entry: c64_sys::cia::Tod::seconds en:87c33f08dff1520e -->
0 bis 59.

<!-- entry: c64_sys::cia::Tod::tenths en:5f056e5979340fed -->
0 bis 9.

<!-- entry: c64_sys::color_ram en:9ecb5e087029bbfa -->
Das Farb-RAM: die Farbe jedes Zeichens auf dem Bildschirm.

Der Bildschirmspeicher sagt, *welches* Zeichen wo steht, das Farb-RAM sagt, in *welcher
Farbe*. Die 40 × 25 **Zellen** zählen von der linken oberen Ecke an, Zeile für Zeile: Die
Zelle in Spalte `x` und Zeile `y` hat die Nummer `y * 40 + x`.

```ignore
color_ram::fill(Color::White);
color_ram::write(3 * 40 + 10, Color::Red); // row 3, column 10
```

`println!` und `screen::set_text_color` aus dem Crate `c64` setzen die Farben von
selbst.

1.024 Zellen zu je 4 Bits bei `$D800`–`$DBFF`, immer da, ganz gleich, welche Bank der VIC
gerade sieht; nur sichtbar, solange die Chips es sind (siehe `c64-mem`). Die oberen 4 Bits
eines daraus gelesenen Bytes sind kein Speicher: Dort steht, was gerade auf dem Bus liegt.
[`read`] lässt sie weg.

In den Multicolor-Modi enthält eine Zelle mehr: siehe [`Mode`](crate::vic::Mode).

<!-- entry: c64_sys::color_ram::BASE en:dd8f484e33ed18d0 -->
Die erste Adresse des Farb-RAMs, `$D800`: Zelle 0, die linke obere Ecke.

```ignore
// The colours of rows 1 to 24 move up by one row.
mem::copy(color_ram::BASE + 40, color_ram::BASE, 24 * 40);
```

<!-- entry: c64_sys::color_ram::CELLS en:9ed4825fda6bcd3a -->
Die Anzahl der Zellen auf dem Bildschirm (40 × 25): 1.000. Das Farb-RAM hat 1.024; die
letzten 24 werden nicht angezeigt.

```ignore
for cell in 0..color_ram::CELLS {
    color_ram::write(cell, Color::from_nibble(cell as u8)); // a colourful mess
}
```

<!-- entry: c64_sys::color_ram::fill en:cc41a99032fe5601 -->
Setzt die Farbe aller 1.000 Zellen: Der ganze Text wechselt die Farbe.

Die Funktion schreibt 1.000 Bytes mit dem `memset` des SDK (`asm/memset.s`: 9 Takte pro Byte
in ganzen Speicherseiten, 11 im Rest), etwas über 9.000 Takte: fast ein halbes PAL-Bild.
Rufen Sie sie nach `vic::wait_frames(1)` auf, dann ist der Strahl noch im Rahmen, wenn die
ersten Zeilen fertig sind.

```ignore
color_ram::fill(Color::LightBlue);
```

<!-- entry: c64_sys::color_ram::read en:e185a31d594e6768 -->
Die Farbe der Zelle `offset` (0 bis 1.023; bei größeren Zahlen zählen nur die unteren 10
Bits). Ein Lesezugriff auf `$D800 + offset`; die 4 Bits, die kein Speicher sind, fallen weg.

```ignore
let c = color_ram::read(0); // the colour of the top left character
```

<!-- entry: c64_sys::color_ram::write en:957efa3b64d57fbf -->
Setzt die Farbe der Zelle `offset` (0 bis 1.023; bei größeren Zahlen zählen nur die unteren
10 Bits). Ein Schreibzugriff auf `$D800 + offset`; das Zeichen dort hat die neue Farbe, sobald
der Strahl es das nächste Mal zeichnet.

```ignore
color_ram::write(12 * 40 + 20, Color::Yellow); // the middle of the screen
```

<!-- entry: c64_sys::cpu en:cc89b90f1b5a3376 -->
Der Prozessor (ein 6510, also ein 6502 mit einem kleinen zusätzlichen Port): sein Takt und
der Schalter für den Speicher, den er sieht.

Der C64 hat 64 KB RAM, aber auch ROM (BASIC, den KERNAL, den Zeichensatz) und die Register
der Chips, und der 6510 kann nur 64 KB adressieren. Deshalb gibt es manche Adressen doppelt,
und die Adresse `$01` entscheidet, welche davon der Prozessor sieht. Schaltet man die falsche
weg, stürzt das Programm ab; deshalb ist das Schreiben hier `unsafe`. **Das Crate `c64-mem`
erledigt es sicher**; dieses Modul ist das, worauf es aufbaut.

Richtungsregister bei `$00`, Daten bei `$01`. Die Bits 0 bis 2 entscheiden über
$A000–$BFFF, $D000–$DFFF und $E000–$FFFF ([`CpuPort`] hat die Tabelle). Dem VIC ist das
gleich: Er sieht dort immer RAM, außer dem Zeichensatz-ROM in zwei seiner Bänke.

<!-- entry: c64_sys::cpu::CpuPort en:3a80a0cabe4041d5 -->
Die Bits von `$01`. Die Bits 0 bis 2 wählen, was der Prozessor an drei Stellen sieht
(ohne Modul):

| Bits 2 bis 0 | `$01` | $A000–$BFFF | $D000–$DFFF | $E000–$FFFF |
|---|---|---|---|---|
| `111` | $37, nach dem Einschalten | BASIC-ROM | I/O | KERNAL-ROM |
| `110` | $36, ein Programm dieses SDK bei seinem Start | RAM | I/O | KERNAL-ROM |
| `101` | $35 | RAM | I/O | RAM |
| `100` | $34 | RAM | RAM | RAM |
| `011` | $33 | BASIC-ROM | Zeichensatz-ROM | KERNAL-ROM |
| `010` | $32 | RAM | Zeichensatz-ROM | KERNAL-ROM |
| `001` | $31 | RAM | Zeichensatz-ROM | RAM |
| `000` | $30 | RAM | RAM | RAM |

Schreiben erreicht immer das RAM unter einem ROM. `Config` im Crate `c64-mem` gibt diesen
Konfigurationen Namen und schaltet sicher zwischen ihnen um.

```ignore
use c64::sys::cpu::{self, CpuPort};
let now = cpu::port();
if now.contains(CpuPort::LORAM | CpuPort::HIRAM) {
    println!("BASIC is there");
}
if now.contains(CpuPort::HIRAM) {
    println!("the KERNAL is there");
}
if now.contains(CpuPort::CHAREN) {
    println!("the chips are there");
}

// The tape recorder is connected here, too.
if !now.contains(CpuPort::CASSETTE_SENSE) {
    println!("Somebody has pressed PLAY");
}
let motor_is_on = !now.contains(CpuPort::CASSETTE_MOTOR_OFF);
let written_signal = now.contains(CpuPort::CASSETTE_OUT);
```

<!-- entry: c64_sys::cpu::CpuPort::CASSETTE_MOTOR_OFF en:5b37ea205e95962d -->
Bit 5: gesetzt, ist der Motor der Datasette aus; gelöscht, läuft er.

<!-- entry: c64_sys::cpu::CpuPort::CASSETTE_OUT en:6ebc50b95c764067 -->
Bit 3: die Schreibleitung der Datasette.

<!-- entry: c64_sys::cpu::CpuPort::CASSETTE_SENSE en:9bd847a0e6a94e08 -->
Bit 4, ein Eingang: gelöscht, solange eine Taste der Datasette gedrückt ist.

<!-- entry: c64_sys::cpu::CpuPort::CHAREN en:d4806561f86f5f62 -->
Bit 2: I/O bei $D000 (gelöscht: das Zeichensatz-ROM). Nur wenn LORAM oder HIRAM gesetzt ist;
sind beide gelöscht, sieht der Prozessor dort so oder so RAM.

<!-- entry: c64_sys::cpu::CpuPort::HIRAM en:ed72893c9aa1d98f -->
Bit 1: KERNAL-ROM bei $E000 (und BASIC-ROM bei $A000, zusammen mit LORAM).

<!-- entry: c64_sys::cpu::CpuPort::LORAM en:51f0b89a8a9a3374 -->
Bit 0: BASIC-ROM bei $A000 (zusammen mit HIRAM).

<!-- entry: c64_sys::cpu::CpuPort::all en:93416441e9f2d1a8 -->
Ein Flags-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::cpu::CpuPort::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der Rückgabewert enthält genau die Bits, die in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cpu::CpuPort::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`, mit beschnittenem Ergebnis.

<!-- entry: c64_sys::cpu::CpuPort::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::cpu::CpuPort::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `difference` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cpu::CpuPort::empty en:e2ca8a983041a578 -->
Ein Flags-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::cpu::CpuPort::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::cpu::CpuPort::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::cpu::CpuPort::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::cpu::CpuPort::from_name en:a94b2a62ef5c519c -->
Ein Flags-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem benannten Flag
gehört.

<!-- entry: c64_sys::cpu::CpuPort::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cpu::CpuPort::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cpu::CpuPort::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::cpu::CpuPort::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::cpu::CpuPort::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::cpu::CpuPort::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flags-Werte nacheinander.

Jeder gelieferte Flags-Wert entspricht einem definierten, benannten Flag. Alle unbekannten
Bits werden zusammen als letzter Flags-Wert geliefert.

<!-- entry: c64_sys::cpu::CpuPort::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flags-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur die Bits enthaltener benannter
Flags. Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, werden nicht
geliefert.

<!-- entry: c64_sys::cpu::CpuPort::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `remove` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::cpu::CpuPort::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::cpu::CpuPort::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cpu::CpuPort::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cpu::CpuPort::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::cpu::NTSC_HZ en:475410db32c0eacd -->
Takte pro Sekunde eines NTSC-C64 (Amerika): 1.022.727, etwa 4 % mehr als PAL. Ein Bild
dauert 263 Zeilen zu 65 Takten, 17.095 Takte: 59,83 Bilder pro Sekunde.

```ignore
// The same tone for both kinds of C64.
const A_PAL: u16 = sid::frequency(440, PAL_HZ);
const A_NTSC: u16 = sid::frequency(440, NTSC_HZ);
```

<!-- entry: c64_sys::cpu::PAL_HZ en:d6ce7304ef977944 -->
Takte pro Sekunde eines PAL-C64 (Europa): 985.248. Ein Bild dauert 312 Zeilen zu
63 Takten, 19.656 Takte: 50,12 Bilder pro Sekunde.

```ignore
irq::Timer::B1.start(PAL_HZ / 100, true); // 100 times per second
const A: u16 = sid::frequency(440, PAL_HZ);
```

<!-- entry: c64_sys::cpu::ddr en:42efa0f1a5eaefd7 -->
Liest das Richtungsregister des Ports, `$00`: Jedes 1-Bit macht dieses Bit von `$01` zu
einem Ausgang. Der KERNAL setzt `$2F`: Die Bits 0 bis 3 und 5 sind Ausgänge, Bit 4 (die
Tasten der Datasette) ist ein Eingang.

```ignore
assert_eq!(c64::sys::cpu::ddr(), 0x2F);
```

<!-- entry: c64_sys::cpu::port en:d678f2fc3e3cf038 -->
Liest `$01`: was der Prozessor jetzt sieht ([`CpuPort`]). Ein Programm dieses SDK beginnt
mit `$36`: RAM bei $A000–$BFFF, I/O, KERNAL.

```ignore
use c64::sys::cpu::{self, CpuPort};
let kernal_is_there = cpu::port().contains(CpuPort::HIRAM);
```

<!-- entry: c64_sys::cpu::set_ddr en:b7e82a337baa2098 -->
Schreibt `$00`, das Richtungsregister des Ports (siehe [`ddr`]). Programme müssen das nicht
tun: Das `$2F` des KERNAL passt für [`set_port`].

# Sicherheit {#safety}
Wie bei [`set_port`]: Ein Bit 0 bis 2, das auf Eingang geschaltet wird, liest sich als 1
(Pull-up), und das kann die Speicherkonfiguration ändern.

```ignore
unsafe { c64::sys::cpu::set_ddr(0x2F) };
```

<!-- entry: c64_sys::cpu::set_port en:f159c20c06d09b7b -->
Schreibt `$01`: Ab dem nächsten Befehl sieht der Prozessor den Speicher so, wie es die
Tabelle bei [`CpuPort`] zeigt. Ein einziger Schreibbefehl; nichts wird geprüft. `mem::with`
im Crate `c64-mem` schaltet für die Dauer einer Funktion um und danach zurück.

# Sicherheit {#safety}
Der laufende Code, seine Daten, der Stack und jede Interrupt-Routine, die laufen kann,
müssen in der neuen Konfiguration sichtbar bleiben (z. B. darf der KERNAL nicht
weggeschaltet sein, solange seine IRQ-Routine laufen kann).

```ignore
use c64::sys::cpu::{self, CpuPort};
// BASIC ROM off: RAM at $A000-$BFFF.
unsafe { cpu::set_port(CpuPort::HIRAM | CpuPort::CHAREN | CpuPort::CASSETTE_MOTOR_OFF) };
```

<!-- entry: c64_sys::map en:0b12fd63cff7906b -->
Die Speicherbelegung des C64: was bei welcher Adresse liegt, wenn der C64 startet.

| Adresse | Was dort liegt |
|---|---|
| `$0000`–`$00FF` | Zeropage: Speicher mit kürzeren, schnelleren Befehlen |
| `$0100`–`$01FF` | der Stack des Prozessors |
| `$0200`–`$03FF` | Variablen von BASIC und KERNAL |
| `$0400`–`$07FF` | der Bildschirm (1.000 Bytes) und die Sprite-Zeiger |
| `$0801`–`$CFFF` | Ihr Programm, seine Variablen und freier Speicher |
| `$D000`–`$DFFF` | die Chips: VIC, SID, Farb-RAM, CIAs |
| `$E000`–`$FFFF` | der KERNAL, das eingebaute Betriebssystem des C64 |

(BASIC liegt bei `$A000`–`$BFFF`, solange der C64 auf Befehle wartet; ein Programm, das mit
diesem SDK gebaut ist, schaltet es ab und hat diesen Speicher für sich.)

Die Konstanten sind einfache Adressen (`u16`), für `mem::ram_read`, `mem::fill` und Ihre
eigenen Zeiger. Wo ROM oder die Chips über dem RAM liegen, entscheidet `$01`, was der
Prozessor sieht ([`cpu::CpuPort`](crate::cpu::CpuPort)).

Quellen: *Mapping the Commodore 64* (c64ref `c64mem`), die Listings von KERNAL und BASIC in
`c64-rom-src/`.

<!-- entry: c64_sys::map::BASIC_ROM en:d1aeb545ca814a17 -->
BASIC-ROM, `$A000`–`$BFFF`, 8 KB (mit RAM darunter). Ein Programm dieses SDK startet mit
abgeschaltetem BASIC-ROM: Dort ist dann RAM.

```ignore
use c64::sys::map;
// BASIC is switched off: the memory below it belongs to your program.
if mem::program_end() <= map::BASIC_ROM {
    println!("8 KB free from $A000 on");
}
```

<!-- entry: c64_sys::map::BASIC_START en:5991d29d223950d0 -->
Beginn der BASIC-Programme, `$0801` (und einer mit c64-rs gebauten `.prg`-Datei, nach ihrer
BASIC-Zeile mit `SYS`).

```ignore
use c64::sys::map;
println!("This program has {} bytes", mem::program_end() - map::BASIC_START);
```

<!-- entry: c64_sys::map::CASSETTE_BUFFER en:e1754aa7dbad5f99 -->
Kassettenpuffer, `$033C`–`$03FB`: 192 Bytes, frei, solange keine Kassette benutzt wird.

```ignore
use c64::sys::map;
// Room for three sprites: $0340, $0380, $03C0 (multiples of 64; the third ends at $03FE, in unused bytes).
static BALL: [u8; 63] = [0xFF; 63];
VideoLayout::START.load_sprite(Sprite::S0, map::CASSETTE_BUFFER + 4, &BALL);
```

<!-- entry: c64_sys::map::CHAR_ROM en:9a5b11cad32a1360 -->
Das Zeichensatz-ROM, `$D000`–`$DFFF`: die Formen der beiden eingebauten Zeichensätze,
8 Bytes pro Zeichen. Der Prozessor sieht es hier, wenn Bit 2 von `$01` gelöscht ist; der VIC
sieht es bei `$1000` der Bänke 0 und 2.

```ignore
use c64::sys::map;
// The shape of the character with screen code 1: 8 rows of dots.
let shape: [u8; 8] = mem::with(mem::Config::Char, || {
    // SAFETY: the character ROM is visible now.
    unsafe { core::ptr::read_volatile((map::CHAR_ROM + 8) as *const [u8; 8]) }
});
```

<!-- entry: c64_sys::map::CIA1 en:edce967e1e01a929 -->
Die Register von CIA 1, `$DC00`–`$DC0F`: Tastatur, Joysticks, der Timer des KERNAL
([`crate::cia::CIA1`]).

```ignore
use c64::sys::map;
assert_eq!(cia::CIA1.base(), map::CIA1);
```

<!-- entry: c64_sys::map::CIA2 en:7a9c518fbe026d8d -->
Die Register von CIA 2, `$DD00`–`$DD0F`: serieller Bus, Userport, die Bank des VIC
([`crate::cia::CIA2`]).

```ignore
use c64::sys::map;
assert_eq!(cia::CIA2.base(), map::CIA2);
```

<!-- entry: c64_sys::map::COLOR_RAM en:1de9c69d7e6c99ea -->
Das Farb-RAM, `$D800`–`$DBFF`: eine Farbe für jedes Zeichen des Bildschirms
([`crate::color_ram`]).

```ignore
use c64::sys::map;
mem::fill(map::COLOR_RAM, 40, Color::Yellow as u8); // the first row of text turns yellow
```

<!-- entry: c64_sys::map::IO en:e1075a392d62e1c2 -->
Der I/O-Bereich, `$D000`–`$DFFF`: die Register der Chips und das Farb-RAM, wenn `$01` sie
einblendet. Sonst liegt dort das Zeichensatz-ROM oder RAM
([`cpu::CpuPort`](crate::cpu::CpuPort)).

```ignore
use c64::sys::map;
assert!(vic::BORDER.addr() >= map::IO); // all chips are from here on
```

<!-- entry: c64_sys::map::IO1 en:297ed05414f79bfa -->
I/O 1 des Expansion-Ports (für Module), `$DE00`–`$DEFF`: Register eines Moduls, wenn eines
eingesteckt ist und welche hat.

```ignore
use c64::sys::map;
use c64::sys::reg::RW;
// SAFETY: your cartridge has a register there.
const LIGHTS: RW<u8> = unsafe { RW::at(map::IO1) };
LIGHTS.write(0xFF);
```

<!-- entry: c64_sys::map::IO2 en:d707483e3d8de37e -->
I/O 2 des Expansion-Ports (für Module), `$DF00`–`$DFFF`, wie [`IO1`]. (Das Debug-Modul von
VICE bei $D7FF ist etwas anderes.)

```ignore
use c64::sys::map;
use c64::sys::reg::RO;
// SAFETY: your cartridge has a register there.
const SENSOR: RO<u8> = unsafe { RO::at(map::IO2) };
let value = SENSOR.read();
```

<!-- entry: c64_sys::map::IRQ_VECTOR en:6dd0abbc478b1fa6 -->
Der IRQ/BRK-Vektor des Prozessors, `$FFFE`–`$FFFF`: wohin er bei jeder Interrupt-Anforderung
(VIC, CIA 1) und bei jedem `BRK` springt. Im KERNAL-ROM ist das `$FF48`, das über [`VECTORS`]
weiterspringt; bei abgeschaltetem KERNAL wird das RAM darunter gelesen.

```ignore
use c64::sys::map;
// Where it goes for each interrupt.
// SAFETY: these two bytes can always be read.
let routine = unsafe { core::ptr::read_volatile(map::IRQ_VECTOR as *const u16) };
println!("${routine:04X}");
```

<!-- entry: c64_sys::map::KERNAL_ROM en:a932951ea212e817 -->
KERNAL-ROM, `$E000`–`$FFFF`, 8 KB (mit RAM darunter): das Betriebssystem des C64, mit den
Vektoren des Prozessors an seinem Ende.

```ignore
use c64::sys::map;
// There is RAM behind the ROM. Writing always reaches it, and ram_read looks there, too.
mem::ram_write(map::KERNAL_ROM, 42);
assert_eq!(mem::ram_read(map::KERNAL_ROM), 42);
```

<!-- entry: c64_sys::map::NMI_VECTOR en:f630a18cef6eb1d9 -->
Der NMI-Vektor des Prozessors, `$FFFA`–`$FFFB`: wohin er bei einem nicht maskierbaren
Interrupt springt (die Taste RESTORE, CIA 2). Im KERNAL-ROM ist das `$FE43`; bei
abgeschaltetem KERNAL wird das RAM darunter gelesen.

```ignore
use c64::sys::map;
// Where the processor goes when somebody presses RESTORE.
// SAFETY: these two bytes can always be read.
let routine = unsafe { core::ptr::read_volatile(map::NMI_VECTOR as *const u16) };
println!("${routine:04X}");
```

<!-- entry: c64_sys::map::RESET_VECTOR en:f377b28d2c9fe86c -->
Der Reset-Vektor des Prozessors, `$FFFC`–`$FFFD`: wo er nach dem Einschalten oder einem
Reset beginnt, `$FCE2` im KERNAL-ROM.

```ignore
use c64::sys::map;
// Where it starts when you switch the C64 on: $FCE2.
// SAFETY: these two bytes can always be read.
let routine = unsafe { core::ptr::read_volatile(map::RESET_VECTOR as *const u16) };
println!("${routine:04X}");
```

<!-- entry: c64_sys::map::SCREEN en:48e704ad6ab6a9c8 -->
Der Textbildschirm beim Start, `$0400`–`$07E7`: 1.000 Bytes, ein Bildschirmcode pro Zeichen,
Zeile für Zeile (40 × 25). Seine Farben stehen im Farb-RAM ([`COLOR_RAM`]). `VideoLayout` in
`c64-mem` kann den Bildschirm woanders hinlegen ([`vic::MEMORY`](crate::vic::MEMORY)).

```ignore
use c64::sys::map;
mem::fill(map::SCREEN, 1000, b'*'); // stars everywhere
```

<!-- entry: c64_sys::map::SID en:37cb8ecef76c3eb9 -->
Die Register des SID, `$D400`–`$D41C` ([`crate::sid`]).

```ignore
use c64::sys::map;
assert_eq!(sid::MODE_VOLUME.addr(), map::SID + 24); // register 24
```

<!-- entry: c64_sys::map::SPRITE_POINTERS en:c1a90deb9219f6e6 -->
Die Sprite-Zeiger des Startbildschirms, `$07F8`–`$07FF`, ein Byte pro Sprite: wo seine
63 Bytes liegen, als Nummer eines 64-Byte-Blocks in der Bank des VIC (13 ist `$0340`). Sie
sind immer die letzten 8 Bytes des 1 KB großen Bildschirms; ein Bildschirm an anderer Stelle
hat also seine eigenen.

```ignore
use c64::sys::map;
// Sprite 0 looks like what is at 13 * 64 = $0340 (VideoLayout::load_sprite does it for you).
mem::ram_write(map::SPRITE_POINTERS, 13);
```

<!-- entry: c64_sys::map::STACK en:baf221af32175a91 -->
Der Stack des 6502, `$0100`–`$01FF`: die Rücksprungadressen von `jsr` und von Interrupts. Er
füllt sich von `$01FF` an abwärts. (Kompiliertes Rust hält seine eigenen Variablen auf einem
zweiten Stack, siehe [`UPPER_RAM`].)

```ignore
use c64::sys::map;
// It fills from the top, $01FF, downwards.
let first = mem::ram_read(map::STACK + 0xFF);
```

<!-- entry: c64_sys::map::UPPER_RAM en:6ce2094fc84b1023 -->
RAM bei `$C000`–`$CFFF`: 4 KB, die BASIC nicht benutzt.

```ignore
use c64::sys::map;
// With this SDK your program's stack is here: it begins at $CFFF and grows down.
assert!(mem::program_end() < map::UPPER_RAM);
```

<!-- entry: c64_sys::map::VECTORS en:90180030049a642f -->
Die RAM-Vektoren des KERNAL, `$0314` (IRQ) bis `$0332` (SAVE): Adressen, über die der
KERNAL springt, damit ein Programm seine eigene Routine dazwischensetzen kann. `c64-kernal`
hat sie mit Typen.

```ignore
use c64::sys::map;
// The first one: where interrupts go.
let low = mem::ram_read(map::VECTORS);
let high = mem::ram_read(map::VECTORS + 1);
println!("${high:02X}{low:02X}");
```

<!-- entry: c64_sys::map::VIC en:e427bc0f3a662ab0 -->
Die Register des VIC-II, `$D000`–`$D02E` ([`crate::vic`]).

```ignore
use c64::sys::map;
assert_eq!(vic::BORDER.addr(), map::VIC + 0x20); // register 32
```

<!-- entry: c64_sys::map::ZERO_PAGE en:8ce76c224bcc8e28 -->
Zeropage, `$0000`–`$00FF`: die 256 Bytes, die der 6502 mit kürzeren, schnelleren Befehlen
erreicht. `$00` und `$01` sind der Port des Prozessors ([`crate::cpu`]); `$02`–`$8F` gehören
BASIC, `$90`–`$FF` dem KERNAL.

```ignore
use c64::sys::map;
// Address $C5 is the KERNAL's: the number of the key that is held down now, 64 for none.
let key = mem::ram_read(map::ZERO_PAGE + 0xC5);
```

<!-- entry: c64_sys::reg en:112b85b17a14cd3f -->
Was ein Register in Rust ist: [`RW`], [`RO`], [`WO`] und Gruppen davon.

Normalerweise brauchen Sie dieses Modul nicht: Die Register stehen fertig in
[`vic`](crate::vic), [`sid`](crate::sid) und [`cia`](crate::cia) bereit. Es erklärt ihre
Typen:

- [`RW`]: kann gelesen und geschrieben werden, z. B. `vic::BORDER`;
- [`RO`]: wird nur gelesen, z. B. `vic::SPRITE_SPRITE_COLLISION`;
- [`WO`]: wird nur geschrieben, z. B. alle Klangregister des SID;
- [`RWArray`], [`WOArray`]: ein Register pro Sprite oder Stimme:
  `vic::SPRITE_COLOR.get(Sprite::S3)`.

# Für Experten {#for-experts}

Ein Register ist ein kleiner `Copy`-Wert, der seine Adresse enthält; jeder Zugriff ist ein
einziger volatiler Lade- oder Speicherbefehl. Die Register sind `const`, daher ist
`vic::BORDER.write(Color::Red)` nach dem Inlining `lda #2 / sta $d020`.

Es gibt nie eine `&`-Referenz auf I/O-Speicher: LLVM darf über eine Referenz lesen, wann
immer es will, und auf dem C64 kann ein Lesezugriff etwas bewirken (er quittiert
CIA-Interrupts und löscht die Kollisionsregister des VIC).

Ein Register für eine eigene Adresse anzulegen ist `unsafe`: Die Adresse könnte der
Speicherschalter sein oder das Programm selbst.

<!-- entry: c64_sys::reg::Index en:b59857a3a6e527e5 -->
Ein Index in eine Gruppe gleicher Register (Sprites 0 bis 7, SID-Stimmen 1 bis 3). Jeder
Wert liegt im gültigen Bereich, also braucht das Indizieren keine Prüfung.

```ignore
use c64::sys::reg::{Index, RWArray};

// A cartridge with four motors. Their speeds are at $DE00, $DE02, $DE04 and $DE06.
#[derive(Clone, Copy)]
enum Motor {
    Left,
    Right,
    Arm,
    Hand,
}

impl Index for Motor {
    fn index(self) -> u8 {
        self as u8
    }
}

// SAFETY: the cartridge's registers.
const SPEED: RWArray<u8, Motor> = unsafe { RWArray::at(0xDE00, 2) };
SPEED.get(Motor::Arm).write(100);
```

<!-- entry: c64_sys::reg::Index::index en:77eaf5fcb5c96628 -->
Die Position in der Gruppe, von 0 an gezählt.

```ignore
use c64::sys::reg::Index;
assert_eq!(Sprite::S3.index(), 3);
assert_eq!(Voice::V1.index(), 0); // counted from 0
```

<!-- entry: c64_sys::reg::RO en:109b3633e47a9d24 -->
Ein Register, das nur gelesen wird. Lesen kann etwas bewirken; die Dokumentation des Registers sagt, was.

```ignore
use c64::sys::reg::RO;

fn in_the_lower_half(paddle: RO<u8>) -> bool {
    paddle.read() < 128
}
let first = in_the_lower_half(sid::POTX);
let second = in_the_lower_half(sid::POTY);
```

<!-- entry: c64_sys::reg::RO::addr en:8bdf016679ba1337 -->
Die Adresse des Registers.

```ignore
assert_eq!(vic::BORDER.addr(), 0xD020);
```

<!-- entry: c64_sys::reg::RO::at en:72897666455cf746 -->
Das Register bei `addr`.

# Sicherheit {#safety}
`addr` muss ein I/O-Register (oder Speicher) sein, auf das mit dem Typ `T` zugegriffen
werden darf, ohne das laufende Programm zu beschädigen.

```ignore
use c64::sys::reg::{RO, RW, WO};
// SAFETY: a cartridge of yours has these registers.
const COMMAND: WO<u8> = unsafe { WO::at(0xDE00) };
const STATUS: RO<u8> = unsafe { RO::at(0xDE01) };
const DATA: RW<u8> = unsafe { RW::at(0xDE02) };

COMMAND.write(1);
while STATUS.read() & 0x80 == 0 {}
let answer = DATA.read();
```

<!-- entry: c64_sys::reg::RO::read en:067c3684d300a5fc -->
Liest das Register: ein einziger Ladebefehl von seiner Adresse. Der Zugriff ist volatil: Der
Compiler behält jeden Lesezugriff bei, in seiner Reihenfolge, und liest nie von sich aus.
Manche Register ändern sich beim Lesen (die Kollisionsregister des VIC und die
Interrupt-Register der CIAs löschen sich selbst); ihre Seiten sagen das.

```ignore
let color = vic::BORDER.read();
```

<!-- entry: c64_sys::reg::RW en:dfbf0e9e3eabeaa5 -->
Ein Register zum Lesen und Schreiben: [`read`](RW::read), [`write`](RW::write), und
[`modify`](RW::modify) für einen Teil davon. Die meisten Register des VIC und der CIAs haben
diesen Typ; was Lesen liefert und was Schreiben bewirkt, steht auf der Seite jedes Registers
(bei manchen bedeuten die beiden Verschiedenes).

```ignore
use c64::sys::reg::RW;

// Works with every colour register.
fn blink(register: RW<Color>) {
    let before = register.read();
    register.write(Color::White);
    vic::wait_frames(5);
    register.write(before);
}
blink(vic::BORDER);
blink(vic::BACKGROUND0);
```

<!-- entry: c64_sys::reg::RW::addr en:8bdf016679ba1337 -->
Die Adresse des Registers.

```ignore
assert_eq!(vic::BORDER.addr(), 0xD020);
```

<!-- entry: c64_sys::reg::RW::at en:72897666455cf746 -->
Das Register bei `addr`.

# Sicherheit {#safety}
`addr` muss ein I/O-Register (oder Speicher) sein, auf das mit dem Typ `T` zugegriffen
werden darf, ohne das laufende Programm zu beschädigen.

```ignore
use c64::sys::reg::{RO, RW, WO};
// SAFETY: a cartridge of yours has these registers.
const COMMAND: WO<u8> = unsafe { WO::at(0xDE00) };
const STATUS: RO<u8> = unsafe { RO::at(0xDE01) };
const DATA: RW<u8> = unsafe { RW::at(0xDE02) };

COMMAND.write(1);
while STATUS.read() & 0x80 == 0 {}
let answer = DATA.read();
```

<!-- entry: c64_sys::reg::RW::modify en:dce609f99f3a66b2 -->
Ändert einen Teil des Registers und behält den Rest: Die Methode liest es, lässt Ihre
Funktion aus dem alten Wert den neuen machen und schreibt diesen.

Ändert eine Interrupt-Routine dasselbe Register dazwischen, geht ihre Änderung verloren.

```ignore
// Switch sprite 3 on, leave the others as they are.
vic::SPRITE_ENABLE.modify(|on| on | vic::Sprites::S3);
```

<!-- entry: c64_sys::reg::RW::read en:067c3684d300a5fc -->
Liest das Register: ein einziger Ladebefehl von seiner Adresse. Der Zugriff ist volatil: Der
Compiler behält jeden Lesezugriff bei, in seiner Reihenfolge, und liest nie von sich aus.
Manche Register ändern sich beim Lesen (die Kollisionsregister des VIC und die
Interrupt-Register der CIAs löschen sich selbst); ihre Seiten sagen das.

```ignore
let color = vic::BORDER.read();
```

<!-- entry: c64_sys::reg::RW::write en:128f1e91ef2f46e4 -->
Schreibt das Register: ein einziger Speicherbefehl an seine Adresse. Der Zugriff ist volatil:
Der Compiler behält jeden Schreibzugriff bei, in seiner Reihenfolge, auch zwei mit demselben
Wert.

```ignore
vic::BORDER.write(Color::Black);
```

<!-- entry: c64_sys::reg::RWArray en:c66f51279ab4b88e -->
Eine Gruppe von Registern zum Lesen und Schreiben: Register `i` liegt bei
`base + i * stride`.

```ignore
use c64::sys::reg::RWArray;

// The same for X and Y: every sprite one step further.
fn step(positions: RWArray<u8, Sprite>) {
    for s in Sprite::ALL {
        positions.get(s).modify(|p| p.wrapping_add(1));
    }
}
step(vic::SPRITE_X);
step(vic::SPRITE_Y);
```

<!-- entry: c64_sys::reg::RWArray::at en:8e652bc933c85fdc -->
Die Gruppe bei `base`, die Register jeweils `stride` Bytes voneinander entfernt.

# Sicherheit {#safety}
Wie bei [`RW::at`], für jedes Register der Gruppe.

```ignore
use c64::sys::reg::RWArray;
// SAFETY: the sprites' Y positions, at every second address from $D001 on.
const Y: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD001, 2) };
Y.get(Sprite::S2).write(100);
```

<!-- entry: c64_sys::reg::RWArray::get en:ea79619db50a342b -->
Register `i` der Gruppe.

```ignore
vic::SPRITE_COLOR.get(Sprite::S3).write(Color::Yellow);
```

<!-- entry: c64_sys::reg::Value en:12e8caa31e99ef7e -->
Ein Wert, der in ein 8-Bit-Register passt.

```ignore
use c64::sys::reg::{RW, Value};

// The eight lights of a cartridge you have built: one bit for each.
#[derive(Clone, Copy)]
struct Lights(u8);

impl Value for Lights {
    fn to_byte(self) -> u8 {
        self.0
    }
    fn from_byte(b: u8) -> Self {
        Lights(b)
    }
}

// SAFETY: the cartridge has its register at $DE00.
const LIGHTS: RW<Lights> = unsafe { RW::at(0xDE00) };
LIGHTS.write(Lights(0b0000_0101));
```

<!-- entry: c64_sys::reg::Value::from_byte en:b7230da3ccf02ea3 -->
Der Wert zu einem Byte, das aus dem Register gelesen wurde. Muss jedes Byte annehmen
(unbenutzte Bits von C64-Registern lesen sich als 1 oder als Rauschen).

```ignore
use c64::sys::reg::Value;
// Colour registers have 4 bits. The others read as 1, and don't count.
assert_eq!(Color::from_byte(0xF7), Color::Yellow);
```

<!-- entry: c64_sys::reg::Value::to_byte en:0421251c8f196402 -->
Das Byte für das Register: [`RW::write`] und [`WO::write`] speichern genau dieses.

```ignore
use c64::sys::reg::Value;
assert_eq!(Color::Yellow.to_byte(), 7);
```

<!-- entry: c64_sys::reg::WO en:5ecc3b92f7d344ac -->
Ein Register, das nur geschrieben wird (Lesen liefert keinen brauchbaren Wert, z. B. beim
SID).

```ignore
use c64::sys::reg::WO;

// The program remembers what can't be read back.
struct Remembered {
    register: WO<u8>,
    value: u8,
}
let mut volume = Remembered { register: sid::MODE_VOLUME, value: 15 };
volume.value -= 1; // a little softer
volume.register.write(volume.value);
```

<!-- entry: c64_sys::reg::WO::addr en:8bdf016679ba1337 -->
Die Adresse des Registers.

```ignore
assert_eq!(vic::BORDER.addr(), 0xD020);
```

<!-- entry: c64_sys::reg::WO::at en:72897666455cf746 -->
Das Register bei `addr`.

# Sicherheit {#safety}
`addr` muss ein I/O-Register (oder Speicher) sein, auf das mit dem Typ `T` zugegriffen
werden darf, ohne das laufende Programm zu beschädigen.

```ignore
use c64::sys::reg::{RO, RW, WO};
// SAFETY: a cartridge of yours has these registers.
const COMMAND: WO<u8> = unsafe { WO::at(0xDE00) };
const STATUS: RO<u8> = unsafe { RO::at(0xDE01) };
const DATA: RW<u8> = unsafe { RW::at(0xDE02) };

COMMAND.write(1);
while STATUS.read() & 0x80 == 0 {}
let answer = DATA.read();
```

<!-- entry: c64_sys::reg::WO::write en:128f1e91ef2f46e4 -->
Schreibt das Register: ein einziger Speicherbefehl an seine Adresse. Der Zugriff ist volatil:
Der Compiler behält jeden Schreibzugriff bei, in seiner Reihenfolge, auch zwei mit demselben
Wert.

```ignore
vic::BORDER.write(Color::Black);
```

<!-- entry: c64_sys::reg::WOArray en:ce2c15e722ce1abf -->
Eine Gruppe von Registern, die nur geschrieben werden: Register `i` liegt bei
`base + i * stride`.

```ignore
use c64::sys::reg::WOArray;

fn all_voices(register: WOArray<u8, Voice>, value: u8) {
    for v in Voice::ALL {
        register.get(v).write(value);
    }
}
all_voices(sid::VOICE_AD, 0x09);
all_voices(sid::VOICE_SR, 0x48);
```

<!-- entry: c64_sys::reg::WOArray::at en:47c7caaa6cca0e7a -->
Die Gruppe bei `base`, die Register jeweils `stride` Bytes voneinander entfernt.

# Sicherheit {#safety}
Wie bei [`WO::at`], für jedes Register der Gruppe.

```ignore
use c64::sys::reg::WOArray;
// SAFETY: the voices' attack and decay. Each voice has 7 registers, one after the other.
const ATTACK_DECAY: WOArray<u8, Voice> = unsafe { WOArray::at(0xD405, 7) };
ATTACK_DECAY.get(Voice::V2).write(0x09);
```

<!-- entry: c64_sys::reg::WOArray::get en:81807cb5fdacb704 -->
Register `i` der Gruppe.

```ignore
sid::VOICE_AD.get(Voice::V1).write(0x09);
```

<!-- entry: c64_sys::sid en:9023ded69d2755bf -->
Der SID, der Chip, der den Klang macht: drei Stimmen, ein Filter, eine Lautstärke.

# Ein Ton {#a-note}

```ignore
const A: u16 = sid::frequency(440, PAL_HZ); // the tone "A", 440 Hz

sid::set_volume(15);                              // 0 (silent) to 15
sid::set_envelope(Voice::V1, 0, 9, 4, 8);         // how it starts and fades
sid::start_note(Voice::V1, A, sid::VoiceControl::SAWTOOTH);
vic::wait_frames(20);
sid::end_note(Voice::V1, sid::VoiceControl::SAWTOOTH);
```

Das Beispiel `melody` spielt eine Melodie.

# Die Begriffe {#the-words}

- Eine **Stimme** spielt einen Ton zur Zeit; drei Stimmen ergeben einen Akkord, oder
  Melodie, Bass und Schlagzeug.
- Die **Wellenform** ist der Charakter des Tons: `TRIANGLE` weich wie eine Flöte,
  `SAWTOOTH` hell wie eine Trompete, `PULSE` hohl (stellen Sie seine Breite ein, siehe
  [`set_pulse_width`]), `NOISE` für Schlagzeug, Wind und Explosionen.
- Die **Hüllkurve** beschreibt, wie sich die Lautstärke ändert: **Attack** (die Zeit bis zur
  vollen Lautstärke), **Decay** (die Zeit, bis sie auf den **Sustain**-Pegel fällt, der
  gehalten wird, solange der Ton dauert), **Release** (die Zeit zum Ausklingen nach
  [`end_note`]).

# Kein Klang? {#no-sound}

Vier Dinge müssen gesetzt sein: die Lautstärke ([`set_volume`]), eine Hüllkurve, die nicht
ganz 0 ist, eine Frequenz und eine Wellenform (`PULSE` braucht außerdem eine Breite).

# Für Experten {#for-experts}

MOS 6581 und 8580, `$D400`–`$D41C`. Die Register $D400–$D418 sind **nur schreibbar**: Lesen
liefert den letzten Wert auf dem Datenbus des SID. Führen Sie Ihre eigene Kopie, wenn Sie
wissen müssen, was Sie geschrieben haben. $D419–$D41C sind nur lesbar. [`start_note`]
schreibt die Frequenz, dann die Wellenform ohne und mit `GATE`: Ein Ton, der noch gehalten
wird, beginnt von vorn.

| Adresse | Register | Was es enthält |
|---|---|---|
| `$D400`–`$D406` | Stimme 1: [`VOICE_FREQ_LO`], [`VOICE_FREQ_HI`], [`VOICE_PW_LO`], [`VOICE_PW_HI`], [`VOICE_CONTROL`], [`VOICE_AD`], [`VOICE_SR`] | Ton, Pulsbreite, Wellenform, Hüllkurve |
| `$D407`–`$D40D` | Stimme 2: dieselben 7 Register | dasselbe, für Stimme 2 |
| `$D40E`–`$D414` | Stimme 3: dieselben 7 Register | dasselbe, für Stimme 3 |
| `$D415`, `$D416` | [`CUTOFF_LO`], [`CUTOFF_HI`] | die Grenzfrequenz (Cutoff) des Filters |
| `$D417` | [`RESONANCE_ROUTE`] | Resonanz, welche Stimmen gefiltert werden |
| `$D418` | [`MODE_VOLUME`] | Art des Filters, Lautstärke |
| `$D419`, `$D41A` | [`POTX`], [`POTY`] | Paddles (nur lesbar) |
| `$D41B`, `$D41C` | [`OSC3`], [`ENV3`] | Welle und Hüllkurve von Stimme 3 (nur lesbar) |

<!-- entry: c64_sys::sid::CUTOFF_HI en:9da8cb78b7f2115c -->
Die Grenzfrequenz des Filters, Bits 3 bis 10, `$D416` (nur schreibbar). Siehe
[`CUTOFF_LO`].

```ignore
sid::CUTOFF_HI.write(128); // the middle; CUTOFF_LO only makes the steps finer
```

<!-- entry: c64_sys::sid::CUTOFF_LO en:847d829be5d4f06d -->
Die Grenzfrequenz des Filters, Bits 0 bis 2 in den unteren 3 Bits, `$D415` (nur
schreibbar). Die Grenzfrequenz ist eine 11-Bit-Zahl; die Bits 3 bis 10 stehen in
[`CUTOFF_HI`]. [`set_cutoff`] schreibt beide.

```ignore
let cutoff: u16 = 1023;
sid::CUTOFF_LO.write(cutoff as u8 & 7);
sid::CUTOFF_HI.write((cutoff >> 3) as u8);
```

<!-- entry: c64_sys::sid::ENV3 en:c8a98737c2572a89 -->
Der Hüllkurvenpegel von Stimme 3, `$D41C` (nur lesbar): 0 (still) bis 255 (voll), während
die Hüllkurve Attack, Decay, Sustain und Release durchläuft. Ein Sustain-Pegel `s` liest
sich als `s * 17` (8: $88).

```ignore
// The border flashes with the drum on voice 3.
vic::BORDER.write(if sid::ENV3.read() > 100 { Color::White } else { Color::Black });
```

<!-- entry: c64_sys::sid::FilterMode en:579756782fa19145 -->
Filtermodus ($D418, Bits 4 bis 7; die Lautstärke steht in den Bits 0 bis 3).
[`set_mode_volume`] setzt beides. Der Filter ändert nur die Stimmen, die durch ihn gehen
([`FilterRoute`]); ohne einen von `LOW_PASS`, `BAND_PASS` und `HIGH_PASS` sind diese Stimmen
still. `LOW_PASS |
HIGH_PASS` nimmt die Töne nahe der Grenzfrequenz weg (ein „Notch“-Filter).

```ignore
use c64::sid::{FilterMode, FilterRoute};
sid::set_resonance(10, FilterRoute::V1);
for mode in [FilterMode::LOW_PASS, FilterMode::BAND_PASS, FilterMode::HIGH_PASS] {
    sid::set_mode_volume(mode, 15);
    // The filter moves through all tones.
    for cutoff in (0..2048).step_by(32) {
        sid::set_cutoff(cutoff);
        vic::wait_frames(1);
    }
}
// Voice 3 is silent, and can make random numbers (see OSC3).
sid::set_mode_volume(FilterMode::LOW_PASS | FilterMode::VOICE3_OFF, 15);
```

<!-- entry: c64_sys::sid::FilterMode::BAND_PASS en:c2a6842235c5d87a -->
Bit 5: lässt nur Töne nahe der Grenzfrequenz durch: dünn, wie ein Telefon.

<!-- entry: c64_sys::sid::FilterMode::HIGH_PASS en:df4f90dd76aede72 -->
Bit 6: lässt hohe Töne durch: scharf.

<!-- entry: c64_sys::sid::FilterMode::LOW_PASS en:eb92a01a508464f8 -->
Bit 4: lässt tiefe Töne durch: dumpf, warm.

<!-- entry: c64_sys::sid::FilterMode::VOICE3_OFF en:dd7cd6d1e20a4499 -->
Bit 7: Stimme 3 nicht in der Ausgabe (ihre [`OSC3`] und [`ENV3`] funktionieren weiter).

<!-- entry: c64_sys::sid::FilterMode::all en:93416441e9f2d1a8 -->
Ein Flags-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::sid::FilterMode::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der Rückgabewert enthält genau die Bits, die in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::sid::FilterMode::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`, mit beschnittenem Ergebnis.

<!-- entry: c64_sys::sid::FilterMode::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::sid::FilterMode::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `difference` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::sid::FilterMode::empty en:e2ca8a983041a578 -->
Ein Flags-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::sid::FilterMode::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::sid::FilterMode::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::sid::FilterMode::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::sid::FilterMode::from_name en:a94b2a62ef5c519c -->
Ein Flags-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem benannten Flag
gehört.

<!-- entry: c64_sys::sid::FilterMode::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterMode::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterMode::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::sid::FilterMode::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::sid::FilterMode::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::sid::FilterMode::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flags-Werte nacheinander.

Jeder gelieferte Flags-Wert entspricht einem definierten, benannten Flag. Alle unbekannten
Bits werden zusammen als letzter Flags-Wert geliefert.

<!-- entry: c64_sys::sid::FilterMode::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flags-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur die Bits enthaltener benannter
Flags. Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, werden nicht
geliefert.

<!-- entry: c64_sys::sid::FilterMode::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `remove` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::sid::FilterMode::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::sid::FilterMode::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterMode::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterMode::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterRoute en:ec32daef5c373101 -->
Welche Stimmen durch den Filter gehen ($D417, Bits 0 bis 3). Die anderen gehen unverändert
an ihm vorbei. [`set_resonance`] setzt es, zusammen mit der Resonanz.

```ignore
use c64::sid::FilterRoute;
sid::set_resonance(8, FilterRoute::V1 | FilterRoute::V2); // voice 3 sounds as before
sid::set_resonance(8, FilterRoute::V3 | FilterRoute::EXT); // voice 3 and what comes from outside
sid::set_resonance(0, FilterRoute::empty()); // nothing is filtered
```

<!-- entry: c64_sys::sid::FilterRoute::EXT en:1c7b31ff995c266b -->
Bit 3: der externe Audioeingang (EXT IN an der Audio/Video-Buchse) durch den Filter.

<!-- entry: c64_sys::sid::FilterRoute::V1 en:ed8c0969e6ad825d -->
Bit 0: Stimme 1 durch den Filter.

<!-- entry: c64_sys::sid::FilterRoute::V2 en:f98e9df837befd35 -->
Bit 1: Stimme 2 durch den Filter.

<!-- entry: c64_sys::sid::FilterRoute::V3 en:481552ae027475a9 -->
Bit 2: Stimme 3 durch den Filter.

<!-- entry: c64_sys::sid::FilterRoute::all en:93416441e9f2d1a8 -->
Ein Flags-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::sid::FilterRoute::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der Rückgabewert enthält genau die Bits, die in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::sid::FilterRoute::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`, mit beschnittenem Ergebnis.

<!-- entry: c64_sys::sid::FilterRoute::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::sid::FilterRoute::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `difference` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::sid::FilterRoute::empty en:e2ca8a983041a578 -->
Ein Flags-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::sid::FilterRoute::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::sid::FilterRoute::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::sid::FilterRoute::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::sid::FilterRoute::from_name en:a94b2a62ef5c519c -->
Ein Flags-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem benannten Flag
gehört.

<!-- entry: c64_sys::sid::FilterRoute::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterRoute::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterRoute::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::sid::FilterRoute::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::sid::FilterRoute::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::sid::FilterRoute::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flags-Werte nacheinander.

Jeder gelieferte Flags-Wert entspricht einem definierten, benannten Flag. Alle unbekannten
Bits werden zusammen als letzter Flags-Wert geliefert.

<!-- entry: c64_sys::sid::FilterRoute::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flags-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur die Bits enthaltener benannter
Flags. Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, werden nicht
geliefert.

<!-- entry: c64_sys::sid::FilterRoute::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `remove` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::sid::FilterRoute::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::sid::FilterRoute::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterRoute::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::FilterRoute::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::MODE_VOLUME en:932b11067e18a802 -->
Filtermodus (obere 4 Bits, [`FilterMode`]) und die Lautstärke von allem (untere 4 Bits,
0 bis 15), `$D418` (nur schreibbar). [`set_volume`] und [`set_mode_volume`] schreiben es.

```ignore
sid::MODE_VOLUME.write(0x1F); // low-pass filter ($10), volume 15
```

<!-- entry: c64_sys::sid::OSC3 en:0a31d75a5f8cd3cd -->
Die Ausgabe der Wellenform von Stimme 3, obere 8 Bits, `$D41B` (nur lesbar). Sie folgt dem
Oszillator, ob die Stimme zu hören ist oder nicht, mit jeder Hüllkurve: Mit `SAWTOOTH`
steigt sie, mit `NOISE` liefert sie Zufallszahlen. [`FilterMode::VOICE3_OFF`] hält
Stimme 3 währenddessen still.

```ignore
// Voice 3 makes noise, as fast as it can. Nobody hears it: its envelope never starts.
sid::set_freq(Voice::V3, 0xFFFF);
sid::VOICE_CONTROL.get(Voice::V3).write(sid::VoiceControl::NOISE);
let dice = sid::OSC3.read() % 6 + 1;
println!("You have thrown a {dice}");
```

<!-- entry: c64_sys::sid::POTX en:bbabd3698b1db8fc -->
Paddle X, `$D419` (nur lesbar): die Stellung des Paddles, 0 bis 255, vom SID immer wieder
gemessen. Die Bits 6 und 7 von Port A des CIA 1 wählen den Control-Port, den er misst. Ist
nichts angeschlossen, liest es sich als 255. Die Maus 1351 nutzt es auch.

```ignore
// A paddle in control port 1 moves a sprite.
vic::set_sprite_x(Sprite::S0, 24 + sid::POTX.read() as u16);
```

<!-- entry: c64_sys::sid::POTY en:ed02b0e4679a89ad -->
Paddle Y, `$D41A` (nur lesbar): das zweite Paddle desselben Ports, wie [`POTX`].

```ignore
let second_paddle = sid::POTY.read(); // 0 to 255
```

<!-- entry: c64_sys::sid::RESONANCE_ROUTE en:f6d883640e25167e -->
Resonanz (obere 4 Bits, 0 bis 15) und welche Stimmen durch den Filter gehen (untere 4 Bits,
[`FilterRoute`]), `$D417` (nur schreibbar). [`set_resonance`] schreibt es.

```ignore
sid::RESONANCE_ROUTE.write(0x83); // resonance 8, voices 1 and 2 (bits 0 and 1)
```

<!-- entry: c64_sys::sid::VOICE_AD en:12818a74ff29f625 -->
Attack (obere 4 Bits) und Decay (untere 4 Bits) einer Stimme: `$D405`, `$D40C`, `$D413`
(nur schreibbar). [`set_envelope`] schreibt es und hat die Tabelle der Zeiten.

```ignore
sid::VOICE_AD.get(Voice::V1).write(0x2A); // attack 2, decay 10
```

<!-- entry: c64_sys::sid::VOICE_CONTROL en:039a55a7a43cf351 -->
Wellenform und Gate einer Stimme: `$D404`, `$D40B`, `$D412` (nur schreibbar). Die Bits sind
[`VoiceControl`]. [`start_note`] und [`end_note`] schreiben es.

```ignore
use c64::sid::VoiceControl;
sid::VOICE_CONTROL.get(Voice::V1).write(VoiceControl::SAWTOOTH | VoiceControl::GATE); // on
vic::wait_frames(10);
sid::VOICE_CONTROL.get(Voice::V1).write(VoiceControl::SAWTOOTH); // it fades out
```

<!-- entry: c64_sys::sid::VOICE_FREQ_HI en:27e404e4fbee9886 -->
Die Frequenz einer Stimme, High-Byte: `$D401`, `$D408`, `$D40F` (nur schreibbar, wie
[`VOICE_FREQ_LO`]). Ein Schritt hier sind 256 Schritte des Low-Bytes, etwa 15 Hz auf PAL.

```ignore
// The high byte alone is enough for sound effects: something falls down.
for high in (10..80).rev() {
    sid::VOICE_FREQ_HI.get(Voice::V1).write(high);
    vic::wait_frames(1);
}
```

<!-- entry: c64_sys::sid::VOICE_FREQ_LO en:56973e39e0a2d148 -->
Die Frequenz einer Stimme, Low-Byte: `$D400`, `$D407`, `$D40E` (nur schreibbar).

Die Frequenz ist eine 16-Bit-Zahl, ihr High-Byte steht in [`VOICE_FREQ_HI`]. Der Ton hat
diese Zahl × Takt / 16.777.216 Hz: etwa 0,059 Hz pro Schritt auf PAL, 0,061 auf NTSC.
[`frequency`] berechnet die Zahl für einen Ton, [`set_freq`] schreibt beide Bytes.

Nur schreibbar: Der SID gibt nicht zurück, was Sie geschrieben haben, und dieses Register hat
kein `read`. Führen Sie eine Kopie, wenn Sie den Wert brauchen.

```ignore
const TONE: u16 = sid::frequency(440, PAL_HZ);
sid::VOICE_FREQ_LO.get(Voice::V1).write(TONE as u8);
sid::VOICE_FREQ_HI.get(Voice::V1).write((TONE >> 8) as u8);
```

<!-- entry: c64_sys::sid::VOICE_PW_HI en:39aaf3a46b1a171e -->
Die Pulsbreite einer Stimme, Bits 8 bis 11 in den unteren 4 Bits: `$D403`, `$D40A`, `$D411`
(nur schreibbar). Die oberen 4 Bits bewirken nichts. Siehe [`VOICE_PW_LO`].

```ignore
sid::VOICE_PW_HI.get(Voice::V1).write(8); // 8 * 256 = 2048, a square wave
```

<!-- entry: c64_sys::sid::VOICE_PW_LO en:89af413e0064ce10 -->
Die Pulsbreite einer Stimme, untere 8 Bits: `$D402`, `$D409`, `$D410` (nur schreibbar).

Die Breite ist eine 12-Bit-Zahl, 0 bis 4.095, die Bits 8 bis 11 stehen in [`VOICE_PW_HI`].
Sie teilt jede Welle der Wellenform `PULSE` in einen hohen und einen tiefen Teil, gemessen in
4.096steln: 2.048 ist halb und halb, eine Rechteckwelle. [`set_pulse_width`] schreibt beide
Register.

```ignore
sid::VOICE_PW_LO.get(Voice::V1).write(0x80);
```

<!-- entry: c64_sys::sid::VOICE_SR en:0df27339ef9c2010 -->
Der Sustain-Pegel einer Stimme (obere 4 Bits, 0 still bis 15 voll) und ihr Release (untere
4 Bits): `$D406`, `$D40D`, `$D414` (nur schreibbar). [`set_envelope`] schreibt es.

```ignore
sid::VOICE_SR.get(Voice::V1).write(0xF9); // sustain 15, release 9
```

<!-- entry: c64_sys::sid::Voice en:aa91e1a10ce3a8a6 -->
Eine der drei Stimmen. Sie klingen gleich; nur die Ausgabe von Stimme 3 lässt sich auch
zurücklesen ([`OSC3`], [`ENV3`]).

```ignore
sid::set_envelope(Voice::V1, 0, 9, 4, 8); // the melody
sid::set_envelope(Voice::V2, 0, 10, 8, 4); // the bass
sid::set_envelope(Voice::V3, 0, 4, 0, 0); // the drums
```

<!-- entry: c64_sys::sid::Voice::ALL en:efb58b703ac08e65 -->
Alle Stimmen, 1 bis 3.

```ignore
for v in Voice::ALL {
    sid::set_envelope(v, 0, 9, 4, 8);
}
```

<!-- entry: c64_sys::sid::Voice::V1 en:7634718d8f84cb4f -->
Stimme 1, Register `$D400`–`$D406`. Ihr `SYNC` und ihr `RING` nutzen Stimme 3.

<!-- entry: c64_sys::sid::Voice::V2 en:341038698837a72f -->
Stimme 2, Register `$D407`–`$D40D`. Ihr `SYNC` und ihr `RING` nutzen Stimme 1.

<!-- entry: c64_sys::sid::Voice::V3 en:7f49a84fb75c3dd1 -->
Stimme 3, Register `$D40E`–`$D414`. Ihr `SYNC` und ihr `RING` nutzen Stimme 2. Ihre Ausgabe
lässt sich lesen ([`OSC3`], [`ENV3`]) und abschalten ([`FilterMode::VOICE3_OFF`]).

<!-- entry: c64_sys::sid::VoiceControl en:d8ff4ead9ba78888 -->
Wellenform und Schalter einer Stimme ([`VOICE_CONTROL`]).

```ignore
use c64::sid::VoiceControl;
sid::set_volume(15);
sid::set_envelope(Voice::V1, 0, 9, 8, 8);
sid::set_pulse_width(Voice::V1, 2048); // for PULSE

// The four waveforms, one after the other.
for wave in [VoiceControl::TRIANGLE, VoiceControl::SAWTOOTH, VoiceControl::PULSE, VoiceControl::NOISE] {
    sid::start_note(Voice::V1, 7000, wave);
    vic::wait_frames(25);
    sid::end_note(Voice::V1, wave);
    vic::wait_frames(25);
}

// Two voices together make new sounds. The second tone comes from voice 3, which stays
// silent itself.
sid::set_freq(Voice::V3, 4300);
sid::start_note(Voice::V1, 7000, VoiceControl::TRIANGLE | VoiceControl::RING); // like a bell
vic::wait_frames(25);
sid::start_note(Voice::V1, 9000, VoiceControl::SAWTOOTH | VoiceControl::SYNC); // sharp, metallic
vic::wait_frames(25);

// Without the functions: GATE starts the note, and without it the note fades out.
let control = sid::VOICE_CONTROL.get(Voice::V1);
control.write(VoiceControl::TRIANGLE | VoiceControl::GATE);
vic::wait_frames(25);
control.write(VoiceControl::TRIANGLE);
vic::wait_frames(25);
control.write(VoiceControl::TEST); // the voice stands still
```

<!-- entry: c64_sys::sid::VoiceControl::GATE en:d53f3381eb669571 -->
Bit 0: gesetzt, beginnt die Hüllkurve (Attack, Decay, dann Sustain, solange das Bit gesetzt
bleibt); gelöscht, beginnt das Release. [`start_note`] und [`end_note`] schalten es.

<!-- entry: c64_sys::sid::VoiceControl::NOISE en:0dbd4f7e197fd48b -->
Bit 7, Wellenform: Rauschen, für Schlagzeug und Explosionen.

<!-- entry: c64_sys::sid::VoiceControl::PULSE en:7f34cc815a3261ac -->
Bit 6, Wellenform: hohl; braucht [`set_pulse_width`], sonst bleibt sie still.

<!-- entry: c64_sys::sid::VoiceControl::RING en:ed62feb6ca3a9c0e -->
Bit 2: das Dreieck mit der vorigen Stimme ringmodulieren (bei Stimme 1: Stimme 3).
Funktioniert mit `TRIANGLE`.

<!-- entry: c64_sys::sid::VoiceControl::SAWTOOTH en:c8086c11fb7ecfa7 -->
Bit 5, Wellenform: hell, wie eine Trompete.

<!-- entry: c64_sys::sid::VoiceControl::SYNC en:134feb61966af92f -->
Bit 1: harte Synchronisation mit der vorigen Stimme (bei Stimme 1: Stimme 3): Die Welle
dieser Stimme beginnt mit jeder Welle jener Stimme von vorn.

<!-- entry: c64_sys::sid::VoiceControl::TEST en:de0b6feeee6113f2 -->
Bit 3: den Oszillator auf 0 halten (und den Rauschgenerator im Reset).

<!-- entry: c64_sys::sid::VoiceControl::TRIANGLE en:8755cea5c96afe7b -->
Bit 4, Wellenform: weich, wie eine Flöte.

<!-- entry: c64_sys::sid::VoiceControl::all en:93416441e9f2d1a8 -->
Ein Flags-Wert, in dem alle bekannten Bits gesetzt sind.

<!-- entry: c64_sys::sid::VoiceControl::bits en:f601c46d0073807f -->
Der zugrunde liegende Bit-Wert.

Der Rückgabewert enthält genau die Bits, die in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::sid::VoiceControl::complement en:74188c9ce3189470 -->
Die bitweise Negation (`!`) der Bits in `self`, mit beschnittenem Ergebnis.

<!-- entry: c64_sys::sid::VoiceControl::contains en:ed8a8c0b80da5c24 -->
Ob alle in `other` gesetzten Bits auch in `self` gesetzt sind.

<!-- entry: c64_sys::sid::VoiceControl::difference en:0a0213c52e3f4559 -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `difference` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::sid::VoiceControl::empty en:e2ca8a983041a578 -->
Ein Flags-Wert, in dem kein Bit gesetzt ist.

<!-- entry: c64_sys::sid::VoiceControl::from_bits en:4e0f7550da35be90 -->
Wandelt einen Bit-Wert um.

Diese Methode gibt `None` zurück, wenn unbekannte Bits gesetzt sind.

<!-- entry: c64_sys::sid::VoiceControl::from_bits_retain en:91a91a15e631e892 -->
Wandelt einen Bit-Wert genau so um, wie er ist.

<!-- entry: c64_sys::sid::VoiceControl::from_bits_truncate en:8cdf81f7b463a327 -->
Wandelt einen Bit-Wert um und löscht dabei alle unbekannten Bits.

<!-- entry: c64_sys::sid::VoiceControl::from_name en:a94b2a62ef5c519c -->
Ein Flags-Wert, in dem die Bits des Flags mit dem angegebenen Namen gesetzt sind.

Diese Methode gibt `None` zurück, wenn `name` leer ist oder zu keinem benannten Flag
gehört.

<!-- entry: c64_sys::sid::VoiceControl::insert en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::VoiceControl::intersection en:c100b997ff114ff5 -->
Das bitweise Und (`&`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::VoiceControl::intersects en:955e00f02117d05d -->
Ob irgendein in `other` gesetztes Bit auch in `self` gesetzt ist.

<!-- entry: c64_sys::sid::VoiceControl::is_all en:a9eebe3d2961c77b -->
Ob alle bekannten Bits in diesem Flags-Wert gesetzt sind.

<!-- entry: c64_sys::sid::VoiceControl::is_empty en:cea4a1df772a7a7b -->
Ob in `self` kein Bit gesetzt ist.

<!-- entry: c64_sys::sid::VoiceControl::iter en:f50d073ae218a99a -->
Liefert die enthaltenen Flags-Werte nacheinander.

Jeder gelieferte Flags-Wert entspricht einem definierten, benannten Flag. Alle unbekannten
Bits werden zusammen als letzter Flags-Wert geliefert.

<!-- entry: c64_sys::sid::VoiceControl::iter_names en:8804ac85f55de185 -->
Liefert die enthaltenen benannten Flags-Werte nacheinander.

Diese Methode ist wie [`iter`](#method.iter), liefert aber nur die Bits enthaltener benannter
Flags. Unbekannte Bits und Bits, die zu keinem enthaltenen Flag gehören, werden nicht
geliefert.

<!-- entry: c64_sys::sid::VoiceControl::remove en:f43264856d42f29e -->
Die Schnittmenge von `self` mit dem Komplement von `other` (`&!`).

Diese Methode ist nicht gleichwertig mit `self & !other`, wenn in `other` unbekannte Bits
gesetzt sind. `remove` beschneidet `other` nicht, der Operator `!` dagegen schon.

<!-- entry: c64_sys::sid::VoiceControl::set en:54bf69cce1556872 -->
Ruft `insert` auf, wenn `value` `true` ist, und `remove`, wenn `value` `false` ist.

<!-- entry: c64_sys::sid::VoiceControl::symmetric_difference en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::VoiceControl::toggle en:99654441de00d2ba -->
Das bitweise exklusive Oder (`^`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::VoiceControl::union en:3daf1cae20ec62a9 -->
Das bitweise Oder (`|`) der Bits in `self` und `other`.

<!-- entry: c64_sys::sid::clear en:7e8bd4080ad51dc7 -->
Stille: setzt alles im SID auf 0, auch die Lautstärke und die Hüllkurven.

Die Funktion schreibt 0 in alle 25 nur schreibbaren Register, `$D400`–`$D418`, eines nach
dem anderen. Nehmen Sie sie am Anfang eines Programms, das Klang macht, damit nichts von
vorher übrig bleibt, und wenn der Klang sofort aufhören muss.

```ignore
sid::clear();
```

<!-- entry: c64_sys::sid::end_note en:a2ddcf73ad0629fa -->
Beendet einen Ton: Er klingt mit der Release-Zeit der Hüllkurve aus. `waveform` ist die
Wellenform, mit der er gestartet wurde (mit einer anderen ändert sich der Klang beim
Ausklingen).

Die Funktion schreibt `waveform` ohne `GATE` in [`VOICE_CONTROL`]. Für einen Ton, der fast
sofort aufhört, geben Sie der Stimme ein Release von 0, also 6 ms ([`set_envelope`]).

```ignore
sid::end_note(Voice::V1, sid::VoiceControl::TRIANGLE);
```

<!-- entry: c64_sys::sid::frequency en:d5578b667b93358a -->
Die Zahl, die der SID für einen Ton von `hz` Hertz braucht, auf einem C64 mit diesem Takt
([`PAL_HZ`](crate::cpu::PAL_HZ) oder [`NTSC_HZ`](crate::cpu::NTSC_HZ)):
`hz × 16,777,216 / clock`, gerundet.

Nehmen Sie sie in einer `const`: Dann rechnet der Compiler, und zwar eine Division von
64-Bit-Zahlen, für die der C64 viele Schritte bräuchte. Der NTSC-Takt ist 4 % schneller;
eine für PAL berechnete Zahl klingt dort etwas mehr als einen halben Halbton zu hoch.

Bricht ab oberhalb des höchsten Tons, 3.848 Hz auf PAL (3.994 Hz auf NTSC), und wenn
`clock` 0 ist. In einer `const` kompiliert das nicht.

```ignore
const C: u16 = sid::frequency(262, PAL_HZ);
const E: u16 = sid::frequency(330, PAL_HZ);
const G: u16 = sid::frequency(392, PAL_HZ);
```

<!-- entry: c64_sys::sid::set_cutoff en:e60e7a070646b9b0 -->
Setzt die Grenzfrequenz des Filters, den Ton, ab dem er zu wirken beginnt: 0 (tief) bis
2.047 (hoch). Der genaue Ton ist von SID zu SID verschieden. Bei größeren Zahlen zählen nur
die unteren 11 Bits.

Die Funktion schreibt [`CUTOFF_LO`] und [`CUTOFF_HI`]. Der Filter wirkt nur auf die Stimmen
von [`set_resonance`], in dem Modus von [`set_mode_volume`].

```ignore
sid::set_cutoff(1024);
```

<!-- entry: c64_sys::sid::set_envelope en:74810d35d97fea69 -->
Setzt die Hüllkurve einer Stimme, vier Zahlen von 0 bis 15 (bei größeren zählen nur die
unteren 4 Bits):

- `attack`: die Zeit bis zur vollen Lautstärke, 2 ms (0) bis 8 s (15);
- `decay`: die Zeit, bis sie auf den Sustain-Pegel fällt, 6 ms bis 24 s;
- `sustain`: die Lautstärke, solange der Ton gehalten wird, 0 (still) bis 15 (voll);
- `release`: die Zeit zum Ausklingen nach [`end_note`], 6 ms bis 24 s.

| Wert | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Attack | 2 ms | 8 ms | 16 ms | 24 ms | 38 ms | 56 ms | 68 ms | 80 ms | 100 ms | 250 ms | 500 ms | 800 ms | 1 s | 3 s | 5 s | 8 s |
| Decay, Release | 6 ms | 24 ms | 48 ms | 72 ms | 114 ms | 168 ms | 204 ms | 240 ms | 300 ms | 750 ms | 1,5 s | 2,4 s | 3 s | 9 s | 15 s | 24 s |

Die Funktion schreibt [`VOICE_AD`] und [`VOICE_SR`]. Rufen Sie sie vor [`start_note`] auf.

```ignore
sid::set_envelope(Voice::V1, 0, 9, 0, 0);  // plucked, like a guitar
sid::set_envelope(Voice::V2, 8, 0, 15, 9); // swelling, like an organ
```

<!-- entry: c64_sys::sid::set_freq en:e062e16acd8da563 -->
Setzt die Frequenz einer Stimme: ändert den Ton, während er klingt. `freq` ist die Zahl des
SID, nicht Hertz: [`frequency`] berechnet sie.

Die Funktion schreibt das Low-Byte in [`VOICE_FREQ_LO`], dann das High-Byte in
[`VOICE_FREQ_HI`].

```ignore
for f in (2000..8000).step_by(100) {
    sid::set_freq(Voice::V1, f); // a rising siren
    vic::wait_frames(1);
}
```

<!-- entry: c64_sys::sid::set_mode_volume en:8c38d317445896e8 -->
Setzt die Art des Filters und die Lautstärke (0 bis 15); die beiden teilen sich ein Register,
[`MODE_VOLUME`]. Ohne Filter ist [`set_volume`] einfacher. Bei Lautstärken über 15 zählen nur
die unteren 4 Bits.

```ignore
sid::set_mode_volume(sid::FilterMode::LOW_PASS, 15);
```

<!-- entry: c64_sys::sid::set_pulse_width en:71409daf6ccb6c6d -->
Setzt die Breite der Wellenform `PULSE`, 1 bis 4.095. 2.048 ist eine Rechteckwelle, voll und
hohl; kleine oder große Zahlen klingen dünn. Mit 0 gibt es keinen Klang. Bei Zahlen über
4.095 zählen nur die unteren 12 Bits.

Die Funktion schreibt [`VOICE_PW_LO`] und [`VOICE_PW_HI`]. Ändern Sie die Breite in jedem
Bild ein wenig, während der Ton klingt, dann klingt der Puls lebendig.

```ignore
sid::set_pulse_width(Voice::V1, 2048);
```

<!-- entry: c64_sys::sid::set_resonance en:a37098cfb77fdd2d -->
Setzt, welche Stimmen durch den Filter gehen, und seine Resonanz: wie stark er die Töne an
der Grenzfrequenz betont, 0 bis 15 (bei größeren Zahlen zählen nur die unteren 4 Bits).
Beides steht in einem Register, [`RESONANCE_ROUTE`]: Diese Funktion setzt beides auf einmal.

```ignore
sid::set_resonance(8, sid::FilterRoute::V1);
```

<!-- entry: c64_sys::sid::set_volume en:0f19d5521ea47457 -->
Setzt die Lautstärke von allem, 0 (still) bis 15, und schaltet den Filter ab. Bei größeren
Zahlen zählen nur die unteren 4 Bits. Mit Filter nehmen Sie [`set_mode_volume`].

Die Funktion schreibt [`MODE_VOLUME`] und löscht damit auch [`FilterMode::VOICE3_OFF`].

```ignore
sid::set_volume(15);
```

<!-- entry: c64_sys::sid::start_note en:d6b33b54cc742f3c -->
Startet einen Ton: Frequenz (siehe [`frequency`]) und Wellenform. Er klingt bis
[`end_note`]. Setzen Sie vorher einmal die Lautstärke und die Hüllkurve der Stimme.

Die Funktion schreibt 4 Register: die Frequenz ([`set_freq`]), dann zweimal
[`VOICE_CONTROL`], mit `waveform` ohne und mit `GATE`. So beginnt ein Ton, der noch gehalten
wird, wieder mit seinem Attack. (`GATE` in `waveform` macht keinen Unterschied.)

Der SID kann einen Ton bis zu 33 ms zu spät beginnen, wenn der Zähler der Hüllkurve erst
einmal ganz herumlaufen muss. Gemessen in x64sc: Mit Attack, Decay, Sustain und Release auf 0
und einem Gate, das vor jedem Ton zwei Sechzigstelsekunden lang aus war, kam kein Ton zu spät.

```ignore
const A: u16 = sid::frequency(440, PAL_HZ);
sid::start_note(Voice::V1, A, sid::VoiceControl::TRIANGLE);
```
