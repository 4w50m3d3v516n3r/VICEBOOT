# Grafik {#graphics}

Text, Farben, eigene Zeichen, Sprites und Bilder: was der VIC zeigen kann und wie es dorthin kommt. Wenn die Wörter
„Bank“, „Farb-RAM“ oder „Rasterzeile“ neu für Sie sind, erklärt [die Maschine](machine.md) sie zuerst.

## Text und Farben {#text-and-colours}

Der Bildschirm beginnt so, wie BASIC ihn hinterlassen hat: 40 × 25 Zeichen, hellblau auf blau.
[`println!`](c64::println) und [`print!`](c64::print) schreiben am Cursor, wie auf einem PC; [`screen`] bewegt ihn und
wählt die Farbe:

```rust,picture
vic::BORDER.write(Color::Blue);
vic::BACKGROUND0.write(Color::Black);
screen::set_text_color(Color::LightGreen);
screen::clear();
println!("Score: {}", 1250);
screen::move_to(15, 12);
screen::set_text_color(Color::Yellow);
print!("GAME OVER");
```

Die erste ausgegebene Zahl kostet 3 bis 7 KB des Programms, für die Formatierung von Rust; danach sind sie umsonst.
[`screen::print`] gibt einen `&str` ohne sie aus, und [`screen::draw_block`] setzt einen Block aus Zeichen mit ihren
Farben an eine beliebige Stelle. Was der C64 Buchstaben nennt, ist sein eigener Code, PETSCII; `println!` kompiliert.

Die Beispiele [hello](../../../c64-rs/c64/examples/hello.rs) und
[scroll_text](../../../c64-rs/c64/examples/scroll_text.rs) sind ganze Programme mit Text.

## Eigene Zeichen {#characters-of-your-own}

Jedes Zeichen auf dem Bildschirm ist ein Bild aus 8 × 8 Punkten ([wie sie aufgebaut sind](machine.md#characters)),
und Sie können andere zeichnen. [`shape::character`] macht aus einem Bild in Ihrem Quelltext seine 8 Bytes;
[`Characters`] legt sie dorthin, wo der VIC sie findet:

```rust,picture
static SMILE: [u8; 8] = shape::character([
    "..####..",
    ".#....#.",
    "#.#..#.#",
    "#......#",
    "#.#..#.#",
    "#..##..#",
    ".#....#.",
    "..####..",
]);
screen::clear();
println!("GOOD MORNING");
let mut characters = Characters::start();
characters.set('O', &SMILE);
println!("HELLO WORLD");
```

Jedes O auf dem Bildschirm lächelt jetzt, auch die, die vorher ausgegeben wurden: Das Bild eines Zeichens wird bei
jedem Bildaufbau neu nachgeschlagen. Spiele bauen so ganze Landschaften: Mauern, Bäume, Wasser, jedes ein Zeichen.
[own_characters](../../../c64-rs/c64-mem/examples/own_characters.rs) zeichnet einige;
[sea](../../../c64-rs/c64-gfx/examples/sea.rs) und [waterfall](../../../c64-rs/c64lib-common/examples/waterfall.rs)
ändern die Bytes eines einzigen Zeichens, und Hunderte von Stellen auf dem Bildschirm bewegen sich mit. Zeichensätze
aus Editoren kommen mit [`Characters::from_file`] herein.

## Sprites {#sprites}

Acht Bilder aus 24 × 21 Punkten, die sich über alles andere bewegen ([wie sie aufgebaut sind](machine.md#sprites)).
Ein [`Actor`] ist ein Sprite mit einer Rolle: Er hat seine Formen, seine Farbe und seinen Platz und weiß, wen er
berührt.

```rust,picture
static BALL: [[u8; 63]; 1] = [shape::sprite([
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
])];
screen::clear();
let mut ball = Actor::new(Sprite::S0, Shapes::load(&BALL), Color::Yellow);
ball.show_at(148, 90);
```

Plätze zählen von der linken oberen Ecke des Bildschirms; ein Sprite kann auch im Rahmen stehen, von -23 bis 343 quer
und von -50 bis 204 nach unten. Um es zu bewegen, ändern Sie seinen Platz einmal pro Bild:

```rust
# static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ball = Actor::new(Sprite::S0, Shapes::load(&BALL), Color::Yellow);
ball.show_at(0, 90);
loop {
    vic::wait_frames(1); // once per picture: 50 times a second
    ball.move_by(2, 0);
}
```

Mehrere Formen ergeben eine Animation ([`Actor::next_frame`]); [`Actor::touches`] sagt Ihnen, wann zwei
zusammenstoßen. [meteors](../../../c64-rs/c64-gfx/examples/meteors.rs) ist ein kleines, ganzes Spiel damit;
[bouncing_ball](../../../c64-rs/c64-sys/examples/bouncing_ball.rs) tut dasselbe mit den Registern des Chips selbst
([`vic::set_sprite_pos`]). Mehr als 8: [`fx::Multiplexer`] zeigt 32.

## Bilder {#pictures}

Ein Bild aus 320 × 200 Punkten oder 160 × 200 mit mehr Farben, aus einem Malprogramm: eine Datei von Koala Painter,
Advanced Art Studio, Art Studio oder Doodle, die auch Multipaint und Pixcen auf dem PC schreiben. [`Picture`] zeigt
es; die Datei kommt mit `include_bytes!` ins Programm:

```text
static TOWN: Picture = Picture::new(include_bytes!("town.koa"));
TOWN.show();
```

Der Compiler prüft, dass die Datei ein Bild ist, das er kennt ([`gfx::Format`]). Jedes Format hat seine Regeln, die die
Malprogramme für Sie einhalten: in Multicolor drei Farben Ihrer Wahl und der Hintergrund in jedem Feld aus 4 × 8
Punkten; in Hires zwei Farben in jedem Feld aus 8 × 8. Ein Bild braucht 10 KB, ein Fünftel des Speichers: Für mehr
lassen Sie sie auf der Diskette und laden sie mit [`gfx::load`], wenn sie gebraucht werden, oder packen sie
([Speicher](memory.md#packed-data)). [sunset](../../../c64-rs/c64-gfx/examples/sunset.rs) ist ein Bild, das der
Compiler gemalt hat; [small_sunset](../../../c64-rs/c64-crunch/examples/small_sunset.rs) dasselbe, gepackt auf
763 Bytes.

## Zeichnen {#drawing}

Ein [`Canvas`] ist ein leeres Bild, auf das Ihr Programm zeichnet: Punkte, Linien, Rechtecke, Kreise und Text.

```rust,picture
let mut canvas = Canvas::hires(Color::White, Color::Blue);
canvas.circle(160, 100, 80);
canvas.line(60, 180, 260, 20);
canvas.text(136, 96, "Hello!");
```

Mit einem zweiten Bild hinter dem ersten flimmert eine bewegte Zeichnung nicht: [`Canvas::double`] zeichnet auf das
verborgene und zeigt es, wenn es fertig ist. [chart](../../../c64-rs/c64-gfx/examples/chart.rs) und
[cube](../../../c64-rs/c64-gfx/examples/cube.rs) sind ganze Programme; [`Pen`] sagt, was das Zeichnen mit den Punkten
macht, die schon da sind.

## Scrollen {#scrolling}

Der VIC verschiebt den ganzen Bildschirm um 0 bis 7 Punkte ([`vic::set_scroll_x`], [`vic::set_scroll_y`]); nach 8
verschiebt das Programm die Zeichen um eins und beginnt wieder bei 0. [`tiles`] erledigt all das für Welten, die viel
größer sind als der Bildschirm, gebaut aus Kacheln von 2 × 2 Zeichen:
[world_map](../../../c64-rs/c64lib-text/examples/world_map.rs) fliegt in jede Richtung über eine Insel,
[side_scroller](../../../c64-rs/c64lib-text/examples/side_scroller.rs) ist der Anfang eines Spiels.
[Der Artikel über Scrollen](effects/scrolling.md) zeigt, wie es getimt wird; [`fx::agsp`](c64_fx::agsp) scrollt, ohne
ein Byte zu verschieben.

## Zwei Dinge auf einmal {#two-things-at-once}

Ein Bild oben und Text unten, zwei Hintergrundfarben, ein Punktestand, der stillsteht, während die Welt scrollt: Der
VIC kann einen Modus auf einmal zeigen, aber ein Programm kann ihn ändern, während der Strahl vorbeiläuft. Das ist die
Arbeit von [Interrupts](interrupts.md), und [`copper`] macht daraus eine Liste.
