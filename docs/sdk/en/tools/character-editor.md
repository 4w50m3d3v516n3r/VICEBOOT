# Character editor

Draw a character of 8 × 8 dots, and take the Rust code with you: [`shape::character`] or
[`shape::multicolor_character`] turns it into 8 bytes while your program is compiled. Walls, trees, water, the
letters of a logo: games build whole landscapes of them.

![Draw a character of 8 × 8 dots](tool:character-editor)

## How a character is made

Eight bytes, one for each row, the leftmost dot in the highest bit ([the machine](../machine.md#characters)). In
**multicolour** two bits make a wide dot, and a character has four colours: `.` the background
([`vic::BACKGROUND0`]), `+` [`vic::BACKGROUND1`], `o` [`vic::BACKGROUND2`], and `#` its own colour from the colour
RAM. The first three are shared by the whole screen.

## Put it on the screen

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

[`Characters`] puts it where the VIC finds it; every `T` on the screen becomes a tree
([graphics](../graphics.md#characters-of-your-own)).
