# Zeichen-Editor {#character-editor}

Zeichnen Sie ein Zeichen aus 8 × 8 Punkten, und nehmen Sie den Rust-Code mit: [`shape::character`] oder
[`shape::multicolor_character`] macht daraus 8 Bytes, während Ihr Programm kompiliert wird. Mauern, Bäume, Wasser, die
Buchstaben eines Logos: Spiele bauen ganze Landschaften daraus.

![Ein Zeichen aus 8 × 8 Punkten zeichnen](tool:character-editor)

## Wie ein Zeichen aufgebaut ist {#how-a-character-is-made}

Acht Bytes, eines für jede Reihe, der Punkt ganz links im höchsten Bit ([die Maschine](../machine.md#characters)). In
**Multicolor** ergeben zwei Bits einen breiten Punkt, und ein Zeichen hat vier Farben: `.` der Hintergrund
([`vic::BACKGROUND0`]), `+` [`vic::BACKGROUND1`], `o` [`vic::BACKGROUND2`] und `#` seine eigene Farbe aus dem
Farb-RAM. Die ersten drei teilt sich der ganze Bildschirm.

## Auf den Bildschirm damit {#put-it-on-the-screen}

```rust,picture
static TREE: [u8; 8] = shape::character([
    "...##...",
    "..####..",
    ".######.",
    "..####..",
    ".######.",
    "########",
    "...##...",
    "...##...",
]);
screen::clear();
let mut characters = Characters::start();
characters.set('T', &TREE);
println!("TTT TTTT TT");
```

[`Characters`] legt es dorthin, wo der VIC es findet; jedes `T` auf dem Bildschirm wird zu einem Baum
([Grafik](../graphics.md#characters-of-your-own)).
