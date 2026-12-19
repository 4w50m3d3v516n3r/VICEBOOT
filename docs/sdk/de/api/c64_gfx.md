<!-- entry: c64_gfx en:830695369c88c7cf -->
Bilder für den C64: Zeigen Sie, was Sie selbst oder andere gemalt haben, oder lassen Sie Ihr Programm zeichnen.

Mit dem Crate `c64` haben Sie es als `c64::gfx`.

# Ein Bild zeigen {#show-a-picture}

Legen Sie die Datei des Bildes neben Ihr Programm, und:

```text
static TOWN: Picture = Picture::new(include_bytes!("town.koa"));

fn start() {
    TOWN.show();
    loop {}
}
```

Das ist alles. Das Bild wird ein Teil des Programms, und der Compiler prüft, dass es wirklich eines
ist. Seine 10 KB sind allerdings ein Fünftel des Speichers: Für mehr als drei oder vier lassen Sie die Bilder
auf der Diskette und holen sie mit [`load`] eines nach dem anderen herein.

# Woher bekomme ich eines? {#where-do-i-get-one}

Die Malprogramme des C64 haben solche Dateien geschrieben, und die für den PC tun es noch heute (zum
Beispiel Multipaint und Pixcen). [`Format`] zählt auf, welche dieses Crate kennt.

# Was der C64 zeigen kann {#what-the-c64-can-show}

Es gibt zwei Arten von Bildern, und jede hat ihre eigene Regel:

- **Multicolor**: 160 x 200 Punkte, doppelt so breit wie hoch. In jedem Feld von 4 x 8 Punkten kann es
  drei Farben geben, und eine vierte, den Hintergrund, der im ganzen Bild derselbe ist.
- **Hires** („high resolution“, hohe Auflösung): 320 x 200 Punkte, aber nur zwei Farben in jedem Feld von 8 x 8.

Gute Grafiker planen ihre Bilder um diese Felder herum, und ein Malprogramm für den C64 hält die Regel
für Sie ein. Wurde das Bild in einem anderen Programm gemalt, muss es erst umgewandelt werden.

# Das Programm zeichnen lassen {#let-the-program-draw}

Eine [`Canvas`] ist ein leeres Bild, auf das Ihr Programm zeichnet:

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Blue);
canvas.circle(160, 100, 80);
canvas.text(120, 96, "Hello!");
```

Mit einem zweiten Bild hinter dem ersten bewegen sich Dinge ohne Flackern: [`Canvas::double`]. Die
Beispiele `chart` und `cube` sind vollständige Programme.

# Dinge bewegen {#let-things-move}

Ein [`Actor`] ist ein Sprite mit einer Rolle: ein Schiff, ein Ball. Er hat eine oder mehrere Formen
([`Shapes`]), bewegt sich über Text und Bilder und weiß, wen er berührt. Mit [`Characters`] malen Sie Ihre
eigenen Buchstaben, Mauern und Bäume. Die Beispiele `meteors` und `sea` zeigen beides.

# Für Experten {#for-experts}

Die Punkte kommen nach $E000, unter das KERNAL, und die Farben der Felder nach $C000 ([`PLACE`]). Mit
[`Picture::show_at`] und [`load_at`] wählen Sie einen anderen Ort.

Alles, was dieses Crate in den Speicher legt, liegt in der Bank 3 des VIC, $C000 bis $FFFF, meist dort, wo
der Prozessor ROM oder die Chips sieht und der VIC RAM: die Formen der Sprites ab $D000, Ihre eigenen Zeichen
ab $D800 ([`TEXT_PLACE`]), der Textbildschirm oder die Farben des Bildes bei $C000. Ein Programm, das bis
$C000 reicht, verliert also nur die 1.000 Bytes dort. Ein zweites Bild für [`Canvas::double`] kommt nach
[`SECOND_PLACE`], in Bank 2.

Gezeichnet wird mit handgeschriebenem Assembler und gezählten Takten; [`Canvas`] sagt, was es kostet.

<!-- entry: c64_gfx::Actor en:3ce8384dd1eb2ae7 -->
Ein Sprite, das eine Rolle spielt: der Held, ein Monster, ein Ball. Ein solcher Darsteller kennt seinen Ort
und seine Formen.

Der VIC hat acht Sprites, und ihre Register liegen bei `$D000` bis `$D02E` ([`c64_sys::vic`]). Ein
Darsteller schreibt sie für Sie: die Position (mit dem Rahmen mitgezählt, wie der VIC es will), ein- oder
ausgeschaltet, die Nummer seiner Form und seine Farbe. Er versteckt das Sprite auch, wenn es ganz außerhalb
des Bildschirms ist.

```ignore
static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ball = Actor::new(Sprite::S0, Shapes::load(&BALL), Color::Yellow);
ball.show_at(100, 50);
for _ in 0..100 {
    vic::wait_frames(1);
    ball.move_by(1, 1);
}
```

Orte zählen wie auf einer [`Canvas`](crate::Canvas): `x` ist, wie viele Punkte der linke Rand des Darstellers
vom linken Rand des Bildschirms entfernt ist, 0 bis 319, und `y`, wie viele Zeilen sein oberer Rand von oben
entfernt ist, 0 bis 199. Ein Sprite hat 24 x 21 Punkte. Ein Darsteller kann teilweise oder ganz draußen sein;
so fliegt er am Rand herein und hinaus.

Es gibt acht, [`Sprite::S0`] bis `S7`. Wo sich zwei überdecken, ist das mit der kleineren Nummer vorn.

Alles, was Sie ändern, ist sofort auf dem Bildschirm. Tun Sie es nach `vic::wait_frames(1)`, dann sieht
niemand eine halbe Bewegung.

<!-- entry: c64_gfx::Actor::frame en:6bc01ff3e5713eb4 -->
Welche seiner Formen Sie gerade sehen, von 0 an gezählt.

```ignore
# static MAN: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Cyan);
man.next_frame();
assert_eq!(man.frame(), 1);
```

<!-- entry: c64_gfx::Actor::hide en:81359cd300384dae -->
Macht ihn unsichtbar, sofort: Sein Bit im VIC-Register `$D015` wird gelöscht. Er behält seinen Ort und seine
Form, und er [berührt](Self::touches) niemanden mehr. [`show`](Self::show) holt ihn zurück.

```ignore
# static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
coin.show();
keyboard::wait_key();
coin.hide(); // somebody has taken it
```

<!-- entry: c64_gfx::Actor::is_shown en:f143a67265cd1eea -->
Ob er gerade mitspielt: nach [`show`](Self::show) ja, nach [`hide`](Self::hide) nicht.

```ignore
# static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
assert!(!coin.is_shown());
coin.show();
assert!(coin.is_shown());
```

<!-- entry: c64_gfx::Actor::move_by en:f7f1633361104728 -->
Bewegt ihn von seinem Ort aus: `dx` Punkte nach rechts und `dy` Zeilen nach unten; mit einem Minus nach links
und oben. Wie [`move_to`](Self::move_to); die Zahlen bleiben bei -32.768 und 32.767 stehen, statt überzulaufen.

```ignore
# static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
ship.show_at(150, 170);
ship.move_by(-2, 0); // a little to the left
```

<!-- entry: c64_gfx::Actor::move_to en:f6be0908cfc09237 -->
Bewegt ihn an diesen Ort: `x` Punkte vom linken Rand des Bildschirms, `y` Zeilen von oben, für seine linke
obere Ecke. Die Register des VIC werden sofort geschrieben; rufen Sie es nach `vic::wait_frames(1)` auf, dann
sieht niemand eine halbe Bewegung. Außerhalb des Bildschirms wird er abgeschaltet, und wieder eingeschaltet,
wenn er zurückkommt.

```ignore
# static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
ship.show();
// In from the left, out on the right.
for x in -24..=320 {
    vic::wait_frames(1);
    ship.move_to(x, 100);
}
```

<!-- entry: c64_gfx::Actor::new en:64d26a62b63b9525 -->
Ein neuer Darsteller, in der linken oberen Ecke, mit der ersten seiner Formen. Sie sehen ihn erst nach
[`show`](Self::show).

Es stellt das Sprite auf eine Farbe und normale Größe ein, vor dem Text oder Bild, und schreibt seine Farbe und
Form. Ein anderer Darsteller mit demselben [`Sprite`] würde es übernehmen.

Bricht ab, wenn der Bildschirm nicht zwischen $C000 und $FFFF liegt, zum Beispiel nach
[`Canvas::double`](crate::Canvas::double): Dort ist der Bildschirm nicht immer da, wo der VIC die Formen sieht.

```ignore
static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
ship.show_at(150, 170);
```

<!-- entry: c64_gfx::Actor::next_frame en:85517650bf05b536 -->
Zeigt die nächste seiner Formen, und nach der letzten wieder die erste: So läuft er, schlägt mit den Flügeln
oder dreht sich. Bricht ab wie [`set_frame`](Self::set_frame).

```ignore
static MAN: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Cyan);
man.show_at(0, 100);
for step in 0..100 {
    vic::wait_frames(1);
    man.move_by(1, 0);
    if step % 6 == 0 {
        man.next_frame(); // eight times per second
    }
}
```

<!-- entry: c64_gfx::Actor::set_behind en:8ddc18a6094e2482 -->
Lässt ihn hinter dem Text oder dem Bild laufen statt davor: zum Beispiel hinter einem Baum. Sie sehen ihn nur
dort, wo Hintergrund ist. `false` holt ihn wieder nach vorn. Es setzt das Bit des Sprites in `$D01B`, sofort.
(In Multicolor-Text und -Bildern zählt der VIC die Punkte mit den Bits `01` ebenfalls als Hintergrund.)

```ignore
# static MAN: [[u8; 63]; 1] = [[0xFF; 63]];
let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Cyan);
man.set_behind(true);
man.show_at(10, 0);
```

<!-- entry: c64_gfx::Actor::set_color en:a7f4c6d30f2b5f3a -->
Gibt ihm sofort eine andere Farbe: die der Punkte seiner Form, die 1 sind (in Multicolor: seine eigene Farbe).
Der VIC hat für jedes Sprite ein Farbregister, `$D027` bis `$D02E`.

```ignore
# static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
ship.show();
ship.set_color(Color::Red); // hit!
```

<!-- entry: c64_gfx::Actor::set_frame en:c1c699db7a77d978 -->
Zeigt sofort eine andere seiner Formen, von 0 an gezählt: Die Nummer der Form kommt in den Sprite-Zeiger,
die letzten Bytes im Kilobyte des Bildschirms.

Bricht ab, wenn es nicht so viele gibt, oder wie [`new`](Self::new), wenn der Bildschirm nicht zwischen $C000
und $FFFF liegt.

```ignore
// One shape for each direction.
static CAR: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
let mut car = Actor::new(Sprite::S0, Shapes::load(&CAR), Color::Red);
car.show_at(100, 100);
car.set_frame(1);
```

<!-- entry: c64_gfx::Actor::set_multicolor en:74939461d5412a81 -->
Zeigt ihn mit drei Farben und doppelt so breiten Punkten, für Formen aus `shape::multicolor_sprite`.

Eine Farbe ist seine eigene, die beiden anderen sind für alle Sprites dieselben: `vic::SPRITE_MULTICOLOR0` und
`vic::SPRITE_MULTICOLOR1`. `false` geht zurück zu einer Farbe. Es setzt das Bit des Sprites in `$D01C`, sofort;
[`touches`](Self::touches) weiß davon.

```ignore
# static MAN: [[u8; 63]; 1] = [[0x1B; 63]];
vic::SPRITE_MULTICOLOR0.write(Color::LightRed); // the dots `+`: skin
vic::SPRITE_MULTICOLOR1.write(Color::Brown); // the dots `#`: hair and shoes
let mut man = Actor::new(Sprite::S0, Shapes::load(&MAN), Color::Blue); // `o`: his clothes
man.set_multicolor(true);
man.show_at(100, 100);
```

<!-- entry: c64_gfx::Actor::set_shapes en:3a4522cfb9d85e73 -->
Gibt ihm andere Formen und beginnt mit der ersten davon: eine Explosion statt des Schiffs. Bricht ab wie
[`set_frame`](Self::set_frame).

```ignore
static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
static BANG: [[u8; 63]; 3] = [[0x18; 63], [0x3C; 63], [0xA5; 63]];
let (ship, bang) = (Shapes::load(&SHIP), Shapes::load(&BANG));
let mut player = Actor::new(Sprite::S0, ship, Color::White);
player.show_at(100, 100);
player.set_shapes(bang);
```

<!-- entry: c64_gfx::Actor::show en:d4b9796a9fccf12a -->
Von jetzt an sehen Sie ihn, wenn er auf dem Bildschirm ist. Die Register des VIC werden sofort geschrieben;
rufen Sie es nach `vic::wait_frames(1)` auf, dann erscheint er nicht nur halb.

Auch nach `gfx::show_text()` oder einem neuen Bild, um einen Darsteller zurückzuholen: Es schreibt die Nummer
seiner Form neu, die neben dem Bildschirm liegt.

Bricht ab wie [`new`](Self::new), wenn der Bildschirm nicht zwischen $C000 und $FFFF liegt.

```ignore
# static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
coin.move_to(200, 40);
coin.show();
```

<!-- entry: c64_gfx::Actor::show_at en:21124c1bf0f27c31 -->
[`move_to`](Self::move_to) und [`show`](Self::show) zusammen. Bricht ab wie `show`.

```ignore
# static COIN: [[u8; 63]; 1] = [[0xFF; 63]];
let mut coin = Actor::new(Sprite::S3, Shapes::load(&COIN), Color::Yellow);
coin.show_at(200, 40);
```

<!-- entry: c64_gfx::Actor::touches en:d959c9f892fb7684 -->
Ob sich die beiden berühren: ob mindestens ein Punkt des einen auf einem Punkt des anderen liegt. Leere Ecken
zählen nicht, damit niemand ein Spiel unfair verliert.

Wer [versteckt](Self::hide) ist, berührt niemanden.

Es vergleicht die Formen in Ihrem Programm, nicht das, was der VIC gezeichnet hat; deshalb gibt es die Antwort
sofort, auch für Darsteller außerhalb des Bildschirms. Zwei Darsteller, die 24 Punkte oder 21 Zeilen
auseinander sind, kosten fast nichts; für nähere zählt der Assemblercode etwa 110 Takte für jede Zeile, die
sie gemeinsam haben, bis zu 21, und mehr, wenn ihr Abstand kein Vielfaches von 8 Punkten ist. Beim ersten
gemeinsamen Punkt hört es auf.

```ignore
static SHIP: [[u8; 63]; 1] = [[0x3C; 63]];
static ROCK: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
let mut rock = Actor::new(Sprite::S1, Shapes::load(&ROCK), Color::Brown);
ship.show_at(150, 170);
rock.show_at(150, 0);
while !ship.touches(&rock) {
    vic::wait_frames(1);
    rock.move_by(0, 2);
}
println!("Crash!");
```

Ob ein Darsteller den Text oder das Bild berührt, weiß der VIC: `vic::SPRITE_BACKGROUND_COLLISION`. Für
Sprites, die Sie mit `vic::SPRITE_EXPAND_X` oder `_Y` doppelt so groß gemacht haben, stimmt diese Funktion
nicht.

<!-- entry: c64_gfx::Actor::x en:39589c73325939a3 -->
Wo sein linker Rand ist, in Punkten vom linken Rand des Bildschirms: wie an [`move_to`](Self::move_to)
gegeben, auch wenn er draußen ist.

```ignore
# static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
ship.show_at(310, 100);
if ship.x() > 320 - 24 {
    println!("Too far to the right");
}
```

<!-- entry: c64_gfx::Actor::y en:f0567ff3dcd1dc83 -->
Wo sein oberer Rand ist, in Zeilen vom oberen Rand des Bildschirms: wie an [`move_to`](Self::move_to)
gegeben, auch wenn er draußen ist.

```ignore
# static SHIP: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
ship.show_at(100, 190);
if ship.y() > 200 - 21 {
    println!("Below the lower border");
}
```

<!-- entry: c64_gfx::Canvas en:01c086b25a2ec650 -->
Ein Bild, das Sie selbst zeichnen: Punkte, Linien, Rechtecke, Kreise und Text.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Blue);
canvas.line(0, 0, 319, 199);
canvas.circle(160, 100, 80);
canvas.text(120, 96, "Hello!");
```

`x` zählt die Punkte von links und `y` die Zeilen von oben, beide ab 0. Eine Hires-Leinwand hat
320 x 200 Punkte, eine Multicolor-Leinwand 160 x 200, jeder doppelt so breit. Was außerhalb des Bildes liegt,
wird einfach nicht gezeichnet; so können Dinge am Rand herein- und hinauswandern.

Wie schnell ist sie? Das sind die Taktzahlen ihres Assemblercodes (`asm/draw.s`): Eine Linie braucht 47 oder
48 Takte für jeden Punkt, und 68 oder 69, wo das KERNAL über den Punkten liegt, wie bei [`PLACE`]; ein Schritt
zur Seite oder ins nächste Feld von 8 x 8 Punkten kostet etwas mehr. Gefüllte Formen sind schneller: Ihre
Zeilen werden byteweise gezeichnet, 25 Takte für 8 Punkte (4 in Multicolor). [`clear`](Self::clear) braucht
41.000 Takte, etwa zwei Bilder lang.

Für das Hauptprogramm, nicht für Interrupt-Routinen. Die laufen weiter, während Sie zeichnen: Bei einem Punkt
unter dem KERNAL warten sie weniger als 40 Takte, bei einem Buchstaben bis zu drei Zeilen des Bildes lang.
(Für Experten: Ein NMI genau in diesem Moment wird bestätigt, erreicht aber Ihre
[NMI-Routine](c64_irq::set_nmi_handler) nicht.)

<!-- entry: c64_gfx::Canvas::circle en:da8c8af603e2e0c8 -->
Zeichnet einen Kreis um den Punkt `x`, `y`. Der `radius` ist in Zeilen; in Multicolor, wo die Punkte doppelt
so breit sind, sind es nach links und rechts halb so viele Punkte, damit er rund aussieht.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
for radius in (10..100).step_by(10) {
    canvas.circle(160, 100, radius);
}
```

<!-- entry: c64_gfx::Canvas::clear en:fdb51afeed4e0a1c -->
Nimmt alles weg, was Sie gezeichnet haben: Alle 8.000 Bytes der Punkte werden 0, Papier oder Hintergrund. Die
Farben der Felder bleiben. Mit [`double`](Self::double) löscht es das Bild, auf das Sie zeichnen, nicht das,
das auf dem Bildschirm ist.

Es braucht 41.000 Takte, etwa zwei Bilder lang (gezählt in `asm/draw.s`). Um etwas Kleines zu bewegen, ist es
schneller, es noch einmal mit [`Pen::Erase`] zu zeichnen.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.disc(160, 100, 50);
keyboard::wait_key();
canvas.clear();
```

<!-- entry: c64_gfx::Canvas::disc en:ca211a4d5e731572 -->
Zeichnet einen gefüllten Kreis, wie [`circle`](Self::circle).

```ignore
let mut canvas = Canvas::hires(Color::Yellow, Color::Black);
canvas.disc(160, 100, 60);
canvas.set_pen(Pen::Erase);
canvas.disc(140, 85, 8); // the eyes
canvas.disc(180, 85, 8);
```

<!-- entry: c64_gfx::Canvas::dot en:40fe584d02478a7f -->
Zeichnet einen Punkt, mit dem Stift ([`Pen`]). Ein Punkt außerhalb des Bildes wird nicht gezeichnet.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
for x in 0..320 {
    canvas.dot(x, 100 + x % 20); // a saw
}
```

<!-- entry: c64_gfx::Canvas::dot_at en:3539adbaea0560e7 -->
Was ist an diesem Punkt? In Hires 0 für Papier und 1 für einen gezeichneten Punkt; in Multicolor 0 für den
Hintergrund und 1, 2 oder 3 für die Farben von [`Pen::Draw`], [`Pen::Draw2`] und [`Pen::Draw3`]. 0 außerhalb
des Bildes.

Für ein Spiel, das fragt, ob ein Schuss eine Mauer trifft, oder für eine Flächenfüllung.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.disc(160, 100, 20);
if canvas.dot_at(150, 95) != 0 {
    canvas.text(0, 0, "Hit!");
}
```

<!-- entry: c64_gfx::Canvas::double en:fc87ac433bba8d50 -->
Für Bewegung ohne Flackern: ein zweites Bild, bei `second`. Von jetzt an zeichnen Sie immer auf dem, das
niemand sieht, und [`flip`](Self::flip) zeigt es.

Ohne das sieht man, wie Sie das Bild löschen und neu zeichnen, und alles flackert. Es braucht 9 KB mehr
Speicher; [`SECOND_PLACE`] ist der übliche Ort. Das neue Bild ist leer und hat dieselben Farben.

Bricht ab, wenn die Leinwand schon zwei Bilder hat, wenn sich die beiden Orte überschneiden, und in den Fällen
von [`hires_at`](Self::hires_at) für `second`. Darsteller ([`Actor`](crate::Actor)) lassen sich nicht zusammen
damit benutzen.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.double(gfx::SECOND_PLACE);
for x in 0..270 {
    canvas.clear();
    canvas.rect(x, 80, 50, 40);
    canvas.flip();
}
```

<!-- entry: c64_gfx::Canvas::fill_rect en:15ce29fe24c711e6 -->
Zeichnet ein gefülltes Rechteck: seine linke obere Ecke, seine Breite und seine Höhe in Punkten. So füllen Sie
eine Fläche am schnellsten: Ganze Bytes brauchen 25 Takte, eine Zeile von 320 Punkten also etwa 1.000.

Nichts geschieht, wenn die Breite oder die Höhe 0 oder kleiner ist.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
// Bars of a chart.
for (i, height) in [30, 80, 55, 120].into_iter().enumerate() {
    canvas.fill_rect(20 + 40 * i as i16, 180 - height, 30, height);
}
```

<!-- entry: c64_gfx::Canvas::flip en:f0b2b46bec662b67 -->
Zeigt, was Sie gezeichnet haben, und macht mit dem anderen Bild weiter. Darauf ist noch, was Sie vorletztes
Mal gezeichnet haben: Beginnen Sie mit [`clear`](Self::clear), oder nehmen Sie nur weg, was sich bewegt hat.

Wartet, bis der Rasterstrahl unter der letzten Zeile des Bildschirms ist, und sagt dann dem VIC, wo das andere
Bild liegt: So sieht man den Wechsel nie halb. Dieses Warten hält auch das Tempo: höchstens 50-mal pro Sekunde,
60-mal auf einem NTSC-C64.

Bricht ohne [`double`](Self::double) ab.

```ignore
let mut canvas = Canvas::multicolor(Color::Black, [Color::Red, Color::Yellow, Color::White]);
canvas.double(gfx::SECOND_PLACE);
for radius in 0..60 {
    canvas.clear();
    canvas.disc(80, 100, radius);
    canvas.flip();
}
```

<!-- entry: c64_gfx::Canvas::height en:87945d7fa3ed28c2 -->
Wie viele Zeilen das Bild hat: 200.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.rect(0, 0, canvas.width(), canvas.height()); // a frame around everything
```

<!-- entry: c64_gfx::Canvas::hires en:e833a161b145d37a -->
Ein leeres Hires-Bild, 320 x 200 Punkte, und zeigt es. Sie zeichnen mit der Farbe `draw` auf `paper`. Für zwei
Farben in jedem Feld von 8 x 8 Punkten; [`multicolor`](Self::multicolor) hat vier, mit doppelt so breiten
Punkten.

Es liegt bei [`PLACE`], wie die Bilder: die Punkte unter dem KERNAL, wo sie Sie nichts kosten, die Farben bei
$C000. Der Bildschirm ist einen Moment dunkel, während die 8.000 Bytes der Punkte gelöscht werden und alle
1.000 Felder ihre Farben bekommen; der Rahmen behält seine Farbe. Zeichnen Sie von da an mit den Methoden von
[`Canvas`].

Bricht ab, wenn Ihr Programm, Speicher von [`mem::claim`](c64_mem::claim) oder ein `SidTune` im Weg ist (siehe
[`PLACE`]).

```ignore
let mut canvas = Canvas::hires(Color::Yellow, Color::Black);
canvas.disc(160, 100, 50); // the sun
```

<!-- entry: c64_gfx::Canvas::hires_at en:faba612eeb2cfa60 -->
Wie [`hires`](Self::hires), an einem anderen Ort im Speicher. Linien sind schneller, wo kein ROM über den
Punkten liegt.

Bricht ab, wenn der Ort für Text ist, wenn das Programm, Speicher von [`mem::claim`](c64_mem::claim) oder ein
`SidTune` dort liegt, oder wenn die Punkte bei $C000 liegen (dann läge die Hälfte davon unter den Chips).

```ignore
// For a program that ends below $5C00, 21 KB.
const FAST: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
let mut canvas = Canvas::hires_at(FAST, Color::White, Color::Black);
canvas.line(0, 0, 319, 199);
```

<!-- entry: c64_gfx::Canvas::line en:3395f938e33ed671 -->
Zeichnet eine Linie von einem Punkt zu einem anderen, beide eingeschlossen. Teile außerhalb des Bildes werden
nicht gezeichnet, und die gezeichneten Punkte sind dieselben, als wäre die ganze Linie da.

Bricht ab, wenn die Linie nicht ganz auf dem Bild liegt und eine der vier Zahlen unter -8.000 oder über 8.000
liegt.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
// Rays from the middle of the lower border.
for x in (0..320).step_by(20) {
    canvas.line(160, 199, x, 0);
}
```

<!-- entry: c64_gfx::Canvas::multicolor en:1cee716297437180 -->
Ein leeres Multicolor-Bild, 160 x 200 Punkte, und zeigt es. Es hat einen Hintergrund und drei Farben zum
Zeichnen: [`Pen::Draw`], [`Pen::Draw2`] und [`Pen::Draw3`]. Seine Punkte sind doppelt so breit wie hoch.

Der Hintergrund ist für das ganze Bild derselbe (`$D021`). Die ersten beiden Farben stehen für jedes Feld von
4 x 8 Punkten in den 1.000 Bytes bei $C000, die dritte im Farb-RAM bei $D800:
[`set_colors`](Self::set_colors) und [`set_third_color`](Self::set_third_color) ändern sie für einzelne Felder.
Sonst wie [`hires`](Self::hires), und es bricht in denselben Fällen ab.

```ignore
let mut canvas = Canvas::multicolor(Color::Blue, [Color::Green, Color::Brown, Color::White]);
canvas.fill_rect(0, 150, 160, 50); // a meadow
canvas.set_pen(Pen::Draw2);
canvas.fill_rect(78, 120, 4, 30); // a tree
```

<!-- entry: c64_gfx::Canvas::multicolor_at en:85294122117c1088 -->
Wie [`multicolor`](Self::multicolor), an einem anderen Ort, siehe [`hires_at`](Self::hires_at). Es bricht in
denselben Fällen ab wie dieses.

```ignore
const FAST: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
let mut canvas = Canvas::multicolor_at(FAST, Color::Black, [Color::Red, Color::Yellow, Color::White]);
canvas.disc(80, 100, 50);
```

<!-- entry: c64_gfx::Canvas::on_screen en:913015d0116bc880 -->
Zeichnen Sie in das Bild, das gerade auf dem Bildschirm ist: zum Beispiel einen Punktestand über einen
Hintergrund.

Die Punkte, die Sie zeichnen, nehmen die Farben der Felder an, in denen sie liegen. Hires oder Multicolor und
der Ort werden von dem übernommen, was der VIC gerade zeigt; nichts wird gelöscht.

Bricht ab, wenn statt eines Bildes Text auf dem Bildschirm ist, und in den Fällen von
[`hires_at`](Self::hires_at), aber nicht wegen belegten Speichers.

```ignore
static TOWN: Picture = Picture::new(&[0; 9009]);
TOWN.show();
let mut canvas = Canvas::on_screen();
canvas.text(8, 8, "Level 1");
```

<!-- entry: c64_gfx::Canvas::rect en:a6621339ea6a146b -->
Zeichnet den Umriss eines Rechtecks: seine linke obere Ecke, seine Breite und seine Höhe in Punkten.

Nichts geschieht, wenn die Breite oder die Höhe 0 oder kleiner ist.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.rect(50, 50, 100, 60);
canvas.text(64, 76, "Game over");
```

<!-- entry: c64_gfx::Canvas::set_colors en:77d9b332307e953f -->
Gibt einigen Feldern andere Farben. Ein Feld hat 8 x 8 Punkte in Hires und 4 x 8 in Multicolor; also gibt es
40 in einer Reihe und 25 Reihen. Die ersten beiden Zahlen sind das Feld in der linken oberen Ecke, die nächsten
beiden, wie viele es nach rechts und nach unten sind.

Die Farben sind: in Hires die Zeichenfarbe und das Papier, in Multicolor [`Pen::Draw`] und [`Pen::Draw2`]. Was
dort schon gezeichnet ist, ändert seine Farbe ebenfalls, sofort. Mit [`double`](Self::double) ändern sich beide
Bilder.

Die zwei Farben eines Feldes sind ein Byte der 1.000, die neben den Punkten liegen (der „Bildschirmspeicher“):
die erste Farbe in seinen oberen vier Bits, die zweite in den unteren.

Bricht ab, wenn nicht alle Felder auf dem Bild liegen.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Blue);
canvas.text(0, 0, "Score: 100");
canvas.set_colors(0, 0, 40, 1, Color::Black, Color::Yellow); // the first row
```

<!-- entry: c64_gfx::Canvas::set_pen en:725897e3da77edad -->
Womit Sie von jetzt an zeichnen, siehe [`Pen`]. Bricht bei [`Pen::Draw2`] und [`Pen::Draw3`] auf einer
Hires-Leinwand ab, denn die hat nur eine Farbe zum Zeichnen.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.set_pen(Pen::Invert);
canvas.rect(10, 10, 50, 50); // a frame ...
canvas.rect(10, 10, 50, 50); // ... and gone
```

<!-- entry: c64_gfx::Canvas::set_third_color en:87e4e4d49316a130 -->
Nur Multicolor: gibt einigen Feldern eine andere dritte Farbe, die von [`Pen::Draw3`]. Die Felder werden
gezählt wie bei [`set_colors`](Self::set_colors). Was dort schon gezeichnet ist, ändert seine Farbe sofort.

Die dritte Farbe liegt im Farb-RAM bei $D800, und davon gibt es nur eines: Mit [`double`](Self::double) ändern
sich beide Bilder.

Bricht auf einer Hires-Leinwand ab, und wenn nicht alle Felder auf dem Bild liegen.

```ignore
let mut canvas = Canvas::multicolor(Color::Black, [Color::Red, Color::Green, Color::White]);
canvas.set_third_color(0, 0, 40, 5, Color::Yellow); // the upper 40 lines
```

<!-- entry: c64_gfx::Canvas::text en:9cbdd88530ef6683 -->
Schreibt Text, mit seiner linken oberen Ecke an einem beliebigen Punkt. Ein Zeichen hat 8 x 8 Punkte; in
Multicolor sind sie doppelt so breit, deshalb passen nur 20 nebeneinander.

Sie können einen Text übergeben, eine Zahl, oder `format_args!` mit beidem. Die Buchstaben und Zeichen sind die
von `println!`. Ein Zeilenumbruch (`\n`) geht zurück zu `x`, 8 Zeilen weiter unten. Nur die Punkte der
Buchstaben werden gezeichnet; was dazwischen ist, bleibt.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
let score = 1250;
canvas.text(8, 8, "Hello");
canvas.text(8, 24, score);
canvas.text(8, 40, format_args!("Score: {score}"));
```

Um einen alten Text zu überschreiben, nehmen Sie ihn zuerst weg, mit [`Pen::Erase`] und
[`fill_rect`](Self::fill_rect).

<!-- entry: c64_gfx::Canvas::width en:41717c00e234a978 -->
Wie viele Punkte eine Zeile hat: 320, oder 160 in Multicolor.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.line(0, 0, canvas.width() - 1, 0); // up to the right border
```

<!-- entry: c64_gfx::Characters en:c5018d1354249ac9 -->
Zeichen mit eigenen Formen: ein Herz, eine Mauer, ein neues Alphabet.

Ein Zeichen ist auf dem C64 ein Bild aus 8 x 8 Punkten, 8 Bytes, eines für jede Reihe; ein Bit, das 1 ist, ist
ein Punkt in der Farbe des Zeichens. Im Bildschirmspeicher steht nur die Nummer jedes Zeichens, sein
Bildschirmcode, und der VIC schlägt seine Form in einem Satz von 256 nach. [`start`](Self::start) kopiert den
eigenen Zeichensatz des C64 in den Speicher, nach [`TEXT_PLACE`], wo Ihr Programm ihn ändern kann.

```ignore
static HEART: [u8; 8] = shape::character([
    ".##..##.",
    "########",
    "########",
    "########",
    ".######.",
    "..####..",
    "...##...",
    "........",
]);
let mut characters = Characters::start();
characters.set('#', &HEART);
println!("I # my C64");
```

Alle Zeichen dieser Art auf dem Bildschirm ändern sich sofort, auch die, die schon da sind. So bewegt sich ein
ganzes Meer, wenn Sie ein einziges Zeichen ändern.

Für mehrere Farben in einem Zeichen siehe `shape::multicolor_character` und
[`vic::Mode::MulticolorText`](c64_sys::vic::Mode::MulticolorText).

<!-- entry: c64_gfx::Characters::from_file en:5950e8dcae8109f4 -->
Ein ganzer Zeichensatz aus einer Datei, wie Zeichen-Editoren sie schreiben: 8 Bytes für jedes Zeichen, bis zu
256 Zeichen. Zwei Bytes mehr am Anfang, die Ladeadresse, stören nicht. Sind es weniger Zeichen, sehen die
übrigen aus wie immer.

Das erste in der Datei ist `@`, dann kommen die kleinen Buchstaben: die Reihenfolge der Bildschirmcodes des C64
(`screen::codes` gibt Ihnen die Nummer jedes Zeichens).

Bricht ab, wenn die Länge nicht stimmen kann, und wie [`start`](Self::start).

```ignore
// Yours comes from include_bytes!("fantasy.64c").
static FILE: [u8; 2 + 8 * 2] = [0x00, 0x38, 0, 60, 102, 110, 110, 96, 98, 60, 0, 0, 60, 6, 62, 102, 62, 0];
let characters = Characters::from_file(&FILE);
println!("aaa");
```

<!-- entry: c64_gfx::Characters::get en:69772f6b4ec795e4 -->
Die Form, die ein Zeichen gerade hat: um einen Teil davon zu ändern, oder für eine Animation. 8 Bytes, wie bei
[`set`](Self::set).

Bricht ab, wenn `c` kein Buchstabe, keine Ziffer und kein Zeichen ist, das der C64 hat.

```ignore
// A sea: this character runs to the right, wherever it is on the screen.
let mut characters = Characters::start();
characters.set('^', &[0, 0, 0x30, 0x78, 0xFF, 0xFF, 0xFF, 0xFF]);
loop {
    vic::wait_frames(4);
    let mut wave = characters.get('^');
    shape::rotate_right(&mut wave);
    characters.set('^', &wave);
}
```

<!-- entry: c64_gfx::Characters::set en:09ae3e42b42b78f9 -->
Gibt einem Zeichen eine andere Form: 8 Reihen, ein Byte für jede, die oberste Reihe zuerst; das höchste Bit ist
der linke Punkt. `shape::character` macht sie aus einem Bild in Ihrem Quelltext.

`c` ist das Zeichen, wie Sie es in `println!` schreiben, und es ändert sich überall auf dem Bildschirm sofort.
Für Codes, für die kein Buchstabe steht, nehmen Sie [`set_codes`](Self::set_codes).

Bricht ab, wenn `c` kein Buchstabe, keine Ziffer und kein Zeichen ist, das der C64 hat.

```ignore
let mut characters = Characters::start();
characters.set('*', &[0, 0x24, 0x18, 0x7E, 0x18, 0x24, 0, 0]);
```

<!-- entry: c64_gfx::Characters::set_codes en:7bc16a2bc096346a -->
Gibt mehreren Zeichen auf einmal neue Formen, ab dem Bildschirmcode `first`: 8 Bytes für jedes. Für die Teile
größerer Bilder, wie die von `shape::tile`; dafür eignen sich die Codes ab 128, denn dort stehen die Buchstaben
nur ein zweites Mal, hell auf dunkel.

Bildschirmcodes sind die Zahlen im Bildschirmspeicher: 0 ist `@`, 1 bis 26 sind die kleinen Buchstaben, 32 ist
das Leerzeichen (`screen::codes` gibt den Code eines Zeichens).

Bricht ab, wenn die Zahl der Bytes kein Vielfaches von 8 ist, oder nach Code 255.

```ignore
static BOX: [u8; 32] = shape::tile([
    "################", "#..............#", "#.#..........#.#", "#..#........#..#",
    "#...#......#...#", "#....#....#....#", "#.....#..#.....#", "#......##......#",
    "#......##......#", "#.....#..#.....#", "#....#....#....#", "#...#......#...#",
    "#..#........#..#", "#.#..........#.#", "#..............#", "################",
]);
let mut characters = Characters::start();
characters.set_codes(128, &BOX);
screen::draw_block(10, 10, 2, &[128, 129, 130, 131], |_| Color::Brown);
```

<!-- entry: c64_gfx::Characters::start en:21b1d508bf8c8351 -->
Macht die Zeichen bereit, geändert zu werden. Zuerst sehen sie aus wie immer, und der Text auf dem Bildschirm
bleibt.

Beim ersten Mal verlegt es den Text nach [`TEXT_PLACE`]: Es kopiert die 2 KB des Zeichen-ROMs und die 1.000
Zeichen des Bildschirms dorthin und zeigt sie, sobald der Rasterstrahl unter dem Bildschirm ist. Ein zweiter
Aufruf kopiert das Zeichen-ROM noch einmal: Alle Zeichen sehen wieder aus wie immer. Interrupts warten etwa zwei
Bilder lang, während das ROM kopiert wird (siehe [`mem::copy_char_rom`](c64_mem::copy_char_rom)).

Bricht ab, wenn ein Bild auf dem Bildschirm ist (rufen Sie vorher [`show_text`](crate::show_text) auf), wenn das
Programm so groß ist, dass es bis $C000 reicht, wenn [`mem::claim`](c64_mem::claim) den Speicher bei $C000
vergeben hat oder ein `SidTune` dort liegt, oder wenn mehr als 32 [`Shapes`](crate::Shapes) im Speicher sind.

```ignore
let mut characters = Characters::start();
characters.set('O', &[0x3C, 0x42, 0xA5, 0x81, 0xA5, 0x99, 0x42, 0x3C]); // each O smiles
println!("HELLO WORLD");
```

<!-- entry: c64_gfx::Format en:d24ec3b686ac3cb4 -->
Die Arten von Bilddateien. Jede ist nach dem Malprogramm aus den 1980er-Jahren benannt, das sie erfunden hat.

Sie müssen nicht wählen: [`Picture::new`] und [`load`] erkennen sie.

```ignore
match gfx::load("town") {
    Ok(gfx::Format::Koala) => println!("from Koala Painter"),
    Ok(gfx::Format::AdvancedArtStudio) => println!("from Advanced Art Studio"),
    Ok(gfx::Format::ArtStudio) => println!("from Art Studio"),
    Ok(gfx::Format::Doodle) => println!("from Doodle"),
    Err(e) => println!("{e}"),
}
```

<!-- entry: c64_gfx::Format::AdvancedArtStudio en:8bb228746edf31ca -->
Advanced Art Studio, Multicolor, 10.018 Bytes: `.ocp`. Dieselben Teile wie Koala, in anderer Reihenfolge.

<!-- entry: c64_gfx::Format::ArtStudio en:c9a74167dcadf245 -->
Art Studio, Hires, 9.009 Bytes: `.art`. Nach der Ladeadresse: 8.000 Bytes Punkte und 1.000 des
Bildschirmspeichers, die zwei Farben jedes Feldes. Dateien mit 9.002 und 9.003 Bytes werden ebenfalls gelesen.

<!-- entry: c64_gfx::Format::Doodle en:ee57f44754743520 -->
Doodle, Hires, 9.218 Bytes: `.dd`. Der Bildschirmspeicher kommt zuerst, dann die Punkte. Dateien mit 9.026,
9.217 und 9.346 Bytes werden ebenfalls gelesen.

<!-- entry: c64_gfx::Format::Koala en:1798901ca7b97510 -->
Koala Painter, Multicolor, 10.003 Bytes. Die meisten Bilder sind so gespeichert: `.koa`, `.kla`. Nach der
Ladeadresse: 8.000 Bytes Punkte, 1.000 des Bildschirmspeichers (zwei Farben pro Feld), 1.000 des Farb-RAMs (die
dritte) und der Hintergrund. Dateien mit 10.006 Bytes werden ebenfalls gelesen.

<!-- entry: c64_gfx::Format::mode en:fd9e63a31cf1ce39 -->
Multicolor oder Hires: der [`Mode`], in dem der VIC ein solches Bild zeigt.

```ignore
assert_eq!(gfx::Format::Koala.mode(), vic::Mode::MulticolorBitmap);
assert_eq!(gfx::Format::Doodle.mode(), vic::Mode::Bitmap);
```

<!-- entry: c64_gfx::LoadError en:4e555583f1ea9264 -->
Warum ein Bild nicht geladen werden konnte.

```ignore
match gfx::load("town") {
    Ok(_) => {}
    Err(gfx::LoadError::Disk(file::Error::NotFound)) => println!("Please insert disk 2"),
    Err(gfx::LoadError::NotAPicture) => println!("This is something else"),
    Err(e) => println!("{e}"),
}
```

<!-- entry: c64_gfx::LoadError::Disk en:a5e575d00b0bb103 -->
Etwas stimmt nicht mit dem Laufwerk, der Diskette oder dem Namen: Der [`file::Error`] sagt, was.

<!-- entry: c64_gfx::LoadError::NotAPicture en:f634198cde5aea66 -->
Die Datei ist da, hat aber keines der Formate ([`Format`]): Keines hat ihre Länge. Der Bildschirm hat
sich nicht verändert.

<!-- entry: c64_gfx::PLACE en:6e0980dd2263d9ad -->
Wohin [`Picture::show`] und [`load`] ein Bild legen: die Punkte nach $E000, die Farben nach $C000.

Die Punkte liegen unter dem KERNAL: Der Prozessor sieht dort das KERNAL und der Grafikchip den Speicher darunter,
also geht nichts verloren. Die Farben brauchen die 1.000 Bytes ab $C000. Sehr große Programme reichen so weit;
dann gibt es eine Meldung, und Sie wählen mit [`show_at`](Picture::show_at) einen anderen Ort.

Beide liegen in der Bank 3 des VIC, $C000 bis $FFFF. Der Grafikchip sieht immer nur 16 KB auf einmal, also
müssen Sprites für ein Bild ebenfalls dort liegen: Zwischen den Farben und den Chips ist Platz, ab $C400.
[`Shapes`](crate::Shapes) legt sie von selbst unter die Chips.

```ignore
// Sprites for a picture: 64 bytes each, between the colours and the dots.
static STAR: [u8; 63] = [0xFF; 63];
gfx::PLACE.load_sprite(Sprite::S0, 0xC400, &STAR);
vic::show_sprite(Sprite::S0);
```

<!-- entry: c64_gfx::Pen en:49b787bdebd8178b -->
Womit eine [`Canvas`] zeichnet: [`set_pen`](Canvas::set_pen) wählt den Stift, und eine neue Leinwand hat
[`Pen::Draw`].

Jeder Punkt ist ein Bit im Speicher des Bildes (in Multicolor zwei Bits). Ein Stift sagt, was mit diesen Bits
geschieht: gesetzt, gelöscht oder umgedreht. Das gilt gleichermaßen für jede Art zu zeichnen: Punkte, Linien,
Rechtecke, Kreise und Text.

```ignore,picture
let mut canvas = Canvas::hires(Color::White, Color::Blue);
canvas.fill_rect(100, 50, 120, 100);
canvas.set_pen(Pen::Erase);
canvas.disc(160, 100, 30); // a hole in it
```

Eine Multicolor-Leinwand hat drei Farben:

```ignore,picture
let mut canvas = Canvas::multicolor(Color::Black, [Color::Red, Color::Yellow, Color::Green]);
// A traffic light; Draw is the first colour, red.
for (i, pen) in [Pen::Draw, Pen::Draw2, Pen::Draw3].into_iter().enumerate() {
    canvas.set_pen(pen);
    canvas.disc(80, 50 + 45 * i as i16, 20);
}
canvas.set_pen(Pen::Invert);
canvas.fill_rect(60, 25, 40, 140); // all dots turned around
```

<!-- entry: c64_gfx::Pen::Draw en:a66b3f1af2ae129c -->
Die Zeichenfarbe. In Multicolor die erste der drei. Eine neue Leinwand hat diesen Stift.

<!-- entry: c64_gfx::Pen::Draw2 en:b7d857677b3b4870 -->
Nur Multicolor: die zweite Farbe.

<!-- entry: c64_gfx::Pen::Draw3 en:894d22dc5c2484cd -->
Nur Multicolor: die dritte Farbe.

<!-- entry: c64_gfx::Pen::Erase en:c58196a7ea4bed7d -->
Die Farbe des Papiers oder der Hintergrund: Was Sie zeichnen, verschwindet.

<!-- entry: c64_gfx::Pen::Invert en:80f167f44e61ef82 -->
Dreht jeden Punkt um: Papier wird Zeichnung und Zeichnung Papier. Zeichnen Sie dasselbe zweimal, und alles ist
wie vorher. So bewegen Sie einen Zeiger oder einen Auswahlrahmen über ein Bild.

In Multicolor tauschen der Hintergrund und die dritte Farbe die Plätze, und ebenso die erste und die zweite.

<!-- entry: c64_gfx::Picture en:cd04a56359fbc08a -->
Ein Bild, das ein Teil Ihres Programms ist: die Bytes seiner Datei, und welches [`Format`] sie haben.

Die Datei bleibt im Programm, etwa 10 KB; [`show`](Self::show) kopiert sie dorthin, wo der VIC sie zeigt. Für
viele Bilder holt [`load`] sie stattdessen von der Diskette.

```text
static TOWN: Picture = Picture::new(include_bytes!("town.koa"));
TOWN.show();
```

<!-- entry: c64_gfx::Picture::format en:8b43948f9cd0328f -->
Was für ein Bild es ist, erkannt von [`new`](Self::new).

```ignore
static EMPTY: gfx::Picture = gfx::Picture::new(&[0; 10003]);
assert_eq!(EMPTY.format(), gfx::Format::Koala);
```

<!-- entry: c64_gfx::Picture::new en:e8da96fcc778a0e0 -->
Ein Bild aus den Bytes seiner Datei, siehe [`Format`]. `include_bytes!` liest die Datei, wenn Ihr Programm
kompiliert wird; ihr Name zählt vom Ordner der Quelldatei aus.

In einem `static` oder `const` prüft es der Compiler: Eine Datei, die kein Bild ist, ergibt eine Fehlermeldung,
kein buntes Durcheinander auf dem Bildschirm. Das [`Format`] wird an der Länge der Datei erkannt.

Bricht ab (in einem `static` oder `const`: wird nicht kompiliert), wenn die Datei keine der Längen der Formate
hat.

```ignore
// An empty picture: 10003 bytes are a Koala. Yours come from `include_bytes!("town.koa")`.
static EMPTY: gfx::Picture = gfx::Picture::new(&[0; 10003]);
EMPTY.show();
```

<!-- entry: c64_gfx::Picture::show en:d1cd8cd44e9c2ec9 -->
Zeigt das Bild. Es bleibt, bis Sie etwas anderes zeigen; [`show_text`] holt den Text zurück.

Was vorher auf dem Bildschirm war, bleibt dort, während das neue Bild kopiert wird: 9.000 Bytes Punkte und
Bildschirmspeicher zu je 16 Takten (siehe [`mem::ram_copy_in`](c64_mem::ram_copy_in)), etwa eine Siebtelsekunde.
Interrupts warten so lange, also pausiert Musik für diese Zeit. Dann ist der Bildschirm einen Moment leer, die
Farben kommen ins Farb-RAM, und das Bild ist da. Die Farbe des Rahmens bleibt, wie sie war.

Die Punkte kommen nach $E000 und der Bildschirmspeicher nach $C000 ([`PLACE`]); ein Multicolor-Bild setzt auch
die Hintergrundfarbe (`$D021`) und das Farb-RAM bei $D800.

Bricht ab, wenn das Programm so groß ist, dass es im Weg ist (siehe [`PLACE`]), oder wenn ein `SidTune` dort
liegt.

```ignore
static TOWN: gfx::Picture = gfx::Picture::new(&[0x55; 10003]);
vic::BORDER.write(Color::Black);
TOWN.show();
keyboard::wait_key();
gfx::show_text();
screen::clear();
```

<!-- entry: c64_gfx::Picture::show_at en:4afa13b454282be3 -->
Zeigt das Bild, mit seinen Punkten und Farben an einem anderen Ort im Speicher. Für ein Programm, das den
Speicher bei $C000 oder $E000 selbst braucht, oder das zwei Bilder bereithält und zwischen ihnen umschaltet.

Ist `place` gerade auf dem Bildschirm, wird der Bildschirm dunkel, während das Bild dorthin kopiert wird.

Bricht ab, wenn `place` für Text ist, oder wenn das Programm oder ein `SidTune` dort liegt.

```ignore
static TOWN: gfx::Picture = gfx::Picture::new(&[0x55; 10003]);
// The colours at $5C00, the dots at $6000: for a program that ends below $5C00.
const PLACE: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
TOWN.show_at(PLACE);
```

<!-- entry: c64_gfx::SECOND_PLACE en:f006663bc8bf38ef -->
Ein guter Ort für ein zweites Bild, für [`Canvas::double`]: die Punkte bei $A000, die Farben bei $8C00.

Er ist frei, solange Ihr Programm unter $8C00 endet, 33 KB, und Sie den Speicher dort nicht belegt haben
([`mem::claim`](c64_mem::claim) beginnt direkt hinter dem Programm). Ein `SidTune` bei $A000 braucht einen
anderen Ort, oder dieses Bild.

Die Punkte liegen unter dem BASIC-ROM, das das Programm nicht braucht: Der VIC sieht den Speicher darunter.
Beide liegen in der Bank 2 des VIC ($8000 bis $BFFF), das erste Bild ([`PLACE`]) in Bank 3; also wechselt der
VIC bei jedem [`flip`](Canvas::flip) die Bank. Darsteller ([`Actor`](crate::Actor)) brauchen den Bildschirm in
Bank 3 und lassen sich damit nicht benutzen.

```ignore
let mut canvas = Canvas::hires(Color::White, Color::Black);
canvas.double(gfx::SECOND_PLACE);
```

<!-- entry: c64_gfx::Shapes en:f333a86f4a9b91f9 -->
Die Formen, die ein Sprite haben kann: eine, oder mehrere für eine Animation.

Ein Sprite ist ein kleines Bild aus 24 x 21 Punkten, das der VIC über den Text oder das Bild zeichnet, wohin Sie
es auch setzen. Seine Form sind 63 Bytes, 3 für jede Reihe. Der VIC findet sie über eine Nummer, ihre Adresse
geteilt durch 64, in den 16 KB, die er sieht; [`Shapes`] kopiert die Formen dorthin und merkt sich ihre
Nummern. Ein [`Actor`] zeigt sie.

```ignore
static BIRD: [[u8; 63]; 2] = [
    shape::sprite([
        "........................", "........................", "........................",
        "........................", "..##................##..", "...####..........####...",
        "....#####......#####....", ".....######..######.....", "......############......",
        ".......##########.......", ".........######.........", "..........####..........",
        "........................", "........................", "........................",
        "........................", "........................", "........................",
        "........................", "........................", "........................",
    ]),
    shape::sprite([
        "........................", "........................", "........................",
        "........................", "........................", "........................",
        "........................", "........................", ".......##########.......",
        ".....##############.....", "....#####.####.#####....", "...####...####...####...",
        "..###......##......###..", ".##..................##.", "........................",
        "........................", "........................", "........................",
        "........................", "........................", "........................",
    ]),
];
let mut bird = Actor::new(Sprite::S0, Shapes::load(&BIRD), Color::White);
bird.show();
for x in -24..320 {
    vic::wait_frames(1);
    bird.move_to(x, 60);
    if x % 8 == 0 {
        bird.next_frame();
    }
}
```

Wo sie im Speicher liegen, muss Sie nicht kümmern: Sie kommen unter die Chips, ab $D000, wo sonst nichts ist.
Dort ist Platz für 32 davon, und für 64, solange ein Bild ([`Canvas`](crate::Canvas),
[`Picture`](crate::Picture)) auf dem Bildschirm ist. Mehrere Darsteller können sich dieselben Formen teilen.
Ein `Shapes` ist nur ein kleiner Verweis (ein paar Bytes); wer ihn kopiert, kopiert keine Formen.

<!-- entry: c64_gfx::Shapes::count en:832053172492115f -->
Wie viele es sind: die Bilder der Animation, die [`Actor::set_frame`] ab 0 zählt.

```ignore
static WALK: [[u8; 63]; 4] = [[0xFF; 63]; 4];
assert_eq!(Shapes::load(&WALK).count(), 4);
```

<!-- entry: c64_gfx::Shapes::free_all en:00d27e6102226e72 -->
Vergisst alle Formen: Die nächsten, die Sie laden, nehmen ihren Platz ein. Für ein Spiel mit Levels. Machen Sie
danach neue Darsteller; die alten würden die neuen Formen zeigen.

Es ändert nichts im Speicher, und nichts auf dem Bildschirm, bis neue Formen geladen werden.

```ignore
static FOREST: [[u8; 63]; 20] = [[0xFF; 63]; 20];
static CASTLE: [[u8; 63]; 25] = [[0x55; 63]; 25];
let trees = Shapes::load(&FOREST);
// ... the first level ...
Shapes::free_all();
let knights = Shapes::load(&CASTLE);
```

<!-- entry: c64_gfx::Shapes::from_file en:cd249693b19bb210 -->
Formen aus einer Datei, wie Sprite-Editoren sie schreiben: 64 Bytes für jede, von denen das letzte nicht benutzt
wird. Zwei Bytes mehr am Anfang, die Ladeadresse, stören nicht.

Bricht ab, wenn die Länge (nach den zwei Bytes) kein Vielfaches von 64 ist, und wie [`load`](Self::load).

```ignore
// Yours comes from include_bytes!("ship.spr").
static FILE: [u8; 2 * 64] = [0x18; 128];
let shapes = Shapes::from_file(&FILE);
assert_eq!(shapes.count(), 2);
```

<!-- entry: c64_gfx::Shapes::load en:311b83921934eae4 -->
Legt Formen in den Speicher, wo der VIC sie sieht. `shape::sprite` macht sie aus einem Bild in Ihrem Quelltext.

Steht der Text an seinem üblichen Ort, zieht er nach [`TEXT_PLACE`] um; Sie sehen nichts davon.

Die Formen werden kopiert, 64 Bytes für jede, hinter die vorher geladenen; [`free_all`](Self::free_all) schafft
wieder Platz. Die 63 Bytes jeder Form bleiben auch in Ihrem Programm: [`Actor::touches`] liest sie dort.

Bricht ab, wenn kein Platz für so viele ist, wenn `shapes` leer ist, oder wenn der Bildschirm an einem Ort ist,
den der VIC nicht zusammen mit $D000 zeigen kann (außerhalb von $C000 bis $FFFF). Das Verlegen des Textes bricht
ab wie [`Characters::start`](crate::Characters::start).

```ignore
static BALL: [[u8; 63]; 1] = [[0xFF; 63]]; // a simple one
let shapes = Shapes::load(&BALL);
let mut left = Actor::new(Sprite::S0, shapes, Color::Red);
let mut right = Actor::new(Sprite::S1, shapes, Color::Green);
left.show_at(50, 100);
right.show_at(250, 100);
```

<!-- entry: c64_gfx::Shapes::pointer en:52f133e2f7b7e7f7 -->
Die Nummer, unter der der VIC die Form `frame` kennt: ihre Adresse in den 16 KB des VIC, geteilt durch 64. Für
Code, der die Sprite-Zeiger selbst schreibt, wie der Multiplexer von `c64::fx`.

Bricht ab, wenn es diese Form nicht gibt.

```ignore
static WALK: [[u8; 63]; 4] = [[0xFF; 63]; 4];
let walk = Shapes::load(&WALK);
assert_eq!(walk.pointer(1), walk.pointer(0) + 1);
```

<!-- entry: c64_gfx::TEXT_PLACE en:bb262036c451194d -->
Wohin [`Characters`] und [`Shapes`](crate::Shapes) den Text legen: den Bildschirm nach $C000, die Zeichen unter
die Chips nach $D800.

Die Formen der Sprites liegen dazwischen, ab $D000. Ihr Programm verliert nur die 1.000 Bytes des Bildschirms.

All das liegt in der Bank 3 des VIC ($C000 bis $FFFF), die der Grafikchip als Ganzes sieht. Die Zeichen liegen
unter den Chips, wo der Prozessor sie nicht sieht, der VIC aber schon: 2 KB, die ein Programm sonst selten
nutzen kann.

```ignore
let characters = Characters::start();
assert_eq!(VideoLayout::current(), gfx::TEXT_PLACE);
```

<!-- entry: c64_gfx::load en:5904f7d263b603c3 -->
Lädt ein Bild von Diskette und zeigt es.

Es liest mit den Routinen des KERNAL: Eine 1541 schafft etwa 410 Bytes pro Sekunde, ein Koala-Bild von 10.003
Bytes dauert also etwa 25 Sekunden. Was auf dem Bildschirm ist, bleibt so lange stehen; geben Sie also vorher
etwas Schönes aus. Bei einem Fehler ändert sich der Bildschirm nicht. Das [`Format`] wird an der Länge der Datei
erkannt.

Namen und Laufwerke: siehe [`disk`](c64_kernal::disk). Außer dem Platz für das Bild ([`PLACE`]) benutzt es
beim Laden 1.016 Bytes des Speichers unter den Chips, ab $D800. Eigene Zeichen
([`Characters`](crate::Characters)) sind danach also weg, und es kann nicht mehr als 32
[`Shapes`](crate::Shapes) geben.

Bricht ab wie [`load_at`].

```ignore
println!("Loading...");
if let Err(e) = gfx::load("town") {
    println!("No picture: {e}");
}
```

<!-- entry: c64_gfx::load_at en:a2a5544adb4b0410 -->
Lädt ein Bild von Diskette an einen anderen Ort im Speicher und zeigt es, wie
[`show_at`](Picture::show_at). Ist dieser Ort schon auf dem Bildschirm, sehen Sie das Bild hereinkommen. Sonst
wie [`load`].

Bricht ab, wenn `place` für Text ist, wenn das Programm oder ein `SidTune` dort liegt, wenn sein Bildschirm bei
$D800 liegt (dieser Speicher wird beim Laden gebraucht), oder wenn es mehr als 32 [`Shapes`](crate::Shapes)
gibt.

```ignore
// One picture is on the screen while the next one comes from the disk.
const OTHER: VideoLayout = VideoLayout::bitmap(0x5C00, 0x6000);
gfx::load("town")?;
gfx::load_at("village", OTHER)?;
# Ok::<(), gfx::LoadError>(())
```

<!-- entry: c64_gfx::show_text en:fda0c73af33f69ae -->
Zurück zum Text: Textmodus, und Bildschirm und Zeichen so, wie ein Programm sie bei seinem Start vorfindet (den
Bildschirm bei $0400, [`VideoLayout::START`]). Es wartet, bis der Rasterstrahl unter dem Bildschirm ist, damit
man den Wechsel nicht halb sieht.

Die Farben des Bildes stehen noch im Farb-RAM; rufen Sie also auch `screen::clear()` auf. Eigene Zeichen
([`Characters`](crate::Characters)) werden nicht mehr gezeigt.

```ignore
gfx::show_text();
screen::clear();
println!("The end");
```
