//! Where the VIC reads its screen, characters, bitmap and sprites: absolute
//! addresses instead of bank numbers and offsets, checked at compile time.

use c64_sys::vic::{self, Bank, MemoryPointers, Sprite};

use crate::{Area, Config, c64_mem_copy, with};

/// What the VIC sees at `addr`: always RAM, also where the processor sees BASIC, the
/// chips or the KERNAL; only at $1000–$1FFF and $9000–$9FFF it sees the built-in
/// character shapes.
///
/// The VIC has its own view of the memory, wired into the C64: the configuration of `$01`
/// ([`Config`]) doesn't change it. So a screen or a sprite can lie under the KERNAL, but
/// not at $1000–$1FFF or $9000–$9FFF. A `const fn`: [`VideoLayout`] checks its addresses
/// with it when the program is built.
///
/// ```ignore
/// assert_eq!(mem::vic_sees(0x1000), mem::Area::CharRom);
/// assert_eq!(mem::vic_sees(0xD000), mem::Area::Ram);
/// ```
pub const fn vic_sees(addr: u16) -> Area {
    if addr & 0x7000 == 0x1000 { Area::CharRom } else { Area::Ram }
}

/// Where the VIC finds the screen, the characters (or the bitmap) and the sprites.
///
/// The **screen memory** has a byte for each of the 1,000 characters on the screen; the
/// **character set** has the dots of each character, 8 bytes per character; a **bitmap**
/// has 8,000 bytes of dots instead. Make a layout with [`text`](VideoLayout::text) or
/// [`bitmap`](VideoLayout::bitmap), switch to it with [`apply`](VideoLayout::apply).
///
/// A program starts with [`VideoLayout::START`]: screen at $0400, the built-in
/// characters. You need another one for characters of your own, for a bitmap picture,
/// or for more than three sprite shapes.
///
/// The VIC's rules: everything inside one of four **banks** of 16 KB ($0000, $4000,
/// $8000, $C000), the screen at a multiple of $400, characters at a multiple of $800,
/// a bitmap at a multiple of $2000, sprites at a multiple of 64. Write the layout as a
/// `const`, and the compiler checks them.
///
/// ```ignore
/// // For a game without the KERNAL: everything in the 8 KB at $E000.
/// const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);
/// GAME.apply();
/// ```
///
/// **Which addresses are free?** Your program begins at $0801 and grows upwards,
/// through the first banks. Two places are always good: the 8 KB at $E000, after
/// `mem::prepare!(mem::Config::Io)`, and, for three sprites, the tape buffer at $0340,
/// $0380 and $03C0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VideoLayout {
    screen: u16,
    chars: u16,
}

const fn same_bank(a: u16, b: u16) -> bool {
    a >> 14 == b >> 14
}

const fn check_screen(screen: u16) {
    assert!(screen & 0x3FF == 0, "VideoLayout: the screen must start at a multiple of $400, like $0400, $C000 or $E400");
    assert!(matches!(vic_sees(screen), Area::Ram), "VideoLayout: no screen at $1000-$1FFF or $9000-$9FFF, the VIC sees the built-in characters there");
}

impl VideoLayout {
    /// The layout every program starts with: screen at $0400, the built-in characters
    /// with small letters and capitals ($1800).
    ///
    /// ```ignore
    /// VideoLayout::START.apply(); // back to normal
    /// ```
    pub const START: VideoLayout = VideoLayout::text(0x0400, 0x1800);

    /// For text: the screen's address and the character set's. The built-in
    /// characters are at $1000 (capitals and graphics) and $1800 (small letters and
    /// capitals), and again at $9000 and $9800.
    ///
    /// Panics if the VIC's rules don't allow it; in a `const` the program then doesn't
    /// compile. The rules: the screen at a multiple of $400, the characters at a multiple
    /// of $800, both in the same bank of 16 KB, and no screen at $1000–$1FFF or
    /// $9000–$9FFF, where the VIC sees the built-in characters.
    ///
    /// ```ignore
    /// // Capitals and graphics, as at power-on.
    /// const CAPITALS: VideoLayout = VideoLayout::text(0x0400, 0x1000);
    /// ```
    pub const fn text(screen: u16, chars: u16) -> VideoLayout {
        check_screen(screen);
        assert!(chars & 0x7FF == 0, "VideoLayout: the character set must start at a multiple of $800, like $3000, $C800 or $E000");
        assert!(same_bank(screen, chars), "VideoLayout: screen and character set must be in the same bank: both in $0000-$3FFF, $4000-$7FFF, $8000-$BFFF or $C000-$FFFF");
        VideoLayout { screen, chars }
    }

    /// For a picture of single dots: the screen memory, which holds the colours here,
    /// and the bitmap with the dots (8000 bytes).
    ///
    /// Panics if the VIC's rules don't allow it; in a `const` the program then doesn't
    /// compile. The rules: the screen at a multiple of $400, the bitmap at a multiple of
    /// $2000, both in the same bank of 16 KB, the screen not inside the bitmap, no bitmap
    /// at $0000 or $8000 (the VIC sees the built-in characters in its middle), and no
    /// screen at $1000–$1FFF or $9000–$9FFF.
    ///
    /// This doesn't switch the bitmap on; do that yourself:
    ///
    /// ```ignore
    /// const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
    /// PICTURE.apply();
    /// vic::CONTROL1.modify(|c| c | vic::Control1::BITMAP);
    /// ```
    pub const fn bitmap(screen: u16, bitmap: u16) -> VideoLayout {
        check_screen(screen);
        assert!(bitmap & 0x1FFF == 0, "VideoLayout: the bitmap must start at a multiple of $2000, like $2000, $6000 or $E000");
        assert!(same_bank(screen, bitmap), "VideoLayout: screen and bitmap must be in the same bank: both in $0000-$3FFF, $4000-$7FFF, $8000-$BFFF or $C000-$FFFF");
        assert!(matches!(vic_sees(bitmap + 0x1000), Area::Ram), "VideoLayout: no bitmap at $0000 or $8000, the VIC sees the built-in characters in the middle of it");
        assert!(screen < bitmap || screen - bitmap >= 0x2000, "VideoLayout: the screen is inside the bitmap; move one of them");
        VideoLayout { screen, chars: bitmap }
    }

    /// The layout the VIC uses now: read from the VIC's register $D018 and from CIA 2's
    /// port at $DD00, which chooses the bank.
    ///
    /// ```ignore
    /// assert_eq!(VideoLayout::current(), VideoLayout::START);
    /// ```
    pub fn current() -> VideoLayout {
        let base = vic::bank().base();
        let p = vic::MEMORY.read();
        VideoLayout { screen: base + p.screen(), chars: base + p.chars() }
    }

    /// Lets the VIC use this layout from now on. Put the characters there first
    /// ([`copy_char_rom`], [`ram_copy_in`](crate::ram_copy_in)), then call
    /// `screen::clear()`: the new screen memory holds anything.
    ///
    /// `println!` follows to the new screen; BASIC and the KERNAL still print at $0400.
    ///
    /// It writes the VIC's register $D018 ([`pointers`](VideoLayout::pointers)) and the
    /// bank into CIA 2's port at $DD00 ([`bank`](VideoLayout::bank)). The VIC reads from
    /// the new places at once, also in the middle of a picture: call it after
    /// `vic::wait_frames(1)` for a clean change.
    ///
    /// ```ignore
    /// const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);
    /// vic::wait_frames(1); // between two pictures: no flicker
    /// GAME.apply();
    /// ```
    pub fn apply(self) {
        vic::MEMORY.write(self.pointers());
        vic::set_bank(self.bank());
    }

    /// The bank everything is in: the 16 KB of memory the VIC sees, $0000, $4000, $8000 or
    /// $C000.
    ///
    /// ```ignore
    /// assert_eq!(VideoLayout::START.bank(), vic::Bank::B0);
    /// ```
    pub const fn bank(self) -> Bank {
        match self.screen >> 14 {
            0 => Bank::B0,
            1 => Bank::B1,
            2 => Bank::B2,
            _ => Bank::B3,
        }
    }

    /// What belongs into the VIC's register $D018: the screen's and the characters' places,
    /// counted from the start of the [`bank`](VideoLayout::bank).
    ///
    /// ```ignore
    /// assert_eq!(VideoLayout::START.pointers().screen(), 0x0400); // counted from the bank
    /// ```
    pub const fn pointers(self) -> MemoryPointers {
        MemoryPointers::new(self.screen & 0x3FFF, self.chars & 0x3FFF)
    }

    /// The screen's address: 1,000 bytes, one for each character, and behind them, from
    /// `screen + $3F8`, the eight sprite pointers.
    ///
    /// ```ignore
    /// assert_eq!(VideoLayout::START.screen(), 0x0400);
    /// ```
    pub const fn screen(self) -> u16 {
        self.screen
    }

    /// The character set's address (2,048 bytes, 8 for each of 256 characters), or the
    /// bitmap's (8,000 bytes) for a layout of [`bitmap`](VideoLayout::bitmap).
    ///
    /// ```ignore
    /// assert_eq!(VideoLayout::START.chars(), 0x1800);
    /// ```
    pub const fn chars(self) -> u16 {
        self.chars
    }

    /// The number that tells the VIC that a sprite's dots are at address `data`.
    /// [`load_sprite`](VideoLayout::load_sprite) and
    /// [`set_sprite_data`](VideoLayout::set_sprite_data) use it; you need it only for
    /// animation tables.
    ///
    /// The number is `data`'s place in the bank divided by 64. Panics (in a `const`:
    /// doesn't compile) if the VIC's rules don't allow the address: a multiple of 64, in
    /// the screen's bank, not at $1000–$1FFF or $9000–$9FFF.
    ///
    /// ```ignore
    /// const BALL: u8 = VideoLayout::START.sprite_pointer(0x0340);
    /// ```
    pub const fn sprite_pointer(self, data: u16) -> u8 {
        assert!(data & 63 == 0, "VideoLayout: a sprite must start at a multiple of 64, like $0340, $0380 or $E400");
        assert!(same_bank(data, self.screen), "VideoLayout: the sprite must be in the same bank as the screen");
        assert!(matches!(vic_sees(data), Area::Ram), "VideoLayout: no sprites at $1000-$1FFF or $9000-$9FFF, the VIC sees the built-in characters there");
        ((data & 0x3FFF) >> 6) as u8
    }

    /// Puts a sprite's dots into memory at address `data` and shows them in sprite `s`.
    ///
    /// The shape is 21 rows of 3 bytes, 8 dots in a byte: 1 is a dot, 0 is transparent.
    /// Written in binary you can see the picture in the source code.
    ///
    /// Where to? With [`VideoLayout::START`] there are three free places: $0340, $0380
    /// and $03C0 (the tape buffer). Sprites with the same shape can share one, see
    /// [`set_sprite_data`](VideoLayout::set_sprite_data).
    ///
    /// Panics if the VIC's rules don't allow the address
    /// ([`sprite_pointer`](VideoLayout::sprite_pointer)) or the program is there. The 63
    /// bytes are copied with [`ram_copy_in`](crate::ram_copy_in), so they can lie under
    /// the KERNAL or the chips.
    ///
    /// ```ignore
    /// let mut arrow = [0u8; 63];
    /// arrow[0..9].copy_from_slice(&[
    ///     0b00000001, 0b10000000, 0b00000000,
    ///     0b11111111, 0b11000000, 0b00000000,
    ///     0b00000001, 0b10000000, 0b00000000,
    /// ]);
    /// VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &arrow);
    /// ```
    pub fn load_sprite(self, s: Sprite, data: u16, shape: &[u8; 63]) {
        crate::ram_copy_in(data, shape);
        self.set_sprite_data(s, data);
    }

    /// Lets sprite `s` show the dots that are in memory at address `data` already: for
    /// several sprites with the same shape, or to switch between pictures of an
    /// animation.
    ///
    /// It writes the sprite's pointer ([`sprite_pointer`](VideoLayout::sprite_pointer))
    /// into the last bytes of the screen memory, at `screen + $3F8 + s`, where the VIC
    /// looks for it in every line it draws. This layout must be the
    /// one the VIC uses ([`apply`](VideoLayout::apply)), or the pointer lands on another
    /// screen.
    ///
    /// Panics if the VIC's rules don't allow the address, or if the screen lies where the
    /// program is.
    ///
    /// ```ignore
    /// static SHAPE: [u8; 63] = [0xFF; 63];
    /// VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &SHAPE);
    /// VideoLayout::START.set_sprite_data(Sprite::S1, 0x0340); // the same shape
    /// ```
    pub fn set_sprite_data(self, s: Sprite, data: u16) {
        let p = self.sprite_pointer(data);
        crate::ram_write(self.screen + 0x3F8 + s as u16, p);
    }
}

/// The C64's two built-in character sets, for [`copy_char_rom`]. Each value is the address
/// where the processor finds that set in the character ROM ($D000 and $D800, with
/// [`Config::Char`]); the VIC sees the same shapes at $1000 and $1800 (and $9000, $9800).
///
/// ```ignore
/// use c64::mem::CharSet;
/// // Both sets, one after the other, at $3000 and $3800.
/// mem::copy_char_rom(CharSet::UpperGraphics, 0x3000);
/// mem::copy_char_rom(CharSet::LowerUpper, 0x3800);
/// VideoLayout::text(0x0400, 0x3000).apply();
/// ```
#[repr(u16)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharSet {
    /// Capitals and graphics: what you see when you switch a C64 on.
    UpperGraphics = 0xD000,
    /// Small letters and capitals: what a program made with this SDK starts with.
    LowerUpper = 0xD800,
}

/// Copies a built-in character set (2048 bytes) into memory at `dst`, so that you can
/// change single characters. Each has 8 bytes, one per row of dots, and the character
/// with screen code `n` begins at `dst + 8 * n`. The example `own_characters` is a
/// complete program.
///
/// Takes about two pictures (2,048 bytes at 16 cycles each, and what the VIC takes of the
/// processor's time; the test `mem_video` checks it), and interrupts wait
/// meanwhile: it switches the character ROM in for the copy ([`with`]). Writes reach the
/// RAM, also under the KERNAL. Panics if `dst` is above $F800, or if it would write over
/// the program itself, its stack or the first 512 bytes. (A set at $F800 covers the
/// interrupt vectors at $FFFA: not while the KERNAL is out.)
///
/// ```ignore
/// const GAME: VideoLayout = VideoLayout::text(0xE000, 0xE800);
/// mem::copy_char_rom(mem::CharSet::LowerUpper, GAME.chars());
/// ```
pub fn copy_char_rom(set: CharSet, dst: u16) {
    assert!(dst <= 0xF800, "mem::copy_char_rom: a character set has 2048 bytes, so it must start at $F800 or below");
    crate::check_target(dst, 2048);
    // Config::Char, not CharKernal: an NMI then goes to a handler that
    // switches I/O in. Writes reach the RAM under the ROMs.
    // SAFETY: reads the ROM; the caller chose the destination.
    with(Config::Char, || unsafe { c64_mem_copy(dst as *mut u8, set as u16 as *const u8, 2048) });
}
