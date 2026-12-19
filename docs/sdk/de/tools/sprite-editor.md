# Sprite-Editor {#sprite-editor}

Zeichnen Sie ein Sprite, und nehmen Sie den Rust-Code mit: ein `static`, das [`shape::sprite`] oder
[`shape::multicolor_sprite`] in die 63 Bytes des Sprites verwandelt, während Ihr Programm kompiliert wird. Klicken
oder ziehen Sie, um zu zeichnen; derselbe Punkt noch einmal löscht.

![Ein Sprite aus 24 × 21 Punkten zeichnen](tool:sprite-editor)

## Wie ein Sprite aufgebaut ist {#how-a-sprite-is-made}

Ein Sprite ist 24 Punkte breit und 21 hoch: 3 Bytes für jede Reihe, 63 insgesamt, der Punkt ganz links im höchsten
Bit ([die Maschine](../machine.md#sprites)). In **Multicolor** ergeben zwei Bits einen doppelt so breiten Punkt, und
ein Sprite hat drei eigene Farben und den durchsichtigen Hintergrund: `+` ist [`vic::SPRITE_MULTICOLOR0`], `o` die
eigene Farbe des Sprites ([`vic::set_sprite_color`]), `#` [`vic::SPRITE_MULTICOLOR1`]. `+` und `#` teilen sich
alle acht Sprites.

Fügen Sie die Reihen eines Sprites, das Sie haben, in das Feld unter dem Code ein, und es ist wieder im Editor.

## Auf den Bildschirm damit {#put-it-on-the-screen}

```rust,picture
static SHIP: [[u8; 63]; 1] = [shape::sprite([
    "...........##...........",
    "..........####..........",
    ".........######.........",
    "........########........",
    ".......##########.......",
    "......############......",
    ".....##############.....",
    "....################....",
    "...##################...",
    "..####################..",
    ".######################.",
    "########################",
    "########################",
    "#####..##########..#####",
    "####....########....####",
    "###......######......###",
    "##........####........##",
    "#..........##..........#",
    "........................",
    "........................",
    "........................",
])];
screen::clear();
let mut ship = Actor::new(Sprite::S0, Shapes::load(&SHIP), Color::White);
ship.show_at(148, 90);
```

[`Actor`] zeigt es und bewegt es ([Grafik](../graphics.md#sprites)); [`VideoLayout::load_sprite`] legt die Bytes
dorthin, wo der VIC sie findet, wenn Sie die Register des Chips selbst verwenden.
