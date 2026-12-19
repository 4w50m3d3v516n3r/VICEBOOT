# Eine Demo: Teile, Nahtstellen, Musik {#a-demo-parts-joins-music}

[`c64::demo`] ([`Part`](demo::Part), [`Until`](demo::Until), [`Step`](demo::Step), [`run`](demo::run), [`Blank`](demo::Blank), [`darker`](demo::darker)), [`irq::frames`], [`sound::music_time`] · Code:
[`c64-rs/c64/src/demo.rs`](../../../../c64-rs/c64/src/demo.rs), die Zähler in [`c64-rs/c64-irq/asm/entry.s`](../../../../c64-rs/c64-irq/asm/entry.s) und [`c64-rs/c64-sound/asm/player.s`](../../../../c64-rs/c64-sound/asm/player.s) ·
Test: `c64rs-loader_demo` (PAL und beide NTSC-Maschinen) · Beispiel [`little_demo`](../../../../c64-rs/c64/examples/little_demo.rs) · Entscheidung: [ADR 0074](../../../adr/0074-demo-framework.md)

![Das Beispiel `little_demo`: Farbbalken, während der Sonnenuntergang lädt, der Sonnenuntergang, der zu Schwarz verblasst, und das Ende](../../../../c64-rs/c64/examples/little_demo.png)

## Was Sie sehen {#what-you-see}

Eine Demo der C64-Szene ist eine Show: ein Logo, ein Bild, ein Scroller, ein Würfel, die Credits, mit einem
Musikstück von der ersten bis zur letzten Sekunde. Die Effekte bekommen den Applaus, aber was eine Demo *fertig*
wirken lässt, sind die Nahtstellen dazwischen. Das Bild wechselt genau, wenn das Schlagzeug einsetzt. Der nächste
Teil ist schon da, wenn der alte verblasst, obwohl das Diskettenlaufwerk fünfzehn Sekunden brauchte, um ihn zu
laden. Und die Musik stolpert nie.

`little_demo` zeigt das in drei Teilen: Farbbalken, die durch den Rahmen scrollen, während der Sonnenuntergang
lädt, der Sonnenuntergang selbst, der Schritt für Schritt zu Schwarz verblasst, und das Ende. Die Musik spielt die
ganze Zeit; die Teile wechseln bei ihren Momenten 900 und 1500.

## Teile und ihre fünf Schritte {#parts-and-their-five-steps}

Die meisten Demogruppen schreiben früher oder später ihr eigenes Framework. Das bekannteste öffentliche ist
Spindle von lft (Linus Åkesson), und sein Handbuch (das *Spindle Operator's Handbook*, Kapitel "Effect linking
framework") beschreibt einen Lebenszyklus, in dem jeder Teil bis zu sechs Routinen hat: `prepare`, `setup`,
`interrupt`, `main`, `fadeout` und `cleanup`. `c64::demo` folgt ihm eng, weil er richtig ist:

| Schritt | Spindle | Wann | Was er darf |
|---|---|---|---|
| `prepare` | prepare | während der Teil davor noch zu sehen ist | Dateien laden, entpacken, Tabellen bauen; keine VIC-Register und nichts von dem Speicher, den der Teil auf dem Bildschirm benutzt |
| `start` | setup (Interrupts aus) | der Wechsel | VIC-Register, Farben, die Rastertabelle: alles, was der Teil davor vielleicht anders hinterlassen hat |
| `run` | main | während der Teil zu sehen ist, immer wieder | im Hauptprogramm zeichnen (einen Würfel, einen Rotozoomer) |
| `fade` | fadeout | nach dem Ende des Teils, immer wieder, bis true | dunklere Farben, ein Vorhang, ein Bild, das wegrutscht |
| `stop` | cleanup | bevor der nächste Teil beginnt | einen NMI, einen Timer zurückgeben |

Spindles sechste Routine, `interrupt`, ist hier die Rastertabelle des Teils: `start` setzt sie mit
`irq::set_rasters`, und der Interrupt-Code wechselt beim nächsten Eintrag von der Tabelle des alten Teils zur neuen.
`start` läuft mit gesperrten Interrupts, damit kein Eintrag der alten Tabelle mehr kommt, nachdem der neue Teil
begonnen hat, sein Bild einzurichten.

### Laden, während die Show weiterläuft {#loading-while-the-show-goes-on}

Die Reihenfolge ist der Trick. Gleich nachdem ein Teil gestartet ist, ruft `run` das `prepare` des **nächsten**
Teils auf, und der Lader (`c64::loader`) arbeitet im Hauptprogramm, während die Raster-Interrupts des gezeigten
Teils weiterlaufen. Spindle macht es genauso: Es "prefers to load during parts that lack a main routine". Ein Teil,
der in `run` zeichnet (er sagt es mit `runs() -> true`), würde in der Zwischenzeit einfrieren, also wird für so
einen Teil der nächste erst nach seinem Ausblenden vorbereitet, wenn sich nichts mehr bewegt.

Was dürfen sich zwei benachbarte Teile teilen? Spindle verlangt von jedem Teil, seine Speicherseiten anzugeben, und
fügt einen leeren Teil ein, wenn zwei zusammenstoßen. Hier ist das Ihre Aufgabe: Braucht das `prepare` des nächsten
Teils Speicher, den der gezeigte Teil benutzt, setzen Sie ein `demo::Blank` dazwischen. Es schaltet den Bildschirm
aus, so dass die ganze Zeit dem Lader gehört, und es lässt eine eigene Rastertabelle laufen, damit sein
`Until::Frames` zählt.

## Wann ein Teil endet {#when-a-part-ends}

`Until` ist die zweite Spalte von Spindles Skript:

- `Until::Space`: Während Sie an einem Teil arbeiten, sehen Sie ihn sich an, so lange Sie wollen. Eine Taste, die
  schon gedrückt war, als der Teil begann, zählt erst, nachdem sie losgelassen wurde, damit ein langer Druck nicht
  drei Teile überspringt. (Der Feuerknopf von Joystick 1 hängt am selben Draht wie die Leertaste, auf jedem C64.)
- `Until::Frames(n)`: so viele Bilder ab dem Start des Teils.
- `Until::Music(moment)`: wenn die Musik diesen Moment erreicht hat. Das benutzt eine fertige Demo.
- `Until::Done`: wenn das `run` des Teils es sagt; für einen Teil ohne `run` nie: der letzte Teil.

Gibt das `run` eines Teils `true` zurück, endet er unter jeder Bedingung: eine Animation, die bis zu ihrem Ende
gespielt hat.

### Zwei Uhren, die keinen Schlag verpassen {#two-clocks-that-never-miss-a-beat}

Eine Schleife, die auf eine Rasterzeile wartet, verpasst Bilder, während das Hauptprogramm lädt oder zeichnet.
Deshalb werden beide Uhren von Interrupts gezählt:

- `irq::frames()` zählt die Runden der Rastertabelle: Der Eintrags-Code zählt eins hinzu, nach dem Handler des
  letzten Eintrags der Tabelle. Danach, nicht davor: Die erste Version zählte vor dem Handler, und diese 9 Takte
  machten den letzten Eintrag jeder Tabelle zu spät. `fx_sides` schlug fehl, und fünf Bilder von Beispielen
  verschoben sich. Jetzt zahlt jeder gewöhnliche Eintrag nach seinem Handler etwa 14 Takte, ein direkter 9 am
  Ende des Bilds (gezählt in `entry.s`). Sie steht still, solange keine Tabelle läuft; deshalb hat `Blank` eine.
- `sound::music_time()` zählt die Momente des `SidTune`, der spielt: jedes Mal, wenn seine Abspielroutine
  aufgerufen wird. Ein Stück, das für PAL gemacht ist, wird auf jedem C64 50-mal pro Sekunde aufgerufen (der Timer
  des Players läuft mit der Geschwindigkeit des Stücks), also ist der Moment, in dem das Schlagzeug einsetzt, auf
  PAL und NTSC dieselbe Zahl, obwohl NTSC 60 Bilder pro Sekunde hat.

Beide werden gelesen, ohne Interrupts zu sperren (oberes Byte, unteres Byte, noch einmal oberes Byte), denn das
Hauptprogramm fragt immer wieder, und jeder gesperrte Augenblick würde einen Raster-Eintrag verzögern.

Warum nicht warten, bis die Musik etwas *schreibt*? Spindles einfachste Bedingung wartet, bis eine Adresse im
Player einen Wert enthält, und sein Handbuch warnt, das sei "somewhat brittle: If there are read errors, loading
might take longer than usual, and the playroutine will keep going and may eventually update the address a second
time. Then, by the time the condition is actually checked, it will be too late, and the trackmo will hang
forever." Einen Zähler, der nur wächst, kann man nicht verpassen: `Until::Music` wartet auf *mindestens* seinen
Moment. Ein Teil, der spät kommt, bekommt weniger Zeit, und der nächste beginnt wieder auf seinem Schlag.
(Spindles robuste Antwort ist eine Verriegelung, die die Musik anhält, bis der Teil bereit ist; wir lassen die
Musik weiterlaufen und kürzen den Teil.)

## Übergänge {#transitions}

- `demo::darker(color)`: die Farbe eine Stufe dunkler, von jeder Farbe aus höchstens 4 Stufen bis Schwarz, nach der
  Helligkeit, die der VIC seinen Farben gibt, mit einem Farbton nahe dem der Farbe selbst, wo es einen gibt: Weiß
  geht über die Grautöne, Gelb über Orange und Braun, Cyan über die Blautöne. Die Helligkeit ist Peptos Tabelle
  (Stufen von 32: Schwarz 0, Blau und Braun 8, Rot und Dunkelgrau 10, Lila und Orange 12, Grau und Hellblau 15, Grün
  und Hellrot 16, Hellgrau und Cyan 20, Gelb und Hellgrün 24, Weiß 32), gemessen an allen VIC-Revisionen nach der
  ersten; der Test prüft jede Farbe daran. Der allererste VIC hatte nur vier Stufen, und dort sind Rot und Braun
  gleich hell: Dieser eine Schritt wird nicht dunkler.
- Ein Koala-Bild blendet damit in vier Schritten aus: Jedes Byte seiner Bildschirmfarben enthält zwei Farben, also
  dunkelt eine Tabelle von 256 Bytes, beim Kompilieren erstellt, beide auf einmal ab; das Farb-RAM und der
  Hintergrund folgen.
- `demo::Blank`: eine schwarze Pause.

## Speicher: was einer Demo zuerst ausgeht {#memory-what-a-demo-runs-out-of-first}

`little_demo` hat 43 KB Programm (die C64-Laufzeit mit ihrem Fehlerbildschirm, der Lader, der Musik-Player, die
Teile). Ein Koala-Bild hat 10.003 Bytes, und seine Punkte müssen sowieso bei `$E000` landen. Also liegt das Bild als
zwei Dateien auf der Diskette: die 8.000 Bytes Punkte, direkt nach `$E000` geladen (das RAM unter dem KERNAL:
Schreibzugriffe gehen dorthin, und der VIC sieht immer RAM), und 2.001 Bytes Farben. Das Musikstück wurde für
`$BC00` gemacht, oberhalb des Programms und der Farben (`tools/make_sid.py --address BC00`). Die erste Version
hielt die ganze Datei in beanspruchtem Speicher und legte das Stück nach `$A000`: Das Programm selbst reichte bis
`$AFF8`, und `SidTune::play` stoppte mit seiner Meldung.

## Gemessen {#measured}

Auf PAL, NTSC und altem NTSC (`c64rs-loader_demo`):

| Was | PAL | NTSC | altes NTSC |
|---|---|---|---|
| Schritte von drei Teilen in Spindles Reihenfolge (auch: nächster Teil nach dem Ausblenden eines Teils vorbereitet, der zeichnet, `fade` bis true, `run` während des Ausblendens) | wie erwartet | wie erwartet | wie erwartet |
| `Until::Frames(10)`, von `start` bis zum ersten `fade` | 10 | 10 | 10 |
| 50 Bilder, durch Beobachten der Rasterzeile gezählt, laut `irq::frames` | 50 | 50 | 50 |
| Takte eines Bilds (daraus; mit einem Timer gemessen, genau 19.656, 17.095 und 16.768) | 19.656 | 17.096 | 16.770 |
| Das Hauptprogramm 7 Bilder lang beschäftigt, ohne hinzusehen: `irq::frames` | 7 | 7 | 7 |
| 100 Momente eines PAL-Stücks, in Takten (erwartet je 1/50 s: 1.965.600 / 2.040.400) | 1.965.328 | 2.040.080 | 2.040.080 |
| `Until::Music`: zu spät um | 0 | 0 | 0 |
| `Until::Space`: schon vorher gehalten, nach 10 Bildern losgelassen, nach 20 gedrückt: endet nach | 20 | 20 | 20 |
| Eine Datei von 507 Bytes, im `prepare` des zweiten Teils geladen, während der erste zu sehen ist: Bilder | 80 | 97 | 99 |
| `Blank` mit `Until::Frames(5)`: Bildschirm aus, Rahmen in seiner Farbe | 5 Bilder | 5 Bilder | 5 Bilder |

Die Leertaste drückt im Test CIA 1 selbst: Leitung 4 ihres Ports B, auf Ausgang mit 0 geschaltet, was das Lesen der
Tastatur nicht von einer Taste unterscheiden kann.

## Benutzung {#using-it}

```text
struct Logo;
impl demo::Part for Logo {
    fn start(&mut self) {
        vic::BORDER.write(Color::Black);
        irq::set_rasters(&LOGO_RASTERS);
    }
}

let mut loader = Loader::install().unwrap();
MUSIC.play();
demo::run(
    &mut [
        demo::Step::new(&mut Logo, Until::Music(400)),
        demo::Step::new(&mut picture, Until::Music(1200)), // loads while the logo shows
        demo::Step::new(&mut end, Until::Done),
    ],
    Some(&mut loader),
);
```

## Grenzen {#limits}

- Ein Programm: Der Code der Teile liegt von Anfang an ganz im Speicher; nur ihre Daten werden geladen. Eine Demo,
  die größer ist als der Speicher, braucht Teile, die ihren Code laden, wie es Spindle und Bitfire tun (Bitfire:
  "any code in the memory can be overwritten, except the resident part of the loader during the
  loading-operation").
- Kein angegebener Speicher: Zwei Teile, die denselben Speicher brauchen, brauchen ein `Blank` dazwischen, nach
  Ihrem Urteil.
- Die Musik spielt vom Timer von CIA 1, nicht von einer Rasterzeile. Während einer langen Strecke mit gesperrten
  Interrupts (die Rasterzeilen eines FLI-Teils, das `start` eines Teils) wartet ein Abspielaufruf, bis sie endet;
  auf PAL hat der Timer eines PAL-Stücks die Periode eines Bilds und kommt jedes Mal in derselben Rasterzeile, auf
  NTSC wandert er durch das Bild. Niemand hat es sich angehört.
- `music_time` zählt für einen `SidTune`, nicht für die eigenen `Tune`s des SDK.
- Nicht auf einem echten C64 getestet.

## Quellen {#references}

- Linus Åkesson (lft), *Spindle Operator's Handbook*, Rev. 2, Spindle 3.1, Teil II "Effect linking framework":
  http://linusakesson.net/software/spindle/v3manual.pdf (gelesen; der Lebenszyklus, die Bedingungen des Skripts,
  Musik und ihre Synchronisierung; "Go ahead and use this in your demos!").
- Bitfire von bboxy, `readme.txt`: https://github.com/bboxy/bitfire (BSD-3-Clause): ein Bildzähler, "bumped each
  frame", Musik einmal pro Bild aufgerufen, `setup_sync` / `sync`, um das Laden mit einem Timer zu überbrücken.
- Pepto, "Calculating the color palette of the VIC II", v1, Feb. 2017: https://www.pepto.de/projects/colorvic/
  (gelesen; die Helligkeitsstufen beider VIC-Revisionen; keine Lizenz angegeben, nur die Zahlen werden benutzt).
