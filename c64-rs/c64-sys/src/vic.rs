//! VIC-II (MOS 6569 PAL / 6567 NTSC) at `$D000`–`$D02E`.
//!
//! Register names follow *Mapping the Commodore 64* (c64ref `c64io`) and
//! Christian Bauer's VIC-II article. Unused bits read as 1; the value
//! types here ignore them on reading.

use bitflags::bitflags;

use crate::reg::{Index, RO, RW, RWArray, Value};

/// The 16 C64 colours.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    Black = 0,
    White = 1,
    Red = 2,
    Cyan = 3,
    Purple = 4,
    Green = 5,
    Blue = 6,
    Yellow = 7,
    Orange = 8,
    Brown = 9,
    LightRed = 10,
    DarkGray = 11,
    Gray = 12,
    LightGreen = 13,
    LightBlue = 14,
    LightGray = 15,
}

impl Color {
    /// All colours, in order of their number.
    pub const ALL: [Color; 16] = [
        Color::Black,
        Color::White,
        Color::Red,
        Color::Cyan,
        Color::Purple,
        Color::Green,
        Color::Blue,
        Color::Yellow,
        Color::Orange,
        Color::Brown,
        Color::LightRed,
        Color::DarkGray,
        Color::Gray,
        Color::LightGreen,
        Color::LightBlue,
        Color::LightGray,
    ];

    /// The colour with number `n & 15` (colour registers and colour RAM
    /// only keep 4 bits).
    ///
    /// ```ignore
    /// assert_eq!(Color::from_nibble(0xF2), Color::Red);
    /// ```
    #[inline(always)]
    pub const fn from_nibble(n: u8) -> Color {
        // SAFETY: repr(u8) with all 16 values 0..=15 defined.
        unsafe { core::mem::transmute(n & 0x0F) }
    }
}

impl Value for Color {
    #[inline(always)]
    fn to_byte(self) -> u8 {
        self as u8
    }
    #[inline(always)]
    fn from_byte(b: u8) -> Self {
        Color::from_nibble(b)
    }
}

/// One of the 8 sprites.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sprite {
    S0 = 0,
    S1 = 1,
    S2 = 2,
    S3 = 3,
    S4 = 4,
    S5 = 5,
    S6 = 6,
    S7 = 7,
}

impl Sprite {
    /// All sprites, 0 to 7.
    pub const ALL: [Sprite; 8] = [Sprite::S0, Sprite::S1, Sprite::S2, Sprite::S3, Sprite::S4, Sprite::S5, Sprite::S6, Sprite::S7];

    /// Sprite `n & 7`.
    ///
    /// ```ignore
    /// assert_eq!(Sprite::new(3), Sprite::S3);
    /// ```
    #[inline(always)]
    pub const fn new(n: u8) -> Sprite {
        // SAFETY: repr(u8) with all 8 values 0..=7 defined.
        unsafe { core::mem::transmute(n & 7) }
    }

    /// This sprite's bit in the sprite registers ($D010, $D015, ...).
    ///
    /// ```ignore
    /// SPRITE_ENABLE.write(Sprite::S0.bit() | Sprite::S1.bit());
    /// ```
    #[inline(always)]
    pub const fn bit(self) -> Sprites {
        Sprites::from_bits_retain(1 << self as u8)
    }
}

impl Index for Sprite {
    #[inline(always)]
    fn index(self) -> u8 {
        self as u8
    }
}

bitflags! {
    /// One bit per sprite ($D010, $D015, $D017, $D01B–$D01F).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Sprites: u8 {
        const S0 = 1 << 0;
        const S1 = 1 << 1;
        const S2 = 1 << 2;
        const S3 = 1 << 3;
        const S4 = 1 << 4;
        const S5 = 1 << 5;
        const S6 = 1 << 6;
        const S7 = 1 << 7;
    }

    /// Control register 1, $D011.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Control1: u8 {
        /// Vertical fine scroll, 0–7 (see [`set_scroll_y`]).
        const YSCROLL = 0b0000_0111;
        /// 25 text rows (clear: 24).
        const ROWS25 = 1 << 3;
        /// Display on (clear: the whole screen shows the border colour).
        const DISPLAY_ON = 1 << 4;
        /// Bitmap mode.
        const BITMAP = 1 << 5;
        /// Extended background colour mode.
        const EXTENDED_COLOR = 1 << 6;
        /// Bit 8 of the raster line (read) / raster compare (write).
        const RASTER8 = 1 << 7;
    }

    /// Control register 2, $D016 (bits 6–7 unused).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Control2: u8 {
        /// Horizontal fine scroll, 0–7 (see [`set_scroll_x`]).
        const XSCROLL = 0b0000_0111;
        /// 40 columns (clear: 38).
        const COLS40 = 1 << 3;
        /// Multicolour mode (text or bitmap).
        const MULTICOLOR = 1 << 4;
        /// No function on the 6569/6567 ("RES" on the 6566).
        const RES = 1 << 5;
    }

    /// Interrupt latch $D019 and enable $D01A.
    #[repr(transparent)]
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Interrupts: u8 {
        /// The raster line reached the compare value.
        const RASTER = 1 << 0;
        /// A sprite touched foreground graphics.
        const SPRITE_BACKGROUND = 1 << 1;
        /// Two sprites touched.
        const SPRITE_SPRITE = 1 << 2;
        /// Light pen triggered.
        const LIGHTPEN = 1 << 3;
        /// $D019 only, read: an enabled source fired (the IRQ line is low).
        const IRQ = 1 << 7;
    }
}
crate::flags_value!(Sprites, Control1, Control2, Interrupts);

/// $D018: where the VIC reads screen and character set (or bitmap),
/// as offsets inside the current 16 KB bank (see [`set_bank`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemoryPointers(u8);

impl MemoryPointers {
    /// Screen at `screen` (multiple of $400), characters at `chars`
    /// (multiple of $800; in bitmap mode: bitmap at $0000 or $2000).
    /// Lower bits are ignored.
    ///
    /// ```ignore
    /// MEMORY.write(MemoryPointers::new(0x0400, 0x1000)); // upper case/graphics ($15)
    /// ```
    #[inline(always)]
    pub const fn new(screen: u16, chars: u16) -> Self {
        MemoryPointers((((screen >> 10) as u8 & 0x0F) << 4) | (((chars >> 11) as u8 & 0x07) << 1))
    }

    /// The screen's offset in the bank.
    ///
    /// ```ignore
    /// assert_eq!(MEMORY.read().screen(), 0x0400);
    /// ```
    #[inline(always)]
    pub const fn screen(self) -> u16 {
        ((self.0 >> 4) as u16) << 10
    }

    /// The character set's (or bitmap's) offset in the bank.
    ///
    /// ```ignore
    /// assert_eq!(MEMORY.read().chars(), 0x1800); // lower/upper case
    /// ```
    #[inline(always)]
    pub const fn chars(self) -> u16 {
        (((self.0 >> 1) & 7) as u16) << 11
    }
}

impl Value for MemoryPointers {
    #[inline(always)]
    fn to_byte(self) -> u8 {
        self.0
    }
    #[inline(always)]
    fn from_byte(b: u8) -> Self {
        MemoryPointers(b & 0xFE)
    }
}

// SAFETY (all registers below): VIC-II registers at their documented
// addresses; reading and writing them never touches program memory.

/// Sprite X positions, low 8 bits ($D000, $D002, ...). Bit 8 is in
/// [`SPRITE_X_MSB`]; [`set_sprite_x`] handles both.
pub const SPRITE_X: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD000, 2) };
/// Sprite Y positions ($D001, $D003, ...).
pub const SPRITE_Y: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD001, 2) };
/// Bit 8 of each sprite's X position.
pub const SPRITE_X_MSB: RW<Sprites> = unsafe { RW::at(0xD010) };
/// Control register 1.
pub const CONTROL1: RW<Control1> = unsafe { RW::at(0xD011) };
/// Raster line, low 8 bits (read); raster compare, low 8 bits (write).
/// [`raster_line`] and [`set_raster_compare`] handle bit 8.
pub const RASTER: RW<u8> = unsafe { RW::at(0xD012) };
/// Light pen X position / 2, latched once per frame.
pub const LIGHTPEN_X: RO<u8> = unsafe { RO::at(0xD013) };
/// Light pen Y position (raster line, low 8 bits), latched once per frame.
pub const LIGHTPEN_Y: RO<u8> = unsafe { RO::at(0xD014) };
/// Sprites switched on.
pub const SPRITE_ENABLE: RW<Sprites> = unsafe { RW::at(0xD015) };
/// Control register 2.
pub const CONTROL2: RW<Control2> = unsafe { RW::at(0xD016) };
/// Sprites doubled in height.
pub const SPRITE_EXPAND_Y: RW<Sprites> = unsafe { RW::at(0xD017) };
/// Screen and character memory.
pub const MEMORY: RW<MemoryPointers> = unsafe { RW::at(0xD018) };
/// Interrupt latch: read which sources fired; write 1 bits to acknowledge
/// them (see [`acknowledge`]).
pub const IRQ_STATUS: RW<Interrupts> = unsafe { RW::at(0xD019) };
/// Interrupt sources that pull the IRQ line.
pub const IRQ_ENABLE: RW<Interrupts> = unsafe { RW::at(0xD01A) };
/// Sprites drawn behind foreground graphics.
pub const SPRITE_PRIORITY: RW<Sprites> = unsafe { RW::at(0xD01B) };
/// Sprites in multicolour mode.
pub const SPRITE_MULTICOLOR: RW<Sprites> = unsafe { RW::at(0xD01C) };
/// Sprites doubled in width.
pub const SPRITE_EXPAND_X: RW<Sprites> = unsafe { RW::at(0xD01D) };
/// Sprites that touched another sprite. **Reading clears it.**
pub const SPRITE_SPRITE_COLLISION: RO<Sprites> = unsafe { RO::at(0xD01E) };
/// Sprites that touched foreground graphics. **Reading clears it.**
pub const SPRITE_BACKGROUND_COLLISION: RO<Sprites> = unsafe { RO::at(0xD01F) };
/// Border colour.
pub const BORDER: RW<Color> = unsafe { RW::at(0xD020) };
/// Background colour 0 (the screen colour).
pub const BACKGROUND0: RW<Color> = unsafe { RW::at(0xD021) };
/// Background colour 1 (multicolour / extended colour modes).
pub const BACKGROUND1: RW<Color> = unsafe { RW::at(0xD022) };
/// Background colour 2.
pub const BACKGROUND2: RW<Color> = unsafe { RW::at(0xD023) };
/// Background colour 3 (extended colour mode).
pub const BACKGROUND3: RW<Color> = unsafe { RW::at(0xD024) };
/// Sprite multicolour 0 (bit pair 01).
pub const SPRITE_MULTICOLOR0: RW<Color> = unsafe { RW::at(0xD025) };
/// Sprite multicolour 1 (bit pair 11).
pub const SPRITE_MULTICOLOR1: RW<Color> = unsafe { RW::at(0xD026) };
/// Each sprite's own colour ($D027–$D02E).
pub const SPRITE_COLOR: RWArray<Color, Sprite> = unsafe { RWArray::at(0xD027, 1) };

/// The current raster line, 0–311 (PAL) / 0–262 (NTSC), all 9 bits.
/// Reads $D011 before and after $D012, so a line change between the reads
/// can't give a wrong bit 8.
///
/// ```ignore
/// let line = c64_sys::vic::raster_line();
/// ```
#[inline]
pub fn raster_line() -> u16 {
    loop {
        let hi = CONTROL1.read().bits() & 0x80;
        let lo = RASTER.read();
        if CONTROL1.read().bits() & 0x80 == hi {
            return ((hi as u16) << 1) | lo as u16;
        }
    }
}

/// Sets the raster compare line (all 9 bits) for the RASTER interrupt.
/// Keeps the other bits of $D011.
///
/// ```ignore
/// c64_sys::vic::set_raster_compare(300); // in the lower border (PAL)
/// ```
#[inline]
pub fn set_raster_compare(line: u16) {
    CONTROL1.modify(|c| if line & 0x100 != 0 { c | Control1::RASTER8 } else { c - Control1::RASTER8 });
    RASTER.write(line as u8);
}

/// Waits until the raster beam reaches `line`, or has passed it (when an
/// interrupt ran while it was there); returns the line it saw. `line`
/// beyond the last line never comes: use a valid one.
///
/// Compiled Rust polls about every 100 cycles, so it returns on `line` or
/// up to 2 lines later, and returns about 100 cycles after it saw the line
/// (measured in `sys_vic`). For line-exact timing use
/// `c64-irq` (hand-written 6502).
///
/// ```ignore
/// c64_sys::vic::wait_line(0); // once per frame
/// ```
#[inline(never)]
pub fn wait_line(line: u16) -> u16 {
    let mut prev = raster_line();
    loop {
        let l = raster_line();
        let wrapped = l < prev;
        if (prev < line && l >= line) || (wrapped && (l >= line || prev < line)) {
            return l;
        }
        prev = l;
    }
}

/// Acknowledges VIC interrupts (writes their bits to $D019).
///
/// ```ignore
/// c64_sys::vic::acknowledge(Interrupts::RASTER);
/// ```
#[inline(always)]
pub fn acknowledge(which: Interrupts) {
    IRQ_STATUS.write(which);
}

/// A sprite's X position, all 9 bits.
///
/// ```ignore
/// let x = c64_sys::vic::sprite_x(Sprite::S0);
/// ```
#[inline]
pub fn sprite_x(s: Sprite) -> u16 {
    let msb = if SPRITE_X_MSB.read().contains(s.bit()) { 0x100 } else { 0 };
    msb | SPRITE_X.get(s).read() as u16
}

/// Sets a sprite's X position (0–511; visible 24–343).
///
/// ```ignore
/// c64_sys::vic::set_sprite_x(Sprite::S0, 300);
/// ```
#[inline]
pub fn set_sprite_x(s: Sprite, x: u16) {
    SPRITE_X.get(s).write(x as u8);
    SPRITE_X_MSB.modify(|m| if x & 0x100 != 0 { m | s.bit() } else { m - s.bit() });
}

/// Sets a sprite's position (X all 9 bits; Y visible 50–249).
///
/// ```ignore
/// c64_sys::vic::set_sprite_pos(Sprite::S0, 24, 50); // top-left corner
/// ```
#[inline]
pub fn set_sprite_pos(s: Sprite, x: u16, y: u8) {
    set_sprite_x(s, x);
    SPRITE_Y.get(s).write(y);
}

/// Sets the vertical fine scroll (0–7) and keeps the other bits of $D011.
/// Leaves bit 7 clear: a write to $D011 also sets bit 8 of the raster
/// compare, so call [`set_raster_compare`] afterwards if it matters.
///
/// ```ignore
/// c64_sys::vic::set_scroll_y(3); // the start-up value
/// ```
#[inline]
pub fn set_scroll_y(n: u8) {
    CONTROL1.modify(|c| Control1::from_bits_retain((c.bits() & 0x78) | (n & 7)));
}

/// Sets the horizontal fine scroll (0–7) and keeps the other bits of $D016.
///
/// ```ignore
/// c64_sys::vic::set_scroll_x(0);
/// ```
#[inline]
pub fn set_scroll_x(n: u8) {
    CONTROL2.modify(|c| Control2::from_bits_retain((c.bits() & 0xF8) | (n & 7)));
}

/// One of the four 16 KB banks the VIC can see.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bank {
    /// $0000–$3FFF (the start-up bank; character ROM at $1000–$1FFF).
    B0 = 0,
    /// $4000–$7FFF (no character ROM).
    B1 = 1,
    /// $8000–$BFFF (character ROM at $9000–$9FFF).
    B2 = 2,
    /// $C000–$FFFF (no character ROM).
    B3 = 3,
}

impl Bank {
    /// The bank's first address.
    ///
    /// ```ignore
    /// assert_eq!(Bank::B3.base(), 0xC000);
    /// ```
    #[inline(always)]
    pub const fn base(self) -> u16 {
        (self as u16) << 14
    }
}

/// The VIC's current bank (CIA 2 port A bits 0–1, inverted).
///
/// ```ignore
/// assert_eq!(c64_sys::vic::bank(), Bank::B0);
/// ```
#[inline]
pub fn bank() -> Bank {
    // SAFETY: repr(u8) with all 4 values 0..=3 defined.
    unsafe { core::mem::transmute(!crate::cia::CIA2.pra().read() & 3) }
}

/// Switches the VIC to `bank`: CIA 2 port A bits 0–1 become outputs with
/// the bank number inverted; the other bits (serial bus, userport PA2)
/// are kept.
///
/// ```ignore
/// c64_sys::vic::set_bank(Bank::B3);
/// ```
#[inline]
pub fn set_bank(bank: Bank) {
    let cia = crate::cia::CIA2;
    cia.ddra().modify(|d| d | 3);
    cia.pra().modify(|a| (a & !3) | (!(bank as u8) & 3));
}
