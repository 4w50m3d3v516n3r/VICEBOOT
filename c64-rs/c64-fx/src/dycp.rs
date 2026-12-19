//! DYCP: each character of a line of text at its own height (`asm/dycp.s`, `docs/sdk/en/effects/dycp.md`).

unsafe extern "C" {
    fn c64_fx_dycp_draw(state: *mut Dycp);
}

/// The columns of the band.
const COLUMNS: usize = 40;

/// A line of text whose characters stand each at its own height, "Different Y Character Position":
/// the classic wavy scroll text of demos. Each picture, every one of the 40 characters can move up
/// or down by any number of lines, smoothly, dot by dot.
///
/// The trick: the VIC shows a band of 2 to 6 rows in which every place has a character code of its
/// own: column c holds the codes `c × rows` to `c × rows + rows − 1`, one below the other. So the dots
/// of a column are one strip of `8 × rows` bytes in the character set, and [`draw`](Dycp::draw) copies
/// each character's 8 bytes into its strip at the height it should have, and clears the bytes it left.
/// No exact cycle, no interrupt: it is drawing, and the VIC shows what was drawn.
///
/// What it needs:
/// - a **character set for the band**, where the VIC can show it (`chars`, 2048 bytes, see
///   [`VideoLayout`](c64_mem::VideoLayout)); the band uses its first `40 × rows` codes, 240 with 6
///   rows. Other text on the screen would show these characters too: give it its own character set
///   with a raster split, or keep the rest of the screen empty.
/// - a **font** in RAM that the processor can read (`font`, at a multiple of 256): 8 bytes for each
///   screen code, as in the C64's own character set. `mem::copy_char_rom` makes one.
/// - [`show`](Dycp::show) once, which clears the band's character set and writes its codes into the
///   screen; the colours of the band's places are yours (colour RAM).
///
/// [`draw`](Dycp::draw) takes 8,952 cycles for 40 characters that stand still, 10,392 when they move
/// one line, 13,952 when all of them jump (measured: `fx_dycp`), half to two thirds of a PAL picture
/// (19,656 cycles). Draw when the beam has left the band (`vic::wait_line`) and be done before it comes
/// again, so that no picture shows a half-drawn band. The example `dycp` does that on NTSC too, with a
/// gentle wave (a few lines from picture to picture): the test `fx_dycp` checks its schedule on all
/// three machines. Not for an interrupt while the main program draws: the routine writes into its own
/// code. The `Dycp` itself is 50 bytes. Letters that bend with every column of dots:
/// [`SineScroller`](crate::SineScroller).
///
/// The article *DYCP* in the guide explains it, and how the example learned its schedule.
///
/// ```ignore
/// # use c64::prelude::*;
/// // A band of 6 rows from row 8 on; the font is a copy of the C64's characters.
/// mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000);
/// VideoLayout::text(0x8800, 0xA000).apply();
/// let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
/// dycp.show(0x8800, 8);
/// let text = [65u8; 40]; // AAAA... (capitals are 65 to 90 in this font)
/// let mut heights = [0u8; 40];
/// for (c, h) in heights.iter_mut().enumerate() {
///     *h = (c as u8 * 3) % 41; // a slope, 0 to 40 lines down
/// }
/// vic::wait_line(250);
/// dycp.draw(&text, &heights);
/// ```
#[repr(C)]
pub struct Dycp {
    strips: u16,
    stride: u8,
    limit: u8,
    font: u16,
    text: *const u8,
    heights: *const u8,
    old: [u8; COLUMNS],
}

impl Dycp {
    /// A band of `rows` rows (2 to 6) drawn into the character set at `chars`, with the characters of
    /// the font at `font`. The heights go from 0 to [`lowest`](Dycp::lowest), `8 × rows − 8` lines.
    ///
    /// `new` writes nothing: [`show`](Dycp::show) prepares the band.
    ///
    /// Panics (in a `const`: doesn't compile) if `rows` isn't 2 to 6, or if `font` doesn't begin at a
    /// multiple of 256 or is 0.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// mem::copy_char_rom(mem::CharSet::LowerUpper, 0x8000); // the font: a copy of the ROM's
    /// let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);      // the band's characters at $A000
    /// ```
    pub const fn new(chars: u16, rows: u8, font: u16) -> Dycp {
        assert!(rows >= 2 && rows <= 6, "fx::Dycp: 2 to 6 rows (40 columns of 6 rows take 240 of the 256 characters)");
        assert!(font % 256 == 0 && font >= 256, "fx::Dycp: the font must begin at a multiple of 256 ($xx00)");
        Dycp { strips: chars, stride: 8 * rows, limit: 8 * rows - 8, font, text: core::ptr::null(), heights: core::ptr::null(), old: [0; COLUMNS] }
    }

    /// The rows of the band.
    ///
    /// ```ignore
    /// assert_eq!(fx::Dycp::new(0xA000, 4, 0x8000).rows(), 4);
    /// ```
    pub const fn rows(&self) -> u8 {
        self.stride / 8
    }

    /// The lowest place of a character: `8 × rows − 8` lines below the band's top; heights below it
    /// count as this one.
    ///
    /// ```ignore
    /// assert_eq!(fx::Dycp::new(0xA000, 6, 0x8000).lowest(), 40);
    /// ```
    pub const fn lowest(&self) -> u8 {
        self.limit
    }

    /// Clears the band's character set and writes its codes into rows `row` to `row + rows − 1` of
    /// the screen at `screen`: all characters stand at height 0, and they are empty.
    ///
    /// Call it once, before the first [`draw`](Dycp::draw), and again when the band moves to other rows.
    ///
    /// Panics if the band would end below row 24, or if the character set or the screen's rows would
    /// lie in the program or its stack (`mem::check_target`).
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
    /// dycp.show(0x8800, 8); // rows 8 to 13
    /// ```
    pub fn show(&mut self, screen: u16, row: u8) {
        let rows = self.rows();
        assert!(row as u16 + rows as u16 <= 25, "fx::Dycp::show: the band must end in row 24 at most");
        let len = COLUMNS as u16 * self.stride as u16;
        c64_mem::check_target(self.strips, len);
        c64_mem::check_target(screen + 40 * row as u16, 40 * rows as u16);
        // SAFETY: checked above: neither lies in the program or its stack.
        unsafe {
            core::ptr::write_bytes(self.strips as *mut u8, 0, len as usize);
            for r in 0..rows {
                let line = (screen + 40 * (row + r) as u16) as *mut u8;
                for c in 0..COLUMNS as u8 {
                    line.add(c as usize).write_volatile(c * rows + r);
                }
            }
        }
        self.old = [0; COLUMNS];
    }

    /// Draws the 40 characters of `text` (screen codes) at their `heights` (lines below the band's
    /// top, 0 to [`lowest`](Dycp::lowest); higher ones count as `lowest`): each one where its height
    /// says, the old places cleared. 8,952 to 13,952 cycles (see [`Dycp`]): call it when the beam has
    /// left the band. [`sample`](crate::sample) makes the heights from a wave.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
    /// let text = screen::codes("     HELLO, WORLD OF THE C64!           ", 0);
    /// let heights = [20u8; 40]; // all in the middle
    /// dycp.draw(&text, &heights);
    /// ```
    pub fn draw(&mut self, text: &[u8; COLUMNS], heights: &[u8; COLUMNS]) {
        self.text = text.as_ptr();
        self.heights = heights.as_ptr();
        // SAFETY: the state lays out what asm/dycp.s reads; the strips were checked by `new`'s caller
        // through `show` (or lie in memory the program owns), and the routine writes only into them.
        unsafe { c64_fx_dycp_draw(self) }
    }
}
