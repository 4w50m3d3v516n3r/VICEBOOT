use c64_mem::{self as mem, CharSet, VideoLayout};
use c64_sys::screen_codes;
use c64_sys::vic::{self, Control1};

use crate::sprites;

/// Where [`Characters`] and [`Shapes`](crate::Shapes) put the text: the screen at $C000, the characters under the
/// chips at $D800.
///
/// The shapes of sprites lie between them, from $D000 on. Your program loses only the 1,000 bytes of the screen.
///
/// All of it is in the VIC's bank 3 ($C000 to $FFFF), which the graphics chip sees together. The characters lie
/// under the chips, where the processor doesn't see them but the VIC does: 2 KB that a program can rarely use
/// otherwise.
///
/// ```ignore
/// let characters = Characters::start();
/// assert_eq!(VideoLayout::current(), gfx::TEXT_PLACE);
/// ```
pub const TEXT_PLACE: VideoLayout = VideoLayout::text(0xC000, 0xD800);

/// Characters with shapes of your own: a heart, a wall, a new alphabet.
///
/// A character on the C64 is a picture of 8 x 8 dots, 8 bytes, one for each row; a bit that is 1 is a dot in
/// the character's colour. The screen holds only the number of each character, its screen code, and the VIC
/// looks up its shape in a set of 256. [`start`](Self::start) copies the C64's own set into memory, at
/// [`TEXT_PLACE`], where your program can change it.
///
/// ```ignore
/// static HEART: [u8; 8] = shape::character([
///     ".##..##.",
///     "########",
///     "########",
///     "########",
///     ".######.",
///     "..####..",
///     "...##...",
///     "........",
/// ]);
/// let mut characters = Characters::start();
/// characters.set('#', &HEART);
/// println!("I # my C64");
/// ```
///
/// All signs of this kind on the screen change at once, also those that are there already. So a whole sea moves
/// when you change one character.
///
/// For several colours in a character see `shape::multicolor_character` and
/// [`vic::Mode::MulticolorText`](c64_sys::vic::Mode::MulticolorText).
pub struct Characters(());

impl Characters {
    /// Gets the characters ready to be changed. At first they look as always, and the text on the screen stays.
    ///
    /// The first time it moves the text to [`TEXT_PLACE`]: it copies the 2 KB of the character ROM and the 1,000
    /// characters of the screen there, and shows them when the raster beam is below the screen. A second call
    /// copies the character ROM again: all characters look as always again. Interrupts wait for about two
    /// pictures while the ROM is copied (see [`mem::copy_char_rom`](c64_mem::copy_char_rom)).
    ///
    /// Panics if there is a picture on the screen (call [`show_text`](crate::show_text) before), if the program is so
    /// big that it reaches $C000, if [`mem::claim`](c64_mem::claim) has given the memory at $C000 away or a
    /// `SidTune` lies there, or if there are more than 32 [`Shapes`](crate::Shapes) in memory.
    ///
    /// ```ignore
    /// let mut characters = Characters::start();
    /// characters.set('O', &[0x3C, 0x42, 0xA5, 0x81, 0xA5, 0x99, 0x42, 0x3C]); // each O smiles
    /// println!("HELLO WORLD");
    /// ```
    pub fn start() -> Characters {
        if !place_text() {
            mem::copy_char_rom(CharSet::LowerUpper, TEXT_PLACE.chars());
        }
        Characters(())
    }

    /// A whole set from a file, as editors for characters make it: 8 bytes for each, up to 256 characters.
    /// Two bytes more at the beginning, the load address, don't matter. If there are fewer, the others
    /// look as always.
    ///
    /// The first one in the file is `@`, then come the small letters: the order of the C64's screen codes
    /// (`screen::codes` gives you the number of each character).
    ///
    /// Panics if the length can't be right, and like [`start`](Self::start).
    ///
    /// ```ignore
    /// // Yours comes from include_bytes!("fantasy.64c").
    /// static FILE: [u8; 2 + 8 * 2] = [0x00, 0x38, 0, 60, 102, 110, 110, 96, 98, 60, 0, 0, 60, 6, 62, 102, 62, 0];
    /// let characters = Characters::from_file(&FILE);
    /// println!("aaa");
    /// ```
    pub fn from_file(file: &[u8]) -> Characters {
        let shapes = if file.len() % 8 == 2 { file.get(2..).unwrap_or(&[]) } else { file };
        assert!(
            shapes.len() % 8 == 0 && !shapes.is_empty() && shapes.len() <= 2048,
            "Characters::from_file: this is no character set. It has 8 bytes for each character, 2048 for all of them, and perhaps 2 more at the beginning"
        );
        let mut characters = Characters::start();
        characters.set_codes(0, shapes);
        characters
    }

    /// Gives a character another shape: 8 rows, one byte for each, the top row first; the highest bit is the left
    /// dot. `shape::character` makes them from a picture in your source code.
    ///
    /// `c` is the character as you write it in `println!`, and it changes everywhere on the screen at once. For
    /// codes that no letter stands for, take [`set_codes`](Self::set_codes).
    ///
    /// Panics if `c` isn't a letter, a digit or a sign that the C64 has.
    ///
    /// ```ignore
    /// let mut characters = Characters::start();
    /// characters.set('*', &[0, 0x24, 0x18, 0x7E, 0x18, 0x24, 0, 0]);
    /// ```
    pub fn set(&mut self, c: char, shape: &[u8; 8]) {
        mem::ram_copy_in(address(c), shape);
    }

    /// The shape a character has now: to change a part of it, or for an animation. 8 bytes, as for
    /// [`set`](Self::set).
    ///
    /// Panics if `c` isn't a letter, a digit or a sign that the C64 has.
    ///
    /// ```ignore
    /// // A sea: this character runs to the right, wherever it is on the screen.
    /// let mut characters = Characters::start();
    /// characters.set('^', &[0, 0, 0x30, 0x78, 0xFF, 0xFF, 0xFF, 0xFF]);
    /// loop {
    ///     vic::wait_frames(4);
    ///     let mut wave = characters.get('^');
    ///     shape::rotate_right(&mut wave);
    ///     characters.set('^', &wave);
    /// }
    /// ```
    pub fn get(&self, c: char) -> [u8; 8] {
        let mut shape = [0; 8];
        mem::ram_copy_out(address(c), &mut shape);
        shape
    }

    /// Gives several characters new shapes at once, from the screen code `first` on: 8 bytes for each. For the parts of
    /// larger pictures, like those of `shape::tile`; the codes from 128 on are good for them, where the
    /// letters are only there a second time, light on dark.
    ///
    /// Screen codes are the numbers the screen holds: 0 is `@`, 1 to 26 the small letters, 32 the space
    /// (`screen::codes` gives the code of a character).
    ///
    /// Panics if the number of bytes isn't a multiple of 8, or after code 255.
    ///
    /// ```ignore
    /// static BOX: [u8; 32] = shape::tile([
    ///     "################", "#..............#", "#.#..........#.#", "#..#........#..#",
    ///     "#...#......#...#", "#....#....#....#", "#.....#..#.....#", "#......##......#",
    ///     "#......##......#", "#.....#..#.....#", "#....#....#....#", "#...#......#...#",
    ///     "#..#........#..#", "#.#..........#.#", "#..............#", "################",
    /// ]);
    /// let mut characters = Characters::start();
    /// characters.set_codes(128, &BOX);
    /// screen::draw_block(10, 10, 2, &[128, 129, 130, 131], |_| Color::Brown);
    /// ```
    pub fn set_codes(&mut self, first: u8, shapes: &[u8]) {
        assert!(shapes.len() % 8 == 0, "Characters::set_codes: each character needs 8 bytes");
        assert!(first as usize * 8 + shapes.len() <= 2048, "Characters::set_codes: these are too many. The last character has the code 255");
        mem::ram_copy_in(TEXT_PLACE.chars() + 8 * first as u16, shapes);
    }
}

fn address(c: char) -> u16 {
    let code = if c.is_ascii() { screen_codes::ascii(c as u8, false) } else { screen_codes::special(c.encode_utf8(&mut [0; 4]).as_bytes()) };
    // Both give a question mark for everything they don't know.
    assert!(code != b'?' || c == '?', "Characters: the C64 doesn't have this character. Take a letter, a digit or a sign like # or *");
    TEXT_PLACE.chars() + 8 * code as u16
}

/// Moves the text to [`TEXT_PLACE`] and lets it look as before. Nothing happens if it is there already: then it
/// gives `false`.
pub(crate) fn place_text() -> bool {
    let now = VideoLayout::current();
    if now == TEXT_PLACE {
        return false;
    }
    assert!(!vic::CONTROL1.read().contains(Control1::BITMAP), "Characters: there is a picture on the screen. Call gfx::show_text() before");
    assert!(sprites::used() <= 32, "Characters: there are so many sprite shapes in memory that they lie where the characters belong. Up to 32 are possible with them, see Shapes");
    assert!(!mem::is_claimed(TEXT_PLACE.screen(), 1000), "Characters: mem::claim has given the memory at $C000 away already, or a SidTune lies there. Claim less, or let the music program write the tune for $A000");
    mem::copy_char_rom(CharSet::LowerUpper, TEXT_PLACE.chars());
    let mut line = [0; 40];
    for at in (0..1000).step_by(40) {
        mem::ram_copy_out(now.screen() + at, &mut line);
        mem::ram_copy_in(TEXT_PLACE.screen() + at, &line);
    }
    vic::wait_line(vic::LAST_LINE + 1);
    TEXT_PLACE.apply();
    true
}
