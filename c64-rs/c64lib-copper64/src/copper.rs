//! Change colours, graphics and scrolling at chosen lines of the picture, with a list.
//!
//! # What a copper list is
//!
//! The VIC draws the picture line by line, from top to bottom. Change the background colour while
//! it is in the middle, and the lower half gets the new one. A **copper list** says what to
//! change and where, and the C64 does it in every picture, while your program does something else.
//! (The name comes from the Amiga, whose graphics chip has a part for this, the copper.)
//!
//! # The smallest example
//!
//! ```ignore
//! static SKY: Copper<3> = Copper::new([
//!     copper::background(40, Color::Cyan),       // the sky
//!     copper::background(150, Color::LightBlue), // the sea
//!     copper::background(200, Color::Yellow),    // the beach
//! ]);
//! SKY.start();
//! ```
//!
//! Each line of the list is made by one of the functions of this module. The first number is the
//! line of the picture: **51 is the first of the screen, 250 the last**, and each row of text has 8.
//! A change holds until another one; after the last entry the list begins again at the top. So what the
//! last entry sets holds at the top of the next picture too, up to the first entry's line.
//!
//! # What you can change
//!
//! | | |
//! |---|---|
//! | colours | [`border`], [`background`], [`border_and_background`], [`background1`] to [`background3`] |
//! | a colour for every line | [`bar`], [`background_bar`] |
//! | text or picture, and where it is in the memory | [`mode`], [`memory`] |
//! | scrolling | [`scroll_x`], [`scroll_y`], [`memory_and_scroll_y`] |
//! | a different scrolling for every line | [`wave`] |
//! | a function of yours | [`Raster::new`], [`Raster::stable`] |
//!
//! Everything can be in one list. Music and movement, for example: `Raster::new(251, play)`.
//!
//! # Moving bars
//!
//! Replace an entry while the list runs, with [`Copper::set`]. This complete program lets three bars
//! swing:
//!
//! ```ignore
#![doc = include_str!("../examples/color_bars.rs")]
//! ```
//!
//! # Rules
//!
//! - The lines go up, and from one entry to the next there are at least 8, one row of text; before a
//!   [`bar`], [`background_bar`] or [`wave`] at least 10. After one of those count from its end. If
//!   a list breaks the rule, the program doesn't compile, and the message says why.
//! - **The processor is busy** from 8 lines before an entry (9 before [`mode`] and [`memory`], 11
//!   before a list for every line) until it is done: it waits for the exact moment. Measured
//!   (ADR 0048): ten colours take 31 % of the processor's time (NTSC 38 %), a bar of 100 lines
//!   37 % (NTSC 43 %).
//! - Sprites take time from the processor, too. One sprite on the lines of a [`wave`] does no harm; with
//!   more of them, or with a bar, the left edge of some lines comes a little late. Keep sprites off
//!   the lines of bars.
//! - Lines go from 16 to 311 on a PAL C64, to 262 on an NTSC one, and to 261 on an old NTSC one.
//! - In your program, change `$D011` only with [`irq::modify_control1`](c64_irq::modify_control1).
//!
//! # For experts
//!
//! A change happens between two lines: the register is written in cycle 2 of its line (in the modes
//! and memory entries from cycle 57 of the line before to cycle 10), on every C64 and also next to
//! bad lines. That takes the timer of [`irq::start_stable_timer`](c64_irq::start_stable_timer), CIA
//! 2's timer B, which [`Copper::start`] starts. The routines are in `asm/copper.s`.

use c64_irq::Raster;
use c64_mem::VideoLayout;
use c64_sys::vic::{Color, Mode};
use core::cell::UnsafeCell;

// asm/copper.s
const LEAD: u8 = 8;
const VIDEO_LEAD: u8 = 9;
const LIST_LEAD: u8 = 11;

unsafe extern "C" {
    safe fn c64_copper_one();
    safe fn c64_copper_two();
    safe fn c64_copper_scroll_x();
    safe fn c64_copper_scroll_y();
    safe fn c64_copper_memory();
    safe fn c64_copper_mode();
    safe fn c64_copper_nothing();
    safe fn c64_copper_bar();
    safe fn c64_copper_background_bar();
    safe fn c64_copper_wave();
}

#[inline(always)]
const fn entry(line: u16, lead: u8, routine: extern "C" fn(), bytes: [u8; 2]) -> Raster {
    // SAFETY: the routines of asm/copper.s are made for it.
    unsafe { Raster::direct(line, lead, routine, bytes) }
}

/// A list of changes for every picture. Put it into a `static`, and [`start`](Copper::start) it.
///
/// `N` is the number of entries, made by the functions of this module ([`border`], [`bar`],
/// [`mode`] and the others) or [`Raster::new`] for a function of yours. Each entry takes 8 bytes;
/// the colours of a [`bar`] or the values of a [`wave`] stay where they are and aren't copied.
/// In a `static`, [`Copper::new`] checks the list when the program is built. While it runs,
/// [`Copper::set`] replaces an entry, and [`Copper::stop`] ends it.
///
/// ```ignore
/// static LIST: Copper<2> = Copper::new([
///     copper::border(51, Color::Red),
///     copper::border(150, Color::Blue),
/// ]);
/// LIST.start();
/// ```
pub struct Copper<const N: usize> {
    entries: UnsafeCell<[Raster; N]>,
}

// SAFETY: changed only with IRQs blocked, see `set`; otherwise only read.
unsafe impl<const N: usize> Sync for Copper<N> {}

impl<const N: usize> Copper<N> {
    /// A list with these entries, from the top of the picture to the bottom. `N` is their number.
    /// It only checks and stores them; nothing changes on the screen before
    /// [`start`](Copper::start).
    ///
    /// Panics if the lines don't go up, or two entries are too close together (the rules are in
    /// the [module's documentation](crate::copper)), if the last entry comes too close to the first
    /// one of the next picture (counted with 262 lines, the shortest picture of any C64), or if there are
    /// more than 255 entries. In a `static` the program then doesn't compile, and the message says
    /// which rule it broke.
    ///
    /// ```ignore
    /// static FRAME: Copper<2> = Copper::new([
    ///     copper::border_and_background(51, Color::White, Color::Black),
    ///     copper::border_and_background(251, Color::Black, Color::Black),
    /// ]);
    /// FRAME.start();
    /// ```
    pub const fn new(entries: [Raster; N]) -> Copper<N> {
        c64_irq::check(&entries);
        Copper { entries: UnsafeCell::new(entries) }
    }

    /// From now on the C64 works through the list in every picture, with raster interrupts: the
    /// VIC interrupts the program a few lines before each entry, the entry waits for its exact
    /// moment and makes its change, and then your program goes on. It takes the place of the list
    /// or the table ([`irq::set_rasters`](c64_irq::set_rasters)) that was running. Call it once;
    /// the list then runs by itself until [`stop`](Copper::stop), or until the program ends.
    ///
    /// The first time it measures this C64 with
    /// [`irq::start_stable_timer`](c64_irq::start_stable_timer): about 5 pictures, a tenth of a
    /// second, with interrupts waiting and sprites hidden meanwhile. From then on CIA 2's timer B
    /// belongs to the copper.
    ///
    /// Panics, the first time, if that measurement fails, which happens when an NMI handler
    /// ([`irq::set_nmi_handler`](c64_irq::set_nmi_handler)) is active: start that one later.
    ///
    /// ```ignore
    /// static TITLE: Copper<1> = Copper::new([copper::background(100, Color::Red)]);
    /// static GAME: Copper<1> = Copper::new([copper::background(200, Color::Green)]);
    /// TITLE.start();
    /// vic::wait_frames(100);
    /// GAME.start();
    /// ```
    pub fn start(&'static self) {
        if !c64_irq::stable_timer_runs() {
            c64_irq::start_stable_timer();
        }
        // SAFETY: static, checked by `new` and `set`, changed only by `set`.
        unsafe { c64_irq::start_table(self.entries.get().cast(), N as u8) }
    }

    /// Switches the list off, from now on: no more raster interrupts. What it changed last stays as
    /// it is, so set the colours or the mode you want afterwards. Start it again with
    /// [`start`](Copper::start).
    ///
    /// It ends whatever list or table runs, also when that isn't this one: it is
    /// [`irq::set_rasters`](c64_irq::set_rasters) with an empty table.
    ///
    /// ```ignore
    /// static LIST: Copper<1> = Copper::new([copper::border(100, Color::Red)]);
    /// LIST.start();
    /// LIST.stop();
    /// vic::BORDER.write(Color::Black);
    /// ```
    pub fn stop(&'static self) {
        c64_irq::set_rasters(&[]);
    }

    /// Replaces the entry number `index`; the first one is 0. Also while the list runs: this is
    /// how bars move and colours change from picture to picture. The new entry can be of another
    /// kind and at another line, as long as the lines still go up in the list.
    ///
    /// The best moment is when the raster beam is below the last line of the list, for example
    /// after [`vic::wait_line(251)`](c64_sys::vic::wait_line): then a picture never has half of
    /// the change. [`nothing`] keeps a place free for an entry that comes later.
///
/// A new entry costs about 950 cycles, measured (ADR 0048): 280 to make it, 670 for `set`.
    ///
    /// Panics if there is no such entry, or if the new line is too close to the one before or
    /// after it (the rules are in the [module's documentation](crate::copper)); then the list stays
    /// as it was. The functions that make the entry panic, too, for their own reasons.
    ///
    /// ```ignore
    /// static LIST: Copper<2> = Copper::new([
    ///     copper::background(60, Color::Red),
    ///     copper::background(100, Color::Black),
    /// ]);
    /// LIST.start();
    /// for line in 100..200 {
    ///     vic::wait_line(251);
    ///     LIST.set(1, copper::background(line, Color::Black)); // the red area grows
    /// }
    /// ```
    pub fn set(&'static self, index: usize, entry: Raster) {
        assert!(index < N, "Copper::set: the list has no entry with this number; the first one is 0");
        // SAFETY: the table of `new`; only this function changes it.
        let good = unsafe { c64_irq::replace_entry(self.entries.get().cast(), N as u8, index as u8, entry) };
        assert!(good, "Copper::set: the new entry is too close to the one before or after it. From one entry to the next there must be 8 lines, before a bar or wave 10");
    }
}

/// From `line` on the border has this colour: the frame around the screen, VIC register
/// [`vic::BORDER`](c64_sys::vic::BORDER) (`$D020`). The colour changes between two lines, so
/// all of `line` has the new one.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static LIST: Copper<2> = Copper::new([copper::border(51, Color::Green), copper::border(251, Color::Black)]);
/// LIST.start();
/// ```
pub const fn border(line: u16, color: Color) -> Raster {
    entry(line, LEAD, c64_copper_one, [0x20, color as u8])
}

/// From `line` on the background has this colour: VIC register
/// [`vic::BACKGROUND0`](c64_sys::vic::BACKGROUND0) (`$D021`), behind the text and in the
/// dots `00` of the multicolour modes. The border stays as it is; [`border_and_background`]
/// changes both.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// // The first five rows are red.
/// static LIST: Copper<2> = Copper::new([
///     copper::background(51, Color::Red),
///     copper::background(51 + 5 * 8, Color::Black),
/// ]);
/// LIST.start();
/// ```
pub const fn background(line: u16, color: Color) -> Raster {
    entry(line, LEAD, c64_copper_one, [0x21, color as u8])
}

/// From `line` on the second background colour is this one
/// ([`vic::BACKGROUND1`](c64_sys::vic::BACKGROUND1), `$D022`): in multicolour text the dots `01`
/// (`+` in `shape::multicolor`), and the second background of the extended colour mode.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static LIST: Copper<2> = Copper::new([copper::background1(51, Color::Red), copper::background1(150, Color::Blue)]);
/// LIST.start();
/// ```
pub const fn background1(line: u16, color: Color) -> Raster {
    entry(line, LEAD, c64_copper_one, [0x22, color as u8])
}

/// From `line` on the third background colour is this one
/// ([`vic::BACKGROUND2`](c64_sys::vic::BACKGROUND2), `$D023`): in multicolour text the dots `10`
/// (`o` in `shape::multicolor`), and the third background of the extended colour mode.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static LIST: Copper<2> = Copper::new([copper::background2(51, Color::Red), copper::background2(150, Color::Blue)]);
/// LIST.start();
/// ```
pub const fn background2(line: u16, color: Color) -> Raster {
    entry(line, LEAD, c64_copper_one, [0x23, color as u8])
}

/// From `line` on the fourth background colour is this one
/// ([`vic::BACKGROUND3`](c64_sys::vic::BACKGROUND3), `$D024`). Only the extended colour mode,
/// text on four different backgrounds, uses it.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static LIST: Copper<2> = Copper::new([copper::background3(51, Color::Red), copper::background3(150, Color::Blue)]);
/// LIST.start();
/// ```
pub const fn background3(line: u16, color: Color) -> Raster {
    entry(line, LEAD, c64_copper_one, [0x24, color as u8])
}

/// From `line` on the border ([`border`], `$D020`) and the background ([`background`], `$D021`)
/// have these colours, both in the same moment. With the same colour twice you get a stripe across
/// the whole picture; for a stripe with a colour in every line, see [`bar`].
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static LIST: Copper<2> = Copper::new([
///     copper::border_and_background(100, Color::Red, Color::Red),
///     copper::border_and_background(108, Color::Black, Color::Blue),
/// ]);
/// LIST.start();
/// ```
pub const fn border_and_background(line: u16, border: Color, background: Color) -> Raster {
    entry(line, LEAD, c64_copper_two, [border as u8, background as u8])
}

const fn as_bytes(colors: &'static [Color]) -> &'static [u8] {
    // SAFETY: a Color is one byte.
    unsafe { core::slice::from_raw_parts(colors.as_ptr().cast(), colors.len()) }
}

/// A bar of many colours across the whole picture, border and background: one colour for each line,
/// from `line` on, 1 to 240 of them. Below it both have the colours again that they had when the
/// bar began. [`background_bar`] leaves the border alone.
///
/// The processor can do nothing else meanwhile: from 11 lines before the bar to its end it writes
/// `$D020` and `$D021` in every line, also in the bad lines (the first line of each row of text),
/// where the VIC takes most of the processor's time (`asm/copper.s`). Keep sprites off its lines:
/// they take time, too, and some lines then change a little late. The colours are read from
/// `colors` in every picture, where they are: give [`Copper::set`] a bar at another line, or with
/// other colours, to make it move.
///
/// Panics if `colors` is empty or has more than 240 colours, if the bar would go past line 311,
/// or if `line` is below 16; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static GOLD: [Color; 7] = [
///     Color::Brown, Color::Orange, Color::Yellow, Color::White, Color::Yellow, Color::Orange, Color::Brown,
/// ];
/// static LIST: Copper<2> = Copper::new([copper::bar(80, &GOLD), copper::bar(200, &GOLD)]);
/// LIST.start();
/// ```
pub const fn bar(line: u16, colors: &'static [Color]) -> Raster {
    // SAFETY: the routine is made for it.
    unsafe { Raster::direct_list(line, LIST_LEAD, c64_copper_bar, as_bytes(colors)) }
}

/// Like [`bar`], only for the background (`$D021`): the border stays as it is, so the bar ends
/// at the edges of the screen. Below it the background has the colour again that it had when the
/// bar began. It keeps the processor busy like a [`bar`].
///
/// Panics if `colors` is empty or has more than 240 colours, if the bar would go past line 311,
/// or if `line` is below 16; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static RED: [Color; 5] = [Color::Red, Color::LightRed, Color::White, Color::LightRed, Color::Red];
/// static LIST: Copper<1> = Copper::new([copper::background_bar(80, &RED)]);
/// LIST.start();
/// ```
pub const fn background_bar(line: u16, colors: &'static [Color]) -> Raster {
    // SAFETY: the routine is made for it.
    unsafe { Raster::direct_list(line, LIST_LEAD, c64_copper_background_bar, as_bytes(colors)) }
}

/// Pushes each line of the picture to the right by its own number of dots, 0 to 7, from `line` on:
/// one number of `dots` for each line, and with a wave in them the picture waves. Below it the
/// scrolling is as it was when the wave began. Sprites don't move with it.
///
/// It writes the lowest three bits of `$D016`, the VIC's fine scrolling to the side, in every
/// line, and keeps the processor busy like a [`bar`]. One sprite on its lines does no harm; with
/// more, the left edge of some lines comes a little late. Let it move by giving [`Copper::set`]
/// another slice, or the same one at another line. The example `waving_text` is a complete
/// program.
///
/// Panics if a number is greater than 7, if `dots` is empty or has more than 240 numbers, if the
/// wave would go past line 311, or if `line` is below 16; in a `static` the program then doesn't
/// compile.
///
/// ```ignore
/// static WAVE: [u8; 16] = [0, 0, 1, 2, 4, 5, 6, 6, 6, 6, 5, 4, 2, 1, 0, 0];
/// static LIST: Copper<1> = Copper::new([copper::wave(51 + 8 * 10, &WAVE)]); // rows 10 and 11
/// LIST.start();
/// ```
pub const fn wave(line: u16, dots: &'static [u8]) -> Raster {
    let mut i = 0;
    while i < dots.len() {
        assert!(dots[i] < 8, "copper::wave: the dots must be 0 to 7");
        i += 1;
    }
    // SAFETY: the routine is made for it.
    unsafe { Raster::direct_list(line, LIST_LEAD, c64_copper_wave, dots) }
}

/// From `line` on the VIC shows another [`Mode`] (text or single dots, in few or many colours),
/// and takes screen and characters or bitmap from `layout`. So a picture can stand above text,
/// without an empty row in between if `line` is the first line of a row: 51, 59, 67 and so on.
///
/// It writes four registers in one go, in the last cycles of the line before `line` and the first
/// ones of `line`, before the VIC draws its first dots: `$D018` (where screen and characters
/// are), `$DD00` (which 16 KB the VIC sees; the other bits, those of the serial bus, stay as they
/// are), and the mode's bits of `$D011` and `$D016`. The scrolling and the other bits of those two
/// stay as they are. The processor is busy from 9 lines before. [`memory`] changes only where the
/// VIC reads, not the mode.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// The example `title_screen` is a complete program.
///
/// ```ignore
/// use c64::vic::Mode;
/// const PICTURE: VideoLayout = VideoLayout::bitmap(0xC000, 0xE000);
/// static LIST: Copper<2> = Copper::new([
///     copper::mode(40, Mode::Bitmap, PICTURE),
///     copper::mode(51 + 8 * 15, Mode::Text, VideoLayout::START), // ten rows of text
/// ]);
/// LIST.start();
/// ```
pub const fn mode(line: u16, mode: Mode, layout: VideoLayout) -> Raster {
    entry(line, VIDEO_LEAD, c64_copper_mode, [pointers(layout), mode.control1().bits() | mode.control2().bits() | bank(layout)])
}

/// From `line` on the VIC takes the screen and the characters from `layout`: two character sets in
/// one picture, for example, or a second screen for the lower part. The mode stays as it is;
/// [`mode`] changes that, too.
///
/// It writes `$D018` (where screen and characters are) and `$DD00` (which 16 KB the VIC sees; the
/// bits of the serial bus stay as they are) in the last cycles of the line before `line` and the
/// first ones of `line`. The processor is busy from 9 lines before.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// // Small letters above, capitals and graphics below.
/// static LIST: Copper<2> = Copper::new([
///     copper::memory(51, VideoLayout::START),
///     copper::memory(51 + 8 * 12, VideoLayout::text(0x0400, 0x1000)),
/// ]);
/// LIST.start();
/// ```
pub const fn memory(line: u16, layout: VideoLayout) -> Raster {
    entry(line, VIDEO_LEAD, c64_copper_memory, [pointers(layout), bank(layout) | 0x80])
}

/// [`memory`] and [`scroll_y`] in the same line: for a part of the picture that scrolls up and
/// down, and a part with another screen that stands still. Two entries would need 8 lines between
/// them; this one changes both at once. `dots` is the vertical fine scrolling, 0 to 7; 3 is
/// normal. [`scroll_y`] says what a change in the middle of the screen does to the rows.
///
/// Panics if `dots` is greater than 7, or if `line` is below 16 or above 311; in a `static` the
/// program then doesn't compile.
///
/// ```ignore
/// const MAP: VideoLayout = VideoLayout::text(0x0400, 0x1800);
/// const PANEL: VideoLayout = VideoLayout::text(0x0400, 0x1000);
/// static LIST: Copper<2> = Copper::new([
///     copper::memory_and_scroll_y(30, MAP, 5),
///     copper::memory_and_scroll_y(200, PANEL, 3),
/// ]);
/// LIST.start();
/// ```
pub const fn memory_and_scroll_y(line: u16, layout: VideoLayout, dots: u8) -> Raster {
    assert!(dots < 8, "copper::memory_and_scroll_y: dots must be 0 to 7; 3 is normal");
    entry(line, VIDEO_LEAD, c64_copper_memory, [pointers(layout), bank(layout) | dots << 2])
}

/// From `line` on everything is `dots` further to the right, 0 to 7. Sprites stay where they are.
/// For one row that scrolls on its own, as in a scrolling text under a picture that stands still.
///
/// It writes the lowest three bits of `$D016`, the VIC's fine scrolling to the side, between two
/// lines; the other bits (38 or 40 columns, multicolour) stay as they are. To scroll further than
/// 7 dots, move the characters by one place and start again at the other end. [`wave`] gives every
/// line its own number.
///
/// Panics if `dots` is greater than 7, or if `line` is below 16 or above 311; in a `static` the
/// program then doesn't compile.
///
/// ```ignore
/// // Rows 20 to 22 can scroll on their own.
/// static LIST: Copper<2> = Copper::new([copper::scroll_x(51 + 8 * 20, 4), copper::scroll_x(51 + 8 * 23, 0)]);
/// LIST.start();
/// for dots in (0..8).rev() {
///     vic::wait_line(251);
///     LIST.set(0, copper::scroll_x(51 + 8 * 20, dots));
/// }
/// ```
pub const fn scroll_x(line: u16, dots: u8) -> Raster {
    assert!(dots < 8, "copper::scroll_x: dots must be 0 to 7");
    entry(line, LEAD, c64_copper_scroll_x, [dots, 0])
}

/// From `line` on the picture is `dots` further down, 0 to 7. **3 is normal.**
///
/// It writes the lowest three bits of `$D011`, the VIC's fine scrolling up and down; the other
/// bits stay as they are. The VIC begins a row of text where the lowest three bits of the line are
/// equal to `dots`. If you change that in the middle of the screen, the row before it gets longer
/// or shorter. Between line 247 and the last one of the picture nobody sees it: best set it there
/// for the next picture, as in the sample. [`memory_and_scroll_y`] changes the screen in the same
/// moment.
///
/// Panics if `dots` is greater than 7, or if `line` is below 16 or above 311; in a `static` the
/// program then doesn't compile.
///
/// ```ignore
/// static LIST: Copper<1> = Copper::new([copper::scroll_y(255, 3)]);
/// LIST.start();
/// vic::wait_line(251);
/// LIST.set(0, copper::scroll_y(255, 4)); // one dot down
/// ```
pub const fn scroll_y(line: u16, dots: u8) -> Raster {
    assert!(dots < 8, "copper::scroll_y: dots must be 0 to 7; 3 is normal");
    entry(line, LEAD, c64_copper_scroll_y, [dots, 0])
}

/// An entry that does nothing. It keeps a place in the list for one that comes later, with
/// [`Copper::set`]: a flash of colour, a bar that appears. It still follows the rules of the list
/// (8 lines to the next entry), and costs the interrupt, but no waiting.
///
/// Panics if `line` is below 16 or above 311; in a `static` the program then doesn't compile.
///
/// ```ignore
/// static LIST: Copper<1> = Copper::new([copper::nothing(100)]);
/// LIST.start();
/// LIST.set(0, copper::border(100, Color::Red)); // now
/// LIST.set(0, copper::nothing(100)); // and off again
/// ```
pub const fn nothing(line: u16) -> Raster {
    entry(line, LEAD, c64_copper_nothing, [0; 2])
}

const fn pointers(layout: VideoLayout) -> u8 {
    ((layout.screen() >> 6) & 0xF0 | (layout.chars() >> 10) & 0x0E) as u8
}

const fn bank(layout: VideoLayout) -> u8 {
    3 - (layout.screen() >> 14) as u8
}
