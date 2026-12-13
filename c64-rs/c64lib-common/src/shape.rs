//! Draw characters and sprites as text in your program, and move the dots of a character.
//!
//! The compiler turns the text into bytes, so it costs nothing on the C64. The example
//! `own_characters` of `c64-mem` uses it.
//!
//! ```ignore
//! static HEART: [u8; 8] = shape::character([
//!     ".##..##.",
//!     "########",
//!     "########",
//!     "########",
//!     ".######.",
//!     "..####..",
//!     "...##...",
//!     "........",
//! ]);
//! ```

/// One row of 8 dots as a byte: `.` is the background, every other character a dot. Usually
/// `#`.
///
/// Panics if the row doesn't have 8 characters, or if there is a space in it (write `.`). In a
/// `static` or `const` that is an error when you build the program.
///
/// ```ignore
/// assert_eq!(shape::hires("#......#"), 0b1000_0001);
/// ```
pub const fn hires(row: &str) -> u8 {
    assert!(row.len() == 8, "shape: a row of normal dots needs 8 characters");
    eight(row.as_bytes(), 0)
}

/// The 8 dots from place `at` on.
const fn eight(row: &[u8], at: usize) -> u8 {
    let (mut byte, mut i) = (0, at);
    while i < at + 8 {
        assert!(row[i] != b' ', "shape: write . for the background, not a space");
        byte = byte << 1 | (row[i] != b'.') as u8;
        i += 1;
    }
    byte
}

/// One row of 4 wide dots in several colours as a byte:
///
/// | | Character mode | Bitmap mode | Sprite |
/// |---|---|---|---|
/// | `.` | background | background | transparent |
/// | `+` | `BACKGROUND1` | screen, high half | `SPRITE_MULTICOLOR0` |
/// | `o` | `BACKGROUND2` | screen, low half | the sprite's own colour |
/// | `#` | colour RAM | colour RAM | `SPRITE_MULTICOLOR1` |
///
/// Panics if the row doesn't have 4 characters or has others in it. In a `static` or `const`
/// that is an error when you build the program.
///
/// ```ignore
/// assert_eq!(shape::multicolor(".+o#"), 0b00_01_10_11);
/// ```
pub const fn multicolor(row: &str) -> u8 {
    assert!(row.len() == 4, "shape: a row of multicolour dots needs 4 characters");
    four(row.as_bytes(), 0)
}

/// The 4 wide dots from place `at` on.
const fn four(row: &[u8], at: usize) -> u8 {
    let (mut byte, mut i) = (0, at);
    while i < at + 4 {
        let dot = match row[i] {
            b'.' => 0,
            b'+' => 1,
            b'o' => 2,
            b'#' => 3,
            _ => panic!("shape: a multicolour dot is one of . + o #"),
        };
        byte = byte << 2 | dot;
        i += 1;
    }
    byte
}

/// A character of 8 rows with 8 dots each. See [`hires`].
///
/// ```ignore
/// static BOX: [u8; 8] = shape::character([
///     "########",
///     "#......#",
///     "#......#",
///     "#......#",
///     "#......#",
///     "#......#",
///     "#......#",
///     "########",
/// ]);
/// ```
pub const fn character(rows: [&str; 8]) -> [u8; 8] {
    let (mut c, mut i) = ([0; 8], 0);
    while i < 8 {
        c[i] = hires(rows[i]);
        i += 1;
    }
    c
}

/// A character of 8 rows with 4 wide dots each, in up to 4 colours. See [`multicolor`].
///
/// ```ignore
/// static BALL: [u8; 8] = shape::multicolor_character([
///     ".++.",
///     "+oo+",
///     "+oo+",
///     "+oo+",
///     "+oo+",
///     "+oo#",
///     "+o##",
///     ".##.",
/// ]);
/// ```
pub const fn multicolor_character(rows: [&str; 8]) -> [u8; 8] {
    let (mut c, mut i) = ([0; 8], 0);
    while i < 8 {
        c[i] = multicolor(rows[i]);
        i += 1;
    }
    c
}

/// A sprite of 21 rows with 24 dots each. See [`hires`]. The example `bouncing_ball` of
/// `c64-sys` uses it.
///
/// ```ignore
/// static SHIP: [u8; 63] = shape::sprite([
///     "...........##...........",
///     "...........##...........",
///     "..........####..........",
///     "..........####..........",
///     "..........####..........",
///     ".........######.........",
///     ".........######.........",
///     ".........##..##.........",
///     ".........##..##.........",
///     "........###..###........",
///     "........########........",
///     "........########........",
///     ".......##########.......",
///     ".....##############.....",
///     "...##################...",
///     ".######################.",
///     "########################",
///     "####....########....####",
///     "##.......######.......##",
///     ".........#.##.#.........",
///     "...........##...........",
/// ]);
/// VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &SHIP);
/// ```
pub const fn sprite(rows: [&str; 21]) -> [u8; 63] {
    let (mut s, mut i) = ([0; 63], 0);
    while i < 63 {
        let row = rows[i / 3].as_bytes();
        assert!(row.len() == 24, "shape: a row of a sprite needs 24 characters");
        s[i] = eight(row, i % 3 * 8);
        i += 1;
    }
    s
}

/// A sprite of 21 rows with 12 wide dots each, in up to 3 colours. See [`multicolor`] for the
/// signs, and `vic::SPRITE_MULTICOLOR` for the colours.
///
/// ```ignore
/// static MAN: [u8; 63] = shape::multicolor_sprite([
///     "............",
///     "....####....",
///     "..########..",
///     ".##########.",
///     ".##++##++##.",
///     "##++++++++##",
///     "##+.+##+.+##",
///     "##++++++++##",
///     "###++++++###",
///     "####++++####",
///     ".##########.",
///     "..########..",
///     "....oooo....",
///     "..oooooooo..",
///     ".oooooooooo.",
///     ".oo.oooo.oo.",
///     ".oo.oooo.oo.",
///     "....oooo....",
///     "...oo..oo...",
///     "...oo..oo...",
///     "..###..###..",
/// ]);
/// VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &MAN);
/// vic::SPRITE_MULTICOLOR.write(vic::Sprites::S0);
/// vic::SPRITE_MULTICOLOR0.write(Color::LightRed); // the dots `+`: his face
/// vic::set_sprite_color(Sprite::S0, Color::Blue); // the dots `o`: his clothes
/// vic::SPRITE_MULTICOLOR1.write(Color::Brown); // the dots `#`: hat and shoes
/// ```
pub const fn multicolor_sprite(rows: [&str; 21]) -> [u8; 63] {
    let (mut s, mut i) = ([0; 63], 0);
    while i < 63 {
        let row = rows[i / 3].as_bytes();
        assert!(row.len() == 12, "shape: a row of a multicolour sprite needs 12 characters");
        s[i] = four(row, i % 3 * 4);
        i += 1;
    }
    s
}

/// Four characters that belong together: a picture of 16 × 16 dots, for the maps of `c64::tiles`.
/// The order is top left, top right, bottom left, bottom right, 8 bytes each. See [`hires`].
///
/// ```ignore
/// static COIN: [u8; 32] = shape::tile([
///     "................",
///     "......####......",
///     "....########....",
///     "...###....###...",
///     "..###..##..###..",
///     "..##..####..##..",
///     ".###.##..##.###.",
///     ".###.##.....###.",
///     ".###.##.....###.",
///     ".###.##..##.###.",
///     "..##..####..##..",
///     "..###..##..###..",
///     "...###....###...",
///     "....########....",
///     "......####......",
///     "................",
/// ]);
/// mem::ram_copy_in(0xE000 + 8 * 128, &COIN); // characters 128 to 131 of a set at $E000
/// ```
pub const fn tile(rows: [&str; 16]) -> [u8; 32] {
    let (mut t, mut i) = ([0; 32], 0);
    while i < 16 {
        let row = rows[i].as_bytes();
        assert!(row.len() == 16, "shape: a row of a tile needs 16 characters");
        // The lower half is 16 bytes further on.
        let at = if i < 8 { i } else { i + 8 };
        t[at] = eight(row, 0);
        t[at + 8] = eight(row, 8);
        i += 1;
    }
    t
}

/// Moves the dots of a character to the right by one. What leaves it on the right comes in on
/// the left: put the character side by side, and something flows without an end. Once per frame
/// is enough for water, clouds or stars, and all places with this character move at once.
///
/// In multicolour characters a dot is two bits wide: call it twice.
///
/// The example `waterfall` is a complete program.
///
/// ```ignore
/// let mut cloud = shape::character([
///     "........",
///     "..###...",
///     ".#####..",
///     "########",
///     "########",
///     ".######.",
///     "........",
///     "........",
/// ]);
/// // Character 1 of a set of your own, at $3000.
/// for _ in 0..100 {
///     shape::rotate_right(&mut cloud);
///     vic::wait_frames(2);
///     mem::ram_copy_in(0x3000 + 8, &cloud);
/// }
/// ```
pub fn rotate_right(character: &mut [u8; 8]) {
    for row in character {
        *row = row.rotate_right(1);
    }
}

/// Moves the dots of a character to the left by one. See [`rotate_right`].
///
/// ```ignore
/// let mut arrow = shape::character(["...#....", "..##....", ".#######", "########", ".#######", "..##....", "...#....", "........"]);
/// shape::rotate_left(&mut arrow);
/// ```
pub fn rotate_left(character: &mut [u8; 8]) {
    for row in character {
        *row = row.rotate_left(1);
    }
}

/// Moves the dots of a character down by one row; the last row comes to the top. See
/// [`rotate_right`].
///
/// ```ignore
/// let mut rain = shape::character(["..#.....", "..#.....", "........", "......#.", "......#.", "........", "#.......", "#......."]);
/// shape::rotate_down(&mut rain);
/// ```
pub fn rotate_down(character: &mut [u8; 8]) {
    c64_mem::rotate_right(character);
}

/// Moves the dots of a character up by one row; the first row comes to the bottom. See
/// [`rotate_right`].
///
/// ```ignore
/// let mut smoke = shape::character(["..##....", "...##...", "....##..", "...##...", "..##....", ".##.....", "..##....", "...##..."]);
/// shape::rotate_up(&mut smoke);
/// ```
pub fn rotate_up(character: &mut [u8; 8]) {
    c64_mem::rotate_left(character);
}
