//! Draw characters and sprites as text in your program, and move the dots of a character.
//!
//! The VIC draws every character of the screen from 8 bytes, one for each row of 8 dots; a set of
//! 256 such characters is a **character set**. A sprite is 63 bytes: 21 rows of 3 bytes. Writing
//! those bytes as numbers is hard to read. Here you draw them as text instead, one string per row,
//! and the compiler turns the text into bytes: in a `static` or `const` it costs nothing on the
//! C64, and a mistake in the drawing stops the build.
//!
//! | You draw | With | Bytes |
//! |---|---|---|
//! | a character, 8 × 8 dots | [`character`] | 8 |
//! | a character in several colours, 4 × 8 wide dots | [`multicolor_character`] | 8 |
//! | a sprite, 24 × 21 dots | [`sprite`] | 63 |
//! | a sprite in several colours, 12 × 21 wide dots | [`multicolor_sprite`] | 63 |
//! | a tile for `c64::tiles`, 16 × 16 dots | [`tile`] | 32 |
//! | one row | [`hires`], [`multicolor`] | 1 |
//!
//! [`rotate_right`], [`rotate_left`], [`rotate_down`] and [`rotate_up`] move the dots of a
//! character while the program runs: water that flows, stars that drift.
//!
//! The example `own_characters` of `c64-mem` puts characters drawn like this into a set of its
//! own; `waterfall` of this crate moves them.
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

/// One row of 8 dots as a byte: `.` is the background, every other character a dot, usually `#`.
/// The first character is the highest bit, the leftmost dot on the screen. [`character`] and
/// [`sprite`] are made of such rows; [`multicolor`] is the same for wide dots in colours.
///
/// Panics if the row doesn't have 8 characters, or if there is a space in it (write `.`). In a
/// `static` or `const` that is an error when you build the program.
///
/// ```ignore
/// assert_eq!(shape::hires("#......#"), 0b1000_0001);
/// assert_eq!(shape::hires("####...."), 0xF0);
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

/// One row of 4 wide dots in several colours as a byte. In the multicolour modes the VIC takes
/// two bits for each dot and draws it twice as wide, so a row has 4 of them instead of 8. The two
/// bits say where its colour comes from:
///
/// | | Bits | Character mode | Bitmap mode | Sprite |
/// |---|---|---|---|---|
/// | `.` | `00` | background (`$D021`) | background (`$D021`) | transparent |
/// | `+` | `01` | `BACKGROUND1` (`$D022`) | screen, high half | `SPRITE_MULTICOLOR0` (`$D025`) |
/// | `o` | `10` | `BACKGROUND2` (`$D023`) | screen, low half | the sprite's own colour |
/// | `#` | `11` | colour RAM, its number minus 8 | colour RAM | `SPRITE_MULTICOLOR1` (`$D026`) |
///
/// [`multicolor_character`] and [`multicolor_sprite`] are made of such rows.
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

/// A character of 8 rows with 8 dots each, as the 8 bytes a character set has for it. Each row is
/// written as for [`hires`]: `.` is the background, every other sign a dot in the character's
/// colour from the colour RAM.
///
/// The VIC finds character `n` of a set at the set's address + 8 × `n`: copy the bytes there with
/// [`ram_copy_in`](c64_mem::ram_copy_in), and let the VIC use the set with a
/// [`VideoLayout`](c64_mem::VideoLayout).
///
/// Panics if a row doesn't have 8 characters or has a space in it. In a `static` or `const`
/// that is an error when you build the program.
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
/// const CHARS: u16 = 0x3000; // a character set of our own
/// mem::copy_char_rom(mem::CharSet::LowerUpper, CHARS);
/// mem::ram_copy_in(CHARS + 8 * b'#' as u16, &BOX); // every # on the screen is a box now
/// VideoLayout::text(0x0400, CHARS).apply();
/// ```
pub const fn character(rows: [&str; 8]) -> [u8; 8] {
    let (mut c, mut i) = ([0; 8], 0);
    while i < 8 {
        c[i] = hires(rows[i]);
        i += 1;
    }
    c
}

/// A character of 8 rows with 4 wide dots each, in up to 4 colours, as the 8 bytes a character set
/// has for it. Each row is written as for [`multicolor`], whose table says which colour each sign
/// gets. Copy it into a character set like a [`character`].
///
/// The VIC draws it in several colours only in the mode `vic::Mode::MulticolorText`, and only
/// where the character's colour in the colour RAM is 8 or more; elsewhere it shows the same bytes
/// as 8 narrow dots.
///
/// Panics if a row doesn't have 4 characters or has others than `. + o #` in it. In a `static`
/// or `const` that is an error when you build the program.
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
/// const CHARS: u16 = 0x3000;
/// mem::copy_char_rom(mem::CharSet::LowerUpper, CHARS);
/// mem::ram_copy_in(CHARS + 8 * b'O' as u16, &BALL); // the letter O becomes the ball
/// VideoLayout::text(0x0400, CHARS).apply();
/// vic::set_mode(vic::Mode::MulticolorText);
/// vic::BACKGROUND1.write(Color::White); // the dots +
/// vic::BACKGROUND2.write(Color::LightRed); // the dots o
/// color_ram::fill(Color::Orange); // the dots #: colour 8, so multicolour, and 8 - 8 = black
/// ```
pub const fn multicolor_character(rows: [&str; 8]) -> [u8; 8] {
    let (mut c, mut i) = ([0; 8], 0);
    while i < 8 {
        c[i] = multicolor(rows[i]);
        i += 1;
    }
    c
}

/// A sprite of 21 rows with 24 dots each, as the 63 bytes the VIC reads for it: 3 bytes for each
/// row. A sprite is a small picture that the VIC puts anywhere on the screen, above or below the
/// text. Each row is written as for [`hires`]: `.` is transparent, every other sign a dot in the
/// sprite's colour.
///
/// [`VideoLayout::load_sprite`](c64_mem::VideoLayout::load_sprite) copies the bytes to a place the
/// VIC can see and points the sprite at them. The example `bouncing_ball` of `c64-sys` uses it.
///
/// Panics if a row doesn't have 24 characters or has a space in it. In a `static` or `const`
/// that is an error when you build the program.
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
/// VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &SHIP); // $0340: free with the usual screen
/// vic::set_sprite_color(Sprite::S0, Color::White);
/// vic::set_sprite_pos(Sprite::S0, 172, 200);
/// vic::show_sprite(Sprite::S0);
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

/// A sprite of 21 rows with 12 wide dots each, in up to 3 colours and transparent, as the 63 bytes
/// the VIC reads for it. Each row is written as for [`multicolor`]: `.` transparent, `+` and `#`
/// the two colours all multicolour sprites share (`vic::SPRITE_MULTICOLOR0` and `1`, `$D025` and
/// `$D026`), `o` the sprite's own colour.
///
/// The VIC draws it so only when the sprite's bit in `vic::SPRITE_MULTICOLOR` (`$D01C`) is on;
/// otherwise it shows the same bytes as 24 narrow dots. Load it like a [`sprite`].
///
/// Panics if a row doesn't have 12 characters or has others than `. + o #` in it. In a `static`
/// or `const` that is an error when you build the program.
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
/// vic::SPRITE_MULTICOLOR0.write(Color::LightRed); // the dots `+`: the face
/// vic::set_sprite_color(Sprite::S0, Color::Blue); // the dots `o`: the clothes
/// vic::SPRITE_MULTICOLOR1.write(Color::Brown); // the dots `#`: hat and shoes
/// vic::set_sprite_pos(Sprite::S0, 172, 150);
/// vic::show_sprite(Sprite::S0);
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
/// The 32 bytes are the four characters one after the other, 8 bytes each: top left, top right,
/// bottom left, bottom right. Copied to characters `n` to `n + 3` of a set, they are the tile
/// that `Tile::four(n, color)` of `c64::tiles` makes. Each row is written as for [`hires`].
///
/// Panics if a row doesn't have 16 characters or has a space in it. In a `static` or `const`
/// that is an error when you build the program.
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
/// the left: put the character side by side, and something flows without an end.
///
/// It changes your copy of the 8 bytes; copy them into the character set afterwards (with
/// [`ram_copy_in`](c64_mem::ram_copy_in)). The VIC reads the set in every picture, so all places
/// of the screen with this character move at once, however many there are: 8 bytes of work for
/// half a screen of water, clouds or stars. Once every picture or two is enough. Copy right after
/// `vic::wait_frames`, while the raster beam is below the screen, and no picture shows half of it.
///
/// In multicolour characters a dot is two bits wide: call it twice. [`rotate_left`],
/// [`rotate_down`] and [`rotate_up`] move the dots the other ways.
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

/// Moves the dots of a character to the left by one; what leaves it on the left comes in on the
/// right. In multicolour characters call it twice. How to show the result: [`rotate_right`].
///
/// ```ignore
/// let mut arrow = shape::character(["...#....", "..##....", ".#######", "########", ".#######", "..##....", "...#....", "........"]);
/// shape::rotate_left(&mut arrow);
/// vic::wait_frames(1);
/// mem::ram_copy_in(0x3000 + 8, &arrow); // character 1 of a set of your own at $3000
/// ```
pub fn rotate_left(character: &mut [u8; 8]) {
    for row in character {
        *row = row.rotate_left(1);
    }
}

/// Moves the dots of a character down by one row; the last row comes to the top. Rain or a
/// waterfall, with the character above itself on the screen. The same for multicolour
/// characters. It uses [`mem::rotate_right`](c64_mem::rotate_right) on the 8 bytes. How to show
/// the result: [`rotate_right`].
///
/// ```ignore
/// let mut rain = shape::character(["..#.....", "..#.....", "........", "......#.", "......#.", "........", "#.......", "#......."]);
/// shape::rotate_down(&mut rain);
/// vic::wait_frames(1);
/// mem::ram_copy_in(0x3000 + 8, &rain); // character 1 of a set of your own at $3000
/// ```
pub fn rotate_down(character: &mut [u8; 8]) {
    c64_mem::rotate_right(character);
}

/// Moves the dots of a character up by one row; the first row comes to the bottom. Smoke or
/// bubbles that rise. The same for multicolour characters. It uses
/// [`mem::rotate_left`](c64_mem::rotate_left) on the 8 bytes. How to show the result:
/// [`rotate_right`].
///
/// ```ignore
/// let mut smoke = shape::character(["..##....", "...##...", "....##..", "...##...", "..##....", ".##.....", "..##....", "...##..."]);
/// shape::rotate_up(&mut smoke);
/// vic::wait_frames(1);
/// mem::ram_copy_in(0x3000 + 8, &smoke); // character 1 of a set of your own at $3000
/// ```
pub fn rotate_up(character: &mut [u8; 8]) {
    c64_mem::rotate_left(character);
}
