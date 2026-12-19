<!-- c64_fx: deutsch -->
<!-- entry: c64_fx en:e5e069b6cee4484f -->
Demo-Effekte: Tricks mit dem VIC-II, die seine Erbauer nie geplant haben, genau auf den Takt.

Mit dem Crate `c64` haben Sie es als `c64::fx`.

Das Bild des C64 hat einen Rahmen, und der VIC zeichnet dort nichts als dessen Farbe: keinen
Text, keine Grafik, nicht einmal die Sprites. In den 1980er-Jahren fand man heraus, dass der Rahmen
keine Wand ist, sondern ein Schalter, den der VIC an bestimmten Stellen einschaltet, und dass er
vergisst, ihn einzuschalten, wenn sich ein Register im richtigen Moment ändert. Seitdem zeigen Demos
Sprites im Rahmen.

```ignore
# use c64::prelude::*;
// Sprites everywhere below the text, also left and right of it: 40 lines.
static TABLE: [Raster; 1] = [fx::open_borders(40)];
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

Der VIC hat 8 Sprites, aber er zeichnet jedes weiter unten noch einmal, wenn jemand es rechtzeitig
verschiebt: [`Multiplexer`] zeigt bis zu 32, von oben nach unten sortiert, 50-mal in der Sekunde.

```ignore
# use c64::prelude::*;
static TABLE: [Raster; 1] = [fx::multiplexer(256)];
let mut sprites = fx::Multiplexer::new();
irq::start_stable_timer();
irq::set_rasters(&TABLE);
sprites.move_to(20, 100, 150);
sprites.show();
```

Und der VIC liest die Farben einer Bitmap einmal in 8 Zeilen, es sei denn, jemand bringt ihn dazu, sie
in jeder Zeile zu lesen: [`Fli`] zeigt FLI- und AFLI-Bilder, mit eigenen Farben für je 4 × 1 oder
8 × 1 Punkte. Das Bild braucht den ganzen Bereich $C000 bis $DFFF: Das Programm beginnt seinen Stack
darunter.

```ignore
# #![no_std]
# #![no_main]
# use c64::prelude::*;
c64::main!(start, stack_top = 0xC000);
static TABLE: [Raster; 1] = [fx::fli()];
# fn start() {
# let file: &'static [u8] = &[0; 17474];
fx::Fli::new(file).show();
irq::start_stable_timer();
irq::set_rasters(&TABLE);
# }
```

Und der VIC beginnt eine Textzeile dort, wo das vertikale Scrolling es ihm sagt: [`fld`] öffnet eine
Lücke aus Zeilen, in der er keine beginnt, sodass alles darunter nach unten rückt; [`line_crunch`]
quetscht Textzeilen auf je eine Zeile zusammen, sodass alles darunter nach oben rückt. Im Speicher
bewegt sich dabei kein Byte.

```ignore
# use c64::prelude::*;
// 20 empty lines above the text, and the scrolling put back for the next picture.
static TABLE: [Raster; 2] = [fx::fld(51, 20), copper::scroll_y(258, 3)];
irq::start_stable_timer(); // for scroll_y
irq::set_rasters(&TABLE);
```

Und wenn eine Textzeile mitten in einer Zeile beginnt, liest der VIC darin weniger Zeichen: [`vsp`]
lässt den Bildschirm weiter hinten beginnen, seitwärts, und [`agsp`] bei jedem seiner 1024 Zeichen,
mit Crunch, Lücke und VSP zusammen: Scrolling in jede Richtung, ohne den Bildschirm zu kopieren.
**Auf manchen C64 beschädigt VSP den Speicher** (der Artikel *VSP* in der Anleitung erklärt es): ein
Risiko für Demos, nicht für Daten, die überleben müssen.

```ignore
# use c64::prelude::*;
// The screen begins at its character 517 (counted from 0), the first row at line 76.
static TABLE: [Raster; 1] = [fx::agsp(517, 1)];
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

Und manche Effekte brauchen gar keinen genauen Takt, nur schnelles Zeichnen: [`Dycp`] stellt jeden
Buchstaben einer Textzeile auf seine eigene Höhe, in einem Zeichensatz, den es in jedem Bild neu
zeichnet. [`sine`] und [`sample`] machen die Wellen.

```ignore
# use c64::prelude::*;
static WAVE: [u8; 256] = fx::sine(20, 20);
mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
VideoLayout::text(0x8800, 0xA000).apply();
let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
dycp.show(0x8800, 8);
let mut heights = [0u8; 40];
fx::sample(&WAVE, 0, 8, &mut heights);
dycp.draw(&[65; 40], &heights); // AAAA... on a wave
```

Noch weicher: [`SineScroller`] gibt jeder der 320 Punktspalten ihre eigene Höhe, sodass sich die
Buchstaben entlang der Welle biegen. Er schreibt für jeden Buchstaben ein kleines Programm, zeichnet
in einen von zwei Zeichensätzen, während der VIC den anderen zeigt, und läuft mit 25 Bildern pro
Sekunde.

```ignore
# use c64::prelude::*;
static WAVE: [u8; 256] = fx::sine(20, 20);
const TEXT: [u8; 40] = screen::codes("LETTERS THAT BEND ALONG A WAVE, BY DOTS!", 0);
let area = mem::Region { start: 0xB000, len: 0x1800 };
let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &TEXT, area);
scroller.show(0x8800, 8);
scroller.draw(&TEXT, 0);
VideoLayout::text(0x8800, scroller.flip()).apply();
```

Und ein Logo, dessen Zeilen zur Seite schwingen, jede für sich: [`TechTech`] schreibt es in bis zu 8
Zeichensätze, jeden 8 Punkte weiter rechts, und der Eintrag [`tech_tech`] wechselt in jeder Zeile des
Bands den Zeichensatz und das feine Scrolling. 0 bis 63 Punkte, 50 Bilder pro Sekunde, und kein Byte
des Bildschirms bewegt sich.

```ignore
# use c64::prelude::*;
# static FONT: [u8; 16] = [0; 16];
# static LOGO: [u8; 48] = [1; 48];
static LIST: Copper<1> = Copper::new([fx::tech_tech(115, 16)]); // rows 8 and 9
let mut tech = fx::TechTech::new(&[0xA000, 0xA800, 0xB000, 0xB800], 0x8800);
tech.show(&FONT, &LOGO, 24, 8, 5);
VideoLayout::text(0x8800, 0xA000).apply();
LIST.start();
let mut places = [0u8; 16];
fx::sample(&fx::sine(15, 15), 0, 4, &mut places);
tech.set(&places); // waits for the picture
```

Ein Plasma, Farbwolken, die über den Bildschirm fließen: [`Plasma`] schreibt für seinen Bereich Code,
der jeder Zelle `xs[column + shifts[row]] + ys[row] + cycle` gibt, 11 Takte pro Zelle. [`sample`] und
[`sample_add`] füllen die Tabellen aus Sinuswellen.

```ignore
# use c64::prelude::*;
static WAVE: [u8; 256] = fx::sine(64, 63);
let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
fx::sample(&WAVE, 0, 5, &mut plasma.xs()[..40]);
fx::sample(&WAVE, 64, 7, plasma.ys());
fx::sample_add(&WAVE, 0, 3, plasma.ys());
plasma.draw(0);
```

Ein Rotozoomer: [`Rotozoomer`] dreht und skaliert eine Kachel aus 16 × 16 Texeln unter einem Bereich
des Bildschirms, ein Texel pro Zelle, 33 Takte pro Zelle.

```ignore
# use c64::prelude::*;
let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
for (i, t) in roto.texture().iter_mut().enumerate() {
    *t = if (i ^ i >> 4) & 4 != 0 { 160 } else { 32 };
}
roto.draw(32, 12, 0x80, 0x80); // 45 degrees, 12/16 of a texel a cell
```

Vektoren: [`Lines`] zeichnet Linien in eine Leinwand aus Zeichen, die spaltenweise nach unten
nummeriert sind (Bresenham, ausgerollt; eine flache Linie sammelt die Punkte eines Bytes, 10,5 Takte
pro Punkt), [`Matrix`] und [`Projection`] drehen 3D-Punkte und setzen sie perspektivisch darauf,
[`facing`] sagt, welche Flächen zum Auge schauen, alles mit Quadrattabellen statt Multiplikation
([`mul`]).

```ignore
# use c64::prelude::*;
static VIEW: fx::Projection = fx::Projection::new(200, [48, 48]);
let triangle = [[0i8, -40, 0], [35, 20, 0], [-35, 20, 0]];
let mut canvas = fx::Lines::new(0x3000, 12, 12);
let mut points = [[0u8; 2]; 3];
VIEW.project(&fx::Matrix::turn(0, 40, 0), &triangle, &mut points);
canvas.edges(&points, &[[0, 1], [1, 2], [2, 0]]);
```

Die Version für Sprites, DYSP: [`open_sides`] öffnet ein Band des Bildschirms ohne Textzeilen, in dem
der seitliche Rahmen in jeder Zeile offen ist. Sprites schwingen darin über die ganze Breite des
Bildes.

```ignore
# use c64::prelude::*;
static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);
LIST.start();
vic::set_sprite_pos(Sprite::S0, 344, 120); // in the right border
```

Die Effekte am Rasterstrahl sind Einträge einer Raster-Tabelle ([`c64_irq::Raster`]); ihr 6502-Code
wartet selbst auf seinen Takt. Die zeichnenden Effekte ([`Dycp`], [`SineScroller`], [`Plasma`],
[`Rotozoomer`], [`Lines`]) brauchen keinen Interrupt: Das Hauptprogramm ruft sie auf. Wie jeder
funktioniert, mit gezählten Takten und dem, was er kostet: die Artikel unter *Demo-Effekte* in der
Anleitung, einer für jeden Effekt.

# Gut zu wissen {#good-to-know}

- Rufen Sie [`irq::start_stable_timer`](c64_irq::start_stable_timer) einmal auf, bevor die Tabelle
  startet (`Copper::start` erledigt das): Die Einträge, die einen genauen Takt brauchen, messen ihre
  Zeit damit. Die Seite jedes Eintrags sagt, ob er ihn braucht.
- Ein Effekt arbeitet auf den Zeilen, die er nennt: Der nächste Eintrag der Tabelle kann danach kommen.
- Die Einträge sind `const fn`s. In einer `static`-Tabelle wird ein falsches Argument nicht kompiliert;
  wird die Tabelle erst zur Laufzeit gebaut (für `Copper::set`), bricht derselbe Fehler das Programm
  mit einer Meldung ab.
- Die Effekte laufen auf PAL- und NTSC-Maschinen; wo ihre Zeilen sich unterscheiden, sagt es die
  Funktion.

<!-- entry: c64_fx::AGSP_FIRST_LINE en:3e14cef509ff3cfe -->
Die Zeile der ersten Textzeile bei `fine` 0 (`asm/agsp.s`, FIRST): Mit [`agsp`]`(start, fine)`
beginnen die Textzeilen bei Zeile `AGSP_FIRST_LINE + fine`, alle 8 Zeilen.

```ignore
# use c64::prelude::*;
// A colour change for the third row of text (row 2), whatever the fine scrolling is.
let fine = 5;
let line = fx::AGSP_FIRST_LINE + fine + 2 * 8;
assert_eq!(line, 96);
```

<!-- entry: c64_fx::Dycp en:38dd7bc906b3b482 -->
Eine Textzeile, deren Zeichen jedes auf seiner eigenen Höhe stehen, „Different Y Character
Position“: der klassische wellige Lauftext der Demos. In jedem Bild kann jedes der 40 Zeichen um
beliebig viele Zeilen nach oben oder unten wandern, weich, Punkt für Punkt.

Der Trick: Der VIC zeigt ein Band aus 2 bis 6 Textzeilen, in dem jeder Platz einen eigenen
Zeichencode hat: Spalte c enthält die Codes `c × rows` bis `c × rows + rows − 1`, untereinander. So
sind die Punkte einer Spalte ein Streifen aus `8 × rows` Bytes im Zeichensatz, und
[`draw`](Dycp::draw) kopiert die 8 Bytes jedes Zeichens in seinen Streifen, auf die Höhe, die es haben
soll, und löscht die Bytes, die es verlassen hat. Kein genauer Takt, kein Interrupt: Es ist Zeichnen,
und der VIC zeigt, was gezeichnet wurde.

Was es braucht:
- einen **Zeichensatz für das Band**, wo der VIC ihn zeigen kann (`chars`, 2048 Bytes, siehe
  [`VideoLayout`](c64_mem::VideoLayout)); das Band nutzt seine ersten `40 × rows` Codes, 240 bei 6
  Textzeilen. Anderer Text auf dem Bildschirm würde diese Zeichen auch zeigen: Geben Sie ihm mit einem
  Raster-Split einen eigenen Zeichensatz, oder lassen Sie den Rest des Bildschirms leer.
- einen **Font** im RAM, den der Prozessor lesen kann (`font`, an einem Vielfachen von 256): 8 Bytes
  für jeden Bildschirmcode, wie im eigenen Zeichensatz des C64. `mem::copy_char_rom` macht einen.
- einmal [`show`](Dycp::show), das den Zeichensatz des Bands löscht und seine Codes in den Bildschirm
  schreibt; die Farben der Plätze des Bands sind Ihre Sache (Farb-RAM).

[`draw`](Dycp::draw) braucht 8.952 Takte für 40 Zeichen, die stillstehen, 10.392, wenn sie sich um eine
Zeile bewegen, und 13.952, wenn alle springen (gemessen: `fx_dycp`), die Hälfte bis zwei Drittel eines
PAL-Bildes (19.656 Takte). Zeichnen Sie, wenn der Rasterstrahl das Band verlassen hat
(`vic::wait_line`), und seien Sie fertig, bevor er wiederkommt, damit kein Bild ein halb gezeichnetes
Band zeigt. Das Beispiel `dycp` macht das auch auf NTSC, mit einer sanften Welle (wenige Zeilen von
Bild zu Bild): Der Test `fx_dycp` prüft seinen Zeitplan auf allen drei Maschinen. Nicht für einen
Interrupt, während das Hauptprogramm zeichnet: Die Routine schreibt in ihren eigenen Code. Das `Dycp`
selbst ist 50 Bytes groß. Buchstaben, die sich mit jeder Punktspalte biegen:
[`SineScroller`](crate::SineScroller).

Der Artikel *DYCP* in der Anleitung erklärt es, und wie das Beispiel seinen Zeitplan gelernt hat.

```ignore
# use c64::prelude::*;
// A band of 6 rows from row 8 on; the font is a copy of the C64's characters.
mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
VideoLayout::text(0x8800, 0xA000).apply();
let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
dycp.show(0x8800, 8);
let text = [65u8; 40]; // AAAA... (capitals are 65 to 90 in this font)
let mut heights = [0u8; 40];
for (c, h) in heights.iter_mut().enumerate() {
    *h = (c as u8 * 3) % 41; // a slope, 0 to 40 lines down
}
vic::wait_line(250);
dycp.draw(&text, &heights);
```

<!-- entry: c64_fx::Dycp::draw en:f213a54ae4664838 -->
Zeichnet die 40 Zeichen von `text` (Bildschirmcodes) auf ihren Höhen `heights` (Zeilen unter der
Oberkante des Bands, 0 bis [`lowest`](Dycp::lowest); größere zählen als `lowest`): jedes dort, wo
seine Höhe es sagt, die alten Plätze gelöscht. 8.952 bis 13.952 Takte (siehe [`Dycp`]): Rufen Sie es
auf, wenn der Rasterstrahl das Band verlassen hat. [`sample`](crate::sample) macht die Höhen aus
einer Welle.

```ignore
# use c64::prelude::*;
# let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
let text = screen::codes("     HELLO, WORLD OF THE C64!           ", 0);
let heights = [20u8; 40]; // all in the middle
dycp.draw(&text, &heights);
```

<!-- entry: c64_fx::Dycp::lowest en:8c6599b94c8186ed -->
Der unterste Platz eines Zeichens: `8 × rows − 8` Zeilen unter der Oberkante des Bands; Höhen
darunter zählen als dieser.

```ignore
assert_eq!(fx::Dycp::new(0xA000, 6, 0x8000).lowest(), 40);
```

<!-- entry: c64_fx::Dycp::new en:ee6a1325b5f398dd -->
Ein Band aus `rows` Textzeilen (2 bis 6), gezeichnet in den Zeichensatz bei `chars`, mit den Zeichen
des Fonts bei `font`. Die Höhen gehen von 0 bis [`lowest`](Dycp::lowest), `8 × rows − 8` Zeilen.

`new` schreibt nichts: [`show`](Dycp::show) bereitet das Band vor.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `rows` nicht 2 bis 6 ist oder wenn `font`
nicht an einem Vielfachen von 256 beginnt oder 0 ist.

```ignore
# use c64::prelude::*;
mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000); // the font: a copy of the ROM's
let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);      // the band's characters at $A000
```

<!-- entry: c64_fx::Dycp::rows en:58ebe8da1b78c196 -->
Die Textzeilen des Bands.

```ignore
assert_eq!(fx::Dycp::new(0xA000, 4, 0x8000).rows(), 4);
```

<!-- entry: c64_fx::Dycp::show en:2faabcbbb2d1fc4a -->
Löscht den Zeichensatz des Bands und schreibt seine Codes in die Textzeilen `row` bis
`row + rows − 1` des Bildschirms bei `screen`: Alle Zeichen stehen auf Höhe 0, und sie sind leer.

Rufen Sie es einmal auf, vor dem ersten [`draw`](Dycp::draw), und wieder, wenn das Band in andere
Textzeilen wandert.

Bricht ab, wenn das Band unterhalb von Textzeile 24 enden würde oder wenn der Zeichensatz oder die
Textzeilen des Bildschirms im Programm oder seinem Stack lägen (`mem::check_target`).

```ignore
# use c64::prelude::*;
let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
dycp.show(0x8800, 8); // rows 8 to 13
```

<!-- entry: c64_fx::Fli en:f1929d985643628e -->
Ein Bild mit Farben für jede Zeile: FLI (Multicolor) oder AFLI (Hires).

Ein gewöhnliches Bild hat seine Farben für jedes Quadrat aus 8 × 8 Punkten: zwei davon in Hires, drei
und den Hintergrund in Multicolor. FLI bringt den VIC dazu, in jeder Zeile neue Farben zu lesen,
sodass jeder Streifen aus 8 × 1 (Hires) oder 4 × 1 Punkten (Multicolor) seine eigenen hat. Der
Preis: Der Interrupt belegt die Zeilen 43 bis 250, den größten Teil der Zeit des Prozessors (das
Hauptprogramm behält 296 Promille der Zeit eines gewöhnlichen Bitmap-Bildes auf PAL, 167 auf NTSC:
[`fli`]), und der Trick hinterlässt zwei Spuren im Bild:

- die 24 Punkte links in den Zeilen 52 bis 247 zeigen Hellgrau und irgendeine andere Farbe, nur der
  Hintergrund stimmt dort (der „FLI-Bug“: Der VIC liest seine ersten drei Farben, bevor der Prozessor
  den Bus freigegeben hat);
- die Zeilen 248 bis 250 behalten die Farben von Zeile 247: Dort lässt sich der VIC nicht dazu
  bringen, neue zu lesen.

Keine Sprites in den Zeilen 50 bis 250: Diese würden die Takte belegen, die der Trick braucht.

Speicher: Das Bild belegt die ganze Bank 3 des VIC, 8 Bildschirme bei $C000 bis $DFFF (das RAM unter
den Chips) und die Punkte bei $E000 (das RAM unter dem KERNAL). Deshalb muss der Stack des Programms
darunter beginnen, mit `c64::main!(start, stack_top = 0xC000)`, und die Datei selbst wird von dort
kopiert, wohin sie geladen wurde: [`show`](Fli::show). Zwei Arten von Dateien, erkannt an ihrer Länge:
[`FliKind`].

Der Artikel *FLI und AFLI* in der Anleitung erklärt den Takt, der es bewirkt, den Speicher und die
Spuren.

```ignore
// The program starts with c64::main!(start, stack_top = 0xC000).
static LAKE: [u8; 17474] = [0; 17474]; // an FLI Graph file, for example from the disk
static PICTURE: fx::Fli = fx::Fli::new(&LAKE);
static TABLE: [Raster; 1] = [fx::fli()];
PICTURE.show();
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

<!-- entry: c64_fx::Fli::kind en:cfe5d1311c9e7af3 -->
Welche Art von Bild es ist.

```ignore
static PICTURE: fx::Fli = fx::Fli::new(&[0; 16386]);
assert_eq!(PICTURE.kind(), fx::FliKind::Afli);
```

<!-- entry: c64_fx::Fli::new en:df6cc94fd1544389 -->
Das Bild in dieser Datei, mit ihren 2 Bytes Adresse am Anfang. Die Länge bestimmt die Art:
17.474 Bytes FLI Graph 2.2 (`.bml`), 16.386 AFLI-editor (`.afl`).

Bricht ab (in einem `const`: wird nicht kompiliert), wenn die Datei eine andere Länge hat.

```ignore
static PICTURE: fx::Fli = fx::Fli::new(&[0; 16386]);
```

<!-- entry: c64_fx::Fli::show en:de98d2ae0a9a16c1 -->
Bringt das Bild an seinen Platz und schaltet den VIC darauf um: die Bildschirme bei $C000 bis $DFFF,
die Punkte bei $E000. Es erscheint ab dem nächsten Bild, in dem [`fli`] läuft; ohne den Eintrag sehen
Sie die Farben jeder achten Zeile. [`gfx::show_text`](c64_gfx::show_text) bringt den Text zurück.

Der Bildschirm ist leer, während das Bild kopiert wird: 430.000 Takte, etwa 22 Bilder (gemessen vom
Test `fx_fli_irq`). Es kopiert eine Page nach der anderen, sodass Interrupts höchstens 4.100 Takte
warten und die Musik ohne Stolpern weiterläuft. Das Programm muss den Stack unterhalb des Bildes
beginnen, mit `c64::main!(start, stack_top = 0xC000)`; `show` bricht ab, wenn es das nicht tut, wenn
das Programm so groß ist, dass es $C000 erreicht, oder, bei einem Bild aus [`new`](Fli::new), dessen
Punkte es nach $E000 kopiert, wenn das Programm dort mit `mem::under_kernal!` Code oder Daten ablegt.

```ignore
static PICTURE: fx::Fli = fx::Fli::new(&[0; 17474]);
PICTURE.show();
```

<!-- entry: c64_fx::Fli::without_dots en:c48dc940bd5df8fd -->
Ein Bild, dessen Punkte das Programm schon bei $E000 abgelegt hat: `head` ist die Datei bis zu ihnen,
9.474 Bytes bei FLI Graph 2.2 (ihre Adresse, die Hintergründe, das Farb-RAM, die 8 Bildschirme) oder
8.194 bei AFLI-editor (ihre Adresse, die 8 Bildschirme). So braucht eine Demo beim Laden nur 9 KB
Platz für das Bild, nicht 17: Der Loader legt die Punkte direkt ins RAM unter dem KERNAL, wo
Schreiben auch funktioniert, während das KERNAL eingeblendet ist (`c64::loader` lädt sie als eigene
Datei; `part` in `Cargo.toml` macht aus einem Bild zwei Dateien).

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `head` eine andere Länge hat.

```ignore
# use c64::prelude::*;
# fn load(loader: &mut c64::loader::Loader) -> Result<(), disk::Error> {
// "lake dots": the last 8,000 bytes of lake.bml, "lake": the rest.
// SAFETY: $E000 to $FF3F is free RAM in this program.
let dots = unsafe { core::slice::from_raw_parts_mut(0xE000 as *mut u8, 8000) };
loader.load("lake dots", dots)?;
let head = mem::claim(9474).into_slice(0);
head[..2].copy_from_slice(&[0x00, 0x3B]); // the loader leaves the address out
loader.load("lake", &mut head[2..])?;
fx::Fli::without_dots(head).show();
# Ok(())
# }
```

<!-- entry: c64_fx::FliKind en:9ef5c389df101e7a -->
Welche Art von FLI-Bild eine Datei enthält.

```ignore
static EMPTY: fx::Fli = fx::Fli::new(&[0; 17474]);
assert_eq!(EMPTY.kind(), fx::FliKind::Fli);
```

<!-- entry: c64_fx::FliKind::Afli en:fe3149d045958650 -->
Hires, 2 Farben in je 8 × 1 Punkten: AFLI-editor 2.0 (`.afl`, 16.386 Bytes).

```ignore
assert_eq!(fx::Fli::new(&[0; 16386]).kind(), fx::FliKind::Afli);
```

<!-- entry: c64_fx::FliKind::Fli en:ea5a0f7703319d80 -->
Multicolor, 4 Farben in je 4 × 1 Punkten: FLI Graph 2.2 (`.bml`, 17.474 Bytes), mit einer
Hintergrundfarbe für jede Zeile.

<!-- entry: c64_fx::Lines en:9537935d9144d6a5 -->
Eine Leinwand für Linien, in einem Zeichensatz: `columns` × `rows` Zeichen, die Codes spaltenweise
nach unten nummeriert (Spalte `c`, Zeile `r` ist Code `c × rows + r`), sodass jede Spalte aus Zeichen
ein Streifen aus Bytes ist und eine Linie mit einem Befehl von Punkt zu Punkt geht. Der Stoff, aus dem
Vektorgrafik ist: drehende Würfel, Drahtgittermodelle von Raumschiffen, Sternenfelder aus Linien.

[`line`](Lines::line) zeichnet mit Bresenham in ausgerolltem 6502: Eine flache Linie sammelt die
Punkte eines Bytes und schreibt es einmal: 10,5 Takte pro Punkt bei einer flachen Linie (5 für einen
Punkt, 44 für ein Byte), 27,4 bei 45 Grad; eine steile Linie 27 bis 31 Takte pro Punkt, senkrecht nach
unten 18 (einen mehr, wo ein Byte in der nächsten Page liegt); etwa 540 Takte für einen Aufruf von
`line`. [`edges`](Lines::edges) zeichnet ein ganzes Drahtgitter mit einem Aufruf: 324 Takte pro Kante
zusätzlich zu ihren Punkten, und 43 pro Eckpunkt. [`clear`](Lines::clear) löscht das Rechteck um das,
was seit dem letzten Löschen gezeichnet wurde, 5 Takte pro Byte. Für ein Bild ohne Flackern zeichnen
Sie in die eine Leinwand, während der VIC die andere zeigt (das Beispiel `vectors`).

Speicher: der Zeichensatz (2 KB, wo der VIC ihn sehen kann) und die Codes des Bildschirms; das
Rechteck, das [`clear`](Lines::clear) löscht, liegt im Speicher des Crates, eines für jeden
Zeichensatz. [`Projection`](crate::Projection), [`Matrix`](crate::Matrix) und
[`facing`](crate::facing) geben den Linien ihre Plätze in 3D.

Der Artikel *Vektoren* in der Anleitung erklärt den ausgerollten Bresenham, die Quadrattabellen und
die Messungen.

```ignore
# use c64::prelude::*;
let mut lines = fx::Lines::new(0x3000, 16, 15); // 128 × 120 dots, codes 0 to 239
lines.show(0x0400, 4, 12);                     // rows 4 to 18, columns 12 to 27
lines.line(0, 0, 127, 119);
```

<!-- entry: c64_fx::Lines::clear en:697d7b4ac5e1d354 -->
Setzt auf null, was [`line`](Lines::line) und [`edges`](Lines::edges) seit dem letzten Löschen
gezeichnet haben: das Rechteck um ihre Punkte (bei `edges` um alle seine Punkte), Zeile für Zeile,
5 Takte pro Byte und 12 pro Zeile: im Beispiel `vectors` höchstens 8.250 Takte statt 10.240 (gezählt)
für die ganze Leinwand. Das Rechteck gehört zum Zeichensatz, also teilen es sich zwei Leinwände im
selben Zeichensatz. Was sonst in den Zeichensatz geschrieben wurde, bleibt:
[`clear_all`](Lines::clear_all).

```ignore
# use c64::prelude::*;
let mut lines = fx::Lines::new(0x3000, 16, 15);
lines.line(0, 0, 127, 0);
lines.clear(); // one row of 16 bytes
```

<!-- entry: c64_fx::Lines::clear_all en:4cdef454a1e081ea -->
Setzt die ganze Leinwand auf null: alle ihre Pages, also auch die Codes nach der Leinwand in ihrer
letzten Page (bis 31). 5,6 Takte pro Byte: 11.606 Takte für alle 2 KB (gemessen: `fx_lines`). Nehmen
Sie es einmal, oder wenn etwas anderes in den Zeichensatz geschrieben hat; zwischen zwei Bildern ist
[`clear`](Lines::clear) billiger.

```ignore
# use c64::prelude::*;
let mut lines = fx::Lines::new(0x3000, 16, 15);
mem::fill(0x3000, 8, 0xff); // code 0 written otherwise
lines.clear_all();
```

<!-- entry: c64_fx::Lines::edges en:3fe23347b23a7014 -->
Zeichnet eine Form: eine Linie für jede Kante `[a, b]`, von `points[a]` nach `points[b]` (jeder Punkt
`[x, y]`). Ein Aufruf für alle ihre Linien, sodass die Kosten eines Aufrufs und seiner Prüfungen nur
einmal anfallen, nicht mit jeder Linie: der Weg, ein Drahtgitter zu zeichnen.

Bricht ab, wenn ein Punkt außerhalb der Leinwand liegt, wenn eine Kante einen Punkt nennt, den es
nicht gibt, oder bei mehr als 128 Punkten oder 128 Kanten.

```ignore
# use c64::prelude::*;
let mut lines = fx::Lines::new(0x3000, 16, 15);
// A triangle.
let points = [[64, 10], [110, 100], [18, 100]];
lines.edges(&points, &[[0, 1], [1, 2], [2, 0]]);
```

<!-- entry: c64_fx::Lines::height en:e94e3eabd88aebd9 -->
Die Höhe der Leinwand in Punkten, 8 × rows.

```ignore
# use c64::prelude::*;
assert_eq!(fx::Lines::new(0x3000, 16, 15).height(), 120);
```

<!-- entry: c64_fx::Lines::line en:98ff1a05b5b3bed8 -->
Zeichnet die Punkte einer Linie von `(x1, y1)` nach `(x2, y2)`, beide Enden eingeschlossen, in die
Leinwand (mit ODER zu dem verknüpft, was dort steht). In beiden Richtungen dieselben Punkte. Etwa
540 Takte pro Aufruf zusätzlich zu den Punkten (siehe [`Lines`]); bei vielen Linien zahlt
[`edges`](Lines::edges) das nur einmal.

Bricht ab, wenn ein Punkt außerhalb der Leinwand liegt.

```ignore
# use c64::prelude::*;
let mut lines = fx::Lines::new(0x3000, 16, 15);
for i in 0..8u8 {
    lines.line(64, 64, 16 * i, 0); // a fan
}
```

<!-- entry: c64_fx::Lines::new en:6419addc0f671e0c -->
Eine Leinwand aus `columns` × `rows` Zeichen im Zeichensatz bei `set` (ein Vielfaches von $800, nicht
bei $1000 oder $9000, wo der VIC seine eigenen Zeichen sieht): 1 bis 32 Spalten, 1 bis 25 Zeilen,
höchstens 255 Zeichen, damit Code 255 frei bleibt. `new` löscht die Leinwand und Code 255, ein leeres
Zeichen für den Bildschirm um die Leinwand herum.

Bricht ab, wenn eine Größe außerhalb ihres Bereichs liegt, wenn `set` nicht an einem Vielfachen von
$800 liegt oder bei $1000 oder $9000, oder wenn der Zeichensatz das Programm oder seinen Stack
überschreiben würde.

```ignore
# use c64::prelude::*;
// 256 × 56 dots: 32 columns of 7 rows.
let lines = fx::Lines::new(0x3000, 32, 7);
assert_eq!((lines.width(), lines.height()), (256, 56));
```

<!-- entry: c64_fx::Lines::show en:8b9b75221008beb0 -->
Schreibt die Codes der Leinwand in den Bildschirm bei `screen`, ihr Zeichen oben links bei `row`,
`column`. Der Rest des Bildschirms gehört dem Aufrufer: Code 255 ist dort ein leeres Zeichen.

Bricht ab, wenn die Leinwand nicht passt oder wenn sie das Programm überschreiben würde.

```ignore
# use c64::prelude::*;
let lines = fx::Lines::new(0x3000, 16, 15);
mem::fill(0x0400, 1000, 255);
lines.show(0x0400, 4, 12);
```

<!-- entry: c64_fx::Lines::width en:f70e8d851e28e8c1 -->
Die Breite der Leinwand in Punkten, 8 × columns.

```ignore
# use c64::prelude::*;
assert_eq!(fx::Lines::new(0x3000, 16, 15).width(), 128);
```

<!-- entry: c64_fx::MOST_SIDE_LINES en:5ad63e8fb87c23dd -->
Die meisten Zeilen mit offenem seitlichem Rahmen für [`open_borders`]: von Zeile 251 bis Zeile 47 des
nächsten Bildes, wo die nächste Textzeile beginnen kann (PAL; NTSC-Maschinen hören nach 59 auf,
ebenfalls bei Zeile 47: Deren Bilder haben nur 262 oder 263 Zeilen).

```ignore
// Sprites in the whole border below and above the text.
static TABLE: [Raster; 1] = [fx::open_borders(fx::MOST_SIDE_LINES)];
```

<!-- entry: c64_fx::MULTIPLEXED en:524f097b03a806ea -->
Wie viele Sprites ein [`Multiplexer`] hat: 0 bis 31.

```ignore
let mut sprites = fx::Multiplexer::new();
for n in 0..fx::MULTIPLEXED {
    sprites.set_color(n, Color::Yellow);
}
```

<!-- entry: c64_fx::Matrix en:9877645c763df495 -->
Eine Drehung in 3D: 3 Zeilen mit je 3 Einträgen, wobei 127 für 1 steht. Ein Punkt p wird zu
`(row 0 · p, row 1 · p, row 2 · p) / 127` gedreht, jedes Produkt auf 1 genau ([`Projection::project`]
tut das). Die Einträge sind öffentlich: `m.0[3 × row + column]`. [`turn`](Matrix::turn) macht eine
aus drei Winkeln.

```ignore
# use c64::prelude::*;
// A quarter turn round the vertical axis: x goes to -z.
let m = fx::Matrix::turn(0, 64, 0);
assert_eq!(m.0[6], -127);
```

<!-- entry: c64_fx::Matrix::0 en:cbf29ce484222325 -->

<!-- entry: c64_fx::Matrix::NONE en:fd37ae5f011d859a -->
Keine Drehung.

```ignore
# use c64::prelude::*;
assert_eq!(fx::Matrix::turn(0, 0, 0), fx::Matrix::NONE);
```

<!-- entry: c64_fx::Matrix::turn en:2cb9fb96ef0bb816 -->
Gedreht um `x` um die x-Achse (nach rechts), dann um `y` um die y-Achse (nach unten), dann um `z` um
die z-Achse (in den Bildschirm hinein); 256 ergeben eine ganze Umdrehung. 14 Produkte aus je zwei
Werten, jedes a / 127: g(a + b) − g(a − b) mit g(x) = x² / 508 aus einer Tabelle (1 KB), auf 1 genau:
1.155 Takte.

```ignore
# use c64::prelude::*;
let (mut a, mut b) = (0u8, 0u8);
loop {
    let m = fx::Matrix::turn(a, b, 0); // tumbling
    a = a.wrapping_add(2);
    b = b.wrapping_add(3);
    # break;
}
```

<!-- entry: c64_fx::Multiplexer en:913d7f0dbc90bc98 -->
32 Sprites auf dem Bildschirm, wo der VIC selbst nur 8 hat: der klassische Trick der Actionspiele.

Der VIC zeichnet ein Sprite auf den 21 Zeilen unter seinem Platz. Darunter kann er es noch einmal
zeichnen, woanders, wenn jemand rechtzeitig seinen Platz, seine Form und seine Farbe geändert hat. Der
Multiplexer tut das in einem Raster-Interrupt: Er sortiert die Sprites nach ihrer Höhe, gibt die
oberen 8 an die 8 Sprites des VIC und jedes weitere an das Sprite des VIC, das gerade mit dem fertig
geworden ist, das 8 Plätze über ihm steht.

```ignore,picture
screen::clear();
static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
let ball = Shapes::load(&BALL);
let mut sprites = fx::Multiplexer::new();
static TABLE: [Raster; 1] = [fx::multiplexer(256)];
irq::start_stable_timer(); // the multiplexer's entry waits for its cycle with the stable timer
irq::set_rasters(&TABLE);
for n in 0..24 {
    sprites.set_shape(n, ball, 0);
    sprites.set_color(n, Color::Yellow);
    sprites.move_to(n, 40 * (n as i16 % 6), 40 * (n as i16 / 6)); // rows 40 lines apart: all fit
}
assert_eq!(sprites.show(), 24); // rows 30 lines apart would show 23: what it leaves out is below
```

Plätze zählen wie bei einem [`Actor`](c64_gfx::Actor): `x` vom linken Rand des Bildschirms, `y` von
seinem oberen Rand. Ein Sprite kann auch im Rahmen stehen: `x` von -23 bis 343, `y` von -50 bis 204.

Was der Multiplexer weglässt: wo sich mehr als 8 Sprites auf derselben Zeile treffen, die weiter
unten; und ein Sprite, das so dicht unter das Sprite 8 Plätze über ihm kommt, dass keine Zeit bleibt,
das Sprite des VIC umzustellen. Sie sehen es wieder, wenn es weitergezogen ist;
[`show`](Self::show) sagt Ihnen, wie viele auf dem Bildschirm sind. Die Sprites teilen sich die
Einstellungen der Sprites des VIC, die auf diese Weise für alle gleich sind: Multicolor, seine zwei
Farben, doppelt breit und doppelt hoch, vor oder hinter dem Text.

Speicher: Plätze, Formen und Farben der Sprites (je 5 Bytes) und zwei Puffer für den Interrupt liegen
im Speicher des Crates, nicht im `Multiplexer`: Es gibt einen Multiplexer, und [`new`](Self::new)
startet ihn neu. Die Sprite-Zeiger sind die des Bildschirms, den [`VideoLayout`] nennt.

Der Artikel *Der Sprite-Multiplexer* in der Anleitung erklärt das Sortieren, den Plan und die Takte
hinter dem, was er weglässt.

<!-- entry: c64_fx::Multiplexer::hide en:914428bdd7b8460f -->
Versteckt Sprite `n` bis zum nächsten [`move_to`](Self::move_to). Wie jede Änderung wirkt es ab dem
nächsten [`show`](Self::show).

Bricht ab, wenn es kein Sprite `n` gibt.

```ignore
let mut sprites = fx::Multiplexer::new();
sprites.move_to(3, 100, 100);
sprites.hide(3); // gone again
sprites.show();
```

<!-- entry: c64_fx::Multiplexer::late en:ce08d17886cff274 -->
Wie oft ein Sprite seit [`new`](Self::new) zu spät für seinen Platz geschrieben wurde: Dann fehlte es
in einem Bild. Der Multiplexer lässt die Sprites weg, bei denen das passieren könnte; für Tests, und
falls andere Interrupts lange dauern.

```ignore
let sprites = fx::Multiplexer::new();
assert_eq!(sprites.late(), 0);
```

<!-- entry: c64_fx::Multiplexer::move_to en:d3dbf995757d57ce -->
Setzt Sprite `n` (0 bis 31) an diesen Platz. Außerhalb dessen, was der VIC zeigen kann, ist es
versteckt.

Bricht ab, wenn es kein Sprite `n` gibt.

```ignore
let mut sprites = fx::Multiplexer::new();
sprites.move_to(0, 160, 100); // in the middle of the screen
sprites.show();
```

<!-- entry: c64_fx::Multiplexer::new en:4321aed828857363 -->
Der Multiplexer, mit allen Sprites versteckt. Laden Sie die [`Shapes`] vorher: Diese können den Text an
einen anderen Platz verlegen, und der Multiplexer muss den Bildschirm kennen. Setzen Sie
[`multiplexer`] in die Raster-Tabelle, dann sehen Sie die Sprites nach [`show`](Self::show).

Bricht ab, wenn der Bildschirm bei $D000-$DFFF liegt, wo der Prozessor die Chips sieht und die
Sprite-Zeiger nicht schreiben kann.

```ignore
let mut sprites = fx::Multiplexer::new();
```

<!-- entry: c64_fx::Multiplexer::set_color en:3c80b5f8bbd6f041 -->
Sprite `n` bekommt diese Farbe, eine der 16 (`$D027` bis `$D02E` für das Sprite des VIC, das es
zeigt), ab dem nächsten [`show`](Self::show).

Bricht ab, wenn es kein Sprite `n` gibt.

```ignore
let mut sprites = fx::Multiplexer::new();
sprites.set_color(0, Color::Red);
```

<!-- entry: c64_fx::Multiplexer::set_shape en:8720d09bfe9fa701 -->
Sprite `n` bekommt die Form `frame` aus `shapes`.

Bricht ab, wenn es kein Sprite `n` oder keine solche Form gibt.

```ignore
static WALK: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
let walk = Shapes::load(&WALK);
let mut sprites = fx::Multiplexer::new();
sprites.set_shape(0, walk, 1);
```

<!-- entry: c64_fx::Multiplexer::show en:4d375f931d04f13a -->
Zeigt alles bisher Eingestellte ab dem nächsten Bild und sagt, wie viele der Sprites gezeigt werden
können. Rufen Sie es einmal pro Bild auf, nach `vic::wait_frames(1)` oder wann immer Sie sie bewegt
haben. Für 32 Sprites braucht es etwa 10.000 Takte, ein halbes Bild, wenn sich ihre Reihenfolge von
oben nach unten seit dem letzten Mal wenig geändert hat: etwa 55 für jedes beim Sortieren, 260, um
sein Schreiben zu planen; wenn ihre Reihenfolge umgekehrt ist, der schlimmste Fall des Sortierens,
23.001 (gemessen: Test `fx_mux`).

Bricht ab, wenn der Bildschirm bei $D000-$DFFF liegt, wo der Prozessor die Chips sieht und die
Sprite-Zeiger nicht schreiben kann.

```ignore
let mut sprites = fx::Multiplexer::new();
sprites.move_to(0, 160, 100);
assert_eq!(sprites.show(), 1);
```

<!-- entry: c64_fx::Plasma en:f2686883601f48ad -->
Ein Plasma: Die Farben (oder Zeichen) eines Bereichs des Bildschirms fließen wie Wolken, 50-mal in der
Sekunde.

Jede Zelle bekommt einen Wert aus drei Tabellen, die das Hauptprogramm füllt, am besten mit
[`sample`](crate::sample) und [`sample_add`](crate::sample_add) aus Sinuswellen:

- [`xs`](Plasma::xs): 256 Werte entlang einer Linie;
- [`ys`](Plasma::ys): ein Wert für jede Zeile;
- [`shifts`](Plasma::shifts): für jede Zeile, wo in `xs` ihre erste Zelle liest.

Die Zelle in Zeile `r` und Spalte `c` bekommt `v = xs[c + shifts[r]] + ys[r] + cycle` (mit Überlauf
bei 256), und das geschriebene Byte ist `v` selbst oder, mit einer Palette, `palette[v]`. Wo die Summe
einer Zelle 255 überschreitet, bekommt die Zelle rechts daneben einen mehr: Die Routine spart sich das
`CLC` (2 Takte von 11).

[`new`](Plasma::new) schreibt eine Routine ohne Schleifen für den Bereich: 11 Takte pro Zelle, 17 mit
einer Palette. Alle 1.000 Zellen des Bildschirms brauchen 11.486 Takte (12.217 mit den Bad Lines des
VIC, gemessen auf dem alten NTSC): 50 oder 60 Bilder pro Sekunde auf jedem C64. Über eine Palette
17.486 (18.560): nur auf PAL. Beginnen Sie unterhalb des Bildschirms (Rasterzeile 251), dann wird
jede Zeile zwischen zwei Darstellungen geschrieben. `shifts[r] + columns` darf 256 nicht
überschreiten: Darüber hinaus lesen die Zellen die Page der Palette (und brauchen einen Takt mehr).

Speicher: der Arbeitsbereich, [`needs`](Plasma::needs) Bytes an einem Vielfachen von 256 (8.877 für
einen ganzen Bildschirm aus Codes, 12.877 über eine Palette), und die Zellen selbst.
[`new`](Plasma::new) schreibt den Code einmal: etwa 151.000 Takte für 40 × 25 Zellen, 195.000 mit
einer Palette (gemessen: `fx_plasma`).

Der Artikel *Plasma* in der Anleitung erklärt den Code ohne Schleifen, die Messungen und warum
Zeichnen ab Rasterzeile 251 nicht reißt.

```ignore
# use c64::prelude::*;
static WAVE: [u8; 256] = fx::sine(64, 63);
let area = mem::Region { start: 0x4000, len: 0x2400 };
let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, area); // screen codes: 8,877 bytes of work area
fx::sample(&WAVE, 0, 5, &mut plasma.xs()[..80]);
fx::sample(&WAVE, 64, 9, plasma.ys());
fx::sample(&WAVE, 0, 2, plasma.shifts());
plasma.draw(0);
```

<!-- entry: c64_fx::Plasma::draw en:b6449513492e70d5 -->
Schreibt alle Zellen: `cycle` wird zu jedem Wert addiert, sodass die Farben ohne neue Tabellen durch
das Plasma laufen. 11 Takte pro Zelle (17 mit einer Palette), 18 pro Zeile: 11.486 Takte für
40 × 25 Zellen (siehe [`Plasma`], auch dafür, warum es bei Rasterzeile 251 beginnen sollte, unterhalb
des Bildschirms).

Nicht aus einem Interrupt, während das Hauptprogramm zeichnet (die Routine schreibt ihren eigenen
Sprung).

```ignore
# use c64::prelude::*;
# let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
let mut t = 0u8;
loop {
    vic::wait_line(251); // below the screen: no cell is written while the VIC shows it
    plasma.draw(t);
    t = t.wrapping_add(1);
}
```

<!-- entry: c64_fx::Plasma::free en:6db1e81722fc29ca -->
Die Bytes des Arbeitsbereichs nach dem Code, frei für andere Zwecke.

```ignore
# use c64::prelude::*;
let plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x4000 });
assert_eq!(plasma.free(), 0x4000 - fx::Plasma::needs(40, 25, false));
```

<!-- entry: c64_fx::Plasma::needs en:a44de6e59c2f523e -->
Die Bytes an Arbeitsbereich, die ein Plasma aus `columns` × `rows` Zellen braucht: 576 für die
Tabellen, 12 pro Zeile und 8 pro Zelle (12 mit einer Palette) für Code. Für die Größen von
[`new`](Plasma::new), höchstens 40 × 25, sind das höchstens 12.877 Bytes; bei einer Größe, deren Bytes
65.535 überschreiten würden, bricht es ab (in einem `const`: wird nicht kompiliert).

```ignore
# use c64::prelude::*;
assert_eq!(fx::Plasma::needs(40, 25, true), 0x240 + 25 * 12 + 1000 * 12 + 1);
```

<!-- entry: c64_fx::Plasma::new en:f55427c20c2e5965 -->
Ein Plasma aus `columns` × `rows` Zellen (1 bis 40, 1 bis 25), die obere linke bei `target`, die
Zeilen 40 Bytes auseinander: in einem Bildschirm (die Werte sind Bildschirmcodes) oder im Farb-RAM bei
`$D800` (die Werte sind Farben; nehmen Sie eine Palette). Mit `palette` wird jeder Wert darin
nachgeschlagen, und [`palette`](Plasma::palette) kann sie später ändern.

`area` ist RAM, das der Prozessor sieht, an einem Vielfachen von 256, mindestens
[`needs`](Plasma::needs) Bytes lang: die Tabellen und der Code, den `new` schreibt. Die Tabellen
beginnen mit Nullen.

Bricht ab, wenn eine Größe außerhalb ihres Bereichs liegt, wenn der Bereich nicht an einem Vielfachen
von 256 beginnt oder zu klein ist, oder wenn der Bereich oder die Zellen das Programm oder seinen
Stack überschreiben würden.

```ignore
# use c64::prelude::*;
static COLOURS: [u8; 256] = [0; 256];
let area = mem::claim_under_kernal().region();
// Colours for the left half of the screen, rows 5 to 19.
let plasma = fx::Plasma::new(0xD800 + 5 * 40, 20, 15, Some(&COLOURS), area);
```

<!-- entry: c64_fx::Plasma::palette en:1de20ea59a95ef95 -->
Die Palette: das Byte, das für jeden Wert geschrieben wird, falls `new` eine bekommen hat (sonst wird
sie nicht gelesen).

```ignore
# use c64::prelude::*;
# static COLOURS: [u8; 256] = [0; 256];
# let mut plasma = fx::Plasma::new(0xD800, 40, 25, Some(&COLOURS), mem::Region { start: 0x4000, len: 0x3400 });
plasma.palette()[0] = Color::White as u8;
```

<!-- entry: c64_fx::Plasma::shifts en:949ef6ba8761f21d -->
Wo die erste Zelle jeder Zeile in [`xs`](Plasma::xs) liest: Die Zeilen gleiten an der Linie entlang,
und das Plasma biegt sich. 0 bis `256 - columns`.

```ignore
# use c64::prelude::*;
# let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
static BEND: [u8; 256] = fx::sine(16, 16);
fx::sample(&BEND, 0, 8, plasma.shifts());
```

<!-- entry: c64_fx::Plasma::xs en:b6c7d38a2a25068c -->
Die Werte entlang einer Linie: Die Zelle in Spalte `c` von Zeile `r` liest `xs[c + shifts[r]]`. Füllen
Sie es mit [`sample`](crate::sample) bis `columns` plus der größten Verschiebung; das nächste
[`draw`](Plasma::draw) liest es. Es liegt in der ersten Page des Arbeitsbereichs.

```ignore
# use c64::prelude::*;
# static WAVE: [u8; 256] = fx::sine(64, 63);
# let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
fx::sample(&WAVE, 0, 3, &mut plasma.xs()[..72]); // 40 columns, shifts up to 32
```

<!-- entry: c64_fx::Plasma::ys en:c4d2a15a439f84b9 -->
Der Wert jeder Zeile, der zu ihren Zellen addiert wird: `rows` Plätze, im Arbeitsbereich.

```ignore
# use c64::prelude::*;
# static WAVE: [u8; 256] = fx::sine(64, 63);
# let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
fx::sample(&WAVE, 0, 4, plasma.ys());
```

<!-- entry: c64_fx::Projection en:05abd650f8eda4ae -->
Perspektive: setzt gedrehte 3D-Punkte auf eine Leinwand von [`Lines`](crate::Lines). Das Auge ist
`distance` vor der Mitte, sodass ein Punkt, der weiter weg ist, näher zur Mitte des Bildes rückt:
`middle + x × distance / (distance + z)`. Beim Kompilieren gemacht (eine `const fn`): eine Tabelle aus
256 Bytes.

[`project`](Projection::project) dreht und projiziert eine Liste von Punkten: etwa 280 Takte pro
Punkt.

Die Tabelle sind die 256 Bytes der `Projection` (und 2 für die Mitte): Ein `static` kostet keine Zeit.
Der Artikel *Vektoren* in der Anleitung erklärt die Rechnung und ihre gemessene Genauigkeit.

```ignore
# use c64::prelude::*;
static VIEW: fx::Projection = fx::Projection::new(200, [52, 52]);
const CUBE: [[i8; 3]; 8] = [
    [-22, -22, -22], [22, -22, -22], [-22, 22, -22], [22, 22, -22],
    [-22, -22, 22], [22, -22, 22], [-22, 22, 22], [22, 22, 22],
];
let mut corners = [[0u8; 2]; 8];
VIEW.project(&fx::Matrix::turn(10, 20, 0), &CUBE, &mut corners);
```

<!-- entry: c64_fx::Projection::new en:4e912a88d3084a38 -->
Das Auge `distance` vor der Mitte (1 bis 65.535: 30.000 ist so gut wie flach), die Mitte bei `middle`
auf der Leinwand.

```ignore
# use c64::prelude::*;
// For a canvas of 104 × 104 dots.
static VIEW: fx::Projection = fx::Projection::new(200, [52, 52]);
```

<!-- entry: c64_fx::Projection::project en:4a284c6604a68fcb -->
Jeder Punkt von `points`, gedreht um `turn`, perspektivisch nach `out`: `[x, y]` auf der Leinwand.
Punkte sind x (nach rechts), y (nach unten), z (in den Bildschirm hinein); kein Punkt sollte weiter als
120 von der Mitte entfernt sein (höchstens 69 in jeder Richtung), sonst läuft seine Drehung über. Jede
Koordinate ist eine Summe aus drei Produkten aus einer Tabelle, jedes auf 1 genau, und die Perspektive
ist eines mehr: Ein Platz liegt höchstens etwa 2 Punkte neben dem genauen. Näher als die halbe
Entfernung wachsen die Dinge nicht weiter (höchstens um den Faktor 2).

Die Plätze liegen, wo sie hinfallen: Einer außerhalb der Leinwand lässt
[`Lines::edges`](crate::Lines::edges) abbrechen; halten Sie Formen also klein genug für ihren nächsten
Punkt: `x × 128 / near`, mit near dem Wert der Tabelle für ihr z.

Bricht ab, wenn `out` kürzer ist als `points`, oder bei mehr als 255 Punkten.

```ignore
# use c64::prelude::*;
static VIEW: fx::Projection = fx::Projection::new(200, [52, 52]);
let points = [[0i8, 0, 0], [40, 0, 0]];
let mut places = [[0u8; 2]; 2];
VIEW.project(&fx::Matrix::NONE, &points, &mut places);
assert_eq!(places[0], [52, 52]);
```

<!-- entry: c64_fx::Rotozoomer en:9f9659f575cd46ed -->
Ein Rotozoomer: Eine Textur aus 16 × 16 Texeln, auf jeden Winkel gedreht und skaliert, füllt einen
Bereich des Bildschirms, ein Texel pro Zelle. Die Textur wiederholt sich in alle Richtungen, wie
Fliesen auf einem Boden.

Die Texel sind die geschriebenen Bytes: Bildschirmcodes (mit einem Zeichensatz aus Vollfarben oder
Schattierungen sieht es aus wie ein Bild aus großen Punkten) oder Farben, für das Farb-RAM.
[`new`](Rotozoomer::new) schreibt eine Routine für den Bereich: 33 Takte pro Zelle, 1.380 für eine
Zeile aus 40. Ein ganzer Bildschirm braucht 37.920 Takte, mehr als ein Bild: Zeichnen Sie in einen
Bildschirm, den der VIC nicht zeigt, und zeigen Sie ihn dann (das Beispiel `rotozoomer` macht das,
25 Bilder pro Sekunde mit 40 × 18 Zellen, 30 auf NTSC).

Speicher: der Arbeitsbereich, [`needs`](Rotozoomer::needs) Bytes an einem Vielfachen von 256 (6.214
für einen ganzen Bildschirm), und die Zellen selbst. [`new`](Rotozoomer::new) schreibt den Code
einmal: etwa 95.000 Takte für 40 × 25 Zellen (gemessen: `fx_roto`). Zwei Rotozoomer, jeder mit eigenem
Bildschirm und Bereich, wechseln sich ab, für ein Bild ohne Reißen.

Der Artikel *Rotozoomer* in der Anleitung erklärt die zwei Additionen pro Zelle und die Messungen.

```ignore
# use c64::prelude::*;
let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
for (i, t) in roto.texture().iter_mut().enumerate() {
    *t = if (i ^ i >> 4) & 8 != 0 { 160 } else { 32 }; // a chessboard of 8 × 8 texels
}
roto.draw(32, 24, 0x80, 0x80); // 45 degrees, 1.5 texels a cell, around the texture's middle
```

<!-- entry: c64_fx::Rotozoomer::draw en:b5abeae104e67a34 -->
Schreibt alle Zellen: die Textur gedreht um `angle` (256 für eine ganze Umdrehung, gegen den
Uhrzeigersinn, so wie der Bildschirm es zeigt), so skaliert, dass eine Zelle `step` Sechzehntel eines
Texels weiterrückt (16: ein Texel pro Zelle; 4: ein Texel bedeckt 4 × 4 Zellen; 1 bis 127), ihr Punkt
`(u, v)` (in Sechzehnteln eines Texels, 0 bis 255: die Textur wiederholt sich) in der mittleren Zelle
des Bereichs (auf 2/16 eines Texels genau: Die Routine nimmt den Weg dorthin aus ihren Tabellen, nur
die High-Bytes).

33 Takte pro Zelle, 60 pro Zeile, 59 pro Spalte und etwa 1.050 für den Rest (gemessen). Nicht aus
einem Interrupt, während das Hauptprogramm zeichnet (die Routine schreibt in ihren eigenen Code).

Bricht ab, wenn `step` 0 oder größer als 127 ist.

```ignore
# use c64::prelude::*;
# let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
let mut angle = 0u8;
loop {
    roto.draw(angle, 12, 0x80, 0x80);
    angle = angle.wrapping_add(1);
}
```

<!-- entry: c64_fx::Rotozoomer::free en:a8b914244b2e8dcd -->
Die Bytes des Arbeitsbereichs nach dem Code, frei für andere Zwecke.

```ignore
# use c64::prelude::*;
let roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x2000 });
assert_eq!(roto.free(), 0x2000 - fx::Rotozoomer::needs(40, 25));
```

<!-- entry: c64_fx::Rotozoomer::needs en:1f2d907dc1edcbb4 -->
Die Bytes an Arbeitsbereich, die `columns` × `rows` Zellen brauchen: 608 für die Textur und die
Tabellen, für jede Gruppe aus 6 Zeilen 23 pro Spalte und 1 mehr, und 40 pro Zeile für den Treiber.
Für die Größen von [`new`](Rotozoomer::new), höchstens 40 × 25, sind das höchstens 6.214; bei einer
Größe, deren Bytes 65.535 überschreiten würden, bricht es ab (in einem `const`: wird nicht
kompiliert).

```ignore
# use c64::prelude::*;
assert_eq!(fx::Rotozoomer::needs(40, 25), 0x260 + 5 * (40 * 23 + 1) + 25 * 40 + 1);
```

<!-- entry: c64_fx::Rotozoomer::new en:4dc9f129e5d44498 -->
Ein Rotozoomer aus `columns` × `rows` Zellen (1 bis 40, 1 bis 25), die obere linke bei `target`, die
Zeilen 40 Bytes auseinander: in einem Bildschirm oder im Farb-RAM.

`area` ist RAM, das der Prozessor sieht, an einem Vielfachen von 256, mindestens
[`needs`](Rotozoomer::needs) Bytes lang: die Textur, Tabellen und der Code, den `new` schreibt. Die
Textur beginnt mit Nullen: Füllen Sie sie mit [`texture`](Rotozoomer::texture).

Bricht ab, wenn eine Größe außerhalb ihres Bereichs liegt, wenn der Bereich nicht an einem Vielfachen
von 256 beginnt oder zu klein ist, oder wenn der Bereich oder die Zellen das Programm oder seinen
Stack überschreiben würden.

```ignore
# use c64::prelude::*;
// Rows 3 to 22 of the screen at $0400.
let roto = fx::Rotozoomer::new(0x0400 + 3 * 40, 40, 20, mem::claim_under_kernal().region());
```

<!-- entry: c64_fx::Rotozoomer::texture en:3d5213558be704df -->
Die Textur: Texel `(u, v)` (je 0 bis 15) bei `16 × v + u`.

```ignore
# use c64::prelude::*;
# let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
roto.texture()[16 * 7 + 7] = 81; // a ball in the middle
```

<!-- entry: c64_fx::SineScroller en:a141cdea709480f9 -->
Eine Textzeile auf einer Welle, Punktspalte für Punktspalte: der klassische Sinus-Scroller der Demos.
Wo ein [`Dycp`](crate::Dycp) ganze Zeichen anhebt, gibt dieser jeder der 320 Punktspalten ihre eigene
Höhe, sodass sich die Buchstaben weich entlang der Welle biegen.

Das Band ist das des DYCP: 2 bis 6 Textzeilen, in denen jeder Platz ein eigenes Zeichen hat, Spalte c
die Codes `c × rows` bis `c × rows + rows − 1`, ein Streifen aus `8 × rows` Bytes pro Spalte.
Punktspalte k von Bildschirmspalte c steht `wave[phase + 8 × c + k]` Zeilen tief (der Index läuft bei
256 über).

Warum es schnell ist: `new` schreibt für jeden Buchstaben des Textes ein kleines Programm, das nur die
Punkte setzt, die der Buchstabe hat (`lda (strip),y : ora #dot : sta (strip),y`, 13 Takte pro Punkt):
etwa 420 Takte für einen Großbuchstaben des C64-Fonts, egal wie die Welle aussieht. Wo alle 8
Punktspalten eines Zeichens auf einer Höhe stehen, kopiert es stattdessen die 8 Bytes des Zeichens,
wie das DYCP. Ein Bild aus 40 Buchstaben braucht 16.000 bis 27.000 Takte bei einer sanften Welle,
37.461, wenn jede Spalte von oben nach unten springt (gemessen: `fx_sine`): mehr, als ein Bild hat
(19.656 Takte auf PAL). Deshalb zeichnet der Scroller in einen von **zwei Zeichensätzen**, während der
VIC den anderen zeigt, und [`flip`](SineScroller::flip) tauscht sie: 25 Bilder pro Sekunde. Der Test
`fx_sine` ließ so drei sanfte Wellen auf PAL und beiden NTSC-Maschinen laufen, ohne ein verspätetes
Bild.

Was er braucht:
- zwei **Zeichensätze für das Band**, wo der VIC sie zeigen kann (je 2048 Bytes, an einem Vielfachen
  von `$800`, in der Bank des Bildschirms); das Band nutzt ihre ersten `40 × rows` Codes.
- einen **Font** im RAM, den der Prozessor lesen kann, an einem Vielfachen von 256: 8 Bytes für jeden
  Bildschirmcode. `mem::copy_char_rom` macht einen.
- eine **Welle**: 256 Höhen von 0 bis [`lowest`](SineScroller::lowest); [`sine`](crate::sine) macht
  eine.
- einen **Arbeitsbereich** an einem Vielfachen von 256: 1.288 Bytes Tabellen, dann der Code der
  Buchstaben, 160 bis 260 Bytes für jeden Buchstaben des C64-Fonts (die 26 Großbuchstaben, Leerzeichen,
  Punkt und Komma: 5.411 Bytes, gemessen von `fx_sine`). [`free`](SineScroller::free) sagt, was übrig
  ist.

Halten Sie den Arbeitsbereich und die Zeichensätze von dort fern, wohin der Stack wachsen kann (nach
unten ab `$D000` oder ab dem `stack_top` des Programms): `new` prüft nur den Stack-Zeiger des
Augenblicks, und tiefere Aufrufe würden später in die Tabellen schreiben. Das RAM unter dem KERNAL
(`mem::claim_under_kernal`) ist ein guter Platz für den Arbeitsbereich.

Der Artikel *Sinus-Scroller* in der Anleitung erklärt die kleinen Programme, die Messungen und die
Fehler, die man nicht wiederholen sollte.

```ignore
# use c64::prelude::*;
static WAVE: [u8; 256] = fx::sine(16, 16);
const TEXT: [u8; 40] = screen::codes("HELLO FROM THE SINE SCROLLER, DOT BY DOT", 0);
mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
let area = mem::Region { start: 0xB000, len: 0x1000 };
let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 5, 0x8000, &WAVE, &TEXT, area);
scroller.show(0x8800, 10);
let mut phase = 0u8;
loop {
    scroller.draw(&TEXT, phase);
    vic::wait_line(251);
    VideoLayout::text(0x8800, scroller.flip()).apply();
    phase = phase.wrapping_add(2);
}
```

<!-- entry: c64_fx::SineScroller::draw en:2119e303368a4b38 -->
Zeichnet die 40 Zeichen von `text` (Bildschirmcodes) in den Zeichensatz, den der VIC nicht zeigt, jede
Punktspalte auf ihrer Höhe: Punktspalte k von Spalte c bei `wave[phase + 8 × c + k]`.

Bei Text, der mit dem feinen Scrolling seitwärts läuft (`vic::set_scroll_x(s)`, der Text `s` Punkte
nach rechts), steht die Welle auf dem Bildschirm still mit `phase = p + s`.

16.000 bis 27.000 Takte bei einer sanften Welle (siehe [`SineScroller`]); dann
[`flip`](SineScroller::flip) unterhalb des Bands. Nicht aus einem Interrupt, während das Hauptprogramm
zeichnet: Die Routine schreibt in ihren eigenen Code.

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
let text = screen::codes("     HELLO, WORLD OF THE C64!           ", 0);
scroller.draw(&text, 0);
```

<!-- entry: c64_fx::SineScroller::flip en:0ec127a85f9e42bf -->
Der zuletzt gezeichnete Zeichensatz soll ab jetzt gezeigt werden: Gibt seine Adresse zurück, für
`$D018` des VIC (`VideoLayout::text(screen, set).apply()` oder einen Raster-Split). Tauschen Sie
zwischen zwei Bildern, wenn der Rasterstrahl unterhalb des Bands ist, damit kein Bild von jedem die
Hälfte zeigt.

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
vic::wait_line(251);
VideoLayout::text(0x8800, scroller.flip()).apply();
```

<!-- entry: c64_fx::SineScroller::free en:90c8b4151d3ff98d -->
Die Bytes des Arbeitsbereichs, die noch frei sind: nach den Tabellen und dem Code der Buchstaben.

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
println!("{} bytes free", scroller.free());
```

<!-- entry: c64_fx::SineScroller::lowest en:7afa31539e12ae8b -->
Der unterste Platz einer Punktspalte: `8 × rows − 8` Zeilen unter der Oberkante des Bands, die größte
Höhe, die eine Welle haben darf.

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
assert_eq!(scroller.lowest(), 40); // 6 rows
```

<!-- entry: c64_fx::SineScroller::new en:b070f17eed1459d9 -->
Ein Band aus `rows` Textzeilen (2 bis 6), gezeichnet in die zwei Zeichensätze `chars`, mit den Zeichen
des Fonts bei `font`, den Höhen von `wave` und Code für jeden Bildschirmcode in `letters` (ein Lauftext
selbst tut es auch: Jeder Buchstabe bekommt seinen Code einmal). Buchstaben, die nicht dabei sind,
lassen ihre Spalte leer. Schreibt die Tabellen und den Code in `area`: etwa 22.000 Takte pro Buchstabe
(29 Buchstaben: 640.000, zwei Drittel einer Sekunde; gemessen: `fx_sine`). Machen Sie es einmal, am Anfang.

Bricht ab, wenn `rows` nicht 2 bis 6 ist, wenn ein Zeichensatz nicht an einem Vielfachen von `$800`
beginnt oder beide derselbe sind, wenn `font` oder `area` nicht an einem Vielfachen von 256 beginnt,
wenn eine Höhe der Welle unterhalb des [`lowest`](SineScroller::lowest)-Platzes liegt,
`8 × rows − 8`, wenn der Bereich zu klein für die Buchstaben ist oder wenn er im Programm oder in dem
Teil des Stacks läge, der gerade benutzt wird (`mem::check_target`).

```ignore
static WAVE: [u8; 256] = fx::sine(20, 20); // 0 to 40: 6 rows
let letters: [u8; 30] = screen::codes("ABCDEFGHIJKLMNOPQRSTUVWXYZ .,!", 0);
let area = mem::Region { start: 0xB000, len: 0x1C00 };
let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &letters, area);
```

<!-- entry: c64_fx::SineScroller::rows en:30e47efd37fc0524 -->
Die Textzeilen des Bands.

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
assert_eq!(scroller.rows(), 6);
```

<!-- entry: c64_fx::SineScroller::set_wave en:6d6240774f8b9350 -->
Ab jetzt eine andere Welle, zum Beispiel eine mit anderer Höhe: 56.596 Takte (gemessen: `fx_sine`),
nicht für jedes Bild. Damit eine Welle wandert, ändern Sie stattdessen `phase` in
[`draw`](SineScroller::draw).

Bricht ab, wenn eine Höhe unterhalb des [`lowest`](SineScroller::lowest)-Platzes liegt.

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
static FLAT: [u8; 256] = fx::sine(20, 4);
scroller.set_wave(&FLAT);
```

<!-- entry: c64_fx::SineScroller::show en:cfd9f7266876efbf -->
Löscht beide Zeichensätze und schreibt die Codes des Bands in die Textzeilen `row` bis
`row + rows − 1` des Bildschirms bei `screen`. Die Farben der Plätze des Bands sind Ihre Sache
(Farb-RAM). Zeigen Sie den Zeichensatz, den [`shown`](SineScroller::shown) zurückgibt.

Bricht ab, wenn das Band unterhalb von Textzeile 24 enden würde oder wenn ein Zeichensatz oder die
Textzeilen des Bildschirms im Programm oder seinem Stack lägen (`mem::check_target`).

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
scroller.show(0x8800, 8); // rows 8 to 13
VideoLayout::text(0x8800, scroller.shown()).apply();
```

<!-- entry: c64_fx::SineScroller::shown en:6c98d316af2f1e52 -->
Der Zeichensatz, den der VIC jetzt zeigt.

```ignore
# static WAVE: [u8; 256] = [0; 256];
# let scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &[], mem::Region { start: 0xB000, len: 0x600 });
assert_eq!(scroller.shown(), 0xA000); // the first set, until the first flip
```

<!-- entry: c64_fx::TECH_TECH_LINES en:a5be3f4a9521f875 -->
Die meisten Zeilen eines Bands: Die Tabellen haben 128 Plätze, und die Routine legt die alten Werte
der Register hinter das Band, zweimal.

```ignore
# use c64::prelude::*;
static LIST: Copper<1> = Copper::new([fx::tech_tech(60, fx::TECH_TECH_LINES)]); // lines 60 to 179
```

<!-- entry: c64_fx::TechTech en:64c799544014e678 -->
Ein Logo in eigenen Zeichensätzen, einem für je 8 Punkte, um die es sich bewegen kann: der Tech-Tech
von [`tech_tech`].

Jede Zeile des Bildes holt der VIC ihre Punkte aus dem Zeichensatz, den `$D018` in diesem Moment
nennt, während die Codes der Zeichen nur einmal in 8 Zeilen aus dem Bildschirm kommen. Deshalb wechselt
der Eintrag in jeder Zeile den Zeichensatz und damit den Platz dieser Zeile des Logos um 8 Punkte,
und das feine Scrolling (`$D016`) für die 0 bis 7 Punkte dazwischen. Mit 8 Zeichensätzen kann sich
eine Zeile um 0 bis 63 Punkte bewegen.

Die Zeichensätze enthalten dasselbe Logo, jeder 8 Punkte weiter rechts; der Bildschirm zeigt es über
eigene Codes: [`show`](TechTech::show) schreibt beides. [`set`](TechTech::set) gibt jeder Zeile ihren
Platz. Bis zum ersten `set` lässt der Eintrag das Band in Ruhe, und auch für ein oder zwei Bilder
danach und nach einer Änderung des vertikalen Scrollings: `set` markiert die Bad Lines dort, wo der
Eintrag sie im Bild davor gesehen hat, und der Eintrag zeigt nur, was für ihn markiert wurde.

Speicher: die 1 bis 8 Zeichensätze (je 2 KB) und der Bildschirm, alle in einer Bank des VIC; das Logo
belegt die ersten `8 × (1 + characters)` Bytes jedes Zeichensatzes. Zeit: [`show`](TechTech::show)
einmal, [`set`](TechTech::set) einmal pro Bild und der Eintrag von 13 Zeilen vor dem Band bis zu
seinem Ende. Der Artikel *Tech-Tech* in der Anleitung erklärt es.

```ignore
# use c64::prelude::*;
# static FONT: [u8; 16] = [0; 16];
# static LOGO: [u8; 48] = [1; 48];
static LIST: Copper<1> = Copper::new([fx::tech_tech(115, 16)]);
let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
tech.show(&FONT, &LOGO, 24, 8, 5);
LIST.start();
tech.set(&[0, 2, 4, 6, 8, 10, 12, 14, 15, 13, 11, 9, 7, 5, 3, 1]);
```

<!-- entry: c64_fx::TechTech::new en:e903ee2b37d260ce -->
Ein Tech-Tech, dessen Zeichensätze bei `sets` liegen (1 bis 8 davon, jeder an einem Vielfachen von
$800) und dessen Bildschirm bei `screen` liegt. Alle müssen in einer Bank des VIC liegen, und nicht
bei $1000-$1FFF oder $9000-$9FFF, wo er seine eigenen Zeichen sieht.

Der Bildschirm darf in der zweiten Hälfte eines Zeichensatzes beginnen, wenn das Logo sie frei lässt
([`show`](TechTech::show) prüft es): So passen 8 Zeichensätze und der Bildschirm in die 16 KB einer
Bank. Mehr Zeichensätze geben mehr Raum zum Bewegen ([`reach`](TechTech::reach), je 8 Punkte) und
belegen je 2 KB. `new` schreibt noch nichts.

Bricht ab, wenn es keine Zeichensätze gibt oder mehr als 8, wenn der Bildschirm nicht an einem
Vielfachen von $400 liegt oder ein Zeichensatz nicht an einem Vielfachen von $800, wenn einer bei
$1000-$1FFF oder $9000-$9FFF liegt, wenn ein Zeichensatz in einer anderen Bank liegt als der
Bildschirm oder wenn zwei Zeichensätze gleich sind.

```ignore
# use c64::prelude::*;
let tech = fx::TechTech::new(&[0x8000, 0x8800, 0xA000, 0xA800], 0x8400);
assert_eq!(tech.reach(), 32);
```

<!-- entry: c64_fx::TechTech::reach en:bb1a3c6ef6d469dc -->
Die Plätze, die eine Zeile haben kann: 0 bis `reach() - 1` Punkte nach rechts, 8 für jeden
Zeichensatz.

```ignore
# use c64::prelude::*;
let tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
assert_eq!(tech.reach(), 16);
```

<!-- entry: c64_fx::TechTech::ready en:20700f52a435d12b -->
Ob [`set`](TechTech::set) sofort weitermachen kann: Das Band hat mit den Plätzen des letzten Aufrufs
begonnen.

```ignore
# use c64::prelude::*;
# let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
if tech.ready() {
    tech.set(&[3; 48]);
}
```

<!-- entry: c64_fx::TechTech::set en:547145130e619aef -->
Gibt den Zeilen des Bands ihre Plätze für das nächste Bild: Zeile `i` rückt `places[i]` Punkte nach
rechts, 0 bis [`reach`](TechTech::reach) − 1.

Wartet, bis das Band mit den Plätzen des letzten Aufrufs begonnen hat: einmal pro Bild. Der Eintrag
[`tech_tech`] muss laufen, sonst wartet der zweite Aufruf ewig: [`ready`](TechTech::ready) sagt, ob er
warten würde. `places` hat so viele Einträge, wie das Band Zeilen hat; bei weniger behalten die Zeilen
darunter Plätze aus früheren Bildern. Zusätzlich zum Warten 1.907 Takte für 48 Plätze und 4.269 für
120 (gemessen: `fx_techtech`).

Bricht ab, wenn es mehr als [`TECH_TECH_LINES`] Plätze sind oder einer zu weit ist.

```ignore
# use c64::prelude::*;
# let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
let mut places = [0u8; 48];
fx::sample(&fx::sine(7, 7), 0, 4, &mut places); // 0 to 14 dots
tech.set(&places);
```

<!-- entry: c64_fx::TechTech::show en:c4794cf39f615afc -->
Schreibt das Logo in die Zeichensätze und seine Codes in die Textzeilen ab `row` des Bildschirms, ab
Spalte `column`, und stellt alle Zeilen auf Platz 0.

Das Logo ist `logo`, Codes von `font` (je 8 Bytes) in Zeilen der Breite `width`. Eine Textzeile des
Bildschirms bekommt `width + sets - 1` eigene Codes, die anderen Spalten den Code 0, ein leeres
Zeichen. So hat das Logo `rows × (width + sets - 1)` Zeichen, höchstens 255: mit 8 Zeichensätzen
6 Zeilen aus 35 oder 8 Zeilen aus 24. In den Zeichensätzen belegen sie die ersten
`8 × (1 + characters)` Bytes.

Die Farben sind die des Farb-RAMs: Schreiben Sie es selbst. Das feine Scrolling des Bands wird zu
`$D016` addiert, so wie es jetzt ist: Schalten Sie 38 Spalten und Multicolor vorher ein oder aus.

Es schreibt die Zeichensätze mit `mem::ram_copy_in`, auch unter den Chips und dem KERNAL (Interrupts
warten während jeder Kopie): 271.745 Takte für 8 Zeichensätze eines Logos aus 4 Zeilen zu 24
(gemessen: `fx_techtech`). Rufen Sie es einmal auf, nicht in jedem Bild.

Bricht ab, wenn das Logo nicht passt, ein Code davon nicht in `font` ist, der Bildschirm in dem Teil
eines Zeichensatzes liegt, den das Logo benutzt, oder etwas im Programm läge.

```ignore
# use c64::prelude::*;
# static FONT: [u8; 16] = [0; 16];
let mut tech = fx::TechTech::new(&[0xA000, 0xA800], 0xB000);
// Two rows of 3: a 3 × 2 block of the font's character 1.
tech.show(&FONT, &[1, 1, 1, 1, 1, 1], 3, 10, 0);
```

<!-- entry: c64_fx::agsp en:900ce7f4f9b31314 -->
Ein Eintrag, der den Bildschirm bei Zeichen `start` seiner 1024 beginnen lässt (0 bis 1023), mit
seiner ersten Textzeile `fine` Zeilen tiefer (0 bis 7): Der Bildschirm und seine Farben scrollen in
jede Richtung, um ganze Zeichen, und kein Byte wird kopiert. „Any Given Screen Position“, der Trick
der großen Scrolling-Spiele der späten C64-Jahre. Die erste Textzeile liegt bei Zeile 75 + `fine`
([`AGSP_FIRST_LINE`]); mit dem feinen horizontalen Scrolling (`vic::set_scroll_x`, 38 Spalten) bewegt
sich der Bildschirm weich.

Der Trick: drei andere im schwarzen Band über der ersten Textzeile (Zeilen 48 bis 74 + `fine`). Eine
Lücke ([`fld`](crate::fld)), in der keine Textzeile beginnt, dann `start / 40` Zeilen
[`line_crunch`](crate::line_crunch), jede 40 Zeichen weiter, dann eine Zeile
[`vsp`](crate::vsp) für den Rest. Der Zähler des VIC hat 10 Bits: Nach Zeichen 1023 kommt 0, auf dem
Bildschirm wie im Farb-RAM, das ebenfalls 1024 Plätze hat. Wenn sich der Bildschirm um ein Zeichen
bewegt, sind die Zeichen, die auf der einen Seite hereinkommen, die, die auf der anderen hinausgehen,
eine Textzeile versetzt: Das Programm schreibt diese, 22 Zeichen für einen Schritt zur Seite, 40 für
einen Schritt nach oben oder unten, und ihre Farben.

**DAS RISIKO von VSP** ([`vsp`](crate::vsp)) ist dasselbe, mit einer Ausnahme: Wenn `start` ein
Vielfaches von 40 ist, findet kein VSP statt, der Eintrag quetscht nur Zeilen zusammen.

Am besten mit 24 Textzeilen (`vic::Control1::ROWS25` aus): Mit 25 lassen `fine` 5 bis 7 die Zeilen
248 bis 250 ohne Textzeile (keine kann nach Zeile 247 beginnen), und der VIC zeigt dort sein
Idle-Byte.

Das vertikale Scrolling bleibt danach bei `(3 + fine) & 7`; der Eintrag braucht kein
`copper::scroll_y` für das nächste Bild. Keine Sprites im Band. Er kostet Zeit des Hauptprogramms von
Zeile 34 bis zur ersten Textzeile: Der Test `fx_vsp` hat auf PAL 855 Promille der Zeit eines
gewöhnlichen Textbildschirms übrig gemessen, 825 und 824 auf den zwei NTSC-Maschinen. Er braucht
[`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` startet ihn). Bilder, in
denen der Interrupt zu spät kam, zeigen den Bildschirm ab Zeichen 0: [`agsp_late`] zählt sie.

Ändern Sie `start`, `fine` und das feine Scrolling zur Seite gemeinsam, unterhalb des Bildschirms
(`vic::wait_line(251)`, dann `Copper::set`), sonst reißt das Bild. Bricht ab (in einem `const`: wird
nicht kompiliert), wenn `start` 1024 oder mehr ist oder `fine` 8 oder mehr.

Der Artikel *AGSP* in der Anleitung erklärt die drei Tricks, ihre Takte und welche Zeichen vor und
nach einem Schritt zu schreiben sind.

```ignore
# use c64::prelude::*;
// The screen and its colours run through the 1024 characters, one line and one character a picture.
static LIST: Copper<1> = Copper::new([fx::agsp(0, 0)]);
LIST.start();
let mut t = 0u16;
loop {
    vic::wait_line(251);
    LIST.set(0, fx::agsp(t / 8 * 41 % 1024, 7 - (t % 8) as u8));
    t = t.wrapping_add(1);
}
```

<!-- entry: c64_fx::agsp_late en:e069bb75d057c492 -->
Wie viele Bilder [`agsp`] seit dem Start verpasst hat, weil sein Interrupt zu spät kam (ein anderer
Interrupt hat ihn aufgehalten); zählt nach 255 bei 0 weiter.

```ignore
# use c64::prelude::*;
if fx::agsp_late() > 0 {
    vic::BORDER.write(Color::Red);
}
```

<!-- entry: c64_fx::clean_gaps en:23bcff145d38ce7e -->
Schreibt eine 0 in das letzte Byte des Speichers des VIC, wenn es frei ist: Dann zeigen die geöffneten
Rahmen ([`open_borders`]), das Band von [`open_sides`] und die Lücken von [`fld`] nur den Hintergrund
und die Sprites, kein Muster aus schwarzen Punkten.

An diesen Stellen hat der VIC nichts zu lesen und zeigt das letzte Byte seiner Bank: `$3FFF` in der
ersten, `$7FFF`, `$BFFF` in den nächsten. `$3FFF` liegt mitten in vielen Programmen, und ein Programm,
das einfach dorthin schreibt, zerstört sich selbst, sobald es so groß wird. Deshalb sieht diese
Funktion zuerst nach. `false`: Das Byte gehört dem Programm, seinen Variablen, seinem Stack oder
Speicher, den es mit `mem::claim` bekommen hat, oder es ist `$FFFF`, der Interrupt-Vektor des
Prozessors: Es wird nichts geschrieben, die Punkte bleiben. Rufen Sie es auf, nachdem Sie die Bank
gewählt haben (`VideoLayout::apply`); später belegter Speicher kann das Byte wieder ändern.

```ignore
# use c64::prelude::*;
if !fx::clean_gaps() {
    vic::BACKGROUND0.write(Color::Black); // the dots are black: on black, nobody sees them
}
```

<!-- entry: c64_fx::facing en:b0a99ba4bc0b4bfa -->
Welche Flächen einer Form zum Auge schauen, aus ihren Punkten auf der Leinwand: Bit `i` ist gesetzt,
wenn die Ecken `[a, b, c]` von Fläche `i` auf der Leinwand im Uhrzeigersinn laufen (mit y nach unten:
Das Kreuzprodukt `(b − a) × (c − a)` ist größer als 0). Geben Sie die Ecken jeder Fläche im
Uhrzeigersinn an, von außen gesehen, dann zeigt eine konvexe Form (ein Würfel, eine Pyramide, ein
Raumschiff ohne Dellen) genau die Flächen, deren Bits gesetzt sind: Die anderen liegen dahinter. Das
Verfahren von Codebase64s `base:backface_culling`, mit exakten Produkten, solange die Ecken weniger
als 128 Punkte auseinanderliegen (sonst halbiert), in Assembler: etwa 340 Takte pro Fläche.

Bricht ab bei mehr als 15 Flächen oder wenn eine Fläche einen Punkt nennt, den es nicht gibt.

```ignore
# use c64::prelude::*;
// A square, clockwise on the canvas: it faces the eye. The same corners the other way round don't.
let points = [[10, 10], [50, 10], [50, 50], [10, 50]];
assert_eq!(fx::facing(&points, &[[0, 1, 2], [0, 2, 1]]), 0b01);
```

<!-- entry: c64_fx::fld en:6312f1c5722c2b7a -->
Ein Eintrag, der ab Zeile `line` eine Lücke aus `lines` Zeilen öffnet: Der VIC beginnt dort keine
Textzeile, und die nächste bei Zeile `line + lines`. Alles unter der Lücke rückt nach unten, und im
Speicher bewegt sich kein Byte: „Flexible Line Distance“.

Der Trick: Der VIC beginnt eine Textzeile dort, wo die untersten drei Bits der Zeile dem vertikalen
Scrolling gleichen (`$D011` Bits 0 bis 2, in den Zeilen 48 bis 247), und der Eintrag ändert das
Scrolling in jeder Zeile der Lücke, sodass es nie passt. Eine Textzeile, die vor `line` begonnen hat,
wird bis zu ihrem Ende gezeigt; lassen Sie die Lücke am besten mit einer Textzeile beginnen, bei 51,
59, ... 243 (mit dem Scrolling auf 3). In der Lücke zeigt der VIC den Hintergrund und das letzte Byte
seines Speichers (`$3FFF` in der ersten Bank) als Muster aus schwarzen Punkten (eine 0 dort:
[`clean_gaps`](crate::clean_gaps)); im Bitmap-Modus Schwarz.

`line` ist 16 bis 247, `line + lines` höchstens 248 (keine Textzeile beginnt nach 247), und `lines`
darf 0 sein: Dann tut der Eintrag nichts, für eine Lücke, die sich von Bild zu Bild ändert (siehe
unten).

**Das vertikale Scrolling bleibt verändert** bis zum Ende des Bildes, damit die Textzeilen unter der
Lücke weiter alle 8 Zeilen kommen: Stellen Sie es für das nächste Bild mit `copper::scroll_y(258, 3)`
in derselben Tabelle zurück (oder im Hauptprogramm, nach `vic::wait_line(251)`).

Er kostet Zeit des Hauptprogramms von Zeile `line - 8` bis zum Ende der Lücke. Anders als die anderen
Effekte braucht er keinen genauen Takt: Sprites dürfen überall sein, und der Eintrag selbst braucht
kein [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`copper::scroll_y` braucht es,
`Copper::start` startet ihn). Der Test `fx_fld` hat eine Lücke von 150 Zeilen ab Zeile 51 gemessen:
483 Promille der Zeit eines gewöhnlichen Textbildschirms übrig auf PAL, 377 und 374 auf den zwei
NTSC-Maschinen.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `line` nicht 16 bis 247 ist oder
`line + lines` größer als 248. Ein [`line_crunch`] kann nicht direkt nach der Lücke kommen, und eine
Lücke nicht direkt nach einem Crunch: Der Interrupt jedes Eintrags kommt 8 Zeilen vor seiner Zeile,
während der davor noch läuft.

Der Artikel *FLD und Line Crunch* in der Anleitung erklärt, wie der VIC eine Textzeile beginnt, und
beide Tricks.

```ignore
# use c64::prelude::*;
// A logo in rows 0 to 4 that bounces: a gap above it, 0 to 40 lines.
static LIST: Copper<2> = Copper::new([fx::fld(51, 0), copper::scroll_y(258, 3)]);
LIST.start();
let mut t = 0u8;
loop {
    vic::wait_line(251);
    LIST.set(0, fx::fld(51, BOUNCE[t as usize % BOUNCE.len()]));
    t = t.wrapping_add(1);
}
# static BOUNCE: [u8; 2] = [0, 40];
```

<!-- entry: c64_fx::fli en:e7329acaba3e1b9a -->
Der Eintrag der Raster-Tabelle, der ein [`Fli`]-Bild zeigt: von Zeile 51 bis 250, das ganze Bild. Sein
Interrupt kommt bei Zeile 43; der nächste Eintrag der Tabelle kann ab Zeile 252 kommen.

In jeder Zeile des Bildes ändert der Eintrag das vertikale Scrolling, den Bildschirm und den
Hintergrund (`$D011`, `$D018`, `$D021`) zu ihren genauen Takten, sodass der VIC dort neue Farben liest.
Er wartet mit dem Timer auf seinen Takt: Er braucht
[`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` startet ihn). Die Zeilen
sind auf PAL und NTSC dieselben; die übrige Zeit nicht. Gemessen mit einer Zählschleife (Test
`fx_fli`), behält das Hauptprogramm 296 Promille der Zeit eines gewöhnlichen Bitmap-Bildes auf PAL,
167 auf NTSC und 162 auf dem alten NTSC: genug für Musik und einen Lader.

Bilder, in denen der Interrupt zu spät kam (ein anderer hat ihn aufgehalten), erscheinen ohne FLI:
[`fli_late`] zählt sie. [`Fli::show`] bringt das Bild an seinen Platz.

```ignore
extern "C" fn play_music() { /* sound::... */ }
static TABLE: [Raster; 2] = [fx::fli(), Raster::new(260, play_music)];
```

<!-- entry: c64_fx::fli_late en:87cd4185b3319941 -->
Wie viele Bilder seit dem Start des Programms ohne FLI erschienen sind: Der Interrupt von [`fli`] kam
zu spät. Für Tests, und um zu sehen, ob andere Interrupts ihm im Weg sind.

```ignore
assert_eq!(fx::fli_late(), 0);
```

<!-- entry: c64_fx::line_crunch en:3938f7c1f70d3fe4 -->
Ein Eintrag, der ab Zeile `line` `rows` Textzeilen auf je eine Zeile zusammenquetscht: Die Textzeilen
darunter rücken nach oben, 7 Zeilen für jede gequetschte Textzeile, und der Bildschirm zeigt, was
`rows` Textzeilen weiter in seinem Speicher liegt. Scrolling nach oben, ohne ein Byte zu bewegen.

`line` muss die erste Zeile einer Textzeile sein (51, 59, ... 243 mit dem vertikalen Scrolling auf 3;
sonst tut der Eintrag nichts), und `line + rows` höchstens 248. Die gequetschten Zeilen sind schwarz
(der VIC wird für sie in einen ungültigen Modus geschaltet), und die Textzeile danach ist eine
gewöhnliche.

Der Trick: In jeder gequetschten Zeile findet der VIC das vertikale Scrolling passend, beginnt eine
Textzeile zu zeigen, und in Takt 4 passt das Scrolling nicht mehr, bevor der VIC den Bus angefordert
hat. Er zeigt eine Zeile, die letzte einer Textzeile, und macht 40 Zeichen weiter hinten weiter. Die
Textzeilen darunter kommen ab `line + rows` alle 8 Zeilen: **Das vertikale Scrolling bleibt
verändert**, wie bei [`fld`]; stellen Sie es mit `copper::scroll_y(258, 3)` zurück. Unten geht der
Bildschirm über seine 1000 Zeichen hinaus: die 24 Bytes danach (darunter die Sprite-Zeiger) und
wieder sein Anfang. Eine Lücke von [`fld`] dort verbirgt das.

Keine Sprites in den gequetschten Zeilen und in der Zeile davor: Diese belegen die Takte, die der Trick
braucht. Er kostet Zeit des Hauptprogramms von Zeile `line - 8` bis `line + rows`. Das Schreiben muss
in einem von 12 Takten am Anfang jeder gequetschten Zeile landen, deshalb wartet der Eintrag mit dem
Timer und braucht [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` startet
ihn); seine Schleife dauert genau eine Zeile auf PAL und auf beiden NTSC-Maschinen, und die Zeilen
sind auf allen dreien dieselben. Bilder, in denen der Interrupt zu spät kam (ein anderer hat ihn
aufgehalten), erscheinen ohne den Crunch: [`line_crunch_late`] zählt sie.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `line` nicht 48 bis 247 ist, `rows` 0 ist
oder `line + rows` größer als 248.

Der Artikel *FLD und Line Crunch* in der Anleitung erklärt es, mit den Takten, einzeln gemessen.

```ignore
# use c64::prelude::*;
// Rows 0 to 2 crunched: row 3 comes at line 54, row 24 ends at line 229. From line 230 on the VIC
// would show what lies beyond the screen: a gap there, to line 247.
static TABLE: [Raster; 3] = [fx::line_crunch(51, 3), fx::fld(230, 18), copper::scroll_y(258, 3)];
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

<!-- entry: c64_fx::line_crunch_late en:1e582948b2f8f34f -->
Wie viele Bilder seit dem Start des Programms ohne [`line_crunch`] erschienen sind: Sein Interrupt kam
zu spät. Für Tests; er zählt bis 255 und beginnt dann wieder bei 0.

```ignore
assert_eq!(fx::line_crunch_late(), 0);
```

<!-- entry: c64_fx::mul en:8990320d9ab87de8 -->
`a × b`, exakt: 61 bis 69 Takte in Assembler (gezählt), 108 mit dem Aufruf aus Rust (gemessen:
`fx_vectors`). Rusts eigenes `*` für `u16` ist eine 32-Bit-Multiplikation mit ihrer Überlaufprüfung,
590 Takte (ADR 0045). Mit Quadrattabellen (2 KB): a × b = f(a + b) − f(a − b), f(x) = x² / 4. Der
Artikel *Vektoren* in der Anleitung erklärt den Trick.

```ignore
# use c64::prelude::*;
assert_eq!(fx::mul(-100, 127), -12_700);
```

<!-- entry: c64_fx::multiplexer en:c1b067984909fa5b -->
Der Eintrag der Raster-Tabelle, der die Sprites des [`Multiplexer`] zeigt. Seine Arbeit beginnt bei
Zeile 8, über dem Bildschirm, und geht bis hinunter zur Zeile `end`: Ab dort kann die Tabelle ihren
nächsten Eintrag haben (eine Punkteanzeige, Musik). Unterhalb von `end` stellt er keine Sprites mehr
um: Dort sehen Sie nur Sprites der oberen 8 eines Bildes, falls sie dort sind. 256 lässt die Sprites
bis in den unteren Rahmen hinunter.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `end` nicht 40 bis 256 ist.

Rufen Sie [`irq::start_stable_timer`](c64_irq::start_stable_timer) einmal vor
[`irq::set_rasters`](c64_irq::set_rasters) mit diesem Eintrag auf: Seine Routine wartet mit diesem
Timer auf den genauen Takt einer Zeile, und `set_rasters` stoppt das Programm mit einer Meldung, wenn
der Timer nicht läuft.

Der Anteil des Interrupts an der Zeit, gemessen mit einer Zählschleife (Test `fx_mux`): Ohne etwas zu
zeigen, behält das Hauptprogramm 97,6 % der Zeit eines gewöhnlichen Bildes auf PAL, mit 32 Sprites in
4 Reihen zu 8 behält es 68,2 % (62,8 % auf NTSC), eingeschlossen das, was der VIC zum Zeichnen der
Sprites braucht.

```ignore
// Sprites down to the last line of the screen, the music below.
extern "C" fn play_music() { /* sound::... */ }
static TABLE: [Raster; 2] = [fx::multiplexer(256), Raster::new(260, play_music)];
```

<!-- entry: c64_fx::open_borders en:56faafc2e1dac7f1 -->
Ein Eintrag, der den oberen und unteren Rahmen öffnet, und mit `side_lines` den seitlichen Rahmen in
so vielen Zeilen ab Zeile 251: Dort können Sprites gezeigt werden.

Ohne den Trick endet der Bildschirm bei Zeile 250, und der Rahmen wird darunter bis zum Ende des
Bildes gezeichnet und über dem Bildschirm bis Zeile 50. Geöffnet ist der Rahmen von Zeile 251 bis
Zeile 50 des nächsten Bildes verschwunden: Was Sie dort sehen, sind Sprites und zwischen ihnen die
Farbe des Hintergrunds. Im Textmodus zeigt der VIC dort außerdem das letzte Byte seines Speichers
(`$3FFF` in der ersten Bank) als Muster aus schwarzen Punkten; mit einer 0 dort ([`clean_gaps`]) oder
einem schwarzen Hintergrund ist die Fläche sauber. Im Bitmap-Modus ist sie schwarz.

Mit seitlichem Rahmen reicht die Fläche außerdem bis zum linken und rechten Rand des Bildes. Ein
Sprite mit X 0 steht im linken Rahmen, mit X 344 im rechten (der Bildschirm ist X 24 bis 343). Sie
bleiben `side_lines` Zeilen lang offen: 2 bis [`MOST_SIDE_LINES`] (auf NTSC-Maschinen bis 59, mehr
werden weggelassen).

Er kostet Zeit des Hauptprogramms von Zeile 241 bis 252, und mit seitlichem Rahmen bis zu dessen
letzter Zeile; der nächste Eintrag der Tabelle muss danach kommen. Das Y eines Sprites hat 8 Bits:
Auf einer PAL-Maschine wird ein Sprite mit Y 10 bei Zeile 11 gezeichnet, über dem Text, und noch
einmal bei Zeile 267, darunter.

Der Textbildschirm bleibt, wie er ist. Mit seitlichem Rahmen verlieren seine letzten zwei Zeilen ihr
Scrolling zur Seite (`$D016` hat von Zeile 249 bis zum Ende des seitlichen Rahmens 40 Spalten und kein
Scrolling, dann wieder seinen alten Wert). Ab Zeile 252 hat der Bildschirm 25 Textzeilen (`$D011`
Bit 3), egal wie viele er vorher hatte: Der Trick schaltet in Zeile 249 auf 24 Textzeilen und zurück.

Er wartet mit dem Timer auf seinen Takt, also braucht er
[`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` startet ihn). In einem Bild,
in dem sein Interrupt zu spät kam (ein anderer Interrupt hat ihn aufgehalten), bleibt der Rahmen
geschlossen; kein Zähler meldet es.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `side_lines` 1 ist oder größer als
[`MOST_SIDE_LINES`].

Der Artikel *Den Rahmen öffnen* in der Anleitung erklärt den Trick, mit gezählten Takten.

```ignore
// Only the upper and lower border.
static TABLE: [Raster; 1] = [fx::open_borders(0)];
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

<!-- entry: c64_fx::open_sides en:4bcf5e12e5e65c76 -->
Ein Eintrag, der den seitlichen Rahmen in `lines` Zeilen ab Zeile `line` öffnet, dort, wo der
Bildschirm ist: Sprites erscheinen dort über die ganze Breite des Bildes, von X 0 im linken Rahmen bis
X 344 im rechten, auf jeder Höhe. Im Band beginnt keine Textzeile: Der VIC zeigt dort seine
Hintergrundfarbe, wie in der Lücke von [`fld`](crate::fld). „Different Y Sprite Position“, DYSP: der
Effekt der Demos mit Sprites, die durch den Rahmen schwingen.

Der Trick, in jeder Zeile des Bands: In ihrem Takt 55 schaltet der Eintrag den Bildschirm für einen
Moment auf 38 Spalten, sodass der VIC den rechten Rand der 40 nicht sieht und seinen Rahmen nie
beginnt ([`open_borders`](crate::open_borders) tut das unterhalb des Bildschirms). Und er ändert das
vertikale Scrolling so, dass es zu keiner Zeile passt: Im Band gibt es keine Bad Lines, in denen der
VIC dem Prozessor die Zeit nehmen würde. Die Sprites in einer Zeile belegen 0 bis 19 ihrer Takte, je
nachdem, welche dort gezeichnet werden; der Eintrag misst die Zeit in jeder Zeile neu, also dürfen die
Sprites überall sein. Er braucht [`irq::start_stable_timer`](c64_irq::start_stable_timer)
(`Copper::start` startet ihn).

`line` ist 51 bis 250 und `line + lines` höchstens 251, das Ende des Bildschirms. Eine Textzeile, die
vor `line` begonnen hat, wird im Band bis zu ihrem Ende gezeigt; lassen Sie das Band am besten mit
einer Textzeile beginnen: 51, 59, ... mit dem vertikalen Scrolling auf 3. Es darf nicht in der zweiten
Zeile einer Textzeile beginnen (52, 60, ...): Dort tut der Eintrag nichts. Die Zeile nach dem Band
zeigt ebenfalls den Hintergrund, und die Textzeilen gehen danach weiter, alle 8 Zeilen: Wie bei
[`fld`](crate::fld) **bleibt das vertikale Scrolling verändert**; stellen Sie es mit
`copper::scroll_y(258, 3)` in derselben Tabelle zurück. Im Textmodus zeigt der VIC im Band das letzte
Byte seines Speichers (`$3FFF` in der ersten Bank) als Muster aus schwarzen Punkten; mit einer 0 dort
([`clean_gaps`](crate::clean_gaps)) oder einem schwarzen Hintergrund ist das Band sauber.

`$D016` hat von Zeile `line - 1` bis zum Ende des Bands 40 Spalten und kein Scrolling, dann wieder
seinen alten Wert. Er kostet Zeit des Hauptprogramms von Zeile `line - 13` bis zum Ende des Bands: Bei
einem Band von 160 Zeilen auf PAL bleiben 138 der 312 Zeilen des Bildes übrig. Bilder, in denen der
Interrupt zu spät kam (ein anderer hat ihn aufgehalten), erscheinen ohne das Band:
[`open_sides_late`] zählt sie. Derselbe Code läuft auf PAL und NTSC; er misst die Länge einer Zeile.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `line` nicht 51 bis 250 ist, `lines` 0 ist
oder das Band über Zeile 250 hinausgeht.

Der Artikel *DYSP* in der Anleitung erklärt die Schleife Takt für Takt, und wie die Takte der Sprites
herausgemessen werden.

```ignore
# use c64::prelude::*;
// Rows 0 to 2 of text, then a band of 160 lines for sprites, then the rows go on.
static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);
LIST.start();
vic::set_sprite_pos(Sprite::S0, 0, 120); // in the left border
```

<!-- entry: c64_fx::open_sides_late en:ba08dabb07ecba72 -->
Wie viele Bilder [`open_sides`] seit dem Start verpasst hat, weil sein Interrupt zu spät kam (ein
anderer Interrupt hat ihn aufgehalten); zählt nach 255 bei 0 weiter.

```ignore
# use c64::prelude::*;
if fx::open_sides_late() > 0 {
    vic::BORDER.write(Color::Red);
}
```

<!-- entry: c64_fx::sample en:971f0dea3ec7434e -->
Füllt `out` aus einer Wellentabelle: `out[k] = table[angle + k × step]` (die Winkel laufen bei 256
über). Die Höhen eines DYCP-Bands, die Positionen von Sprites auf einer Welle, ein Eintrag pro Zeile
eines Tech-Techs: Jeder Effekt, der schwingt, braucht das, 50-mal in der Sekunde.

```ignore
# use c64::prelude::*;
static WAVE: [u8; 256] = fx::sine(20, 20);
let mut heights = [0u8; 40];
fx::sample(&WAVE, 0, 16, &mut heights); // two waves over 40 columns
assert_eq!(heights[4], 40);
```

Bricht ab, wenn `out` mehr als 255 Plätze hat. 40 Werte brauchen 1.107 Takte, 25 bis 26 pro Wert
(gemessen: `fx_dycp`; dieselbe Schleife in Rust brauchte 3.058). [`sample_add`] addiert eine zweite
Welle. Nicht aus einem Interrupt, während das Hauptprogramm gerade Werte abtastet: Die Routine schreibt in ihren
eigenen Code.

<!-- entry: c64_fx::sample_add en:a39794a67aed4bb8 -->
Addiert eine Welle zu `out`: `out[k] += table[angle + k × step]` (Winkel und Summen laufen bei 256
über). Zwei Wellen anderer Längen, addiert, ergeben die Wolken eines Plasmas, die sich nie ganz
wiederholen.

```ignore
# use c64::prelude::*;
static WAVE: [u8; 256] = fx::sine(64, 63);
let mut values = [0u8; 25];
fx::sample(&WAVE, 0, 7, &mut values);
fx::sample_add(&WAVE, 64, 3, &mut values);
assert_eq!(values[0], 64 + 127);
```

Bricht ab, wenn `out` mehr als 255 Plätze hat. 32 bis 34 Takte pro Wert (gezählt in `asm/dycp.s`);
füllen Sie `out` vorher mit [`sample`]. [`Plasma`](crate::Plasma) bekommt seine Tabellen auf diese
Weise. Nicht aus einem Interrupt, während das Hauptprogramm gerade Werte abtastet: Die Routine schreibt in ihren
eigenen Code.

<!-- entry: c64_fx::sine en:1460f17d9914c2d4 -->
Eine Sinuswelle aus 256 Schritten um `middle`, `amplitude` nach oben und unten: Eintrag `a` ist
`middle + amplitude × sin(a × 360° / 256)`, gerundet. Beim Kompilieren gemacht, aus einer Tabelle einer
Viertelwelle in 16 Bits: Ein `static` kostet 256 Bytes und keine Zeit.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn die Welle 0 bis 255 verlässt: `middle` muss
mindestens `amplitude` sein und `middle + amplitude` höchstens 255. Am besten in einem `static` oder
einem `const`: Zur Laufzeit aufgerufen, berechnet es die 256 Einträge womöglich dort, mit
32-Bit-Arithmetik.

```ignore
# use c64::prelude::*;
// Heights for a DYCP band of 6 rows: 0 to 40 lines.
static WAVE: [u8; 256] = fx::sine(20, 20);
assert_eq!((WAVE[0], WAVE[64], WAVE[128], WAVE[192]), (20, 40, 20, 0));
```

<!-- entry: c64_fx::tech_tech en:7fa7d30cd1be118e -->
Ein Eintrag für ein Tech-Tech-Band aus `lines` Zeilen ab Zeile `line`: In jeder seiner Zeilen zeigt der
VIC das Logo von [`TechTech`] an dem Platz, den [`TechTech::set`] dieser Zeile gegeben hat. Unter dem
Band ist alles wie vorher.

`line` ist 16 bis 250, `lines` 1 bis [`TECH_TECH_LINES`], und das Band endet spätestens in Zeile 250.
Er braucht [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` startet ihn). Er
kostet Zeit des Hauptprogramms von Zeile `line - 13` bis zum Ende des Bands. Bilder, in denen das Band
zu spät begann (ein anderer Interrupt hat es aufgehalten) oder eine Zeile verlor, zählt
[`tech_tech_late`]. Ein Band zur Zeit: Die Zeilentabellen gehören dem Eintrag.

Sprites belegen in den Zeilen des Bands Takte, die es braucht. Halten Sie sie aus dem Band und den
zwei Zeilen davor heraus; ein Sprite im Band schadet nicht, außer, auf PAL, Sprite 5, 6 oder 7 in einer
Bad Line direkt davor (gemessen im Test `fx_techtech_band`).

Der Test `fx_techtech_band` ließ Bänder oben, unten, aus 120 Zeilen und solche, die in einer Bad Line
beginnen, auf PAL und beiden NTSC-Maschinen laufen: kein Bild verspätet.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `line` nicht 16 bis 250 ist, `lines` nicht 1
bis [`TECH_TECH_LINES`] oder das Band über Zeile 250 hinausgeht.

Der Artikel *Tech-Tech* in der Anleitung erklärt die Routine, 22 Takte pro Zeile, und ihr Timing.

```ignore
# use c64::prelude::*;
// A logo of 6 rows from row 8 on: lines 115 to 162.
static LIST: Copper<1> = Copper::new([fx::tech_tech(51 + 8 * 8, 48)]);
LIST.start();
```

<!-- entry: c64_fx::tech_tech_late en:492758fd04541bc0 -->
Wie viele Bilder [`tech_tech`] seit dem Start zu spät begonnen hat (ein anderer Interrupt hat es
aufgehalten) oder in wie vielen eine Zeile zu spät kam (Sprites); zählt nach 255 bei 0 weiter.

```ignore
# use c64::prelude::*;
if fx::tech_tech_late() > 0 {
    vic::BORDER.write(Color::Red);
}
```

<!-- entry: c64_fx::vsp en:f44b310fd2320bd6 -->
Ein Eintrag, der den Bildschirm `chars` Zeichen weiter hinten in seinem Speicher beginnen lässt (0 bis
39): Der ganze Bildschirm rückt um so viele Zeichen nach links, jede Textzeile fließt in die darüber,
und die Farben wandern mit. Kein Byte wird kopiert, weder im Bildschirm noch im Farb-RAM. „Variable
Screen Position“, der Trick hinter dem schnellsten seitlichen Scrolling des C64; mit
[`agsp`](crate::agsp) beginnt der Bildschirm irgendwo in seinen 1024 Bytes.

Der Trick, „DMA Delay“: In der Zeile direkt über der ersten Textzeile ist der VIC untätig, und in ihrer
Mitte lässt der Eintrag das vertikale Scrolling zur Zeile passen. Der VIC beginnt dort eine Textzeile
zu zeigen, verspätet: Er liest weniger als 40 Zeichen, bevor die Zeile endet, und die nächste
Textzeile beginnt dort, wo er aufgehört hat. Das Schreiben muss im richtigen von 40 Takten landen; der
Eintrag wartet mit dem Timer darauf, also braucht er
[`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` startet ihn). Die Zeile
(47 + das vertikale Scrolling: 50 mit dem üblichen Wert 3) erscheint schwarz; bei einem Scrolling von
0 tut der Eintrag nichts, dann gibt es keine Zeile über der ersten Textzeile. Auch `chars` 0 tut
nichts.

**DAS RISIKO.** Auf manchen C64 beschädigt dieses Umschalten des VIC mitten in einer Zeile den
Speicher: In jeder Page des RAMs können die Bytes bei `$xx07`, `$xx0F`, ... `$xxFF` Bits voneinander
annehmen. Es hängt von der Maschine ab, von ihrem VIC, ihrer Temperatur, sogar vom Einschalten; auf
vielen Maschinen passiert es nie. VICE zeigt es mit `-VICIIvspbug`: Auf zwei von sechs emulierten
Maschinen hat die Beschädigung das VSP unseres Testbildes nach 6 und nach 22 Bildern gestoppt. Der
Artikel *VSP* in der Anleitung erklärt es und wie Demos sich schützen: Halten Sie die Bytes an diesen
Adressen in jeder Page gleich, oder legen Sie dort nichts von Wert ab. Nehmen Sie es in einer Demo;
nicht in einem Programm, dessen Daten überleben müssen.

Keine Sprites in den Zeilen des Eintrags. Er kostet Zeit des Hauptprogramms von Zeile 40 bis zur
VSP-Zeile. Bilder, in denen der Interrupt zu spät kam, erscheinen ohne VSP: [`vsp_late`] zählt sie.
Die Zeilen sind auf PAL und NTSC dieselben.

Bricht ab (in einem `const`: wird nicht kompiliert), wenn `chars` 40 oder mehr ist.

```ignore
# use c64::prelude::*;
// The screen runs to the left, one character a picture.
static LIST: Copper<1> = Copper::new([fx::vsp(0)]);
LIST.start();
let mut x = 0u8;
loop {
    vic::wait_line(251);
    LIST.set(0, fx::vsp(x));
    x = (x + 1) % 40;
}
```

<!-- entry: c64_fx::vsp_late en:b83ba7815496072a -->
Wie viele Bilder [`vsp`] seit dem Start verpasst hat, weil sein Interrupt zu spät kam (ein anderer
Interrupt hat ihn aufgehalten); zählt nach 255 bei 0 weiter.

```ignore
# use c64::prelude::*;
if fx::vsp_late() > 0 {
    vic::BORDER.write(Color::Red);
}
```
