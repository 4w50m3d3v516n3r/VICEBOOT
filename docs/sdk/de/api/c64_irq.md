<!-- c64_irq: deutsch -->
<!-- entry: c64_irq en:bf9cff0db6221309 -->
Funktionen, die der C64 von selbst aufruft: in einer genau bestimmten Zeile des Bildes oder viele
Male pro Sekunde.

# Was ein Interrupt ist {#what-an-interrupt-is}

Ihr Programm läuft von oben nach unten. Ein **Interrupt** hält es kurz an, ruft eine
Funktion auf (den **Handler**) und lässt es dann weiterlaufen, als wäre nichts gewesen. Musik,
die weiterspielt, während das Spiel läuft, zwei Hintergrundfarben auf einem Bildschirm, mehr als
acht Sprites: All das wird mit Interrupts gemacht.

# Zwei Farben auf einem Bildschirm {#two-colours-on-one-screen}

Der VIC zeichnet das Bild Zeile für Zeile. Ein **Raster-Interrupt** kommt, wenn er eine
bestimmte Zeile erreicht: Ändern Sie dort die Farbe, und der Rest des Bildes hat die neue.
Dies ist ein vollständiges Programm:

```ignore
// Two background colours on one screen: a blue sky and green grass.
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// The C64 calls these two functions in every frame, at the lines in TABLE.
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
    screen::set_text_color(Color::White);
    screen::clear();
    irq::set_rasters(&TABLE);

    // The main program knows nothing about the colours and goes on.
    let mut seconds = 0u16;
    loop {
        screen::move_to(12, 5);
        print!("{seconds} seconds");
        vic::wait_frames(50);
        seconds += 1;
    }
}
```

[`Raster::new`] macht einen Eintrag der Tabelle, [`set_rasters`] startet sie. Zeile 51 ist
die erste des Bildschirms, 250 die letzte ([`vic::FIRST_LINE`], [`vic::LAST_LINE`]); darüber und
darunter liegt der Rahmen. Die Seite „Interrupts und der Rasterstrahl" im Leitfaden erzählt die
ganze Geschichte, mit Bildern.

# Viele Male pro Sekunde {#many-times-per-second}

- In jedem Bild, 50-mal pro Sekunde (60-mal bei NTSC): eine Tabelle mit einem Eintrag, zum
  Beispiel in Zeile 251, unterhalb des Bildschirms. Das ist der Ort für Musik und für alles,
  was sich bewegt.
- In jedem anderen Tempo: ein [`Timer`] und [`set_cia1_handler`]. Das Beispiel `stopwatch`
  zeigt es.
- Für [`frames`], [`critical`] und die anderen Funktionen müssen Sie nichts einrichten:
  [`install`] geschieht von selbst.

# Regeln für Handler {#rules-for-handlers}

1. **Schreiben Sie `extern "C" fn name()`.** Der Interrupt-Code ist Assembler und ruft
   Funktionen so auf, wie C es tut.
2. **Seien Sie schnell.** Ein Bild hat auf einem PAL-C64 19.656 Takte (312 Zeilen zu 63),
   auf einem NTSC-C64 17.095 (263 zu 65), für alles. Solange ein Handler läuft, steht das
   Hauptprogramm still, und andere Interrupts warten.
3. **Teilen Sie Variablen mit [`zero_page!`](c64_mem::zero_page)** oder
   [`ZeroPage`]. Hat ein geteilter Wert mehr als ein Byte, liest und schreibt das Hauptprogramm
   ihn innerhalb von [`critical`].
4. **Geben Sie nichts aus** und belegen Sie keinen Speicher in einem Handler: Das Hauptprogramm
   könnte gerade mitten in derselben Sache sein.
5. **Ändern Sie `$D011`** (Bildschirm an/aus, vertikales Scrollen) **mit
   [`modify_control1`]**, solange Raster-Interrupts laufen, auch im Hauptprogramm.

Wenn der Bildschirm flackert oder das Programm hängt, braucht meistens ein Handler zu lange.

# Wann genau startet ein Handler? {#when-exactly-does-a-handler-start}

4 bis 5 Zeilen nach dem Beginn seiner Zeile (allein der Einsprungcode braucht etwa 300 Takte,
bevor er den Handler aufruft), und nicht immer nach derselben Zeit: Sie schwankt um etwa eine Zeile.
Um eine Farbe genau zwischen zwei Zeichen zu wechseln oder den Rahmen zu öffnen, nehmen Sie
[`Raster::stable`]: Dessen Handler startet in jedem Bild im selben Takt. Das
Beispiel `stable_split` zeigt den Unterschied.

# Für Experten {#for-experts}

- Funktioniert mit eingeblendetem KERNAL (Vektor $0314; sein 60-Hz-Interrupt läuft weiter, also
  funktionieren Tastatur und Uhr) und ohne ihn (nach [`c64_mem::prepare!`], Vektor $FFFE).
- Handler laufen mit gesperrten IRQs, auf einem eigenen Stack von 256 Bytes ([`irq_stack_used`]).
  Der Einsprungcode ist Assembler und sichert, was kompiliertes Rust benutzt (A, X, Y und 20 Bytes
  der Register des Compilers); die Taktzahlen stehen in `asm/entry.s`. Ein Interrupt kostet
  etwa 400 bis 500 Takte, auch wenn sein Handler nichts tut. Der Einsprungcode programmiert die
  nächste Zeile, bevor er den Handler aufruft; ein langsamer Handler verzögert also den nächsten,
  aber es geht keiner verloren.
- Keine KERNAL-Aufrufe in Handlern.
- NMIs: [`set_nmi_handler`].

<!-- entry: c64_irq::MIN_DISTANCE en:83590961b5683d4a -->
Der kleinste Abstand zwischen zwei Zeilen einer Rastertabelle, 4 Zeilen: Wenn der Interrupt eines
Eintrags kommt, vergehen bis zu 3 Zeilen, bevor der Einsprungcode dem VIC die Zeile des nächsten
Eintrags mitgeteilt hat: Der Prozessor beendet, was er gerade tut, der 60-Hz-Interrupt des KERNALs
kommt vielleicht zuerst, und der Einsprungcode selbst braucht etwa 150 Takte bis dorthin (166 mit
eingeblendetem KERNAL; `asm/entry.s`). Eine so nahe Zeile wäre schon vorbei.

[`set_rasters`] bricht ab, wenn zwei Einträge näher beieinander liegen. Der Interrupt eines
[`Raster::stable`]-Eintrags kommt 8 Zeilen vor seiner Zeile: Zählen Sie von dort.

```ignore
extern "C" fn white() {
    vic::BORDER.write(Color::White);
}
extern "C" fn black() {
    vic::BORDER.write(Color::Black);
}
// The narrowest bar you can make with two entries. Its edges tremble by about
// a line: Raster::stable makes them exact.
static BAR: [Raster; 2] = [Raster::new(100, white), Raster::new(100 + irq::MIN_DISTANCE, black)];
irq::set_rasters(&BAR);
```

<!-- entry: c64_irq::Raster en:6dce043c7fb20f5d -->
Ein Eintrag einer Rastertabelle: eine Zeile des Bildes und die Funktion, die dort aufgerufen wird.

Machen Sie Einträge mit [`Raster::new`] (der Handler startet 4 bis 5 Zeilen nach der Zeile) oder
[`Raster::stable`] (in jedem Bild im selben Takt), legen Sie sie in ein `static`-Array, die Zeilen
aufsteigend, und starten Sie es mit [`set_rasters`]. Beide sind `const fn`: Eine Zeile, die es nicht
gibt, ist schon beim Kompilieren des Programms ein Fehler. Jeder Eintrag hat 8 Bytes.

```ignore
extern "C" fn sky() {
    vic::BACKGROUND0.write(Color::LightBlue);
}
extern "C" fn ground() {
    vic::BACKGROUND0.write(Color::Green);
}
static TABLE: [Raster; 2] = [Raster::new(40, sky), Raster::new(180, ground)];
irq::set_rasters(&TABLE);
```

<!-- entry: c64_irq::Raster::line en:d4e5707fae7e8702 -->
Die Zeile, für die dieser Eintrag gilt: die `line`, die [`Raster::new`] oder
[`Raster::stable`] bekommen hat. (Der Interrupt eines stabilen Eintrags kommt 8 Zeilen früher;
dies ist trotzdem die Zeile, in der sein Handler startet.)

```ignore
extern "C" fn music() {}
assert_eq!(Raster::new(250, music).line(), 250);
assert_eq!(Raster::stable(100, music).line(), 100);
```

<!-- entry: c64_irq::Raster::new en:f711f9c9ed00eae8 -->
Ein Eintrag, der `handler` aufruft, wenn der VIC `line` erreicht: für eine Farbe, die dort
wechselt, für Musik oder für Bewegung einmal pro Bild. Für einen Wechsel mitten in einer
Zeile, der nicht zittern darf, nehmen Sie [`Raster::stable`].

So funktioniert es: Der VIC vergleicht die Zeile, die er gerade zeichnet, mit einer Zahl in seinen
Registern ($D012 und Bit 7 von $D011 für Zeilen ab 256) und unterbricht den Prozessor, wenn
beide gleich sind. Der Handler startet 4 bis 5 Zeilen später, nachdem der Einsprungcode die
Register gesichert hat (`asm/entry.s`). Diese Zeit schwankt von Bild zu Bild um etwa eine
Zeile: Der Prozessor beendet zuerst den Befehl, in dem er gerade ist, und der VIC liest vielleicht
gerade eine *Bad Line*, in der er den Prozessor für etwa 40 Takte anhält, um die nächste
Textzeile zu holen.

Zeilen: 51 ist die erste des Bildschirms, 250 die letzte. Alle zusammen: 0 bis 311 auf einem
PAL-C64, 0 bis 262 auf einem NTSC-C64. Bleiben Sie unter 262, wenn ein Programm auf beiden laufen
soll: Eine Zeile, die es nicht gibt, kommt nie, und die Einträge danach auch nicht.

Bricht ab, wenn `line` 312 oder mehr ist; in einem `static` wie hier wird das Programm dann nicht
kompiliert.

```ignore
extern "C" fn move_everything() {}
static TABLE: [Raster; 1] = [Raster::new(251, move_everything)];
irq::set_rasters(&TABLE);
```

Siehe auch [`MIN_DISTANCE`], den kleinsten Schritt von der Zeile eines Eintrags zur nächsten.

<!-- entry: c64_irq::Raster::stable en:13f7b911f6fd7607 -->
Ein Eintrag, dessen Handler in jedem Bild in genau demselben Takt startet, sodass ein Wechsel
mitten in einer Zeile nicht zittert. Rufen Sie [`start_stable_timer`] einmal vor
[`set_rasters`] auf.

`line` ist 8 bis 256, oder auf einem PAL-C64 264 bis 311. Er kostet 8 Zeilen Rechenzeit:
Sein Interrupt kommt 8 Zeilen vor `line`, und der Einsprungcode wartet auf den richtigen
Moment. Das Beispiel `stable_split` ist ein vollständiges Programm.

So funktioniert es: [`start_stable_timer`] hat einen Timer von CIA 2 eingerichtet, der die
Takte jeder Zeile im Gleichschritt mit dem Rasterstrahl zählt. Der Einsprungcode liest ihn und wartet
den Rest der Zeile ab, Takt für Takt (`asm/stable.s`).

Bricht ab, wenn `line` unter 8 liegt, 257 bis 263 ist oder 312 und mehr; in einem `static` wie hier
wird das Programm dann nicht kompiliert. [`set_rasters`] bricht ab, wenn [`start_stable_timer`]
nicht aufgerufen wurde.

```ignore
extern "C" fn split() {
    vic::BACKGROUND0.write(Color::Red);
}
static TABLE: [Raster; 1] = [Raster::stable(100, split)];
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

Für Experten: Der erste Befehl des Handlers beginnt 3 Takte, bevor $D012 `line` zeigt. Was der
Handler tut, ist nur so stabil wie sein eigener Code: keine Verzweigungen, die von wechselnden
Daten abhängen; schreiben Sie ihn in Assembler, oder prüfen Sie den kompilierten Code.

Direkt nach einer Bad Line (der ersten Zeile einer Textzeile, 51, 59, ... 243) startet der Handler
**eine Zeile später**, im selben Takt, in jedem Bild: für `line` 52, 60, ... 244.
Die Einträge von `c64::copper` sind dort ebenfalls genau. Sprites in der Zeile vor `line` können den
Start verschieben, in jedem Bild gleich. Wenn ein anderer Handler oder Sprites in allen 8 Zeilen ihn
verspäten, startet er im richtigen Takt einer späteren Zeile. Ein NMI in der letzten Zeile davor
verschiebt diesen einen Start.

<!-- entry: c64_irq::Timer en:63703ef96b9f9c2c -->
Die vier Timer, die eine Funktion von Ihnen aufrufen können. **Nehmen Sie `B1`**, er ist in jedem
Programm frei, und geben Sie ihm mit [`set_cia1_handler`] eine Funktion.

Ein Timer zählt Takte: etwa eine Million pro Sekunde ([`PAL_HZ`], [`NTSC_HZ`]).
`PAL_HZ / 100` Takte sind eine Hundertstelsekunde.

Jeder der beiden CIA-Chips des C64 hat zwei Timer, A und B. Die von CIA 1 ($DC00) rufen
die Funktion von [`set_cia1_handler`] mit einem IRQ auf, einem Interrupt, der wartet, solange
[`critical`] läuft; die von CIA 2 ($DD00) rufen die von [`set_nmi_handler`] mit einem
NMI auf, den nichts aufhält. [`Timer::start`] und [`Timer::stop`] funktionieren für alle vier.

```ignore
use c64::cia::CiaInterrupts;
use c64::irq::Timer;

static TICKS: mem::ZeroPage<u16> = mem::ZeroPage::new(0);
extern "C" fn tick(_: CiaInterrupts) {
    TICKS.set(TICKS.get().wrapping_add(1));
}

irq::set_cia1_handler(Some(tick));
Timer::B1.start(PAL_HZ / 100, true); // 100 times per second

// The two timers of CIA 2 have a function of their own.
extern "C" fn flash(_: CiaInterrupts) {
    vic::BORDER.modify(|c| Color::from_nibble(c as u8 + 1));
}
irq::set_nmi_handler(Some(flash));
Timer::A2.start(PAL_HZ / 50, true);
Timer::B2.start(PAL_HZ / 20, false); // once, in a 20th of a second

Timer::A1.stop(); // the KERNAL's: now it doesn't look at the keyboard any more
```

<!-- entry: c64_irq::Timer::A1 en:1389cae15ad3273c -->
Timer A von CIA 1: Er gehört dem KERNAL, zum Abfragen der Tastatur. Frei nur in
Programmen ohne KERNAL, und nicht, während `c64::sound` spielt: Er zählt auch dafür die Zeit. Ruft
die Funktion von [`set_cia1_handler`] auf.

<!-- entry: c64_irq::Timer::A2 en:4066e72c6830280f -->
Timer A von CIA 2: frei. Ruft die Funktion von [`set_nmi_handler`] auf.

<!-- entry: c64_irq::Timer::B1 en:d11b80fa111d60d7 -->
Timer B von CIA 1: frei, außer während ein Diskettenlaufwerk oder die Datasette arbeitet: Dann
benutzt ihn der KERNAL, und danach steht er still. Starten Sie ihn mit [`start`](Timer::start) neu. Ruft
die Funktion von [`set_cia1_handler`] auf.

<!-- entry: c64_irq::Timer::B2 en:15a1fd5b9a7cffc1 -->
Timer B von CIA 2: frei, wenn Sie [`start_stable_timer`] nicht benutzen. Ruft die Funktion von
[`set_nmi_handler`] auf.

<!-- entry: c64_irq::Timer::start en:ef0569985d8ed3ae -->
Startet den Timer. Nach `cycles` Takten (2 bis 65536) ruft er den Handler auf:
mit `repeat` immer wieder, sonst einmal.

65.536 Takte sind etwa 1/15 Sekunde; für etwas Langsameres zählen Sie im Handler mit.
Gehen Sie nicht weit unter 1.000: Ein Interrupt kostet etwa 400 Takte und mehr, auch wenn
der Handler nichts tut (`asm/entry.s`). Bricht ab, wenn `cycles` außerhalb des Bereichs liegt.

Er hält den Timer an, lädt ihn mit `cycles - 1` (die CIA zählt bis 0 herunter und beginnt
einen Takt später von vorn), schaltet seinen Interrupt ein und startet ihn. Der Timer zählt die
Takte des Prozessors, und die laufen bei NTSC ein wenig schneller: Für dasselbe Tempo auf beiden
rechnen Sie auf einem PAL-C64 mit [`PAL_HZ`] und auf einem NTSC-C64 mit [`NTSC_HZ`].

```ignore
use c64::irq::Timer;
Timer::B1.start(PAL_HZ / 200, true); // 200 times per second (on PAL)
```

<!-- entry: c64_irq::Timer::stop en:f7cf4d3109855534 -->
Hält den Timer an: Der Handler wird für ihn nicht mehr aufgerufen. Sein Interrupt wird in der
CIA abgeschaltet, und er hört auf zu zählen. [`start`](Timer::start) startet ihn wieder.

```ignore
irq::Timer::B1.stop();
```

<!-- entry: c64_irq::critical en:83d8bb2070897cf4 -->
Führt `f` aus, ohne unterbrochen zu werden: zum Lesen oder Ändern eines Werts von mehr als einem
Byte, den auch ein Handler benutzt.

Ohne das könnte der Handler dazwischenkommen, und Sie bekommen das erste Byte von vor und das
zweite von nach seiner Änderung. Werte von einem Byte brauchen es nicht.

Es setzt das Interrupt-Flag des Prozessors (`sei`) und stellt es danach wieder her, wie es war;
Aufrufe lassen sich also verschachteln. Interrupts, die währenddessen kommen, gehen nicht verloren,
sie warten: Halten Sie `f` kurz, sonst startet ein Raster-Handler zu spät, und man sieht es im
Bild. NMIs ([`set_nmi_handler`]) kommen trotzdem. Dasselbe wie [`c64_mem::without_irqs`].

```ignore
zero_page! { static SCORE: u16 = 0; } // a handler adds points
let score = irq::critical(|| SCORE.get());
irq::critical(|| SCORE.set(0)); // a new game
```

<!-- entry: c64_irq::frames en:95dcbaef233678a8 -->
Bilder seit dem Programmstart, gezählt von den Raster-Interrupts: eines jedes Mal, wenn die
Tabelle von [`set_rasters`] ihre nächste Runde beginnt, 50 pro Sekunde bei PAL, 60 bei NTSC. Nach
65.535 beginnt es wieder bei 0, vergleichen Sie also mit `wrapping_sub`. Es steht still, solange
keine Tabelle läuft.

Anders als eine Schleife, die auf eine Zeile wartet ([`vic::wait_frames`]), verpasst es kein Bild,
während das Hauptprogramm beschäftigt ist: Das braucht eine Demo, um ihre Teile pünktlich zu
wechseln (`c64::demo`).

Gezählt wird nach dem Handler des letzten Eintrags der Tabelle, es verzögert also keinen Eintrag.
Die Kosten, nach den in `asm/entry.s` gezählten Takten: 17 Takte nach dem Handler jedes Eintrags,
8 weitere nach dem letzten. Das Lesen sperrt keinen Interrupt: Ändert sich der Zähler zwischen
seinen beiden Bytes, liest es noch einmal.

```ignore
let start = irq::frames();
while irq::frames().wrapping_sub(start) < 100 {
    // two seconds on PAL
}
```

<!-- entry: c64_irq::install en:87eb1ba8e092f892 -->
Bereitet den C64 auf die Interrupts dieses Crates vor. Sie müssen es nicht aufrufen:
[`set_rasters`], [`set_cia1_handler`] und [`set_vic_handler`] tun es, wenn nötig. Ein
zweiter Aufruf tut nichts.

Wählen Sie die Speicheraufteilung vorher (`c64_mem::prepare!`), und blenden Sie den KERNAL
danach nicht dauerhaft ein oder aus; [`c64_mem::with`] ist in Ordnung.

```ignore
irq::install();
```

Für Experten: Übernimmt den IRQ-Vektor, $0314, solange der KERNAL eingeblendet ist, $FFFE, solange
er ausgeblendet ist, und merkt sich den alten für [`uninstall`]. Schaltet die Interrupts des VIC
ab ($D01A) und füllt den Stack der Handler mit einem Muster für [`irq_stack_used`]. Mit
dem KERNAL läuft dessen 60-Hz-Interrupt weiter (siehe [`set_kernal_tick`]). In einem Programm mit
`c64::main!` läuft [`uninstall`] am Ende von selbst.

<!-- entry: c64_irq::irq_stack_used en:2e523f0470962a9b -->
Wie viel ihres Stacks von 256 Bytes die Interrupt-Handler höchstens gebraucht haben. Kommt es
nahe an 256, nehmen Sie kleinere lokale Variablen in den Handlern: Was darüber hinausgeht,
zerstört andere Variablen.

Die IRQ-Handler (Raster, CIA 1, VIC) teilen sich einen eigenen Stack, getrennt von dem des
Hauptprogramms. [`install`] füllt ihn mit einem Muster, und diese Funktion zählt die Bytes,
die es nicht mehr haben (eine Schleife über bis zu 256 Bytes). Der NMI-Handler hat einen weiteren
Stack von 128 Bytes, der hier nicht mitgezählt wird.

```ignore
assert!(irq::irq_stack_used() < 200);
```

<!-- entry: c64_irq::modify_control1 en:6646c44baa0e69c6 -->
Ändert das VIC-Register [`CONTROL1`](vic::CONTROL1) bei $D011 (Bildschirm an oder aus,
Text oder Bitmap, 24 oder 25 Zeilen, vertikales Scrollen), während Raster-Interrupts laufen. Aus
dem Hauptprogramm oder aus einem Handler. `f` bekommt das Register, wie es ist, und gibt den neuen
Wert zurück, der sofort geschrieben wird.

```ignore
use c64::vic::Control1;
irq::modify_control1(|c| c - Control1::DISPLAY_ON); // screen off
irq::modify_control1(|c| c | Control1::DISPLAY_ON); // and on again
```

Warum nicht `vic::CONTROL1.modify`? Ein Bit dieses Registers ist zweierlei: Beim Lesen
gehört es zu der Zeile, die gerade gezeichnet wird; beim Schreiben zur Zeile des nächsten
Raster-Interrupts. Wer zurückschreibt, was er gelesen hat, schickt den Interrupt hin und wieder
in eine falsche Zeile. [`vic::set_scroll_y`] ist nicht besser, solange eine Tabelle läuft: Es
schreibt das Bit immer als 0, und das verschiebt einen Interrupt, der für Zeile 256 oder später
gedacht ist, um 256 Zeilen nach oben. Diese Funktion schreibt stattdessen das Bit der nächsten
Zeile der Rastertabelle, mit gesperrten IRQs ([`critical`]).

<!-- entry: c64_irq::nmi_missed en:0d8dbe64f1cce284 -->
Wie viele NMIs seit [`set_nmi_handler`] verloren gingen, weil der Handler noch mit dem vorigen
beschäftigt war. Ist das nicht 0, ist der Handler zu langsam oder der Timer zu schnell:
Lassen Sie den Timer langsamer laufen ([`Timer::start`]), oder machen Sie den Handler kürzer.
(Nach 255 beginnt es wieder bei 0.)

```ignore
use c64::cia::CiaInterrupts;
use c64::irq::Timer;

extern "C" fn sample(_: CiaInterrupts) {}
irq::set_nmi_handler(Some(sample));
Timer::A2.start(2000, true);
vic::wait_frames(50); // a second on PAL
assert_eq!(irq::nmi_missed(), 0); // none lost meanwhile
```

<!-- entry: c64_irq::set_cia1_handler en:5fc7009b849a9664 -->
Die Funktion, die aufgerufen wird, wenn [`Timer::B1`] (oder [`Timer::A1`]) abgelaufen ist: für
etwas, das viele Male pro Sekunde geschieht, in einem Tempo, das Sie wählen. `None` nimmt sie
wieder weg. Sie ersetzt die vorher gesetzte Funktion; den Timer selbst starten Sie mit
[`Timer::start`].

CIA 1, der Chip bei $DC00, der auch Tastatur und Joysticks abfragt, hat zwei Timer, die
Takte herunterzählen; bei 0 unterbrechen sie den Prozessor (ein IRQ, wie die Raster-Interrupts),
und diese Funktion wird aufgerufen. Sie läuft mit gesperrten IRQs, wie jeder Handler dieses
Crates.

```ignore
use c64::cia::CiaInterrupts;
use c64::irq::Timer;

zero_page! { static TICKS: u8 = 0; }
extern "C" fn tick(_why: CiaInterrupts) {
    TICKS.set(TICKS.get().wrapping_add(1));
}
irq::set_cia1_handler(Some(tick));
Timer::B1.start(PAL_HZ / 100, true); // 100 times per second
```

Für Experten: Das Argument enthält die Quellen, die seit dem letzten Interrupt ausgelöst haben.
Eine CIA meldet auch abgeschaltete Quellen, prüfen Sie also auf die, die Sie benutzen. Timer A
gehört dem KERNAL, solange er eingeblendet ist, und ruft den Handler dann nicht auf. Andere Quellen
werden mit [`Cia::enable_interrupts`] eingeschaltet.

<!-- entry: c64_irq::set_kernal_tick en:3d62d532003f6286 -->
Ob der KERNAL weiterhin die Tastatur abfragt und seine Uhr zählt, 60-mal pro Sekunde. Anfangs tut
er es. Abgeschaltet hat Ihr Programm ein paar Prozent mehr Rechenzeit (der Teil des KERNALs braucht
jedes Mal tausend Takte und mehr), aber die Tastatur ist tot, und die Uhr des KERNALs (TI, die
„Jiffies" bei $A0–$A2) steht still.

Keine Wirkung in einem Programm ohne KERNAL. (Der Teil des KERNALs läuft mit erlaubten Interrupts,
er verzögert also keine Raster-Interrupts.)

```ignore
irq::set_kernal_tick(false);
```

<!-- entry: c64_irq::set_mode en:ca110993790bbd20 -->
[`vic::set_mode`] für Programme mit Raster-Interrupts und für die Funktionen, die sie aufrufen.

Der Modus (Text, Bitmap, Multicolor, erweiterte Hintergrundfarben) steckt in zwei VIC-Registern,
$D011 und $D016. `vic::set_mode` liest $D011 und schreibt es zurück, was den nächsten
Raster-Interrupt in eine falsche Zeile schicken kann; diese Funktion ändert es über
[`modify_control1`]. Beide Register werden sofort geschrieben: Aus einem Handler aufgerufen,
wechselt der Modus in der Zeile dieses Handlers.

Halb Bild, halb Text: Das Beispiel `picture_and_text` ist ein vollständiges Programm.

```ignore
extern "C" fn picture() {
    irq::set_mode(vic::Mode::Bitmap);
}
extern "C" fn text() {
    irq::set_mode(vic::Mode::Text);
}
static TABLE: [Raster; 2] = [Raster::new(20, picture), Raster::new(150, text)];
irq::set_rasters(&TABLE);
```

<!-- entry: c64_irq::set_nmi_handler en:93db8aae78376b04 -->
Die Funktion, die für **NMIs** aufgerufen wird, Interrupts, die nichts aufhalten kann: die Timer
[`Timer::A2`] und [`Timer::B2`] und die RESTORE-Taste. `None` nimmt sie wieder weg.

Sie kann in jedem Moment kommen, auch mitten in einem anderen Handler und innerhalb von
[`critical`]. Das macht sie genau, gut zum Abspielen von aufgenommenem Klang, und schwierig: Teilen
Sie mit ihr nur Werte von einem Byte. Wenn Sie das nicht brauchen, nehmen Sie [`set_cia1_handler`].
Starten Sie die Timer mit [`Timer::start`] erst nach diesem Aufruf: Er schaltet zuerst die
Interrupts von CIA 2 ab.

Ihre Kosten: Der Einsprungcode braucht etwa 400 Takte rund um den Handler, auch wenn dieser nichts
tut (`asm/entry.s`).

```ignore
use c64::cia::CiaInterrupts;
use c64::irq::Timer;

zero_page! { static COUNT: u8 = 0; }
extern "C" fn on_nmi(why: CiaInterrupts) {
    if why.contains(CiaInterrupts::TIMER_A) {
        COUNT.set(COUNT.get().wrapping_add(1));
    }
}
irq::set_nmi_handler(Some(on_nmi));
Timer::A2.start(2000, true); // every 2000 clock cycles
```

**Halten Sie den Timer an, bevor Sie ein Diskettenlaufwerk benutzen.** Das Laufwerk sendet seine
Bits in seinem eigenen Tempo. Während Ihre Funktion läuft, gehen einige verloren, und der KERNAL
wartet für immer auf sie.

Für Experten: Das Argument enthält die Quellen von CIA 2, die ausgelöst haben; keine davon
bedeutet die RESTORE-Taste. Der Handler hat einen eigenen Stack von 128 Bytes. Ein NMI, der kommt,
während er läuft, wird in [`nmi_missed`] gezählt, nicht behandelt. Mit eingeblendetem KERNAL
(Vektor $0318) werden NMIs innerhalb eines [`c64_mem::with`], das den KERNAL ausblendet, quittiert,
erreichen aber den Handler nicht. RS232 und RUN/STOP+RESTORE funktionieren nicht, solange er
installiert ist.

<!-- entry: c64_irq::set_rasters en:2366c12c9423c32e -->
Startet eine Tabelle von Raster-Interrupts: Von jetzt an wird die Funktion jedes Eintrags in
jedem Bild aufgerufen, wenn das Bild ihre Zeile erreicht. Eine leere Tabelle hält sie an.

Die Regeln, die hier geprüft werden:

- Die Zeilen steigen auf, mit mindestens 4 von einer zur nächsten ([`MIN_DISTANCE`]).
  [`Raster::stable`]-Einträge beginnen 8 Zeilen vor ihrer Zeile; das zählt hier mit.
- Der erste Eintrag der Tabelle im nächsten Bild muss ebenfalls 4 Zeilen nach ihrem letzten liegen,
  wobei das Bild mit 262 Zeilen gerechnet wird, dem kürzesten, das es gibt (die ersten NTSC-C64):
  Mit dem ersten Eintrag in Zeile 10 darf der letzte höchstens in Zeile 268 liegen.
- Höchstens 255 Einträge.

Bricht ab, wenn die Tabelle eine davon verletzt oder wenn sie stabile Einträge hat und
[`start_stable_timer`] nicht aufgerufen wurde.

So funktioniert es: Die Funktion teilt dem VIC die Zeile des ersten Eintrags mit, der mindestens 4
Zeilen unter dem Strahl liegt (oder die des ersten der Tabelle), und schaltet seinen
Raster-Interrupt ein ($D012, $D01A). Von da an teilt der Einsprungcode (`asm/entry.s`) dem VIC jedes
Mal die Zeile des nächsten Eintrags mit, bevor er den Handler aufruft. Jeder Eintrag kostet etwa
500 Takte Einsprungcode rund um seinen Handler: 492 in `asm/entry.s` gezählt, 16 mehr mit
eingeblendetem KERNAL.

Sie können die Tabelle jederzeit ändern, auch aus einem Handler. Die Tabelle muss
`'static` sein: Der Einsprungcode liest sie in jedem Bild.

Ein Handler, der über die nächste Zeile hinaus läuft, verzögert den Handler dieser Zeile, aber
keiner geht verloren, solange nicht ein ganzes Bild vergeht.

```ignore
extern "C" fn music() {}
static TABLE: [Raster; 1] = [Raster::new(251, music)];
irq::set_rasters(&TABLE);
irq::set_rasters(&[]); // off
```

<!-- entry: c64_irq::set_vic_handler en:a777be73276ee3bf -->
Die Funktion, die aufgerufen wird, wenn Sprites einander oder das Bild berühren oder wenn ein
Lichtgriffel den Strahl sieht. `which` sagt, was Sie wissen wollen; `None` nimmt den Handler weg.

Der VIC bemerkt es beim Zeichnen: einen Punkt eines Sprites auf dem Punkt eines anderen Sprites
oder auf einem Punkt des Textes oder der Bitmap. Dann unterbricht er den Prozessor, und der Handler
läuft mit gesperrten IRQs. Auch der Raster-Interrupt gehört dem VIC, er bleibt aber bei
[`set_rasters`].

```ignore
use c64::vic::Interrupts;

extern "C" fn crash(_why: Interrupts) {
    vic::BORDER.write(Color::Red);
    let _who = vic::SPRITE_SPRITE_COLLISION.read(); // reading clears it
}
irq::set_vic_handler(Interrupts::SPRITE_SPRITE, Some(crash));
```

Lesen Sie das Kollisionsregister im Handler, wie hier: Bis dahin meldet der VIC keine weitere.
Oft ist es einfacher, es einmal pro Bild zu lesen und ohne Handler auszukommen.

(Das Argument enthält die Quellen, die ausgelöst haben. Die nicht in `which` enthaltenen werden
abgeschaltet; die Rastertabelle ist davon nicht betroffen.)

<!-- entry: c64_irq::start_stable_timer en:3a4d0d3538053a92 -->
Bereitet [`Raster::stable`] vor. Rufen Sie es einmal auf, vor [`set_rasters`].

Es vermisst diesen C64 und gibt die Takte pro Rasterzeile zurück: 63 auf einem PAL-C64,
65 auf einem NTSC-C64 (64 auf den allerersten NTSC-C64). So funktioniert es auf allen.

Dauert etwa 5 Bilder; Interrupts warten so lange, und Sprites sind währenddessen ausgeblendet. Von
da an ist [`Timer::B2`] belegt, bis [`uninstall`]. Bricht ab, wenn das Messen schiefgeht, und das
geschieht, wenn ein [NMI-Handler](set_nmi_handler) aktiv ist: Starten Sie diesen später.

```ignore
let cycles = irq::start_stable_timer();
println!("{}", if cycles == 63 { "PAL" } else { "NTSC" });
```

Für Experten: Timer B von CIA 2 zählt genau eine Rasterzeile, ausgerichtet am Strahl
(ADR 0041).

<!-- entry: c64_irq::uninstall en:deba0b7830137139 -->
Schaltet alle Interrupts dieses Crates ab: Rastertabelle, Timer, Handler.
Alles ist wie vor [`install`].

In einem Programm mit `c64::main!` geschieht das von selbst, wenn das Programm endet.

Es schaltet die Interrupts des VIC und die von CIA 1 ab, außer Timer A, der dem KERNAL
gehört; hält [`Timer::B2`] an, wenn [`start_stable_timer`] ihn benutzt hat; nimmt den NMI-Handler
weg ([`set_nmi_handler`]); und setzt den alten IRQ-Vektor wieder ein. Ein späteres
[`set_rasters`] oder `set_..._handler` installiert alles wieder.

```ignore
irq::uninstall();
```
