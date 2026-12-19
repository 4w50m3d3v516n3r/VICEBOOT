//! The VIC-II, the chip that draws the picture: colours, sprites, scrolling,
//! the raster beam.
//!
//! # The picture
//!
//! In the middle is the **screen**: 320 × 200 dots, or 40 × 25 characters. Around
//! it is the **border** in a single colour.
//!
//! ```ignore
//! vic::BORDER.write(Color::Black);
//! vic::BACKGROUND0.write(Color::Blue);
//! ```
//!
//! # Sprites
//!
//! Eight small pictures, 24 × 21 dots each, that the VIC draws over the screen.
//! Moving one means writing its position, nothing has to be erased or redrawn.
//! Four steps show one (the example `bouncing_ball` is a complete program):
//!
//! ```ignore,picture
//! static BALL: [u8; 63] = [0xFF; 63];                             // 1. its dots
//! VideoLayout::START.load_sprite(Sprite::S0, 0x0340, &BALL);      //    ... where the VIC finds them
//! vic::set_sprite_color(Sprite::S0, Color::Yellow);               // 2. its colour
//! vic::set_sprite_pos(Sprite::S0, 160, 120);                      // 3. its place
//! vic::show_sprite(Sprite::S0);                                   // 4. on
//! ```
//!
//! # The raster beam
//!
//! The VIC sends the picture to the television line by line, from top to bottom:
//! 312 **raster lines** on a PAL C64 (Europe), 263 on an NTSC one (America), and
//! then the next picture (**frame**). The first line of the screen is line 51,
//! the last is 250. If you change something while the beam is on it, half the
//! picture is old and half new. [`wait_frames`] avoids that: it waits until the
//! beam is below the screen.
//!
//! ```ignore
//! for x in 24..200 {
//!     vic::wait_frames(1); // 50 times per second (NTSC: 60)
//!     vic::set_sprite_x(Sprite::S0, x);
//! }
//! ```
//!
//! # For experts
//!
//! Chips: MOS 6569 and 8565 (PAL), 6567 and 8562 (NTSC), `$D000`–`$D02E`. The
//! names follow *Mapping the Commodore 64* (c64ref `c64io`) and Christian
//! Bauer's VIC-II article. Unused bits read as 1; a value you read can
//! therefore have more bits set than the ones named here.

use bitflags::bitflags;

use crate::reg::{Index, RO, RW, RWArray, Value};

/// The C64's 16 colours. There are no others, and no brightness to set.
///
/// ```ignore
/// vic::BORDER.write(Color::LightGreen);
/// ```
///
/// They are few, but they go well together:
///
/// ```ignore
/// const FIRE: [Color; 5] = [Color::Red, Color::Orange, Color::Yellow, Color::White, Color::LightRed];
/// const SEA: [Color; 4] = [Color::Blue, Color::LightBlue, Color::Cyan, Color::White];
/// const FOREST: [Color; 3] = [Color::Brown, Color::Green, Color::LightGreen];
/// const METAL: [Color; 5] = [Color::Black, Color::DarkGray, Color::Gray, Color::LightGray, Color::White];
/// const MAGIC: [Color; 2] = [Color::Purple, Color::LightRed];
///
/// // The border glows.
/// for color in FIRE {
///     vic::BORDER.write(color);
///     vic::wait_frames(5);
/// }
/// ```
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    /// Black.
    Black = 0,
    /// White.
    White = 1,
    /// Red.
    Red = 2,
    /// Cyan.
    Cyan = 3,
    /// Purple.
    Purple = 4,
    /// Green.
    Green = 5,
    /// Blue.
    Blue = 6,
    /// Yellow.
    Yellow = 7,
    /// Orange.
    Orange = 8,
    /// Brown.
    Brown = 9,
    /// Light red (pink).
    LightRed = 10,
    /// Dark grey.
    DarkGray = 11,
    /// Medium grey.
    Gray = 12,
    /// Light green.
    LightGreen = 13,
    /// Light blue: the border and text at power-on.
    LightBlue = 14,
    /// Light grey.
    LightGray = 15,
}

impl Color {
    /// All colours, in order of their number.
    ///
    /// ```ignore
    /// for c in Color::ALL {
    ///     vic::BORDER.write(c);
    ///     vic::wait_frames(10);
    /// }
    /// ```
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

    /// The colour with number `n` (0–15). Of higher numbers only the lower
    /// 4 bits count, as in the C64's colour registers.
    ///
    /// ```ignore
    /// assert_eq!(Color::from_nibble(2), Color::Red);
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

/// One of the 8 sprites. Where two overlap, the one with the lower number is
/// in front.
///
/// ```ignore
/// // All eight in a row.
/// let row = [Sprite::S0, Sprite::S1, Sprite::S2, Sprite::S3, Sprite::S4, Sprite::S5, Sprite::S6, Sprite::S7];
/// for (i, s) in row.into_iter().enumerate() {
///     vic::set_sprite_pos(s, 40 + 32 * i as u16, 100);
///     vic::show_sprite(s);
/// }
/// ```
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sprite {
    /// Sprite 0.
    S0 = 0,
    /// Sprite 1.
    S1 = 1,
    /// Sprite 2.
    S2 = 2,
    /// Sprite 3.
    S3 = 3,
    /// Sprite 4.
    S4 = 4,
    /// Sprite 5.
    S5 = 5,
    /// Sprite 6.
    S6 = 6,
    /// Sprite 7.
    S7 = 7,
}

impl Sprite {
    /// All sprites, 0 to 7.
    ///
    /// ```ignore
    /// for s in Sprite::ALL {
    ///     vic::hide_sprite(s);
    /// }
    /// ```
    pub const ALL: [Sprite; 8] = [Sprite::S0, Sprite::S1, Sprite::S2, Sprite::S3, Sprite::S4, Sprite::S5, Sprite::S6, Sprite::S7];

    /// Sprite number `n` (0–7). Of higher numbers only the lower 3 bits count.
    ///
    /// ```ignore
    /// assert_eq!(Sprite::new(3), Sprite::S3);
    /// ```
    #[inline(always)]
    pub const fn new(n: u8) -> Sprite {
        // SAFETY: repr(u8) with all 8 values 0..=7 defined.
        unsafe { core::mem::transmute(n & 7) }
    }

    /// This sprite's bit in the registers that have one bit per sprite.
    ///
    /// ```ignore
    /// let hit = vic::SPRITE_SPRITE_COLLISION.read();
    /// if hit.contains(Sprite::S0.bit()) {
    ///     println!("Crash!");
    /// }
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
    /// A set of sprites: the registers with one bit per sprite use it.
    /// Combine them with `|`.
    ///
    /// ```ignore
    /// use c64::vic::Sprites;
    /// let team = Sprites::S0 | Sprites::S1 | Sprites::S2;
    /// let enemies = Sprites::S3 | Sprites::S4 | Sprites::S5 | Sprites::S6 | Sprites::S7;
    ///
    /// vic::SPRITE_ENABLE.write(team | enemies); // all eight are on
    /// vic::SPRITE_EXPAND_X.write(enemies); // these five are twice as wide
    /// vic::SPRITE_ENABLE.modify(|on| on - Sprites::S7); // one enemy less
    ///
    /// let hit = vic::SPRITE_SPRITE_COLLISION.read();
    /// if hit.intersects(team) && hit.intersects(enemies) {
    ///     println!("Ouch!");
    /// }
    /// ```
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Sprites: u8 {
        /// Sprite 0.
        const S0 = 1 << 0;
        /// Sprite 1.
        const S1 = 1 << 1;
        /// Sprite 2.
        const S2 = 1 << 2;
        /// Sprite 3.
        const S3 = 1 << 3;
        /// Sprite 4.
        const S4 = 1 << 4;
        /// Sprite 5.
        const S5 = 1 << 5;
        /// Sprite 6.
        const S6 = 1 << 6;
        /// Sprite 7.
        const S7 = 1 << 7;
    }

    /// The switches in [`CONTROL1`], $D011.
    ///
    /// ```ignore
    /// use c64::vic::Control1;
    /// vic::CONTROL1.modify(|c| c - Control1::DISPLAY_ON); // the screen goes dark
    /// vic::CONTROL1.modify(|c| c | Control1::DISPLAY_ON); // and is back
    /// vic::CONTROL1.modify(|c| c - Control1::ROWS25); // 24 rows, to scroll up and down
    /// vic::CONTROL1.modify(|c| c | Control1::EXTENDED_COLOR); // text on four background colours
    /// vic::CONTROL1.modify(|c| (c - Control1::EXTENDED_COLOR) | Control1::BITMAP); // a picture instead of text
    ///
    /// let dots = (vic::CONTROL1.read() & Control1::YSCROLL).bits(); // how far it is scrolled: 0 to 7
    /// let far_down = vic::CONTROL1.read().contains(Control1::RASTER8); // the beam is at line 256 or below
    /// ```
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

    /// The switches in [`CONTROL2`], $D016 (bits 6–7 unused).
    ///
    /// ```ignore
    /// use c64::vic::Control2;
    /// vic::CONTROL2.modify(|c| c - Control2::COLS40); // 38 columns, to scroll left and right
    /// vic::CONTROL2.modify(|c| c | Control2::MULTICOLOR); // characters with several colours
    ///
    /// let dots = (vic::CONTROL2.read() & Control2::XSCROLL).bits(); // how far it is scrolled: 0 to 7
    /// vic::CONTROL2.modify(|c| c - Control2::RES); // without an effect: the C64's VIC doesn't use this bit
    /// ```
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

    /// The reasons for which the VIC can interrupt the program
    /// ([`IRQ_STATUS`], [`IRQ_ENABLE`]). The crate `c64-irq` handles them.
    ///
    /// ```ignore
    /// use c64::vic::Interrupts;
    /// // The VIC notes what happened, also when it doesn't interrupt anybody.
    /// let what = vic::IRQ_STATUS.read();
    /// if what.contains(Interrupts::SPRITE_SPRITE) {
    ///     println!("Two sprites have touched");
    /// }
    /// if what.contains(Interrupts::SPRITE_BACKGROUND) {
    ///     println!("A sprite has touched the picture");
    /// }
    /// if what.contains(Interrupts::LIGHTPEN) {
    ///     println!("The light pen has seen the beam");
    /// }
    /// if what.contains(Interrupts::RASTER) {
    ///     println!("The beam was at the line of set_raster_compare");
    /// }
    /// if what.contains(Interrupts::IRQ) {
    ///     println!("One of them was switched on in IRQ_ENABLE");
    /// }
    /// vic::acknowledge(what); // forget it, and wait for the next time
    /// ```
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

/// Where the VIC reads the screen and the character set (or bitmap), $D018.
///
/// The VIC sees only 16 KB of memory at a time, its **bank** ([`set_bank`]); both
/// addresses here count from the start of the bank. `VideoLayout` in the crate
/// `c64-mem` takes ordinary addresses, checks them and does both at once: use that.
///
/// ```ignore
/// let now = vic::MEMORY.read();
/// println!("Screen: {}, characters: {}", now.screen(), now.chars());
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemoryPointers(u8);

impl MemoryPointers {
    /// Screen at `screen` (multiple of $400), characters at `chars`
    /// (multiple of $800; in bitmap mode: bitmap at $0000 or $2000).
    /// Lower bits are ignored.
    ///
    /// ```ignore
    /// // The character set with capitals and graphics, as at power-on.
    /// vic::MEMORY.write(vic::MemoryPointers::new(0x0400, 0x1000));
    /// ```
    #[inline(always)]
    pub const fn new(screen: u16, chars: u16) -> Self {
        MemoryPointers((((screen >> 10) as u8 & 0x0F) << 4) | (((chars >> 11) as u8 & 0x07) << 1))
    }

    /// The screen's offset in the bank.
    ///
    /// ```ignore
    /// assert_eq!(vic::MEMORY.read().screen(), 0x0400);
    /// ```
    #[inline(always)]
    pub const fn screen(self) -> u16 {
        ((self.0 >> 4) as u16) << 10
    }

    /// The character set's (or bitmap's) offset in the bank.
    ///
    /// ```ignore
    /// assert_eq!(vic::MEMORY.read().chars(), 0x1800); // small letters and capitals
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

/// Sprite X positions, low 8 bits ($D000, $D002, ...). Positions go past 255, so
/// there is a ninth bit in [`SPRITE_X_MSB`]. [`set_sprite_x`] handles both.
///
/// ```ignore
/// vic::SPRITE_X.get(Sprite::S0).write(100);
/// ```
pub const SPRITE_X: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD000, 2) };
/// Sprite Y positions ($D001, $D003, ...); [`set_sprite_pos`] sets X and Y.
///
/// ```ignore
/// // Sprite 0 falls by one line.
/// vic::SPRITE_Y.get(Sprite::S0).modify(|y| y.wrapping_add(1));
/// ```
pub const SPRITE_Y: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD001, 2) };
/// Bit 8 of each sprite's X position.
///
/// ```ignore
/// // Sprite 0 to X position 300, which is 256 + 44.
/// vic::SPRITE_X.get(Sprite::S0).write(44);
/// vic::SPRITE_X_MSB.modify(|high| high | vic::Sprites::S0);
/// ```
pub const SPRITE_X_MSB: RW<Sprites> = unsafe { RW::at(0xD010) };
/// Control register 1 ($D011): screen on or off, text or bitmap, vertical
/// scrolling. While raster interrupts run, change it with
/// `c64_irq::modify_control1`.
///
/// ```ignore
/// // The screen goes dark. A program runs faster then: the VIC leaves it nearly all clock cycles.
/// vic::CONTROL1.modify(|c| c - vic::Control1::DISPLAY_ON);
/// ```
pub const CONTROL1: RW<Control1> = unsafe { RW::at(0xD011) };
/// Raster line, low 8 bits (read); raster compare, low 8 bits (write).
/// [`raster_line`] and [`set_raster_compare`] handle bit 8.
///
/// ```ignore
/// while vic::RASTER.read() != 100 {} // wait until the beam is at line 100
/// vic::BORDER.write(Color::White);
/// ```
pub const RASTER: RW<u8> = unsafe { RW::at(0xD012) };
/// Light pen X position / 2, latched once per frame.
///
/// ```ignore
/// let x = vic::LIGHTPEN_X.read() as u16 * 2;
/// ```
pub const LIGHTPEN_X: RO<u8> = unsafe { RO::at(0xD013) };
/// Light pen Y position (raster line, low 8 bits), latched once per frame.
///
/// ```ignore
/// let row = vic::LIGHTPEN_Y.read().saturating_sub(51) / 8; // the row of text it points to
/// ```
pub const LIGHTPEN_Y: RO<u8> = unsafe { RO::at(0xD014) };
/// Sprites switched on ($D015); [`show_sprite`], [`hide_sprite`].
///
/// ```ignore
/// use c64::vic::Sprites;
/// vic::SPRITE_ENABLE.write(Sprites::S0 | Sprites::S1); // these two, all others off
/// ```
pub const SPRITE_ENABLE: RW<Sprites> = unsafe { RW::at(0xD015) };
/// Control register 2 ($D016): 40 or 38 columns, multicolour, horizontal
/// scrolling.
///
/// ```ignore
/// vic::CONTROL2.modify(|c| c | vic::Control2::MULTICOLOR);
/// ```
pub const CONTROL2: RW<Control2> = unsafe { RW::at(0xD016) };
/// Sprites drawn twice as high ($D017).
///
/// ```ignore
/// // Sprite 0 twice as large, in both directions.
/// vic::SPRITE_EXPAND_X.modify(|s| s | vic::Sprites::S0);
/// vic::SPRITE_EXPAND_Y.modify(|s| s | vic::Sprites::S0);
/// ```
pub const SPRITE_EXPAND_Y: RW<Sprites> = unsafe { RW::at(0xD017) };
/// Where the screen and the character set are ($D018), see [`MemoryPointers`].
///
/// ```ignore
/// // Capitals and graphics instead of small letters and capitals.
/// vic::MEMORY.write(vic::MemoryPointers::new(0x0400, 0x1000));
/// ```
pub const MEMORY: RW<MemoryPointers> = unsafe { RW::at(0xD018) };
/// Interrupt latch: read which sources fired; write 1 bits to acknowledge
/// them (see [`acknowledge`]).
///
/// ```ignore
/// // Has the beam been at line 200 since the last time?
/// vic::set_raster_compare(200);
/// if vic::IRQ_STATUS.read().contains(vic::Interrupts::RASTER) {
///     vic::acknowledge(vic::Interrupts::RASTER);
/// }
/// ```
pub const IRQ_STATUS: RW<Interrupts> = unsafe { RW::at(0xD019) };
/// Interrupt sources that pull the IRQ line.
///
/// ```ignore
/// let raster_is_on = vic::IRQ_ENABLE.read().contains(vic::Interrupts::RASTER);
/// vic::IRQ_ENABLE.write(vic::Interrupts::empty()); // the VIC doesn't interrupt any more
/// ```
pub const IRQ_ENABLE: RW<Interrupts> = unsafe { RW::at(0xD01A) };
/// Sprites that appear behind the text or picture instead of in front ($D01B).
///
/// ```ignore
/// // Sprite 1 walks behind the trees.
/// vic::SPRITE_PRIORITY.modify(|behind| behind | vic::Sprites::S1);
/// ```
pub const SPRITE_PRIORITY: RW<Sprites> = unsafe { RW::at(0xD01B) };
/// Sprites in multicolour mode ($D01C): three colours, but dots twice as wide.
///
/// ```ignore
/// vic::SPRITE_MULTICOLOR.modify(|s| s | vic::Sprites::S0);
/// vic::set_sprite_color(Sprite::S0, Color::Green); // a colour of its own
/// vic::SPRITE_MULTICOLOR0.write(Color::Black); // and two that all sprites share
/// vic::SPRITE_MULTICOLOR1.write(Color::White);
/// ```
pub const SPRITE_MULTICOLOR: RW<Sprites> = unsafe { RW::at(0xD01C) };
/// Sprites drawn twice as wide ($D01D).
///
/// ```ignore
/// vic::SPRITE_EXPAND_X.write(vic::Sprites::S0 | vic::Sprites::S1);
/// ```
pub const SPRITE_EXPAND_X: RW<Sprites> = unsafe { RW::at(0xD01D) };
/// Sprites that touched another sprite ($D01E). Only visible dots count, not the
/// empty corners. **Reading clears it**: read it once per frame and keep the value.
///
/// ```ignore
/// let hit = vic::SPRITE_SPRITE_COLLISION.read();
/// if hit.contains(Sprite::S0.bit()) {
///     println!("The player has touched another sprite");
/// }
/// ```
pub const SPRITE_SPRITE_COLLISION: RO<Sprites> = unsafe { RO::at(0xD01E) };
/// Sprites that touched the text or picture ($D01F). **Reading clears it.**
///
/// ```ignore
/// let hit = vic::SPRITE_BACKGROUND_COLLISION.read();
/// if hit.contains(Sprite::S0.bit()) {
///     println!("Into the wall!");
/// }
/// ```
pub const SPRITE_BACKGROUND_COLLISION: RO<Sprites> = unsafe { RO::at(0xD01F) };
/// The border's colour ($D020).
///
/// ```ignore
/// vic::BORDER.write(Color::Black);
/// ```
pub const BORDER: RW<Color> = unsafe { RW::at(0xD020) };
/// The screen's background colour ($D021).
///
/// ```ignore
/// vic::BACKGROUND0.write(Color::Blue);
/// ```
pub const BACKGROUND0: RW<Color> = unsafe { RW::at(0xD021) };
/// Background colour 1 (multicolour / extended colour modes).
///
/// ```ignore
/// // Characters in several colours: this one is for the dots `+` of shape::multicolor_character.
/// vic::CONTROL2.modify(|c| c | vic::Control2::MULTICOLOR);
/// vic::BACKGROUND1.write(Color::Gray);
/// ```
pub const BACKGROUND1: RW<Color> = unsafe { RW::at(0xD022) };
/// Background colour 2.
///
/// ```ignore
/// vic::BACKGROUND2.write(Color::Brown); // for the dots `o` of shape::multicolor_character
/// ```
pub const BACKGROUND2: RW<Color> = unsafe { RW::at(0xD023) };
/// Background colour 3 (extended colour mode).
///
/// ```ignore
/// // Four colours behind the text. The screen code of a character chooses: 0 to 63 have
/// // BACKGROUND0, 64 to 127 BACKGROUND1, 128 to 191 BACKGROUND2, and the rest BACKGROUND3.
/// vic::CONTROL1.modify(|c| c | vic::Control1::EXTENDED_COLOR);
/// vic::BACKGROUND3.write(Color::Red);
/// mem::fill(0x0400, 40, 192 + 32); // 32 is the space: a red row
/// ```
pub const BACKGROUND3: RW<Color> = unsafe { RW::at(0xD024) };
/// Sprite multicolour 0 (bit pair 01).
///
/// ```ignore
/// vic::SPRITE_MULTICOLOR0.write(Color::Black); // the outlines of all multicolour sprites
/// ```
pub const SPRITE_MULTICOLOR0: RW<Color> = unsafe { RW::at(0xD025) };
/// Sprite multicolour 1 (bit pair 11).
///
/// ```ignore
/// vic::SPRITE_MULTICOLOR1.write(Color::LightRed); // and their faces
/// ```
pub const SPRITE_MULTICOLOR1: RW<Color> = unsafe { RW::at(0xD026) };
/// Each sprite's own colour ($D027–$D02E); [`set_sprite_color`].
///
/// ```ignore
/// // Sprite 0 gets the next of the 16 colours.
/// vic::SPRITE_COLOR.get(Sprite::S0).modify(|c| Color::from_nibble(c as u8 + 1));
/// ```
pub const SPRITE_COLOR: RWArray<Color, Sprite> = unsafe { RWArray::at(0xD027, 1) };

/// The line the raster beam is drawing now: 0–311 (PAL) or 0–262 (NTSC).
///
/// The number has 9 bits in two registers ($D011, $D012). This reads them so
/// that a line change in between can't give a wrong result.
///
/// ```ignore
/// let line = vic::raster_line();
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

/// The first line of the screen, as the raster beam counts. Above it is the border.
///
/// ```ignore
/// vic::wait_line(vic::FIRST_LINE + 10 * 8); // the beam begins to draw row 10 of the text
/// ```
pub const FIRST_LINE: u16 = 51;
/// The last line of the screen.
///
/// ```ignore
/// vic::wait_line(vic::LAST_LINE + 1); // now you can change the picture without flicker
/// ```
pub const LAST_LINE: u16 = 250;
/// How many lines a picture has on a PAL C64 (Europe), with the border and the lines nobody
/// sees: they count from 0 to 311.
///
/// ```ignore
/// // The time between two pictures, as clock cycles: 63 for each line.
/// const FRAME: u16 = vic::PAL_LINES * 63; // 19,656
/// ```
pub const PAL_LINES: u16 = 312;
/// How many lines a picture has on an NTSC C64 (America): they count from 0 to 262. (The
/// very first ones, with the chip 6567R56A, have one less.)
///
/// ```ignore
/// let lines = if kernal::is_pal() { vic::PAL_LINES } else { vic::NTSC_LINES };
/// ```
pub const NTSC_LINES: u16 = 263;

/// How the VIC draws the screen: text or a picture, and with how many colours. For
/// [`set_mode`].
///
/// | | Dots | Colours |
/// |---|---|---|
/// | `Text` | 8 × 8 in each character | one for each character, one background |
/// | `MulticolorText` | 4 × 8, twice as wide | up to four in each character, three of them the same everywhere |
/// | `ExtendedColorText` | 8 × 8 | one for each character, four backgrounds, but only 64 different characters |
/// | `Bitmap` | 320 × 200, each on its own | two in each field of 8 × 8 |
/// | `MulticolorBitmap` | 160 × 200, twice as wide | four in each field, one of them the same everywhere |
///
/// ```ignore
/// use c64::vic::Mode;
/// vic::set_mode(Mode::MulticolorText); // a game's landscape
/// vic::set_mode(Mode::ExtendedColorText); // a menu with coloured rows
/// vic::set_mode(Mode::Bitmap); // a drawing with fine lines
/// vic::set_mode(Mode::MulticolorBitmap); // a colourful title picture
/// vic::set_mode(Mode::Text); // as at the start
/// ```
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Text, as at the start.
    Text = 0b000,
    /// Text whose characters can have several colours. A character is drawn this way if its
    /// colour in the colour RAM has a number of 8 or more; its own colour is then that number
    /// minus 8. The others stay as they were, so both kinds can be on one screen.
    MulticolorText = 0b001,
    /// Every dot on its own. Where the dots are: `VideoLayout::bitmap` in `c64-mem`.
    Bitmap = 0b010,
    /// Every dot on its own, in more colours.
    MulticolorBitmap = 0b011,
    /// Text on four different background colours: [`BACKGROUND3`] shows how.
    ExtendedColorText = 0b100,
}

impl Mode {
    /// This mode's bits for [`CONTROL1`]: `EXTENDED_COLOR` and `BITMAP`.
    ///
    /// ```ignore
    /// assert_eq!(vic::Mode::Bitmap.control1(), vic::Control1::BITMAP);
    /// ```
    #[inline(always)]
    pub const fn control1(self) -> Control1 {
        Control1::from_bits_retain((self as u8 & 0b110) << 4)
    }

    /// This mode's bit for [`CONTROL2`]: `MULTICOLOR`.
    ///
    /// ```ignore
    /// assert_eq!(vic::Mode::MulticolorText.control2(), vic::Control2::MULTICOLOR);
    /// ```
    #[inline(always)]
    pub const fn control2(self) -> Control2 {
        Control2::from_bits_retain((self as u8 & 0b001) << 4)
    }
}

/// Switches between text and picture, and between few and many colours. What the screen
/// shows then has to be in the memory already.
///
/// Call it between two pictures, after [`wait_frames`], or you see half of each for a moment.
/// While raster interrupts run, and in their functions, use `irq::set_mode` instead.
///
/// ```ignore
/// const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
/// mem::fill(0xE000, 8000, 0b1010_1010); // the dots: thin vertical lines
/// mem::fill(0xC000, 1000, 0x16); // the colours: white on blue
/// vic::wait_frames(1);
/// PICTURE.apply();
/// vic::set_mode(vic::Mode::Bitmap);
/// ```
#[inline]
pub fn set_mode(mode: Mode) {
    CONTROL2.modify(|c| (c - Control2::MULTICOLOR) | mode.control2());
    CONTROL1.modify(|c| (c - Control1::EXTENDED_COLOR - Control1::BITMAP) | mode.control1());
}

/// Sets the line at which the VIC raises its raster interrupt. The crate
/// `c64-irq` does this for you, with a table of lines and functions.
///
/// ```ignore
/// vic::set_raster_compare(300); // in the lower border (PAL)
/// ```
#[inline]
pub fn set_raster_compare(line: u16) {
    CONTROL1.modify(|c| if line & 0x100 != 0 { c | Control1::RASTER8 } else { c - Control1::RASTER8 });
    RASTER.write(line as u8);
}

/// Waits until the raster beam reaches `line`; returns the line it saw.
///
/// It returns up to 2 lines late, because compiled Rust looks about every 100
/// clock cycles and a line takes 63 (measured in the test `sys_vic`). That is
/// fine for waiting once per frame ([`wait_frames`] does). To change something at
/// an exact line, use the crate `c64-irq`.
///
/// A line that doesn't exist never comes: `line` must be below 262 to work on
/// every C64, below 312 on a PAL one.
///
/// ```ignore
/// vic::wait_line(251); // just below the screen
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

/// Tells the VIC that an interrupt has been dealt with; otherwise it raises the
/// same one again at once. Only for interrupt handlers of your own: `c64-irq`
/// does it for you.
///
/// ```ignore
/// vic::acknowledge(vic::Interrupts::RASTER);
/// ```
#[inline(always)]
pub fn acknowledge(which: Interrupts) {
    IRQ_STATUS.write(which);
}

/// A sprite's X position (0–511).
///
/// ```ignore
/// let x = vic::sprite_x(Sprite::S0);
/// ```
#[inline]
pub fn sprite_x(s: Sprite) -> u16 {
    let msb = if SPRITE_X_MSB.read().contains(s.bit()) { 0x100 } else { 0 };
    msb | SPRITE_X.get(s).read() as u16
}

/// Sets a sprite's X position, the column of its left edge.
///
/// 24 is the left edge of the screen, 320 the last position where a whole sprite
/// fits. Below 24 and above 320 the border covers a part of it, from 344 on all
/// of it. Of numbers above 511 only the lower 9 bits count.
///
/// ```ignore
/// vic::set_sprite_x(Sprite::S0, 300);
/// ```
#[inline]
pub fn set_sprite_x(s: Sprite, x: u16) {
    SPRITE_X.get(s).write(x as u8);
    SPRITE_X_MSB.modify(|m| if x & 0x100 != 0 { m | s.bit() } else { m - s.bit() });
}

/// Moves a sprite: `x` is the column of its left edge, `y` the line of its upper
/// edge.
///
/// The screen's corners, for a sprite of normal size: top left (24, 50), top
/// right (320, 50), bottom left (24, 229), bottom right (320, 229). Outside of
/// that the border covers a part of the sprite: that's how sprites fly in from
/// the side.
///
/// ```ignore
/// vic::set_sprite_pos(Sprite::S0, 24, 50); // top left corner
/// ```
#[inline]
pub fn set_sprite_pos(s: Sprite, x: u16, y: u8) {
    set_sprite_x(s, x);
    SPRITE_Y.get(s).write(y);
}

/// Moves the whole screen down by 0–7 dots (3 is the normal position). Of higher
/// numbers only the lower 3 bits count.
///
/// Smooth scrolling over longer distances: go through 0–7, then move the text
/// itself by one row and start again at 0.
///
/// Not while raster interrupts run: the register holds a bit of their line, too.
/// Use `c64_irq::modify_control1` then.
///
/// ```ignore
/// vic::set_scroll_y(3);
/// ```
#[inline]
pub fn set_scroll_y(n: u8) {
    CONTROL1.modify(|c| Control1::from_bits_retain((c.bits() & 0x78) | (n & 7)));
}

/// Moves the whole screen right by 0–7 dots (0 is the normal position). Of higher
/// numbers only the lower 3 bits count.
///
/// ```ignore
/// vic::set_scroll_x(4);
/// ```
#[inline]
pub fn set_scroll_x(n: u8) {
    CONTROL2.modify(|c| Control2::from_bits_retain((c.bits() & 0xF8) | (n & 7)));
}

/// Sets a sprite's colour.
///
/// ```ignore
/// vic::set_sprite_color(Sprite::S0, Color::Yellow);
/// ```
#[inline]
pub fn set_sprite_color(s: Sprite, c: Color) {
    SPRITE_COLOR.get(s).write(c);
}

/// Switches a sprite on. Set its dots, colour and position first, or it
/// flashes up somewhere else.
///
/// ```ignore
/// vic::show_sprite(Sprite::S0);
/// ```
#[inline]
pub fn show_sprite(s: Sprite) {
    SPRITE_ENABLE.modify(|on| on | s.bit());
}

/// Switches a sprite off.
///
/// ```ignore
/// vic::hide_sprite(Sprite::S0);
/// ```
#[inline]
pub fn hide_sprite(s: Sprite) {
    SPRITE_ENABLE.modify(|on| on - s.bit());
}

/// Waits until the VIC has drawn the screen `n` more times, 50 times per second
/// (PAL) or 60 (NTSC): `wait_frames(50)` waits a second on a PAL C64.
///
/// It returns when the raster beam is just below the screen. What you change
/// right after it appears all at once in the next picture, without flicker. Put
/// `wait_frames(1)` into the main loop of a game and it runs at the same speed
/// everywhere.
///
/// ```ignore
/// loop {
///     vic::wait_frames(1);
///     let x = vic::sprite_x(Sprite::S0);
///     vic::set_sprite_x(Sprite::S0, if x < 320 { x + 1 } else { 24 });
/// }
/// ```
pub fn wait_frames(n: u16) {
    for _ in 0..n {
        wait_line(251);
    }
}

/// One of the four 16 KB banks of memory. The VIC sees one at a time, and looks
/// there for screen, characters, bitmap and sprites.
///
/// ```ignore
/// use c64::vic::Bank;
/// match vic::bank() {
///     Bank::B0 | Bank::B2 => println!("The VIC sees the built-in characters."),
///     Bank::B1 | Bank::B3 => println!("It needs characters in memory."),
/// }
/// ```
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
    /// assert_eq!(vic::Bank::B3.base(), 0xC000);
    /// ```
    #[inline(always)]
    pub const fn base(self) -> u16 {
        (self as u16) << 14
    }
}

/// The bank the VIC sees now (in CIA 2, port A, bits 0–1, inverted).
///
/// ```ignore
/// assert_eq!(vic::bank(), vic::Bank::B0); // at the start
/// ```
#[inline]
pub fn bank() -> Bank {
    // SAFETY: repr(u8) with all 4 values 0..=3 defined.
    unsafe { core::mem::transmute(!crate::cia::CIA2.pra().read() & 3) }
}

/// Lets the VIC see another bank. Its screen, characters and sprites must be
/// there already, or you see whatever is in that memory. `VideoLayout` in the
/// crate `c64-mem` does this together with the addresses inside the bank.
///
/// ```ignore
/// vic::set_bank(vic::Bank::B3);
/// ```
///
/// It may run in an interrupt while `c64::loader` loads: the other bits of the port stay as they are.
// Not inlined: every program has it at least twice (when it ends, `c64` shows the text screen again), at 21 bytes.
#[inline(never)]
pub fn set_bank(bank: Bank) {
    let cia = crate::cia::CIA2;
    let outputs = cia.ddra().read() | 3;
    cia.ddra().write(outputs);
    // The bits of the serial bus only where they are outputs: a pin that is an input reads as 1, and that 1 in the
    // latch would pull its line as soon as the pin is an output again. The loader switches CLK and DATA with the
    // direction register (ADR 0061); the KERNAL keeps them outputs, and gets its bits back unchanged.
    let keep = cia.pra().read() & outputs & !3;
    cia.pra().write(keep | (!(bank as u8) & 3));
}
