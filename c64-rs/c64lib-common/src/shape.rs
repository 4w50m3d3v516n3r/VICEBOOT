//! Draw characters and other shapes as text in your program.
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
    let row = row.as_bytes();
    assert!(row.len() == 8, "shape: a row of normal dots needs 8 characters");
    let (mut byte, mut i) = (0, 0);
    while i < 8 {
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
    let row = row.as_bytes();
    assert!(row.len() == 4, "shape: a row of multicolour dots needs 4 characters");
    let (mut byte, mut i) = (0, 0);
    while i < 4 {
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
