//! A rotozoomer in characters: a texture of 16 × 16 texels, turned and scaled, a texel per cell
//! (`asm/roto.s`, `docs/sdk/en/effects/rotozoomer.md`).

use c64_mem::Region;

/// What `c64_fx_roto_make` needs (asm/roto.s, its offsets).
#[repr(C)]
struct Make {
    target: u16,
    area: u8,
    columns: u8,
    rows: u8,
}

/// What `c64_fx_roto_draw` needs (asm/roto.s, its offsets).
#[repr(C)]
struct Draw {
    sin: u8,
    cos: u8,
    step: u8,
    u: u8,
    v: u8,
    hc: u8,
    hr: u8,
    area: u8,
    columns: u8,
    fill: u8,
}

unsafe extern "C" {
    fn c64_fx_roto_make(make: *const Make) -> u16;
    fn c64_fx_roto_draw(draw: *const Draw);
}

/// The work area's parts (asm/roto.s).
const TEXTURE: u16 = 0x000;
const CODE: u16 = 0x260;

/// A sine of 256 steps, 1 to 255 around 128: minus 128, ±127.
static SINE: [u8; 256] = crate::sine(128, 127);

/// A rotozoomer: a texture of 16 × 16 texels, turned to any angle and scaled, fills an area of the
/// screen, a texel per cell. The texture repeats in all directions, like tiles on a floor.
///
/// The texels are the bytes written: screen codes (with a character set of solid colours or shades, it
/// looks like a picture of big dots) or colours, for the colour RAM. [`new`](Rotozoomer::new) writes
/// a routine for the area: 33 cycles a cell, 1,380 a row of 40. A full screen takes 37,920 cycles,
/// more than a picture: draw into a screen that the VIC doesn't show, then show it (the example
/// `rotozoomer` does, 25 pictures a second with 40 × 18 cells, 30 on NTSC).
///
/// Memory: the work area, [`needs`](Rotozoomer::needs) bytes at a multiple of 256 (6,214 for a whole
/// screen), and the cells themselves. [`new`](Rotozoomer::new) writes the code once: about 95,000
/// cycles for 40 × 25 cells (measured: `fx_roto`). Two rotozoomers, each with its own screen and
/// area, take turns for a picture without tearing.
///
/// The article *Rotozoomer* in the guide explains the two additions a cell, and the measurements.
///
/// ```ignore
/// # use c64::prelude::*;
/// let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
/// for (i, t) in roto.texture().iter_mut().enumerate() {
///     *t = if (i ^ i >> 4) & 8 != 0 { 160 } else { 32 }; // a chessboard of 8 × 8 texels
/// }
/// roto.draw(32, 24, 0x80, 0x80); // 45 degrees, 1.5 texels a cell, around the texture's middle
/// ```
pub struct Rotozoomer {
    area: Region,
    end: u16,
    columns: u8,
    rows: u8,
}

impl Rotozoomer {
    /// The bytes of work area that `columns` × `rows` cells need: 608 for the texture and the tables,
    /// for each group of 6 rows 23 a column and 1 more, and 40 a row for the driver. For the sizes of
    /// [`new`](Rotozoomer::new), 40 × 25 at most, that is 6,214 at most; a size whose bytes would pass
    /// 65,535 panics (in a `const`: doesn't compile).
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// assert_eq!(fx::Rotozoomer::needs(40, 25), 0x260 + 5 * (40 * 23 + 1) + 25 * 40 + 1);
    /// ```
    pub const fn needs(columns: u8, rows: u8) -> u16 {
        let groups = (rows as u16).div_ceil(6);
        CODE + groups * (columns as u16 * 23 + 1) + rows as u16 * 40 + 1
    }

    /// A rotozoomer of `columns` × `rows` cells (1 to 40, 1 to 25), the top left one at `target`, the
    /// rows 40 bytes apart: in a screen or in the colour RAM.
    ///
    /// `area` is RAM that the processor sees, at a multiple of 256, at least
    /// [`needs`](Rotozoomer::needs) bytes long: the texture, tables and the code that `new` writes.
    /// The texture begins with zeros: fill it with [`texture`](Rotozoomer::texture).
    ///
    /// Panics if a size is out of range, if the area doesn't begin at a multiple of 256 or is too
    /// small, or if the area or the cells would overwrite the program or its stack.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// // Rows 3 to 22 of the screen at $0400.
    /// let roto = fx::Rotozoomer::new(0x0400 + 3 * 40, 40, 20, mem::claim_under_kernal().region());
    /// ```
    pub fn new(target: u16, columns: u8, rows: u8, area: Region) -> Rotozoomer {
        assert!(columns >= 1 && columns <= 40, "fx::Rotozoomer: 1 to 40 columns");
        assert!(rows >= 1 && rows <= 25, "fx::Rotozoomer: 1 to 25 rows");
        assert!(area.start % 256 == 0 && area.start >= 256, "fx::Rotozoomer: the work area must begin at a multiple of 256 ($xx00)");
        let needs = Self::needs(columns, rows);
        assert!(area.len >= needs, "fx::Rotozoomer: the work area is too small, see Rotozoomer::needs");
        c64_mem::check_target(area.start, needs);
        c64_mem::check_target(target, 40 * (rows as u16 - 1) + columns as u16);
        // SAFETY: the area's texture, checked above.
        unsafe { core::ptr::write_bytes(area.start as *mut u8, 0, 256) };
        let make = Make { target, area: (area.start >> 8) as u8, columns, rows };
        // SAFETY: the routine writes the NIB page and `needs - CODE` bytes from area + CODE on.
        let end = unsafe { c64_fx_roto_make(&make) };
        Rotozoomer { area, end, columns, rows }
    }

    /// The texture: texel `(u, v)` (0 to 15 each) at `16 × v + u`.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
    /// roto.texture()[16 * 7 + 7] = 81; // a ball in the middle
    /// ```
    pub fn texture(&mut self) -> &mut [u8; 256] {
        // SAFETY: the area's first page, which only this rotozoomer uses.
        unsafe { &mut *((self.area.start + TEXTURE) as *mut [u8; 256]) }
    }

    /// Writes all cells: the texture turned by `angle` (256 to a full turn, against the clock as the
    /// screen shows it), scaled so that a cell moves `step` sixteenths of a texel (16: a texel a cell;
    /// 4: a texel covers 4 × 4 cells; 1 to 127), its point `(u, v)` (in sixteenths of a texel, 0 to 255:
    /// the texture wraps) in the area's middle cell (to 2/16 of a texel: the routine takes the way there
    /// from its tables, high bytes only).
    ///
    /// 33 cycles a cell, 60 a row, 59 a column, and about 1,050 for the rest (measured). Not from an
    /// interrupt while the main program draws (the routine writes into its own code).
    ///
    /// Panics if `step` is 0 or above 127.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # let mut roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x1900 });
    /// let mut angle = 0u8;
    /// loop {
    ///     roto.draw(angle, 12, 0x80, 0x80);
    ///     angle = angle.wrapping_add(1);
    /// }
    /// ```
    pub fn draw(&mut self, angle: u8, step: u8, u: u8, v: u8) {
        assert!(step >= 1 && step <= 127, "fx::Rotozoomer::draw: a step of 1 to 127");
        // Sine and cosine as signed bytes, -127 to 127; the routine multiplies (asm/roto.s: in Rust the
        // steps and the middle cost 2,700 cycles a picture, in assembly about 1,000).
        let sin = SINE[angle as usize].wrapping_sub(128);
        let cos = SINE[angle.wrapping_add(64) as usize].wrapping_sub(128);
        let draw = Draw { sin, cos, step, u, v, hc: self.columns / 2, hr: self.rows / 2, area: (self.area.start >> 8) as u8, columns: self.columns, fill: self.columns.max(self.rows / 2 + 1) };
        // SAFETY: the code and tables that `new` wrote into the area.
        unsafe { c64_fx_roto_draw(&draw) }
    }

    /// The bytes of the work area after the code, free for other uses.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let roto = fx::Rotozoomer::new(0x0400, 40, 25, mem::Region { start: 0x4000, len: 0x2000 });
    /// assert_eq!(roto.free(), 0x2000 - fx::Rotozoomer::needs(40, 25));
    /// ```
    pub fn free(&self) -> u16 {
        (self.area.end() - self.end as u32) as u16
    }
}
