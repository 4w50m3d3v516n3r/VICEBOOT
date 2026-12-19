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
//!
//! | Address | Register | What it holds |
//! |---|---|---|
//! | `$D000`–`$D00F` | [`SPRITE_X`], [`SPRITE_Y`] | the sprites' positions |
//! | `$D010` | [`SPRITE_X_MSB`] | bit 8 of each X position |
//! | `$D011` | [`CONTROL1`] | screen on, text or bitmap, 24 or 25 rows, vertical fine scroll, bit 8 of the line |
//! | `$D012` | [`RASTER`] | the beam's line (read), the raster interrupt's line (write) |
//! | `$D013`, `$D014` | [`LIGHTPEN_X`], [`LIGHTPEN_Y`] | where the light pen saw the beam |
//! | `$D015` | [`SPRITE_ENABLE`] | which sprites are on |
//! | `$D016` | [`CONTROL2`] | 38 or 40 columns, multicolour, horizontal fine scroll |
//! | `$D017` | [`SPRITE_EXPAND_Y`] | sprites twice as high |
//! | `$D018` | [`MEMORY`] | where the screen and the characters are |
//! | `$D019` | [`IRQ_STATUS`] | what has happened (interrupts) |
//! | `$D01A` | [`IRQ_ENABLE`] | what may interrupt the program |
//! | `$D01B` | [`SPRITE_PRIORITY`] | sprites behind the text |
//! | `$D01C` | [`SPRITE_MULTICOLOR`] | multicolour sprites |
//! | `$D01D` | [`SPRITE_EXPAND_X`] | sprites twice as wide |
//! | `$D01E`, `$D01F` | [`SPRITE_SPRITE_COLLISION`], [`SPRITE_BACKGROUND_COLLISION`] | which sprites touched something |
//! | `$D020`–`$D026` | [`BORDER`], [`BACKGROUND0`] to [`BACKGROUND3`], [`SPRITE_MULTICOLOR0`], [`SPRITE_MULTICOLOR1`] | colours |
//! | `$D027`–`$D02E` | [`SPRITE_COLOR`] | each sprite's own colour |

use bitflags::bitflags;

use crate::reg::{Index, RO, RW, RWArray, Value};

/// The C64's 16 colours. There are no others, and no brightness to set: every colour
/// register of the VIC and every cell of the colour RAM holds one of these 16 numbers.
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
///
/// Each colour has its own brightness, and some pairs share one. For a fade, go
/// from one step to the next; for text that is easy to read, choose colours far
/// apart. (Measured by Pepto, in steps of 32, for all VICs after the very first,
/// which had fewer steps. `c64::demo::darker` uses them.)
///
/// | Brightness | Colours |
/// |---|---|
/// | 0 | `Black` |
/// | 8 | `Blue`, `Brown` |
/// | 10 | `Red`, `DarkGray` |
/// | 12 | `Purple`, `Orange` |
/// | 15 | `Gray`, `LightBlue` |
/// | 16 | `Green`, `LightRed` |
/// | 20 | `Cyan`, `LightGray` |
/// | 24 | `Yellow`, `LightGreen` |
/// | 32 | `White` |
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
    /// Blue: the screen's background at power-on.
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
    /// 4 bits count, as in the C64's colour registers: that is how a byte read
    /// from one becomes a colour.
    ///
    /// ```ignore
    /// assert_eq!(Color::from_nibble(2), Color::Red);
    /// assert_eq!(Color::from_nibble(0xF2), Color::Red); // as the border's register reads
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

/// One of the 8 sprites. Each has its own position, colour and shape, and one
/// bit in the registers that switch sprites on, make them larger and so on
/// ([`Sprite::bit`]). Where two overlap, the one with the lower number is in front.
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
    /// Sprite 0, in front of all others. Position `$D000`/`$D001`, colour `$D027`, bit 0.
    S0 = 0,
    /// Sprite 1. Position `$D002`/`$D003`, colour `$D028`, bit 1.
    S1 = 1,
    /// Sprite 2. Position `$D004`/`$D005`, colour `$D029`, bit 2.
    S2 = 2,
    /// Sprite 3. Position `$D006`/`$D007`, colour `$D02A`, bit 3.
    S3 = 3,
    /// Sprite 4. Position `$D008`/`$D009`, colour `$D02B`, bit 4.
    S4 = 4,
    /// Sprite 5. Position `$D00A`/`$D00B`, colour `$D02C`, bit 5.
    S5 = 5,
    /// Sprite 6. Position `$D00C`/`$D00D`, colour `$D02D`, bit 6.
    S6 = 6,
    /// Sprite 7, behind all others. Position `$D00E`/`$D00F`, colour `$D02E`, bit 7.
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

    /// This sprite's bit in the registers that have one bit per sprite
    /// ([`SPRITE_ENABLE`], the collision registers, ...): `Sprite::S3.bit()` is
    /// [`Sprites::S3`].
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
        /// Sprite 0 (bit 0).
        const S0 = 1 << 0;
        /// Sprite 1 (bit 1).
        const S1 = 1 << 1;
        /// Sprite 2 (bit 2).
        const S2 = 1 << 2;
        /// Sprite 3 (bit 3).
        const S3 = 1 << 3;
        /// Sprite 4 (bit 4).
        const S4 = 1 << 4;
        /// Sprite 5 (bit 5).
        const S5 = 1 << 5;
        /// Sprite 6 (bit 6).
        const S6 = 1 << 6;
        /// Sprite 7 (bit 7).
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
        /// Bits 0–2: vertical fine scroll, moves the screen down by 0 to 7 dots
        /// (see [`set_scroll_y`]). 3 at the start: then the first row begins at line 51.
        /// It also decides which lines are **bad lines**, in which the VIC stops the processor
        /// for about 40 cycles to read a row of characters: the lines from 48 to 247 whose
        /// lowest 3 bits equal it.
        const YSCROLL = 0b0000_0111;
        /// Bit 3: 25 text rows, the screen from line 51 to 250. Clear: 24 rows, lines 55
        /// to 246; the border hides the rest, so a new row can scroll in unseen.
        const ROWS25 = 1 << 3;
        /// Bit 4: the screen is on. Clear: the whole picture shows the border colour,
        /// and from the next picture on the VIC no longer stops the processor to read the
        /// text (no bad lines): programs run faster.
        const DISPLAY_ON = 1 << 4;
        /// Bit 5: bitmap mode, every dot on its own ([`Mode::Bitmap`]; [`set_mode`]).
        const BITMAP = 1 << 5;
        /// Bit 6: extended background colour mode ([`Mode::ExtendedColorText`]; [`set_mode`]).
        const EXTENDED_COLOR = 1 << 6;
        /// Bit 7, two things: read, bit 8 of the line the beam is on ([`raster_line`]);
        /// written, bit 8 of the raster interrupt's line ([`set_raster_compare`]).
        const RASTER8 = 1 << 7;
    }

    /// The switches in [`CONTROL2`], $D016. Bits 6 and 7 have no function and read
    /// as 1: mask them away before you compare what you read.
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
        /// Bits 0–2: horizontal fine scroll, moves the screen right by 0 to 7 dots
        /// (see [`set_scroll_x`]). 0 at the start.
        const XSCROLL = 0b0000_0111;
        /// Bit 3: 40 columns, the screen from dot 24 to 343. Clear: 38 columns, dots 31
        /// to 334; the border hides 7 dots on the left and 9 on the right, so a new
        /// column can scroll in unseen.
        const COLS40 = 1 << 3;
        /// Bit 4: multicolour mode, for text or bitmap ([`Mode::MulticolorText`],
        /// [`Mode::MulticolorBitmap`]; [`set_mode`]).
        const MULTICOLOR = 1 << 4;
        /// Bit 5: no function on the 6569/6567 ("RES" on the 6566).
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
        /// Bit 0: the beam has reached the line of [`set_raster_compare`].
        const RASTER = 1 << 0;
        /// Bit 1: a sprite has touched a dot of the text or picture;
        /// [`SPRITE_BACKGROUND_COLLISION`] says which.
        const SPRITE_BACKGROUND = 1 << 1;
        /// Bit 2: two sprites have touched; [`SPRITE_SPRITE_COLLISION`] says which.
        const SPRITE_SPRITE = 1 << 2;
        /// Bit 3: the light pen has seen the beam ([`LIGHTPEN_X`], [`LIGHTPEN_Y`]).
        const LIGHTPEN = 1 << 3;
        /// Bit 7, only in $D019, only read: one of the reasons switched on in
        /// [`IRQ_ENABLE`] has happened, and the VIC holds the processor's IRQ line low.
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
/// The byte: bits 4–7 are the screen's offset / $400, bits 1–3 the characters'
/// offset / $800 (in bitmap mode only bit 3 counts). Bit 0 has no function and
/// reads as 1; reading drops it.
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
    /// In banks 0 and 2 the VIC sees the character ROM at $1000–$1FFF of the bank:
    /// `chars` $1000 is the set with capitals and graphics, $1800 the one with small
    /// letters and capitals. A screen or bitmap there would show the ROM.
    ///
    /// ```ignore
    /// // The character set with capitals and graphics, as at power-on.
    /// vic::MEMORY.write(vic::MemoryPointers::new(0x0400, 0x1000));
    /// ```
    #[inline(always)]
    pub const fn new(screen: u16, chars: u16) -> Self {
        MemoryPointers((((screen >> 10) as u8 & 0x0F) << 4) | (((chars >> 11) as u8 & 0x07) << 1))
    }

    /// The screen's offset in the bank: $0000 to $3C00, a multiple of $400.
    ///
    /// ```ignore
    /// assert_eq!(vic::MEMORY.read().screen(), 0x0400);
    /// ```
    #[inline(always)]
    pub const fn screen(self) -> u16 {
        ((self.0 >> 4) as u16) << 10
    }

    /// The character set's (or bitmap's) offset in the bank: $0000 to $3800, a
    /// multiple of $800.
    ///
    /// ```ignore
    /// assert_eq!(vic::MEMORY.read().chars(), 0x1000); // at the start: capitals and graphics ($1800: small letters)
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

/// Each sprite's X position, low 8 bits: `$D000`, `$D002`, ... `$D00E` (sprite `n` at
/// `$D000 + 2 n`). Reading gives what was written.
///
/// X is the column of the sprite's left edge, and goes from 0 to 511: 24 is the
/// screen's left edge. The ninth bit is in [`SPRITE_X_MSB`]. [`set_sprite_x`] and
/// [`set_sprite_pos`] write both, [`sprite_x`] reads both.
///
/// ```ignore
/// vic::SPRITE_X.get(Sprite::S0).write(100);
/// ```
pub const SPRITE_X: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD000, 2) };
/// Each sprite's Y position: `$D001`, `$D003`, ... `$D00F` (sprite `n` at `$D001 + 2 n`).
/// Reading gives what was written.
///
/// The sprite is drawn on the lines Y + 1 to Y + 21: 50 puts its top on the screen's
/// first line, 229 its bottom on the last (normal size). [`set_sprite_pos`] sets X and Y.
/// A new Y while the VIC is drawing the sprite doesn't move it: the VIC finishes it, and
/// the new Y counts the next time the beam reaches that line. That is how a multiplexer
/// shows one sprite several times in a picture.
///
/// ```ignore
/// // Sprite 0 falls by one line.
/// vic::SPRITE_Y.get(Sprite::S0).modify(|y| y.wrapping_add(1));
/// ```
pub const SPRITE_Y: RWArray<u8, Sprite> = unsafe { RWArray::at(0xD001, 2) };
/// Bit 8 of each sprite's X position, `$D010`: bit `n` belongs to sprite `n`, and is set
/// for X 256 to 511. Reading gives what was written. [`set_sprite_x`] keeps it right.
///
/// ```ignore
/// // Sprite 0 to X position 300, which is 256 + 44.
/// vic::SPRITE_X.get(Sprite::S0).write(44);
/// vic::SPRITE_X_MSB.modify(|high| high | vic::Sprites::S0);
/// ```
pub const SPRITE_X_MSB: RW<Sprites> = unsafe { RW::at(0xD010) };
/// Control register 1, `$D011`: screen on or off, text or bitmap, 24 or 25 rows,
/// vertical fine scroll, and bit 8 of the raster line. The bits are [`Control1`];
/// [`set_mode`], [`set_scroll_y`] and [`set_raster_compare`] change them for you.
///
/// Bit 7 means two things. Read, it is bit 8 of the line the beam is on now; written,
/// it is bit 8 of the line where the raster interrupt comes. So `modify` writes the
/// beam's bit as the interrupt's line: no harm without raster interrupts, but with
/// them the interrupt comes 256 lines off now and then. While they run, change this
/// register with `c64_irq::modify_control1`.
///
/// ```ignore
/// // The screen goes dark. A program runs faster then: the VIC leaves it nearly all clock cycles.
/// vic::CONTROL1.modify(|c| c - vic::Control1::DISPLAY_ON);
/// ```
pub const CONTROL1: RW<Control1> = unsafe { RW::at(0xD011) };
/// The raster line, `$D012`, low 8 bits. Read, it is the line the beam is drawing now;
/// written, it sets the line of the raster interrupt. Bit 8 of both is in [`CONTROL1`]:
/// [`raster_line`] and [`set_raster_compare`] handle all 9 bits.
///
/// The low byte alone comes twice in some pictures: 10 is line 10, and on PAL also line
/// 266. Below 56 on PAL (below 7 on NTSC) a wait for one value can therefore end in the
/// lower border. [`wait_line`] waits for the whole number.
///
/// ```ignore
/// while vic::RASTER.read() != 100 {} // wait until the beam is at line 100
/// vic::BORDER.write(Color::White);
/// ```
pub const RASTER: RW<u8> = unsafe { RW::at(0xD012) };
/// Where the light pen saw the beam, X / 2, `$D013` (read-only): 0 to 255 for the dots 0
/// to 511.
///
/// The light pen's input is the fire line of control port 1 (CIA 1, port B, bit 4).
/// When it goes low, the VIC notes the beam's position here and in [`LIGHTPEN_Y`], and
/// sets [`Interrupts::LIGHTPEN`]. Only the first time in each picture counts.
///
/// ```ignore
/// let x = vic::LIGHTPEN_X.read() as u16 * 2;
/// ```
pub const LIGHTPEN_X: RO<u8> = unsafe { RO::at(0xD013) };
/// Where the light pen saw the beam: its line, low 8 bits, `$D014` (read-only). Noted
/// once per picture, as [`LIGHTPEN_X`].
///
/// ```ignore
/// let row = vic::LIGHTPEN_Y.read().saturating_sub(51) / 8; // the row of text it points to
/// ```
pub const LIGHTPEN_Y: RO<u8> = unsafe { RO::at(0xD014) };
/// Which sprites the VIC draws, `$D015`: bit `n` switches sprite `n` on. Reading gives what
/// was written.
///
/// Writing it changes all eight; [`show_sprite`] and [`hide_sprite`] change one and keep the
/// others. A sprite switched on appears the next time the beam reaches its Y position: in
/// this picture or the next.
///
/// ```ignore
/// use c64::vic::Sprites;
/// vic::SPRITE_ENABLE.write(Sprites::S0 | Sprites::S1); // these two, all others off
/// ```
pub const SPRITE_ENABLE: RW<Sprites> = unsafe { RW::at(0xD015) };
/// Control register 2, `$D016`: 38 or 40 columns, multicolour, horizontal fine scroll.
/// The bits are [`Control2`]; [`set_mode`] and [`set_scroll_x`] change them for you.
/// Bits 6 and 7 read as 1.
///
/// ```ignore
/// vic::CONTROL2.modify(|c| c | vic::Control2::MULTICOLOR);
/// ```
pub const CONTROL2: RW<Control2> = unsafe { RW::at(0xD016) };
/// Sprites drawn twice as high, `$D017`: bit `n` for sprite `n`. Each of its 21 rows is
/// drawn twice, 42 lines in all, from the same 63 bytes; Y is still its top. Reading
/// gives what was written. [`SPRITE_EXPAND_X`] makes them wider.
///
/// ```ignore
/// // Sprite 0 twice as large, in both directions.
/// vic::SPRITE_EXPAND_X.modify(|s| s | vic::Sprites::S0);
/// vic::SPRITE_EXPAND_Y.modify(|s| s | vic::Sprites::S0);
/// ```
pub const SPRITE_EXPAND_Y: RW<Sprites> = unsafe { RW::at(0xD017) };
/// Where the screen and the character set (or bitmap) are, `$D018`, as offsets in the
/// VIC's bank: see [`MemoryPointers`]. `VideoLayout` in the crate `c64-mem` sets it
/// together with the bank, and checks the addresses.
///
/// Changing it between two pictures (after [`wait_frames`]) switches from one screen to
/// another at once: that is how double buffering works on the C64.
///
/// ```ignore
/// // Capitals and graphics instead of small letters and capitals.
/// vic::MEMORY.write(vic::MemoryPointers::new(0x0400, 0x1000));
/// ```
pub const MEMORY: RW<MemoryPointers> = unsafe { RW::at(0xD018) };
/// What has happened, `$D019`, the VIC's interrupt latch ([`Interrupts`]).
///
/// - Read: bits 0–3 are set for each reason that has happened since it was last
///   acknowledged, whether or not it may interrupt ([`IRQ_ENABLE`]). Bit 7 is set if one
///   of those that may has happened. Bits 4–6 read as 1: mask them away before you
///   compare with 0.
/// - Written: each 1 bit acknowledges that reason (clears it); 0 bits change nothing.
///   [`acknowledge`] does that.
///
/// ```ignore
/// // Has the beam been at line 200 since the last time?
/// vic::set_raster_compare(200);
/// if vic::IRQ_STATUS.read().contains(vic::Interrupts::RASTER) {
///     vic::acknowledge(vic::Interrupts::RASTER);
/// }
/// ```
pub const IRQ_STATUS: RW<Interrupts> = unsafe { RW::at(0xD019) };
/// What may interrupt the program, `$D01A`: each of the bits 0–3 of [`Interrupts`] that is
/// set lets that reason pull the processor's IRQ line. Reading gives bits 0–3 as written;
/// the others read as 1, so `read().is_empty()` is never true: look at `bits() & 0x0F`.
///
/// An interrupt needs a handler that acknowledges it ([`acknowledge`]); the crate `c64-irq`
/// sets up both together.
///
/// ```ignore
/// let raster_is_on = vic::IRQ_ENABLE.read().contains(vic::Interrupts::RASTER);
/// vic::IRQ_ENABLE.write(vic::Interrupts::empty()); // the VIC doesn't interrupt any more
/// ```
pub const IRQ_ENABLE: RW<Interrupts> = unsafe { RW::at(0xD01A) };
/// Sprites behind the text or picture, `$D01B`: bit `n` set puts sprite `n` behind the dots
/// of the characters or the bitmap, but still in front of the background colour. Clear:
/// in front of everything. Between two sprites the lower number is in front either way.
/// Reading gives what was written.
///
/// ```ignore
/// // Sprite 1 walks behind the trees.
/// vic::SPRITE_PRIORITY.modify(|behind| behind | vic::Sprites::S1);
/// ```
pub const SPRITE_PRIORITY: RW<Sprites> = unsafe { RW::at(0xD01B) };
/// Multicolour sprites, `$D01C`: bit `n` makes sprite `n` a multicolour sprite. Its dots are
/// twice as wide, 12 in a row, and each is a pair of bits:
///
/// | Pair | Colour |
/// |---|---|
/// | `00` | none: what is behind shows |
/// | `01` | [`SPRITE_MULTICOLOR0`], shared by all sprites |
/// | `10` | the sprite's own ([`SPRITE_COLOR`]) |
/// | `11` | [`SPRITE_MULTICOLOR1`], shared by all sprites |
///
/// Reading gives what was written.
///
/// ```ignore
/// vic::SPRITE_MULTICOLOR.modify(|s| s | vic::Sprites::S0);
/// vic::set_sprite_color(Sprite::S0, Color::Green); // a colour of its own
/// vic::SPRITE_MULTICOLOR0.write(Color::Black); // and two that all sprites share
/// vic::SPRITE_MULTICOLOR1.write(Color::White);
/// ```
pub const SPRITE_MULTICOLOR: RW<Sprites> = unsafe { RW::at(0xD01C) };
/// Sprites drawn twice as wide, `$D01D`: bit `n` for sprite `n`, 48 dots instead of 24.
/// X is still its left edge. Reading gives what was written. [`SPRITE_EXPAND_Y`] makes
/// them higher.
///
/// ```ignore
/// vic::SPRITE_EXPAND_X.write(vic::Sprites::S0 | vic::Sprites::S1);
/// ```
pub const SPRITE_EXPAND_X: RW<Sprites> = unsafe { RW::at(0xD01D) };
/// Sprites that have touched another sprite, `$D01E` (read-only): bit `n` for sprite `n`.
/// Only dots count, not the empty parts of the 24 × 21 (in a multicolour sprite every pair
/// but `00`). The VIC also sets [`Interrupts::SPRITE_SPRITE`].
///
/// **Reading clears it**: read it once per picture and keep the value.
///
/// ```ignore
/// let hit = vic::SPRITE_SPRITE_COLLISION.read();
/// if hit.contains(Sprite::S0.bit()) {
///     println!("The player has touched another sprite");
/// }
/// ```
pub const SPRITE_SPRITE_COLLISION: RO<Sprites> = unsafe { RO::at(0xD01E) };
/// Sprites that have touched the text or picture, `$D01F` (read-only): bit `n` for sprite `n`.
/// Only foreground dots count: in the multicolour modes the pair `01` is background, too.
/// The VIC also sets [`Interrupts::SPRITE_BACKGROUND`].
///
/// **Reading clears it**: read it once per picture and keep the value.
///
/// ```ignore
/// let hit = vic::SPRITE_BACKGROUND_COLLISION.read();
/// if hit.contains(Sprite::S0.bit()) {
///     println!("Into the wall!");
/// }
/// ```
pub const SPRITE_BACKGROUND_COLLISION: RO<Sprites> = unsafe { RO::at(0xD01F) };
/// The border's colour, `$D020`. With the screen off ([`Control1::DISPLAY_ON`] clear) the
/// whole picture has this colour. A new colour shows from the point where the beam is:
/// written in the middle of a picture, the border has two colours.
///
/// ```ignore
/// vic::BORDER.write(Color::Black);
/// ```
pub const BORDER: RW<Color> = unsafe { RW::at(0xD020) };
/// The screen's background colour, `$D021`: behind the dots of text (`0` bits), the pair
/// `00` in the multicolour modes, the characters 0–63 in extended colour mode. Not used in
/// [`Mode::Bitmap`], where the screen memory holds both colours.
///
/// ```ignore
/// vic::BACKGROUND0.write(Color::Blue);
/// ```
pub const BACKGROUND0: RW<Color> = unsafe { RW::at(0xD021) };
/// Background colour 1, `$D022`: the pair `01` in multicolour text, and the background of
/// the characters 64–127 in extended colour mode.
///
/// ```ignore
/// // Characters in several colours: this one is for the dots `+` of shape::multicolor_character.
/// vic::CONTROL2.modify(|c| c | vic::Control2::MULTICOLOR);
/// vic::BACKGROUND1.write(Color::Gray);
/// ```
pub const BACKGROUND1: RW<Color> = unsafe { RW::at(0xD022) };
/// Background colour 2, `$D023`: the pair `10` in multicolour text, and the background of
/// the characters 128–191 in extended colour mode.
///
/// ```ignore
/// vic::BACKGROUND2.write(Color::Brown); // for the dots `o` of shape::multicolor_character
/// ```
pub const BACKGROUND2: RW<Color> = unsafe { RW::at(0xD023) };
/// Background colour 3, `$D024`: the background of the characters 192–255 in extended
/// colour mode. No other mode uses it.
///
/// ```ignore
/// // Four colours behind the text. The screen code of a character chooses: 0 to 63 have
/// // BACKGROUND0, 64 to 127 BACKGROUND1, 128 to 191 BACKGROUND2, and the rest BACKGROUND3.
/// vic::CONTROL1.modify(|c| c | vic::Control1::EXTENDED_COLOR);
/// vic::BACKGROUND3.write(Color::Red);
/// mem::fill(0x0400, 40, 192 + 32); // 32 is the space: a red row
/// ```
pub const BACKGROUND3: RW<Color> = unsafe { RW::at(0xD024) };
/// Sprite multicolour 0, `$D025`: the pair `01` of every multicolour sprite
/// ([`SPRITE_MULTICOLOR`]).
///
/// ```ignore
/// vic::SPRITE_MULTICOLOR0.write(Color::Black); // the outlines of all multicolour sprites
/// ```
pub const SPRITE_MULTICOLOR0: RW<Color> = unsafe { RW::at(0xD025) };
/// Sprite multicolour 1, `$D026`: the pair `11` of every multicolour sprite
/// ([`SPRITE_MULTICOLOR`]).
///
/// ```ignore
/// vic::SPRITE_MULTICOLOR1.write(Color::LightRed); // and their faces
/// ```
pub const SPRITE_MULTICOLOR1: RW<Color> = unsafe { RW::at(0xD026) };
/// Each sprite's own colour, `$D027`–`$D02E` (sprite `n` at `$D027 + n`): the colour of its
/// `1` dots, or of the pairs `10` in a multicolour sprite. [`set_sprite_color`] writes it.
///
/// ```ignore
/// // Sprite 0 gets the next of the 16 colours.
/// vic::SPRITE_COLOR.get(Sprite::S0).modify(|c| Color::from_nibble(c as u8 + 1));
/// ```
pub const SPRITE_COLOR: RWArray<Color, Sprite> = unsafe { RWArray::at(0xD027, 1) };

/// The line the raster beam is drawing now: 0–311 (PAL) or 0–262 (NTSC).
///
/// The number has 9 bits in two registers ([`CONTROL1`] bit 7, [`RASTER`]). This reads
/// bit 8, the low byte and bit 8 again, and reads once more if bit 8 has changed in
/// between, so a line change can't give a wrong number (read once each, the step from
/// line 255 to 256 can give 0).
///
/// Compiled Rust needs some time for it: by the time you use the number, the beam can be
/// a line further. [`wait_line`] waits for a line.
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

/// The first line of the screen, as the raster beam counts: 51, with 25 rows and the
/// vertical fine scroll at 3, as at the start. Above it is the border. A sprite with Y 50
/// begins on this line.
///
/// ```ignore
/// vic::wait_line(vic::FIRST_LINE + 10 * 8); // the beam begins to draw row 10 of the text
/// ```
pub const FIRST_LINE: u16 = 51;
/// The last line of the screen: 250. The lower border begins at line 251, where
/// [`wait_frames`] returns.
///
/// ```ignore
/// vic::wait_line(vic::LAST_LINE + 1); // now you can change the picture without flicker
/// ```
pub const LAST_LINE: u16 = 250;
/// How many lines a picture has on a PAL C64 (Europe), with the border and the lines nobody
/// sees: they count from 0 to 311. Each line takes 63 clock cycles, a picture 19,656.
///
/// ```ignore
/// // The time between two pictures, as clock cycles: 63 for each line.
/// const FRAME: u16 = vic::PAL_LINES * 63; // 19,656
/// ```
pub const PAL_LINES: u16 = 312;
/// How many lines a picture has on an NTSC C64 (America): they count from 0 to 262. Each
/// line takes 65 clock cycles, a picture 17,095. (The very first ones, with the chip
/// 6567R56A, have 262 lines of 64 cycles: 16,768.)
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
/// Each mode is a combination of three bits: [`Control1::EXTENDED_COLOR`],
/// [`Control1::BITMAP`] and [`Control2::MULTICOLOR`].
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
    /// Text, as at the start: each character's `1` dots in its colour from the colour RAM,
    /// the `0` dots in [`BACKGROUND0`].
    Text = 0b000,
    /// Text whose characters can have several colours. A character is drawn this way if its
    /// colour in the colour RAM has a number of 8 or more; its own colour is then that number
    /// minus 8. The others stay as they were, so both kinds can be on one screen.
    ///
    /// Each pair of bits is a dot: `00` [`BACKGROUND0`], `01` [`BACKGROUND1`], `10`
    /// [`BACKGROUND2`], `11` the character's own colour.
    MulticolorText = 0b001,
    /// Every dot on its own: 8,000 bytes of dots, and in each field of 8 × 8 dots two colours
    /// from the screen memory: the upper 4 bits of its byte for `1` dots, the lower 4 for `0`
    /// dots. Where the dots are: `VideoLayout::bitmap` in `c64-mem`.
    Bitmap = 0b010,
    /// Every dot on its own, in more colours: each pair of bits is a dot. `00` is
    /// [`BACKGROUND0`], `01` the upper 4 bits of the field's byte in the screen memory, `10`
    /// its lower 4 bits, `11` the field's colour RAM.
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
/// It changes the three bits of the mode in [`CONTROL2`] and [`CONTROL1`] and leaves the
/// others as they are. The VIC draws the new way from that moment on.
///
/// Call it between two pictures, after [`wait_frames`], or you see half of each for a moment.
/// While raster interrupts run, and in their functions, use `irq::set_mode` instead: this one
/// writes bit 7 of `CONTROL1` back as it reads it (see [`CONTROL1`]).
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

/// Sets the line at which the VIC raises its raster interrupt: bit 8 into [`CONTROL1`],
/// the low byte into [`RASTER`]. The crate `c64-irq` does this for you, with a table of
/// lines and functions.
///
/// From then on the VIC sets [`Interrupts::RASTER`] in [`IRQ_STATUS`] each time the beam
/// reaches that line, also when the interrupt isn't switched on in [`IRQ_ENABLE`]. A line
/// that doesn't exist (312 or more on PAL, 263 or more on NTSC) never comes.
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
/// If the beam is already past `line`, it waits for the next picture: up to one whole
/// picture. A line that doesn't exist never comes: `line` must be below 262 to work on
/// every C64, below 312 on a PAL one. Interrupts go on while it waits.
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

/// Tells the VIC that an interrupt has been dealt with: writes the 1 bits of `which` to
/// [`IRQ_STATUS`], which clears them there. Otherwise the VIC raises the same interrupt
/// again at once. Only for interrupt handlers of your own: `c64-irq` does it for you.
///
/// ```ignore
/// vic::acknowledge(vic::Interrupts::RASTER);
/// ```
#[inline(always)]
pub fn acknowledge(which: Interrupts) {
    IRQ_STATUS.write(which);
}

/// A sprite's X position (0–511), from [`SPRITE_X`] and its bit in [`SPRITE_X_MSB`].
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
/// It writes the low byte to [`SPRITE_X`] and changes the sprite's bit in
/// [`SPRITE_X_MSB`], which it reads first (see [`RW::modify`](crate::reg::RW::modify)).
/// The VIC uses the new X for the lines it draws from then on. [`set_sprite_pos`] sets Y,
/// too.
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
/// It writes [`SPRITE_X`], [`SPRITE_X_MSB`] ([`set_sprite_x`]) and then [`SPRITE_Y`]. Move
/// sprites right after [`wait_frames`], while the beam is below the screen, and each moves
/// in one piece.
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
/// itself by one row and start again at 0. With 24 rows ([`Control1::ROWS25`]
/// clear) the border hides the row that comes in.
///
/// It changes bits 0–2 of [`CONTROL1`], keeps bits 3–6 and writes bit 7 as 0. So not
/// while raster interrupts run: bit 7 is bit 8 of their line. Use
/// `c64_irq::modify_control1` then.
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
/// It changes bits 0–2 of [`CONTROL2`] and keeps the others. With 38 columns
/// ([`Control2::COLS40`] clear) the border hides the column that comes in.
///
/// ```ignore
/// vic::set_scroll_x(4);
/// ```
#[inline]
pub fn set_scroll_x(n: u8) {
    CONTROL2.modify(|c| Control2::from_bits_retain((c.bits() & 0xF8) | (n & 7)));
}

/// Sets a sprite's own colour: one write to its register in [`SPRITE_COLOR`]. It colours the
/// sprite's `1` dots, or the pairs `10` of a multicolour sprite ([`SPRITE_MULTICOLOR`]).
///
/// ```ignore
/// vic::set_sprite_color(Sprite::S0, Color::Yellow);
/// ```
#[inline]
pub fn set_sprite_color(s: Sprite, c: Color) {
    SPRITE_COLOR.get(s).write(c);
}

/// Switches a sprite on: sets its bit in [`SPRITE_ENABLE`] and keeps the others. It
/// appears the next time the beam reaches its Y position, in this picture or the next.
///
/// Set its dots, colour and position first, or it flashes up somewhere else. Eight
/// sprites are all the VIC has; `c64::fx::Multiplexer` shows more.
///
/// ```ignore
/// vic::show_sprite(Sprite::S0);
/// ```
#[inline]
pub fn show_sprite(s: Sprite) {
    SPRITE_ENABLE.modify(|on| on | s.bit());
}

/// Switches a sprite off: clears its bit in [`SPRITE_ENABLE`] and keeps the others. It
/// disappears, at the latest in the next picture; its position, colour and dots stay as
/// they are, ready for [`show_sprite`].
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
/// It waits for line 251 `n` times ([`wait_line`]), so the first wait ends at the next
/// line 251, which can be very soon: `wait_frames(1)` takes between nothing and one
/// picture, `wait_frames(0)` returns at once. A picture is 19,656 clock cycles on PAL,
/// 17,095 on NTSC. Interrupts go on while it waits.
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
/// there for screen, characters, bitmap and sprites. [`set_bank`] chooses it.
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
    /// $4000–$7FFF (no character ROM): 16 KB of plain RAM, for screens and character sets
    /// of your own.
    B1 = 1,
    /// $8000–$BFFF (character ROM at $9000–$9FFF).
    B2 = 2,
    /// $C000–$FFFF (no character ROM). The VIC sees the RAM under the chips and the
    /// KERNAL: room for a screen at $C000 and a bitmap at $E000 in one bank.
    B3 = 3,
}

impl Bank {
    /// The bank's first address: $0000, $4000, $8000 or $C000. Add an offset of
    /// [`MemoryPointers`] to it for the address the processor uses.
    ///
    /// ```ignore
    /// assert_eq!(vic::Bank::B3.base(), 0xC000);
    /// ```
    #[inline(always)]
    pub const fn base(self) -> u16 {
        (self as u16) << 14
    }
}

/// The bank the VIC sees now. It is in CIA 2, port A (`$DD00`), bits 0–1, inverted:
/// 3 there is bank 0.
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
/// It writes bits 0–1 of CIA 2's port A (`$DD00`, see [`bank`]) and makes them outputs.
/// The VIC reads from the new bank from that moment on: call it after [`wait_frames`], or
/// the picture changes in the middle.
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
