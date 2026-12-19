# Sprite editor

Draw a sprite, and take the Rust code with you: a `static` that [`shape::sprite`] or [`shape::multicolor_sprite`]
turns into the sprite's 63 bytes while your program is compiled. Click or drag to draw; the same dot again erases.

![Draw a sprite of 24 × 21 dots](tool:sprite-editor)

## How a sprite is made

A sprite is 24 dots wide and 21 high: 3 bytes for each row, 63 in all, the leftmost dot in the highest bit
([the machine](../machine.md#sprites)). In **multicolour** two bits make a dot twice as wide, and a sprite has
three colours of its own and the transparent background: `+` is [`vic::SPRITE_MULTICOLOR0`], `o` the sprite's own
colour ([`vic::set_sprite_color`]), `#` [`vic::SPRITE_MULTICOLOR1`]. The first two are shared by all eight sprites.

Paste the rows of a sprite you have into the box below the code, and it is in the editor again.

## Put it on the screen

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

[`Actor`] shows it and moves it ([graphics](../graphics.md#sprites)); [`VideoLayout::load_sprite`] puts the bytes
where the VIC finds them when you use the chip's registers yourself.
