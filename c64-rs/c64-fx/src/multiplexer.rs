//! The sprite multiplexer: more sprites than the VIC has (`asm/mux.s`, `docs/sdk/en/effects/multiplexer.md`).

use c64_gfx::Shapes;
use c64_irq::Raster;
use c64_mem::VideoLayout;
use c64_sys::vic::Color;

unsafe extern "C" {
    safe fn c64_fx_mux_irq();
    fn c64_fx_mux_init(screen_high: u8);
    fn c64_fx_mux_update(screen_high: u8) -> u8;
    static mut c64_fx_mux_x: [u8; MULTIPLEXED as usize];
    static mut c64_fx_mux_xhi: [u8; MULTIPLEXED as usize];
    static mut c64_fx_mux_y: [u8; MULTIPLEXED as usize];
    static mut c64_fx_mux_ptr: [u8; MULTIPLEXED as usize];
    static mut c64_fx_mux_color: [u8; MULTIPLEXED as usize];
    static mut c64_fx_mux_late: u8;
}

/// How many sprites a [`Multiplexer`] has: 0 to 31.
///
/// ```ignore
/// let mut sprites = fx::Multiplexer::new();
/// for n in 0..fx::MULTIPLEXED {
///     sprites.set_color(n, Color::Yellow);
/// }
/// ```
pub const MULTIPLEXED: u8 = 32;

/// The line of [`multiplexer`]'s entry; its interrupt comes 8 lines earlier, at line 8, where it writes the first 8 sprites.
const MUX_LINE: u16 = 16;
const MUX_LEAD: u8 = 8;
/// A Y that means "not shown" (`asm/mux.s`, HIDDEN).
const HIDDEN: u8 = 255;

/// The entry of the raster table that shows the sprites of the [`Multiplexer`]. Its work begins at line 8, above
/// the screen, and goes on down to the line `end`: from there on the table can have its next entry (a score
/// panel, music). Below `end` it doesn't change sprites any more: there you only see sprites from the upper 8
/// of a picture, if they are there. 256 lets the sprites go down to the lower border.
///
/// Panics (in a `const`: doesn't compile) if `end` isn't 40 to 256.
///
/// Call [`irq::start_stable_timer`](c64_irq::start_stable_timer) once before [`irq::set_rasters`](c64_irq::set_rasters)
/// with this entry: its routine waits for the exact cycle of a line with that timer, and `set_rasters` stops the
/// program with a message if the timer doesn't run.
///
/// The interrupt's share of the time, measured with a counting loop (test `fx_mux`): with nothing to
/// show the main program keeps 97.6 % of an ordinary picture's time on PAL, with 32 sprites in 4 rows
/// of 8 it keeps 68.2 % (62.8 % on NTSC), what the VIC takes for drawing the sprites included.
///
/// ```ignore
/// // Sprites down to the last line of the screen, the music below.
/// extern "C" fn play_music() { /* sound::... */ }
/// static TABLE: [Raster; 2] = [fx::multiplexer(256), Raster::new(260, play_music)];
/// ```
pub const fn multiplexer(end: u16) -> Raster {
    assert!(end >= 40 && end <= 256, "fx::multiplexer: the end must be line 40 to 256");
    let bottom = if end > 255 { 255 } else { end as u8 };
    // From line 16 to `end`, and the write that began just above it (3 lines).
    let lines = (end - MUX_LINE) as u8 + 3;
    // SAFETY: c64_fx_mux_irq is a direct routine (asm/mux.s): it reads its argument at (c64_irq_cur) + 4,
    // asks for its next calls with `jmp c64_irq_again`, always before `end`, and ends with `jmp c64_irq_next`.
    unsafe { Raster::direct_lines(MUX_LINE, MUX_LEAD, c64_fx_mux_irq, [bottom, 0], lines) }
}

/// 32 sprites on the screen, where the VIC itself has only 8: the classic trick of action games.
///
/// The VIC draws a sprite on the 21 lines below its place. Below them it can draw it once more, somewhere else, if
/// somebody has changed its place, its shape and its colour in time. The multiplexer does that in a raster
/// interrupt: it sorts the sprites by their height, gives the upper 8 to the VIC's 8 sprites, and each further one to
/// the VIC's sprite that has just finished the one 8 places above it.
///
/// ```ignore,picture
/// screen::clear();
/// static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
/// let ball = Shapes::load(&BALL);
/// let mut sprites = fx::Multiplexer::new();
/// static TABLE: [Raster; 1] = [fx::multiplexer(256)];
/// irq::start_stable_timer(); // the multiplexer's entry waits for its cycle with the stable timer
/// irq::set_rasters(&TABLE);
/// for n in 0..24 {
///     sprites.set_shape(n, ball, 0);
///     sprites.set_color(n, Color::Yellow);
///     sprites.move_to(n, 40 * (n as i16 % 6), 40 * (n as i16 / 6)); // rows 40 lines apart: all fit
/// }
/// assert_eq!(sprites.show(), 24); // rows 30 lines apart would show 23: what it leaves out is below
/// ```
///
/// Places count as for an [`Actor`](c64_gfx::Actor): `x` from the left edge of the screen, `y` from its upper edge.
/// A sprite can also be in the border: `x` from -23 to 343, `y` from -50 to 204.
///
/// What the multiplexer leaves out: where more than 8 sprites meet on the same line, the ones further down; and a
/// sprite that comes so close below the one 8 places above it that there is no time to change the VIC's sprite. You
/// see it again when it has moved on; [`show`](Self::show) tells you how many are on the screen. The sprites share
/// the settings of the VIC's sprites that are the same for all of them in this way: multicolour, the two colours for
/// it, wide and tall, in front of or behind the text.
///
/// Memory: the sprites' places, shapes and colours (5 bytes each) and two buffers for the interrupt
/// are in the crate's memory, not in the `Multiplexer`: there is one multiplexer, and
/// [`new`](Self::new) starts it afresh. The sprite pointers are those of the screen that
/// [`VideoLayout`] names.
///
/// The article *The multiplexer* in the guide explains the sort, the plan and the cycles behind what
/// it leaves out.
pub struct Multiplexer {
    _only_one: (),
}

impl Multiplexer {
    /// The multiplexer, with all sprites hidden. Load the [`Shapes`] before: they can move the text to another place,
    /// and the multiplexer must know the screen. Put [`multiplexer`] into the raster table, then you see the sprites
    /// after [`show`](Self::show).
    ///
    /// Panics if the screen is at $D000-$DFFF, where the processor sees the chips and can't write the
    /// sprite pointers.
    ///
    /// ```ignore
    /// let mut sprites = fx::Multiplexer::new();
    /// ```
    pub fn new() -> Multiplexer {
        // SAFETY: the interrupt only reads the buffers c64_fx_mux_init sets; if it runs, it shows nothing.
        unsafe { c64_fx_mux_init(screen_high()) };
        Multiplexer { _only_one: () }
    }

    /// Moves sprite `n` (0 to 31) to this place. Outside of what the VIC can show it is hidden.
    ///
    /// Panics if there is no sprite `n`.
    ///
    /// ```ignore
    /// let mut sprites = fx::Multiplexer::new();
    /// sprites.move_to(0, 160, 100); // in the middle of the screen
    /// sprites.show();
    /// ```
    pub fn move_to(&mut self, n: u8, x: i16, y: i16) {
        let n = index(n);
        let visible = x > -24 && x < 344 && y >= -50 && y < 205;
        let (vx, vy) = if visible { ((x + 24) as u16, (y + 50) as u8) } else { (0, HIDDEN) };
        // SAFETY: only the main program uses these, in c64_fx_mux_update.
        unsafe {
            c64_fx_mux_x[n] = vx as u8;
            c64_fx_mux_xhi[n] = if vx > 255 { 0xFF } else { 0 }; // a mask (asm/mux.s)
            c64_fx_mux_y[n] = vy;
        }
    }

    /// Hides sprite `n`, till the next [`move_to`](Self::move_to). Like every change, it shows from the
    /// next [`show`](Self::show) on.
    ///
    /// Panics if there is no sprite `n`.
    ///
    /// ```ignore
    /// let mut sprites = fx::Multiplexer::new();
    /// sprites.move_to(3, 100, 100);
    /// sprites.hide(3); // gone again
    /// sprites.show();
    /// ```
    pub fn hide(&mut self, n: u8) {
        let n = index(n);
        // SAFETY: as in move_to.
        unsafe { c64_fx_mux_y[n] = HIDDEN };
    }

    /// Sprite `n` gets shape `frame` of `shapes`.
    ///
    /// Panics if there is no sprite `n` or no such shape.
    ///
    /// ```ignore
    /// static WALK: [[u8; 63]; 2] = [[0xF0; 63], [0x0F; 63]];
    /// let walk = Shapes::load(&WALK);
    /// let mut sprites = fx::Multiplexer::new();
    /// sprites.set_shape(0, walk, 1);
    /// ```
    pub fn set_shape(&mut self, n: u8, shapes: Shapes, frame: u8) {
        let n = index(n);
        // SAFETY: as in move_to.
        unsafe { c64_fx_mux_ptr[n] = shapes.pointer(frame) };
    }

    /// Sprite `n` gets this colour, one of the 16 (`$D027` to `$D02E` for the VIC's sprite that shows
    /// it), from the next [`show`](Self::show) on.
    ///
    /// Panics if there is no sprite `n`.
    ///
    /// ```ignore
    /// let mut sprites = fx::Multiplexer::new();
    /// sprites.set_color(0, Color::Red);
    /// ```
    pub fn set_color(&mut self, n: u8, color: Color) {
        let n = index(n);
        // SAFETY: as in move_to.
        unsafe { c64_fx_mux_color[n] = color as u8 };
    }

    /// Shows everything set so far from the next picture on, and tells how many of the sprites can be shown. Call it
    /// once per picture, after `vic::wait_frames(1)` or whenever you have moved them. For 32 sprites it takes about
    /// 10,000 cycles, half a picture, when their order from top to bottom has changed little since the last time:
    /// about 55 for each in the sort, 260 to plan its write; when their order is reversed, the sort's
    /// worst case, 23,001 (measured: test `fx_mux`).
    ///
    /// Panics if the screen is at $D000-$DFFF, where the processor sees the chips and can't write the
    /// sprite pointers.
    ///
    /// ```ignore
    /// let mut sprites = fx::Multiplexer::new();
    /// sprites.move_to(0, 160, 100);
    /// assert_eq!(sprites.show(), 1);
    /// ```
    pub fn show(&mut self) -> u8 {
        // SAFETY: c64_fx_mux_update fills the buffer that the interrupt doesn't read (asm/mux.s).
        unsafe { c64_fx_mux_update(screen_high()) }
    }

    /// How often a sprite was written too late for its place since [`new`](Self::new): then it was missing in a
    /// picture. The multiplexer leaves out the sprites for which that could happen; for tests, and if other
    /// interrupts take long.
    ///
    /// ```ignore
    /// let sprites = fx::Multiplexer::new();
    /// assert_eq!(sprites.late(), 0);
    /// ```
    pub fn late(&self) -> u8 {
        // SAFETY: one byte, read once.
        unsafe { core::ptr::read_volatile(&raw const c64_fx_mux_late) }
    }
}

impl Default for Multiplexer {
    fn default() -> Self {
        Multiplexer::new()
    }
}

fn index(n: u8) -> usize {
    assert!(n < MULTIPLEXED, "fx::Multiplexer: there are sprites 0 to 31");
    n as usize
}

/// The high byte of the sprite pointers' address (screen + $3F8).
fn screen_high() -> u8 {
    let screen = VideoLayout::current().screen();
    assert!(screen >> 12 != 0xD, "fx::Multiplexer: the screen can't be at $D000-$DFFF: the chips are there for the processor");
    ((screen + 0x3F8) >> 8) as u8
}
