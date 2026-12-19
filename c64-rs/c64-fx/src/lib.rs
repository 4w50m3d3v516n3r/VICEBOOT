//! Demo effects: tricks with the VIC-II that its makers never planned, exact to the clock cycle.
//!
//! With the crate `c64` you have it as `c64::fx`.
//!
//! The C64's picture has a frame, the border, and the VIC draws nothing but its colour there: not
//! the text, not the graphics, not even the sprites. In the 1980s people found out that the border
//! is no wall but a switch that the VIC turns on at certain places, and that it forgets to turn it on
//! if a register changes at the right moment. Demos have shown sprites in the border ever since.
//!
//! ```ignore
//! # use c64::prelude::*;
//! // Sprites everywhere below the text, also left and right of it: 40 lines.
//! static TABLE: [Raster; 1] = [fx::open_borders(40)];
//! irq::start_stable_timer();
//! irq::set_rasters(&TABLE);
//! ```
//!
//! The VIC has 8 sprites, but it draws each one again further down if somebody moves it in time:
//! [`Multiplexer`] shows up to 32, sorted from top to bottom, 50 times a second.
//!
//! ```ignore
//! # use c64::prelude::*;
//! static TABLE: [Raster; 1] = [fx::multiplexer(256)];
//! let mut sprites = fx::Multiplexer::new();
//! irq::start_stable_timer();
//! irq::set_rasters(&TABLE);
//! sprites.move_to(20, 100, 150);
//! sprites.show();
//! ```
//!
//! And the VIC reads the colours of a bitmap once in 8 lines, unless somebody makes it read them in
//! every line: [`Fli`] shows FLI and AFLI pictures, with colours of their own for each 4 × 1 or 8 × 1
//! dots. The picture needs all of $C000 to $DFFF: the program begins its stack below.
//!
//! ```ignore
//! # #![no_std]
//! # #![no_main]
//! # use c64::prelude::*;
//! c64::main!(start, stack_top = 0xC000);
//! static TABLE: [Raster; 1] = [fx::fli()];
//! # fn start() {
//! # let file: &'static [u8] = &[0; 17474];
//! fx::Fli::new(file).show();
//! irq::start_stable_timer();
//! irq::set_rasters(&TABLE);
//! # }
//! ```
//!
//! And the VIC begins a row of text wherever the vertical scrolling tells it to: [`fld`] opens a gap of
//! lines in which it begins none, so everything below moves down; [`line_crunch`] squeezes rows into one
//! line each, so everything below moves up. Not a byte moves in memory.
//!
//! ```ignore
//! # use c64::prelude::*;
//! // 20 empty lines above the text, and the scrolling put back for the next picture.
//! static TABLE: [Raster; 2] = [fx::fld(51, 20), copper::scroll_y(258, 3)];
//! irq::start_stable_timer(); // for scroll_y
//! irq::set_rasters(&TABLE);
//! ```
//!
//! And if a row begins in the middle of a line, the VIC reads fewer characters in it: [`vsp`] lets
//! the screen begin further on, sideways, and [`agsp`] at any of its 1024 characters, with a crunch,
//! a gap and VSP together: scrolling in every direction without copying the screen. **On some C64s
//! VSP corrupts memory** (the article *VSP* in the guide explains it): a risk for demos, not for data
//! that must survive.
//!
//! ```ignore
//! # use c64::prelude::*;
//! // The screen begins at its character 517 (counted from 0), the first row at line 76.
//! static TABLE: [Raster; 1] = [fx::agsp(517, 1)];
//! irq::start_stable_timer();
//! irq::set_rasters(&TABLE);
//! ```
//!
//! And some effects need no exact cycle at all, only fast drawing: [`Dycp`] puts every letter of a
//! line of text at its own height, in a character set that it redraws in every picture. [`sine`] and
//! [`sample`] make the waves.
//!
//! ```ignore
//! # use c64::prelude::*;
//! static WAVE: [u8; 256] = fx::sine(20, 20);
//! mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
//! VideoLayout::text(0x8800, 0xA000).apply();
//! let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
//! dycp.show(0x8800, 8);
//! let mut heights = [0u8; 40];
//! fx::sample(&WAVE, 0, 8, &mut heights);
//! dycp.draw(&[65; 40], &heights); // AAAA... on a wave
//! ```
//!
//! Smoother still: [`SineScroller`] gives each of the 320 columns of dots its own height, so the
//! letters bend along the wave. It writes a little program for each letter, draws into one of two
//! character sets while the VIC shows the other, and runs at 25 pictures a second.
//!
//! ```ignore
//! # use c64::prelude::*;
//! static WAVE: [u8; 256] = fx::sine(20, 20);
//! const TEXT: [u8; 40] = screen::codes("LETTERS THAT BEND ALONG A WAVE, BY DOTS!", 0);
//! let area = mem::Region { start: 0xB000, len: 0x1800 };
//! let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, &TEXT, area);
//! scroller.show(0x8800, 8);
//! scroller.draw(&TEXT, 0);
//! VideoLayout::text(0x8800, scroller.flip()).apply();
//! ```
//!
//! And a logo whose lines sway to the side, each one on its own: [`TechTech`] writes it into up to 8
//! character sets, each one 8 dots further right, and the entry [`tech_tech`] changes the set and the
//! fine scrolling in every line of the band. 0 to 63 dots, 50 pictures a second, not a byte of the
//! screen moves.
//!
//! ```ignore
//! # use c64::prelude::*;
//! # static FONT: [u8; 16] = [0; 16];
//! # static LOGO: [u8; 48] = [1; 48];
//! static LIST: Copper<1> = Copper::new([fx::tech_tech(115, 16)]); // rows 8 and 9
//! let mut tech = fx::TechTech::new(&[0xA000, 0xA800, 0xB000, 0xB800], 0x8800);
//! tech.show(&FONT, &LOGO, 24, 8, 5);
//! VideoLayout::text(0x8800, 0xA000).apply();
//! LIST.start();
//! let mut places = [0u8; 16];
//! fx::sample(&fx::sine(15, 15), 0, 4, &mut places);
//! tech.set(&places); // waits for the picture
//! ```
//!
//! A plasma, clouds of colour that flow over the screen: [`Plasma`] writes code for its area that gives
//! each cell `xs[column + shifts[row]] + ys[row] + cycle`, 11 cycles a cell. [`sample`] and
//! [`sample_add`] fill the tables from sine waves.
//!
//! ```ignore
//! # use c64::prelude::*;
//! static WAVE: [u8; 256] = fx::sine(64, 63);
//! let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
//! fx::sample(&WAVE, 0, 5, &mut plasma.xs()[..40]);
//! fx::sample(&WAVE, 64, 7, plasma.ys());
//! fx::sample_add(&WAVE, 0, 3, plasma.ys());
//! plasma.draw(0);
//! ```
//!
//! A rotozoomer: [`Rotozoomer`] turns and scales a tile of 16 × 16 texels under an area of the screen,
//! a texel per cell, 33 cycles a cell.
//!
//! ```ignore
//! # use c64::prelude::*;
//! let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
//! for (i, t) in roto.texture().iter_mut().enumerate() {
//!     *t = if (i ^ i >> 4) & 4 != 0 { 160 } else { 32 };
//! }
//! roto.draw(32, 12, 0x80, 0x80); // 45 degrees, 12/16 of a texel a cell
//! ```
//!
//! Vectors: [`Lines`] draws lines into a canvas of characters numbered down the columns (Bresenham,
//! unrolled; a flat line collects the dots of a byte, 10.5 cycles a dot), [`Matrix`] and [`Projection`] turn
//! 3D points and put them on it in perspective, [`facing`] tells which faces look at the eye, all with tables
//! of squares instead of multiplication ([`mul`]).
//!
//! ```ignore
//! # use c64::prelude::*;
//! static VIEW: fx::Projection = fx::Projection::new(200, [48, 48]);
//! let triangle = [[0i8, -40, 0], [35, 20, 0], [-35, 20, 0]];
//! let mut canvas = fx::Lines::new(0x3000, 12, 12);
//! let mut points = [[0u8; 2]; 3];
//! VIEW.project(&fx::Matrix::turn(0, 40, 0), &triangle, &mut points);
//! canvas.edges(&points, &[[0, 1], [1, 2], [2, 0]]);
//! ```
//!
//! The sprites' version, DYSP: [`open_sides`] opens a band of the screen, without rows of text, in which
//! the side borders are open in every line. Sprites wave through it over the whole width of the
//! picture.
//!
//! ```ignore
//! # use c64::prelude::*;
//! static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);
//! LIST.start();
//! vic::set_sprite_pos(Sprite::S0, 344, 120); // in the right border
//! ```
//!
//! The effects on the beam are entries of a raster table ([`c64_irq::Raster`]); their 6502 code waits
//! for its clock cycle by itself. The drawing effects ([`Dycp`], [`SineScroller`], [`Plasma`],
//! [`Rotozoomer`], [`Lines`]) need no interrupt: the main program calls them. How each one works,
//! with the cycles counted and what it costs: the articles under *Demo effects* in the guide, one for
//! each effect.
//!
//! # Good to know
//!
//! - Call [`irq::start_stable_timer`](c64_irq::start_stable_timer) once before the table starts
//!   (`Copper::start` does it): the entries that need an exact cycle measure their time with it. Each
//!   entry's page says whether it needs it.
//! - An effect works on the lines it names: the next entry of the table can come after them.
//! - The entries are `const fn`s. In a `static` table a wrong argument doesn't compile; built while
//!   the program runs (for `Copper::set`), the same mistake panics.
//! - Effects run in PAL and NTSC machines; where their lines differ, the function says so.

#![no_std]
#![warn(missing_docs)]

use c64_irq::Raster;

mod agsp;
mod dycp;
mod fld;
mod fli;
mod lines;
mod vectors;
mod multiplexer;
mod plasma;
mod roto;
mod sides;
mod sine_scroll;
mod techtech;
mod vsp;
mod wave;
pub use agsp::{AGSP_FIRST_LINE, agsp, agsp_late};
pub use dycp::Dycp;
pub use vsp::{vsp, vsp_late};
pub use wave::{sample, sample_add, sine};
pub use fld::{fld, line_crunch, line_crunch_late};
pub use fli::{Fli, FliKind, fli, fli_late};
pub use lines::Lines;
pub use vectors::{Matrix, Projection, facing, mul};
pub use multiplexer::{MULTIPLEXED, Multiplexer, multiplexer};
pub use plasma::Plasma;
pub use roto::Rotozoomer;
pub use sides::{open_sides, open_sides_late};
pub use sine_scroll::SineScroller;
pub use techtech::{TECH_TECH_LINES, TechTech, tech_tech, tech_tech_late};

unsafe extern "C" {
    safe fn c64_fx_open_borders();
}

/// Writes a 0 into the last byte of the VIC's memory, if it is free: then the opened borders
/// ([`open_borders`]), the band of [`open_sides`] and the gaps of [`fld`] show only the background and the
/// sprites, not a pattern of black dots.
///
/// In those places the VIC has nothing to read, and shows the last byte of its bank: `$3FFF` in the
/// first one, `$7FFF`, `$BFFF` in the next ones. `$3FFF` lies in the middle of many programs, and a
/// program that just writes there destroys itself as soon as it gets that big. So this function looks
/// first. `false`: the byte belongs to the program, its variables, its stack or memory it got with
/// `mem::claim`, or it is `$FFFF`, the processor's interrupt vector: nothing is written, the dots stay. Call it
/// after choosing the bank (`VideoLayout::apply`); memory claimed later may change the byte again.
///
/// ```ignore
/// # use c64::prelude::*;
/// if !fx::clean_gaps() {
///     vic::BACKGROUND0.write(Color::Black); // the dots are black: on black, nobody sees them
/// }
/// ```
pub fn clean_gaps() -> bool {
    let last = c64_sys::vic::bank().base() + 0x3FFF;
    let stack = c64_mem::stack_top() - c64_mem::stack_reserve()..c64_mem::stack_top();
    if last >= 0xE000 || last < c64_mem::program_end() || stack.contains(&last) || c64_mem::is_claimed(last, 1) {
        return false;
    }
    // SAFETY: nobody uses the byte: checked above.
    unsafe { core::ptr::write_volatile(last as *mut u8, 0) };
    true
}

/// The line of [`open_borders`]: its work begins at the end of line 248.
const BORDERS_LINE: u16 = 249;
/// The lines before it in which the interrupt comes (`asm/borders.s`, LEAD).
const BORDERS_LEAD: u8 = 8;

/// The most lines with open side borders for [`open_borders`]: from line 251 to line 47 of the next
/// picture, where the next row of text can begin (PAL; NTSC machines stop after 59, also at line 47:
/// their pictures have only 262 or 263 lines).
///
/// ```ignore
/// // Sprites in the whole border below and above the text.
/// static TABLE: [Raster; 1] = [fx::open_borders(fx::MOST_SIDE_LINES)];
/// ```
pub const MOST_SIDE_LINES: u8 = 109;
/// The same on NTSC machines (`asm/borders.s` stops there).
const NTSC_SIDE_LINES: u8 = 59;

/// An entry that opens the upper and lower border, and with `side_lines` the side borders in so many
/// lines from line 251 on: sprites can be shown there.
///
/// Without the trick, the screen ends at line 250 and the border is drawn below it to the end of
/// the picture, and above the screen to line 50. Opened, the border is gone from line 251 to line
/// 50 of the next picture: what you see there are sprites, and between them the colour of the
/// background. In text mode the VIC also shows the last byte of its memory there (`$3FFF` in the
/// first bank) as a pattern of black dots; with a 0 there ([`clean_gaps`]), or a black background, the
/// area is clean. In bitmap mode it is black.
///
/// With side borders the area also reaches to the left and right edge of the picture. A sprite
/// with X 0 is in the left border, with X 344 in the right one (the screen is X 24 to 343). They
/// stay open for `side_lines` lines: 2 to [`MOST_SIDE_LINES`] (on NTSC machines up to 59, more
/// are left out).
///
/// It costs the main program's time from line 241 to 252, and with side borders to their last
/// line; the table's next entry must come after them. A sprite's Y has 8 bits: on a PAL machine a
/// sprite with Y 10 is drawn at line 11, above the text, and again at line 267, below it.
///
/// The text screen stays as it is. With side borders its last two lines lose their scrolling to the
/// side (`$D016` has 40 columns and no scrolling from line 249 to the end of the side borders, then
/// its old value again). From line 252 on the screen has 25 rows (`$D011` bit 3), whatever it had
/// before: the trick switches to 24 rows in line 249 and back.
///
/// It waits for its cycle with the timer, so it needs
/// [`irq::start_stable_timer`](c64_irq::start_stable_timer) (`Copper::start` starts it). In a picture
/// in which its interrupt came too late (another interrupt held it up) the border stays closed; no
/// counter tells it.
///
/// Panics (in a `const`: doesn't compile) if `side_lines` is 1 or more than [`MOST_SIDE_LINES`].
///
/// The article *Opening the borders* in the guide explains the trick, with its cycles counted.
///
/// ```ignore
/// // Only the upper and lower border.
/// static TABLE: [Raster; 1] = [fx::open_borders(0)];
/// irq::start_stable_timer();
/// irq::set_rasters(&TABLE);
/// ```
pub const fn open_borders(side_lines: u8) -> Raster {
    assert!(side_lines != 1, "fx::open_borders: side borders need at least 2 lines");
    assert!(side_lines <= MOST_SIDE_LINES, "fx::open_borders: side borders for 109 lines at most: then the next picture's text begins");
    // For the table's check, which counts 262 lines to the next picture: on NTSC the routine stops
    // after 59 side lines, at line 47 of the next picture, as on PAL after 109. (Only an entry at line
    // 311 of a PAL machine could come too early.)
    let lines = 2 + if side_lines < NTSC_SIDE_LINES { side_lines } else { NTSC_SIDE_LINES };
    // SAFETY: c64_fx_open_borders is a direct routine (asm/borders.s): it waits with c64_beam_wait,
    // reads its argument at (c64_irq_cur) + 4 and ends with `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(BORDERS_LINE, BORDERS_LEAD, c64_fx_open_borders, [side_lines, 0], lines) }
}
