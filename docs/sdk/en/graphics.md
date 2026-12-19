# Graphics

Text, colours, characters of your own, sprites and pictures: what the VIC can show, and how to get it there. If
the words "bank", "colour RAM" or "raster line" are new to you, [the machine](machine.md) explains them first.

## Text and colours

The screen starts as BASIC left it: 40 × 25 characters, light blue on blue. [`println!`](c64::println) and
[`print!`](c64::print) write at the cursor, as on a PC; [`screen`] moves it and chooses the colour:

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

The first number printed costs 3 to 7 KB of the program, for Rust's formatting; after that they are free.
[`screen::print`] prints a `&str` without it, and [`screen::draw_block`] puts a block of characters with their
colours anywhere. What the C64 calls letters is its own code, PETSCII; `println!` translates.

The examples [hello](../../../c64-rs/c64/examples/hello.rs) and [scroll_text](../../../c64-rs/c64/examples/scroll_text.rs)
are whole programs with text.

## Characters of your own

Every character on the screen is a picture of 8 × 8 dots ([how they are made](machine.md#characters)), and you can
draw others. [`shape::character`] turns a picture in your source code into its 8 bytes; [`Characters`] puts them
where the VIC finds them:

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

Every O on the screen smiles now, also those printed before: a character's picture is looked up anew in every
frame. Games build whole landscapes this way: walls, trees,
water, each a character. [own_characters](../../../c64-rs/c64-mem/examples/own_characters.rs) draws some;
[sea](../../../c64-rs/c64-gfx/examples/sea.rs) and [waterfall](../../../c64-rs/c64lib-common/examples/waterfall.rs)
change a single character's bytes and hundreds of places on the screen move with it. Character sets from editors
come in with [`Characters::from_file`].

## Sprites

Eight pictures of 24 × 21 dots that move over everything else ([how they are made](machine.md#sprites)).
An [`Actor`] is a sprite with a role: it has its shapes, its colour and its place, and knows whom it touches.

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

Places count from the screen's upper left corner; a sprite can also stand in the border, from -23 to 343 across and
from -50 to 204 down. To move it, change its place once per picture:

```rust
# static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
let mut ball = Actor::new(Sprite::S0, Shapes::load(&BALL), Color::Yellow);
ball.show_at(0, 90);
loop {
    vic::wait_frames(1); // once per picture: 50 times a second
    ball.move_by(2, 0);
}
```

Several shapes make an animation ([`Actor::next_frame`]); [`Actor::touches`] tells you when two collide.
[meteors](../../../c64-rs/c64-gfx/examples/meteors.rs) is a small whole game with them;
[bouncing_ball](../../../c64-rs/c64-sys/examples/bouncing_ball.rs) does the same with the chip's registers
themselves ([`vic::set_sprite_pos`]). More than 8: [`fx::Multiplexer`] shows 32.

## Pictures

A picture of 320 × 200 dots, or 160 × 200 with more colours, from a paint program: a file of Koala Painter,
Advanced Art Studio, Art Studio or Doodle, which Multipaint and Pixcen on the PC write as well. [`Picture`] shows
it; the file goes into the program with `include_bytes!`:

```text
static TOWN: Picture = Picture::new(include_bytes!("town.koa"));
TOWN.show();
```

The compiler checks that the file is a picture it knows ([`gfx::Format`]). Each has its rules, which the paint
programs keep for you: in multicolour, three colours of your choice and the background in every field of 4 × 8 dots;
in hires, two colours in every field of 8 × 8. A picture takes 10 KB, a fifth of the memory: for more, leave them on
the disk and [`gfx::load`] them when they are needed, or pack them ([memory](memory.md#packed-data)).
[sunset](../../../c64-rs/c64-gfx/examples/sunset.rs) is a picture painted by the compiler;
[small_sunset](../../../c64-rs/c64-crunch/examples/small_sunset.rs) the same, packed to 763 bytes.

## Drawing

A [`Canvas`] is an empty picture that your program draws on: dots, lines, rectangles, circles and text.

```rust,picture
let mut canvas = Canvas::hires(Color::White, Color::Blue);
canvas.circle(160, 100, 80);
canvas.line(60, 180, 260, 20);
canvas.text(136, 96, "Hello!");
```

With a second picture behind the first one, a moving drawing doesn't flicker: [`Canvas::double`] draws on the hidden
one and shows it when it is done. [chart](../../../c64-rs/c64-gfx/examples/chart.rs) and
[cube](../../../c64-rs/c64-gfx/examples/cube.rs) are whole programs; [`Pen`] says what drawing does to the dots
already there.

## Scrolling

The VIC moves the whole screen by 0 to 7 dots ([`vic::set_scroll_x`], [`vic::set_scroll_y`]); after 8, the program
moves the characters by one and starts again at 0. [`tiles`] does all of it for worlds that are much bigger than the
screen, made of tiles of 2 × 2 characters: [world_map](../../../c64-rs/c64lib-text/examples/world_map.rs) flies over
an island in every direction, [side_scroller](../../../c64-rs/c64lib-text/examples/side_scroller.rs) is the
beginning of a game. [The article on scrolling](effects/scrolling.md) shows how it is timed;
[`fx::agsp`](c64_fx::agsp) scrolls without moving a byte.

## Two things at once

A picture above and text below, two background colours, a score that stands still while the world scrolls: the VIC
can show one mode at a time, but a program can change it while the beam passes. That is the work of
[interrupts](interrupts.md), and [`copper`] makes it a list.
