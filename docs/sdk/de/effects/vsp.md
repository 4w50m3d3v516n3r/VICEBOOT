# VSP: Der Bildschirm beginnt weiter hinten, und nichts bewegt sich {#vsp-the-screen-begins-further-on-and-nothing-moves}

[`c64::fx::vsp`] · Code: [`c64-rs/c64-fx/asm/vsp.s`](../../../../c64-rs/c64-fx/asm/vsp.s) · Test: `c64rs-fx_vsp`, Bildtest `fx_vsp` · Entscheidung: [ADR 0066](../../../adr/0066-vsp-agsp.md) ·
mit Crunch und Lücke: [AGSP](agsp.md)

![Der Bildtest `fx_vsp`: Der Bildschirm beginnt weiter hinten](../../../../c64-rs/tests/examples/fx_vsp.png)

## Was Sie sehen {#what-you-see}

Der ganze Bildschirm verschiebt sich seitlich um ganze Zeichen: Jede Zeile rutscht nach links, was an ihrem linken
Ende herausfällt, kommt am rechten Ende der Zeile darüber wieder herein, und die Farben wandern mit den Zeichen.
Um einen Bildschirm auf dem üblichen Weg um ein Zeichen zu scrollen, kopiert ein Programm 1.000 Bytes Zeichen und
1.000 Bytes Farben: etwa 20.000 Takte, die Zeit eines ganzen Bildes. VSP kopiert **nichts**. Es sagt dem VIC-II,
dass sein Bildschirm `chars` Zeichen weiter hinten im Speicher beginnt, mit einem einzigen Schreibzugriff auf
`$D011`, der im richtigen von 40 Takten landet. Das ist die "Variable Screen Position", der Trick hinter einigen
der schnellsten Scroll-Spiele des C64.

Er hat auch eine dunkle Seite, die diese Seite vollständig erklärt: Auf manchen C64 verfälscht er den Speicher.

## Der Trick: DMA-Verzögerung {#the-trick-dma-delay}

Christian Bauers Artikel über den VIC-II nennt ihn "DMA delay" (Abschnitt 3.14.6). Zur Erinnerung, wie der VIC eine
Textzeile beginnt (die vollständige Tabelle steht bei [FLD](fld.md)): In einer *Bad Line*, einer Rasterzeile, deren
unterste drei Bits gleich YSCROLL sind, geht der VIC in den Display-Zustand, verlangt in Takt 11 den Bus vom
Prozessor und liest in den Takten 14 bis 53 die 40 Zeichen der Zeile. Jedes zählt er in seinem Zähler `VC` mit. Am
Ende der Zeile, wenn ihr Zeilenzähler `RC` bei 7 steht, beginnt die nächste Zeile bei `VCBASE = VC`.

Machen Sie nun eine Rasterzeile **mittendrin** zur Bad Line: Der VIC ist im Idle-Zustand, und in Takt 14 + k passt
YSCROLL plötzlich.

- Der VIC geht sofort in den Display-Zustand und verlangt den Bus. Ab da liest er Zeichen, wie immer bis Takt 53,
  aber er hat spät angefangen: nur 40 − k Lesezugriffe, und `VC` zählt nur 40 − k.
- `RC` hat er nicht auf 0 gesetzt (das geschieht nur in Takt 13), also steht `RC` noch von der letzten Zeile auf 7.
  In Takt 58 ist die Zeile vorbei, und `VCBASE` übernimmt `VC`.

Die nächste Zeile beginnt 40 − k Zeichen weiter hinten, und jede Zeile danach ebenso. Der Bildschirm hat sich
verschoben; kein Byte wurde kopiert.

Unsere Routine tut das in der Rasterzeile direkt über der ersten Zeile (47 + YSCROLL, 50 mit dem üblichen Wert 3),
die nie eine sichtbare Zeile ist: Sie zeigt Schwarz (die Routine schreibt in ihrem Takt 2 einen ungültigen Modus,
ECM und Bitmap zugleich, und stellt in Takt 59 den alten Modus wieder her). Die erste Zeile beginnt dann eine
Rasterzeile später als gewöhnliche Bad Line, an der neuen Stelle.

**Gemessen in VICE** auf PAL, NTSC und altem NTSC, mit dem Schreibzugriff jeweils um einen Takt verschoben (alle 25
Zeilen Zeichen für Zeichen mit der erwarteten Stelle im Speicher verglichen, einschließlich des Umbruchs nach
Zeichen 1023):

| der Schreibzugriff auf `$D011` landet in unserem Takt | der Bildschirm beginnt bei Zeichen |
|---|---|
| 13 und früher | (eine gewöhnliche Bad Line: nichts bewegt sich) |
| 14 | 39 |
| 14 + k | 39 − k |
| 52 | 1 |
| 53 | 0 (der VIC geht in den Display-Zustand, aber zu spät, um noch etwas zu lesen) |
| 54 und später | keine Wirkung |

Also schreibt `fx::vsp(chars)` in Takt 53 − chars. Eine Rutsche (eine Reihe von `cmp #$c9`, so weit vor ihrem Ende
betreten wie nötig) bringt ihn taktgenau dorthin; nach dem Schreibzugriff wartet der Prozessor bis Takt 54 auf den
Bus, egal welchen Wert `chars` hatte (gemessen: Der nächste Befehl unserer Routine beginnt immer in Takt 54).

## Die dunkle Seite: VSP kann den Speicher verfälschen {#the-dark-side-vsp-can-corrupt-memory}

Zwei Jahrzehnte lang raunten Szener, VSP "bringe manche Maschinen zum Absturz". 2013 fand Linus Åkesson heraus,
warum ([Safe VSP](https://linusakesson.net/scene/safevsp/index.php)):

- Solange der VIC im Idle-Zustand ist, liest er von Adresse `$3FFF` seiner Bank: Alle seine Adressleitungen sind high,
  das untere Byte ist `$FF`.
- Wird die Rasterzeile plötzlich zur Bad Line, wechselt der VIC zur Adresse eines Zeichens. Das DRAM nimmt das
  untere Byte einer Adresse als seine Zeile. Wechselt es von `$FF` auf einen Wert, der auf `111` endet, genau
  während das DRAM die Zeile übernimmt (RAS), werden die Bits 3 bis 7 auf halbem Weg erwischt, metastabil, und das
  DRAM **öffnet mehrere Zeilen zugleich**: Zeilen, deren Adressen auf `111` enden.
- Wenn die Zeilen wieder geschlossen werden, schreibt jede zurück, was die Leseverstärker gerade hielten: Bits der
  einen Zeile landen in einer anderen.

Das Ergebnis: **In jeder Seite des RAM können die Bytes bei `$xx07`, `$xx0F`, `$xx17`, ... `$xxFF`** (die
"zerbrechlichen" Bytes, 32 pro Seite) Bits voneinander übernehmen. Andere Bytes werden nie berührt. Es liegt nicht
am Refresh, und eine andere VIC-Bank schützt gar nichts: Das ganze RAM ist gefährdet.

Ob es passiert, hängt von der Maschine ab: von ihrer VIC-Revision, ihren RAM-Chips, ihrer Temperatur und sogar von
der Phase ihres Farbtakts, die bei jedem Einschalten neu festgelegt wird. Åkesson: "on many machines the critical
situation simply doesn't occur". Auf anderen passiert es oft. VSP Lab (lft, 2013,
[csdb 120810](https://csdb.dk/release/?id=120810)) vermisst eine Maschine eine Stunde lang; seine Benutzer berichten
von seltenen Fehlern, die von Maschine zu Maschine und von Einschalten zu Einschalten verschieden sind.

### In VICE beobachtet {#seen-in-vice}

VICE emuliert das (`vicii_handle_vsp_bug` in `vice/src/viciisc/`), wenn es mit **`-VICIIvspbug`** gestartet wird.
Es wählt bei jedem Einschalten, welche "Kanäle" (altes YSCROLL xor neues, 0 bis 7) auf dieser Maschine sicher sind,
protokolliert die ersten 100 VSP-Zeilen und verfälscht zerbrechliche Bits auf den unsicheren Kanälen. Unsere
Routine schaltet YSCROLL von 3 auf 2 (`3 xor 2 = 1`: Kanal 1); VICE protokolliert `fx::vsp(13)` als
`VSP Bug: Line: 2/50  Cycle: 41  Channel: 1` (VICE zählt die Takte einer Zeile ab 1: Seine 41 ist unsere
40 = 53 − 13).

Wir haben den Bildtest mit `-VICIIvspbug` auf sechs emulierten Maschinen laufen lassen (`-seed 1` bis `6`). Wo
Kanal 1 sicher war (vier Maschinen), lief er fehlerfrei, solange VICE protokollierte (100 VSP-Zeilen). **Auf den
anderen beiden traf die Verfälschung das Programm: VSP hörte nach 6 und nach 22 Bildern auf**, und der Bildschirm
zeigte oben wieder Zeichen 0.

Zum Selbst-Ansehen: Starten Sie ein Programm, das `fx::vsp` benutzt, in VICEs x64sc mit `-VICIIvspbug -seed 2` und
beobachten Sie VICEs Protokoll: Es nennt jede VSP-Zeile und ob ihr Kanal riskant ist (`*`); die Verfälschung selbst
protokolliert es nicht. Die Seeds 2 und 5 waren in unserem VICE die Maschinen mit Fehlern; eine andere VICE-Version
wählt für sie vielleicht andere Kanäle.

### Wie Demos sich schützen {#how-demos-protect-themselves}

Åkessons Text nennt die Wege, und alle betreffen die zerbrechlichen Bytes, denn nichts anderes kann getroffen
werden:

1. **Alle zerbrechlichen Bytes einer Seite gleich machen** (untereinander): Dann ist ein Bit, das von einem anderen
   zerbrechlichen Byte übernommen wird, dasselbe Bit. Code lässt sich so anordnen, dass `$xx07`, `$xx0F` ... alle
   denselben Opcode enthalten, zum Beispiel `$EA` (`nop`).
2. **Sie überspringen**: `$80` (ein 2-Byte-`nop #imm` auf dem 6510) davorsetzen, so dass der Code nie von ihnen
   abhängt.
3. **Nichts Wertvolles dort ablegen**, oder eine sichere Kopie halten und sie wiederherstellen.

Das SDK nimmt Ihnen nichts davon ab: Kompilierter Rust-Code und seine Daten liegen überall. Deshalb sind `fx::vsp`
und `fx::agsp` für **Demos** gedacht, wo ein seltener Fehler auf einer seltenen Maschine ein bekanntes Risiko der
Kunstform ist. Ein Programm, dessen Daten überleben müssen (der Spielstand eines Spiels, eine Textverarbeitung),
sollte sie nicht benutzen oder seine Daten von den zerbrechlichen Adressen fernhalten und sie prüfen.

Es gibt noch einen möglichen Schutz, den wir *nicht* ausprobiert haben: den Kanal. Die Routine könnte YSCROLL mit
anderen Bits umschalten (etwa von 6 auf 2: Kanal 4), indem sie vor dem Auslösen einen anderen Wert schreibt, und
einer mit VSP Lab vermessenen Maschine könnte man ihre sicheren Kanäle mitteilen. Nichts in den Quellen zeigt, dass
ein Kanal auf einer echten Maschine dauerhaft sicher ist, also bleibt das eine Idee.

## Was es kostet, was es braucht {#what-it-costs-what-it-needs}

| | `fx::vsp` |
|---|---|
| Prozessorzeit | von Rasterzeile 40 (8 Zeilen vor 48) bis zur VSP-Zeile, 50 mit YSCROLL 3 |
| taktgenau | ja; `irq::start_stable_timer` (`Copper::start` startet ihn) |
| Sprites | keine in den Rasterzeilen 40 bis zur VSP-Zeile |
| YSCROLL | 1 bis 7 (0: keine Rasterzeile über der ersten Zeile, der Eintrag tut nichts); bleibt, wie es war |
| verspätete Bilder | `fx::vsp_late()` zählt Bilder, in denen der Interrupt zu spät kam (sie erscheinen ohne VSP) |

## PAL und NTSC {#pal-and-ntsc}

Bad Lines und ihre Takte sind auf allen drei Maschinen gleich; nur die Rasterzeile ist länger (63, 64, 65 Takte),
und die Routine wartet mit dem stabilen Timer auf den Anfang ihrer Rasterzeile, und der weiß das. Die Tabelle oben
wurde auf allen dreien gemessen.

## Ausprobieren {#try-it}

- Der Bildtest `fx_vsp`: ein Bildschirm, dessen 1.024 Bytes immer wieder die Zeichen 0 bis 39 enthalten; mit
  `fx::vsp(13)` beginnt jede Zeile mit M, dem 14., und die Farben wandern mit.
- [AGSP](agsp.md) und sein Beispiel `wander`: VSP zusammen mit Crunch und Lücke, um den Bildschirm an beliebiger
  Stelle beginnen zu lassen.
