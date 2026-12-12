//! Where the VIC reads its screen, characters, bitmap and sprites: absolute
//! addresses instead of bank numbers and offsets, checked at compile time.

use c64_sys::vic::{self, Bank, MemoryPointers, Sprite};

use crate::{Area, Config, c64_mem_copy, with};

/// What the VIC sees at `addr`. It always sees RAM, also under BASIC, I/O
/// and KERNAL, whatever `$01` says, except for the character ROM at
/// $1000–$1FFF and $9000–$9FFF.
///
/// ```ignore
/// assert_eq!(vic_sees(0x1000), Area::CharRom);
/// assert_eq!(vic_sees(0xD000), Area::Ram);
/// ```
pub const fn vic_sees(addr: u16) -> Area {
    if addr & 0x7000 == 0x1000 { Area::CharRom } else { Area::Ram }
}

/// A VIC memory setup: 16 KB bank, screen, and character set or bitmap.
/// Build it in a `const`: an impossible setup is then a compile error.
///
/// ```ignore
/// // Bank 3: screen at $C000, character set at $E000 in the RAM under the KERNAL.
/// const GAME: VideoLayout = VideoLayout::text(0xC000, 0xE000);
/// GAME.apply();
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VideoLayout {
    screen: u16,
    chars: u16,
}

const fn same_bank(a: u16, b: u16) -> bool {
    a >> 14 == b >> 14
}

const fn check_screen(screen: u16) {
    assert!(screen & 0x3FF == 0, "the screen must start at a multiple of $400");
    assert!(matches!(vic_sees(screen), Area::Ram), "the VIC sees character ROM there, not a screen");
}

impl VideoLayout {
    /// The layout a c64-rs program starts with: screen $0400, lower/upper
    /// case character ROM ($1800).
    pub const START: VideoLayout = VideoLayout::text(0x0400, 0x1800);

    /// Text mode: screen (multiple of $400) and character set (multiple of
    /// $800) in the same 16 KB bank. $1000/$1800 and $9000/$9800 are the
    /// character ROM's two sets.
    ///
    /// ```ignore
    /// const L: VideoLayout = VideoLayout::text(0x0400, 0x3000);
    /// ```
    pub const fn text(screen: u16, chars: u16) -> VideoLayout {
        check_screen(screen);
        assert!(chars & 0x7FF == 0, "the character set must start at a multiple of $800");
        assert!(same_bank(screen, chars), "screen and character set must be in the same 16 KB bank");
        VideoLayout { screen, chars }
    }

    /// Bitmap mode: screen (the colours, multiple of $400) and bitmap
    /// (multiple of $2000, 8000 bytes) in the same bank. Doesn't switch the
    /// mode on (`Control1::BITMAP`).
    ///
    /// ```ignore
    /// const PICTURE: VideoLayout = VideoLayout::bitmap(0xCC00, 0xE000);
    /// ```
    pub const fn bitmap(screen: u16, bitmap: u16) -> VideoLayout {
        check_screen(screen);
        assert!(bitmap & 0x1FFF == 0, "the bitmap must start at a multiple of $2000");
        assert!(same_bank(screen, bitmap), "screen and bitmap must be in the same 16 KB bank");
        assert!(matches!(vic_sees(bitmap + 0x1000), Area::Ram), "the VIC sees character ROM in this bitmap");
        assert!(screen < bitmap || screen - bitmap >= 0x2000, "the screen is inside the bitmap");
        VideoLayout { screen, chars: bitmap }
    }

    /// The layout the VIC uses now.
    ///
    /// ```ignore
    /// assert_eq!(VideoLayout::current(), VideoLayout::START);
    /// ```
    pub fn current() -> VideoLayout {
        let base = vic::bank().base();
        let p = vic::MEMORY.read();
        VideoLayout { screen: base + p.screen(), chars: base + p.chars() }
    }

    /// Switches the VIC to this layout: $D018, then the bank a few cycles
    /// later. Do it outside the visible area to avoid a flicker. The KERNAL
    /// goes on printing to its own screen page ($0288).
    ///
    /// ```ignore
    /// GAME.apply();
    /// ```
    pub fn apply(self) {
        vic::MEMORY.write(self.pointers());
        vic::set_bank(self.bank());
    }

    /// The VIC bank.
    ///
    /// ```ignore
    /// assert_eq!(GAME.bank(), Bank::B3);
    /// ```
    pub const fn bank(self) -> Bank {
        match self.screen >> 14 {
            0 => Bank::B0,
            1 => Bank::B1,
            2 => Bank::B2,
            _ => Bank::B3,
        }
    }

    /// The $D018 value.
    ///
    /// ```ignore
    /// assert_eq!(GAME.pointers().screen(), 0); // offset in the bank
    /// ```
    pub const fn pointers(self) -> MemoryPointers {
        MemoryPointers::new(self.screen & 0x3FFF, self.chars & 0x3FFF)
    }

    /// The screen's address.
    ///
    /// ```ignore
    /// assert_eq!(GAME.screen(), 0xC000);
    /// ```
    pub const fn screen(self) -> u16 {
        self.screen
    }

    /// The character set's (or bitmap's) address.
    ///
    /// ```ignore
    /// assert_eq!(GAME.chars(), 0xE000);
    /// ```
    pub const fn chars(self) -> u16 {
        self.chars
    }

    /// The sprite pointer value for sprite data at `data`: a multiple of 64
    /// in this layout's bank, not under the character ROM. Panics otherwise
    /// (at compile time in a `const`).
    ///
    /// ```ignore
    /// const SHIP: u8 = GAME.sprite_pointer(0xC400);
    /// ```
    pub const fn sprite_pointer(self, data: u16) -> u8 {
        assert!(data & 63 == 0, "sprite data must start at a multiple of 64");
        assert!(same_bank(data, self.screen), "sprite data must be in the layout's 16 KB bank");
        assert!(matches!(vic_sees(data), Area::Ram), "the VIC sees character ROM there, not sprite data");
        ((data & 0x3FFF) >> 6) as u8
    }

    /// Points sprite `s` at its 63 bytes at `data` (the pointers are the last
    /// 8 bytes of the screen's 1 KB).
    ///
    /// ```ignore
    /// GAME.set_sprite_data(Sprite::S0, 0xC400);
    /// ```
    pub fn set_sprite_data(self, s: Sprite, data: u16) {
        let p = self.sprite_pointer(data);
        crate::ram_write(self.screen + 0x3F8 + s as u16, p);
    }
}

/// One of the two character sets in the character ROM.
#[repr(u16)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharSet {
    /// Upper case and graphics.
    UpperGraphics = 0xD000,
    /// Lower and upper case (the one a c64-rs program starts with).
    LowerUpper = 0xD800,
}

/// Copies a character set (2048 bytes) from the ROM to RAM at `dst`, to
/// change single characters. `dst` can be anywhere up to $F800, also under
/// I/O and KERNAL (a set at $F800 covers the vectors at $FFFA). Blocks IRQs
/// for about two PAL frames.
///
/// ```ignore
/// c64_mem::copy_char_rom(CharSet::LowerUpper, GAME.chars());
/// ```
pub fn copy_char_rom(set: CharSet, dst: u16) {
    assert!(dst <= 0xF800, "copy_char_rom past $FFFF");
    // Config::Char, not CharKernal: an NMI then goes to a handler that
    // switches I/O in. Writes reach the RAM under the ROMs.
    // SAFETY: reads the ROM; the caller chose the destination.
    with(Config::Char, || unsafe { c64_mem_copy(dst as *mut u8, set as u16 as *const u8, 2048) });
}
