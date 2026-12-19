//! Plasma: a value for every cell of an area of the screen, from waves along its lines and its rows,
//! written by code made for the area (`asm/plasma.s`, `docs/sdk/en/effects/plasma.md`).

use c64_mem::Region;

/// What `c64_fx_plasma_make` needs (asm/plasma.s, its offsets).
#[repr(C)]
struct Make {
    target: u16,
    area: u8,
    columns: u8,
    rows: u8,
    palette: u8,
}

unsafe extern "C" {
    fn c64_fx_plasma_make(make: *const Make) -> u16;
    fn c64_fx_plasma_draw(cycle: u8, area: u8);
}

/// The work area's parts (asm/plasma.s).
const XS: u16 = 0x000;
const PALETTE: u16 = 0x100;
const YS: u16 = 0x200;
const SHIFTS: u16 = 0x220;
const CODE: u16 = 0x240;

/// A plasma: the colours (or characters) of an area of the screen flow like clouds, 50 times a second.
///
/// Each cell gets a value from three tables that the main program fills, best with [`sample`](crate::sample)
/// and [`sample_add`](crate::sample_add) from sine waves:
///
/// - [`xs`](Plasma::xs): 256 values along a line;
/// - [`ys`](Plasma::ys): a value for each row;
/// - [`shifts`](Plasma::shifts): for each row, where in `xs` its first cell reads.
///
/// The cell in row `r` and column `c` gets `v = xs[c + shifts[r]] + ys[r] + cycle` (wrapping at 256),
/// and the byte written is `v` itself, or `palette[v]` with a palette. Where a cell's sum passes 255,
/// the cell to its right gets one more: the routine saves the `CLC` (2 cycles of 11).
///
/// [`new`](Plasma::new) writes a routine without loops for the area: 11 cycles a cell, 17 with a
/// palette. All 1,000 cells of the screen take 11,486 cycles (12,217 with the VIC's bad lines, measured on
/// old NTSC): 50 or 60 pictures a second on every C64. Through a palette 17,486 (18,560): on PAL only.
/// Start below the screen (line 251), and every row is written between two showings.
/// `shifts[r] + columns` must not pass 256: beyond it the cells read the palette's page (and take a
/// cycle more).
///
/// Memory: the work area, [`needs`](Plasma::needs) bytes at a multiple of 256 (8,877 for a whole
/// screen of codes, 12,877 through a palette), and the cells themselves. [`new`](Plasma::new) writes
/// the code once: about 151,000 cycles for 40 × 25 cells, 195,000 with a palette (measured:
/// `fx_plasma`).
///
/// The article *Plasma* in the guide explains the code without loops, the measurements, and why
/// drawing from line 251 doesn't tear.
///
/// ```ignore
/// # use c64::prelude::*;
/// static WAVE: [u8; 256] = fx::sine(64, 63);
/// let area = mem::Region { start: 0x4000, len: 0x2400 };
/// let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, area); // screen codes: 8,877 bytes of work area
/// fx::sample(&WAVE, 0, 5, &mut plasma.xs()[..80]);
/// fx::sample(&WAVE, 64, 9, plasma.ys());
/// fx::sample(&WAVE, 0, 2, plasma.shifts());
/// plasma.draw(0);
/// ```
pub struct Plasma {
    area: Region,
    end: u16,
    rows: u8,
}

impl Plasma {
    /// The bytes of work area a plasma of `columns` × `rows` cells needs: 576 for the tables, 12 a row
    /// and 8 a cell (12 with a palette) of code. For the sizes of [`new`](Plasma::new), 40 × 25 at
    /// most, that is 12,877 bytes at most; a size whose bytes would pass 65,535 panics (in a `const`:
    /// doesn't compile).
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// assert_eq!(fx::Plasma::needs(40, 25, true), 0x240 + 25 * 12 + 1000 * 12 + 1);
    /// ```
    pub const fn needs(columns: u8, rows: u8, palette: bool) -> u16 {
        let cell = if palette { 12 } else { 8 };
        CODE + rows as u16 * (12 + columns as u16 * cell) + 1
    }

    /// A plasma of `columns` × `rows` cells (1 to 40, 1 to 25), the top left one at `target`, the rows
    /// 40 bytes apart: in a screen (the values are screen codes) or in the colour RAM at `$D800` (the
    /// values are colours; use a palette). With `palette` each value is looked up in it, and
    /// [`palette`](Plasma::palette) can change it later.
    ///
    /// `area` is RAM that the processor sees, at a multiple of 256, at least
    /// [`needs`](Plasma::needs) bytes long: the tables and the code that `new` writes. The tables
    /// begin with zeros.
    ///
    /// Panics if a size is out of range, if the area doesn't begin at a multiple of 256 or is too
    /// small, or if the area or the cells would overwrite the program or its stack.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// static COLOURS: [u8; 256] = [0; 256];
    /// let area = mem::claim_under_kernal().region();
    /// // Colours for the left half of the screen, rows 5 to 19.
    /// let plasma = fx::Plasma::new(0xD800 + 5 * 40, 20, 15, Some(&COLOURS), area);
    /// ```
    pub fn new(target: u16, columns: u8, rows: u8, palette: Option<&[u8; 256]>, area: Region) -> Plasma {
        assert!(columns >= 1 && columns <= 40, "fx::Plasma: 1 to 40 columns");
        assert!(rows >= 1 && rows <= 25, "fx::Plasma: 1 to 25 rows");
        assert!(area.start % 256 == 0 && area.start >= 256, "fx::Plasma: the work area must begin at a multiple of 256 ($xx00)");
        let needs = Self::needs(columns, rows, palette.is_some());
        assert!(area.len >= needs, "fx::Plasma: the work area is too small, see Plasma::needs");
        c64_mem::check_target(area.start, needs);
        c64_mem::check_target(target, 40 * (rows as u16 - 1) + columns as u16);
        // SAFETY: the area's tables, checked above.
        unsafe { core::ptr::write_bytes(area.start as *mut u8, 0, CODE as usize) };
        let mut plasma = Plasma { area, end: 0, rows };
        if let Some(p) = palette {
            plasma.palette().copy_from_slice(p);
        }
        let make = Make { target, area: (area.start >> 8) as u8, columns, rows, palette: palette.is_some() as u8 };
        // SAFETY: the routine writes `needs` bytes from area + CODE on, checked above.
        plasma.end = unsafe { c64_fx_plasma_make(&make) };
        plasma
    }

    /// The values along a line: the cell in column `c` of row `r` reads `xs[c + shifts[r]]`. Fill it
    /// with [`sample`](crate::sample) as far as `columns` plus the largest shift; the next
    /// [`draw`](Plasma::draw) reads it. It lies in the work area's first page.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # static WAVE: [u8; 256] = fx::sine(64, 63);
    /// # let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
    /// fx::sample(&WAVE, 0, 3, &mut plasma.xs()[..72]); // 40 columns, shifts up to 32
    /// ```
    pub fn xs(&mut self) -> &mut [u8; 256] {
        // SAFETY: the area's first page, which only this plasma uses.
        unsafe { &mut *((self.area.start + XS) as *mut [u8; 256]) }
    }

    /// The value of each row, added to its cells: `rows` places, in the work area.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # static WAVE: [u8; 256] = fx::sine(64, 63);
    /// # let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
    /// fx::sample(&WAVE, 0, 4, plasma.ys());
    /// ```
    pub fn ys(&mut self) -> &mut [u8] {
        // SAFETY: `rows` bytes of the area's Y table (32 places).
        unsafe { core::slice::from_raw_parts_mut((self.area.start + YS) as *mut u8, self.rows as usize) }
    }

    /// Where each row's first cell reads in [`xs`](Plasma::xs): the rows slide along the line, and
    /// the plasma bends. 0 to `256 - columns`.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
    /// static BEND: [u8; 256] = fx::sine(16, 16);
    /// fx::sample(&BEND, 0, 8, plasma.shifts());
    /// ```
    pub fn shifts(&mut self) -> &mut [u8] {
        // SAFETY: `rows` bytes of the area's S table (32 places).
        unsafe { core::slice::from_raw_parts_mut((self.area.start + SHIFTS) as *mut u8, self.rows as usize) }
    }

    /// The palette: the byte written for each value, if `new` got one (else it isn't read).
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # static COLOURS: [u8; 256] = [0; 256];
    /// # let mut plasma = fx::Plasma::new(0xD800, 40, 25, Some(&COLOURS), mem::Region { start: 0x4000, len: 0x3400 });
    /// plasma.palette()[0] = Color::White as u8;
    /// ```
    pub fn palette(&mut self) -> &mut [u8; 256] {
        // SAFETY: the area's second page, which only this plasma uses.
        unsafe { &mut *((self.area.start + PALETTE) as *mut [u8; 256]) }
    }

    /// Writes all cells: `cycle` is added to every value, so the colours run through the plasma
    /// without new tables. 11 cycles a cell (17 with a palette), 18 a row: 11,486 cycles for 40 × 25
    /// cells (see [`Plasma`], also for why it should start at line 251, below the screen).
    ///
    /// Not from an interrupt while the main program draws (the routine writes its own jump).
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// # let mut plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x2400 });
    /// let mut t = 0u8;
    /// loop {
    ///     vic::wait_line(251); // below the screen: no cell is written while the VIC shows it
    ///     plasma.draw(t);
    ///     t = t.wrapping_add(1);
    /// }
    /// ```
    pub fn draw(&mut self, cycle: u8) {
        // SAFETY: the code that `new` wrote into the area.
        unsafe { c64_fx_plasma_draw(cycle, (self.area.start >> 8) as u8) }
    }

    /// The bytes of the work area after the code, free for other uses.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let plasma = fx::Plasma::new(0x0400, 40, 25, None, mem::Region { start: 0x4000, len: 0x4000 });
    /// assert_eq!(plasma.free(), 0x4000 - fx::Plasma::needs(40, 25, false));
    /// ```
    pub fn free(&self) -> u16 {
        (self.area.end() - self.end as u32) as u16
    }
}
