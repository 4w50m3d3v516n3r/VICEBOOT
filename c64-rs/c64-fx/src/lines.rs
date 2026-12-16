//! Fast lines for vector graphics, in a canvas of characters (`asm/lines.s`, `docs/effects/lines.md`).

unsafe extern "C" {
    static mut c64_fx_lines_page: u8;
    fn c64_fx_lines_select(page: u8, rows: u8, columns: u8);
    fn c64_fx_lines_clear();
    fn c64_fx_lines_line(x1: u8, y1: u8, x2: u8, y2: u8);
    fn c64_fx_lines_edges(points: *const [u8; 2], edges: *const [u8; 2], count: u8);
    fn c64_fx_lines_max(pairs: *const [u8; 2], count: u8) -> u16;
}

/// The largest first and the largest second byte of 0 to 128 pairs.
fn largest(pairs: &[[u8; 2]]) -> [u8; 2] {
    if pairs.is_empty() {
        return [0, 0];
    }
    // SAFETY: 1 to 128 pairs (checked by the caller), only read.
    let m = unsafe { c64_fx_lines_max(pairs.as_ptr(), pairs.len() as u8) };
    [m as u8, (m >> 8) as u8]
}

/// A canvas for lines, in a character set: `columns` × `rows` characters, the codes numbered down the
/// columns (column `c`, row `r` is code `c × rows + r`), so that each column of characters is one strip
/// of bytes and a line steps from dot to dot with one instruction. The stuff of vector graphics:
/// spinning cubes, wireframe ships, starfields of lines.
///
/// [`line`](Lines::line) draws with Bresenham in unrolled 6502: 23 to 27 cycles a dot for a flat line,
/// 27 to 31 for a steep one, 18 straight down (one more where a byte is in the next page), and about 200
/// cycles to set up a line.
/// [`edges`](Lines::edges) draws a whole wireframe in one call: 314 cycles an edge besides its dots.
/// [`clear`](Lines::clear) zeros the canvas, 5.6 cycles a byte. For a picture without flicker, draw into
/// one canvas while the VIC shows the other (the example `vectors`).
///
/// ```ignore
/// # use c64::prelude::*;
/// let mut lines = fx::Lines::new(0x3000, 16, 15); // 128 × 120 dots, codes 0 to 239
/// lines.show(0x0400, 4, 12);                     // rows 4 to 18, columns 12 to 27
/// lines.line(0, 0, 127, 119);
/// ```
pub struct Lines {
    set: u16,
    columns: u8,
    rows: u8,
    /// The last dot's x and y.
    right: u8,
    bottom: u8,
}

impl Lines {
    /// A canvas of `columns` × `rows` characters in the character set at `set` (a multiple of $800, not
    /// at $1000 or $9000, where the VIC sees its own characters): 1 to 32 columns, 1 to 25 rows, at most
    /// 255 characters, so code 255 stays free. `new` clears the canvas and code 255, a blank character
    /// for the screen around the canvas.
    ///
    /// Panics if a size is out of range, or if the canvas would overwrite the program.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// // 256 × 56 dots: 32 columns of 7 rows.
    /// let lines = fx::Lines::new(0x3000, 32, 7);
    /// assert_eq!((lines.width(), lines.height()), (256, 56));
    /// ```
    pub fn new(set: u16, columns: u8, rows: u8) -> Lines {
        assert!(columns >= 1 && columns <= 32, "fx::Lines: 1 to 32 columns");
        assert!(rows >= 1 && rows <= 25, "fx::Lines: 1 to 25 rows");
        assert!((columns as u16) * (rows as u16) <= 255, "fx::Lines: 255 characters at most");
        assert!(set % 0x800 == 0, "fx::Lines: the character set begins at a multiple of $800");
        assert!(set & 0x7000 != 0x1000, "fx::Lines: at $1000 and $9000 the VIC sees its own characters");
        c64_mem::check_target(set, 2048);
        let mut lines = Lines { set, columns, rows, right: (8 * columns as u16 - 1) as u8, bottom: 8 * rows - 1 };
        // SAFETY: a byte of the asm routines: chosen again, with these sizes.
        unsafe { core::ptr::write_volatile(&raw mut c64_fx_lines_page, 0) };
        lines.clear();
        // SAFETY: code 255's 8 bytes, in the set checked above.
        unsafe { core::ptr::write_bytes((set + 255 * 8) as *mut u8, 0, 8) };
        lines
    }

    /// The canvas's width in dots, 8 × columns.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// assert_eq!(fx::Lines::new(0x3000, 16, 15).width(), 128);
    /// ```
    pub fn width(&self) -> u16 {
        8 * self.columns as u16
    }

    /// The canvas's height in dots, 8 × rows.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// assert_eq!(fx::Lines::new(0x3000, 16, 15).height(), 120);
    /// ```
    pub fn height(&self) -> u8 {
        8 * self.rows
    }

    /// Writes the canvas's codes into the screen at `screen`, its top left character at `row`,
    /// `column`. The rest of the screen is the caller's: code 255 is a blank character there.
    ///
    /// Panics if the canvas doesn't fit, or if it would overwrite the program.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let lines = fx::Lines::new(0x3000, 16, 15);
    /// mem::fill(0x0400, 1000, 255);
    /// lines.show(0x0400, 4, 12);
    /// ```
    pub fn show(&self, screen: u16, row: u8, column: u8) {
        assert!(row + self.rows <= 25 && column + self.columns <= 40, "fx::Lines::show: the canvas must fit into the screen");
        let first = screen + 40 * row as u16 + column as u16;
        c64_mem::check_target(first, 40 * (self.rows as u16 - 1) + self.columns as u16);
        for r in 0..self.rows {
            for c in 0..self.columns {
                // SAFETY: inside the screen's area, checked above.
                unsafe { core::ptr::write_volatile((first + 40 * r as u16 + c as u16) as *mut u8, c * self.rows + r) };
            }
        }
    }

    /// The asm routines draw on the canvas chosen last: this one, if it isn't.
    fn select(&self) {
        let page = (self.set >> 8) as u8;
        // SAFETY: only the main program draws; a byte.
        unsafe {
            if core::ptr::read_volatile(&raw const c64_fx_lines_page) != page {
                c64_fx_lines_select(page, self.rows, self.columns);
            }
        }
    }

    /// Zeros the canvas: all its pages, so also the codes after the canvas in its last page (up to 31).
    /// 5.6 cycles a byte with 8 pages (11,520 cycles).
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let mut lines = fx::Lines::new(0x3000, 16, 15);
    /// lines.line(0, 0, 127, 0);
    /// lines.clear();
    /// ```
    pub fn clear(&mut self) {
        self.select();
        // SAFETY: the canvas's pages, inside its set (checked by new).
        unsafe { c64_fx_lines_clear() }
    }

    /// Draws the dots of a line from `(x1, y1)` to `(x2, y2)`, both ends included, into the canvas (ORed
    /// into what is there). The same dots in both directions.
    ///
    /// Panics if a point is off the canvas.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let mut lines = fx::Lines::new(0x3000, 16, 15);
    /// for i in 0..8u8 {
    ///     lines.line(64, 64, 16 * i, 0); // a fan
    /// }
    /// ```
    pub fn line(&mut self, x1: u8, y1: u8, x2: u8, y2: u8) {
        assert!(x1 <= self.right && x2 <= self.right && y1 <= self.bottom && y2 <= self.bottom, "fx::Lines::line: a point is off the canvas");
        self.select();
        // SAFETY: both ends on the canvas, checked above; the routine writes only between them.
        unsafe { c64_fx_lines_line(x1, y1, x2, y2) }
    }

    /// Draws a shape: a line for each edge `[a, b]`, from `points[a]` to `points[b]` (each point
    /// `[x, y]`). One call for all its lines, so the cost of a call and its checks comes once, not with
    /// each line: the way to draw a wireframe.
    ///
    /// Panics if a point is off the canvas, if an edge names a point that isn't there, or with more than
    /// 128 points or 128 edges.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let mut lines = fx::Lines::new(0x3000, 16, 15);
    /// // A triangle.
    /// let points = [[64, 10], [110, 100], [18, 100]];
    /// lines.edges(&points, &[[0, 1], [1, 2], [2, 0]]);
    /// ```
    pub fn edges(&mut self, points: &[[u8; 2]], edges: &[[u8; 2]]) {
        assert!(points.len() <= 128 && edges.len() <= 128, "fx::Lines::edges: 128 points and 128 edges at most");
        if edges.is_empty() {
            return;
        }
        // The largest of each, in asm: a loop over slices costs Rust about 70 cycles a pair.
        let [x, y] = largest(points);
        assert!(x <= self.right && y <= self.bottom, "fx::Lines::edges: a point is off the canvas");
        let [a, b] = largest(edges);
        let n = points.len() as u8;
        assert!(a < n && b < n, "fx::Lines::edges: an edge names a point that isn't there");
        self.select();
        // SAFETY: all points on the canvas and all names below their number, checked above.
        unsafe { c64_fx_lines_edges(points.as_ptr(), edges.as_ptr(), edges.len() as u8) }
    }
}
