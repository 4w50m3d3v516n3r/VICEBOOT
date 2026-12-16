//! 3D for vector graphics: fast multiplication, turns and perspective (`asm/vectors.s`,
//! `docs/effects/lines.md`).

unsafe extern "C" {
    fn c64_fx_mul(a: i8, b: i8) -> i16;
    fn c64_fx_project(job: *const Job);
    fn c64_fx_turn(out: *mut [i8; 9], sine: *const [u8; 256], x: u8, y: u8, z: u8);
}

/// What `c64_fx_project` reads (asm/vectors.s).
#[repr(C)]
struct Job {
    points: *const [i8; 3],
    out: *mut [u8; 2],
    near: *const [u8; 256],
    turn: [i8; 9],
    count: u8,
    middle: [u8; 2],
}

/// `a × b`, exactly, in about 60 cycles: Rust's own multiplication of two `i16` takes the 6502 several
/// hundred. With tables of squares (2 KB): a × b = f(a + b) − f(a − b), f(x) = x² / 4.
///
/// ```ignore
/// # use c64::prelude::*;
/// assert_eq!(fx::mul(-100, 127), -12_700);
/// ```
pub fn mul(a: i8, b: i8) -> i16 {
    // SAFETY: reads only its tables.
    unsafe { c64_fx_mul(a, b) }
}

/// For `c64_fx_turn`: sine and cosine.
static SINE: [u8; 256] = crate::sine(128, 127);

/// A turn in 3D: 3 rows of 3 entries, 127 standing for 1. A point p turns into
/// `(row 0 · p, row 1 · p, row 2 · p) / 128`.
///
/// ```ignore
/// # use c64::prelude::*;
/// // A quarter turn round the vertical axis: x goes to -z.
/// let m = fx::Matrix::turn(0, 64, 0);
/// assert_eq!(m.0[6], -127);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Matrix(pub [i8; 9]);

impl Matrix {
    /// No turn.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// assert_eq!(fx::Matrix::turn(0, 0, 0), fx::Matrix::NONE);
    /// ```
    pub const NONE: Matrix = Matrix([127, 0, 0, 0, 127, 0, 0, 0, 127]);

    /// Turned by `x` round the x axis (to the right), then `y` round the y axis (down), then `z` round
    /// the z axis (into the screen); 256 make a whole turn. 14 products of two values, each a / 127:
    /// g(a + b) − g(a − b) with g(x) = x² / 508 from a table (1 KB), within 1. About 700 cycles.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// let (mut a, mut b) = (0u8, 0u8);
    /// loop {
    ///     let m = fx::Matrix::turn(a, b, 0); // tumbling
    ///     a = a.wrapping_add(2);
    ///     b = b.wrapping_add(3);
    ///     # break;
    /// }
    /// ```
    pub fn turn(x: u8, y: u8, z: u8) -> Matrix {
        let mut m = Matrix([0; 9]);
        // SAFETY: writes the 9 entries, reads the table.
        unsafe { c64_fx_turn(&mut m.0, &SINE, x, y, z) };
        m
    }
}

/// Perspective: puts turned 3D points on a canvas of [`Lines`](crate::Lines). The eye is `distance`
/// in front of the middle, so a point further away comes nearer to the middle of the picture:
/// `middle + x × distance / (distance + z)`. Made at compile time (a `const fn`): a table of 256 bytes.
///
/// [`project`](Projection::project) turns and projects a list of points: about 750 cycles a point.
///
/// ```ignore
/// # use c64::prelude::*;
/// static VIEW: fx::Projection = fx::Projection::new(200, [52, 52]);
/// const CUBE: [[i8; 3]; 8] = [
///     [-22, -22, -22], [22, -22, -22], [-22, 22, -22], [22, 22, -22],
///     [-22, -22, 22], [22, -22, 22], [-22, 22, 22], [22, 22, 22],
/// ];
/// let mut corners = [[0u8; 2]; 8];
/// VIEW.project(&fx::Matrix::turn(10, 20, 0), &CUBE, &mut corners);
/// ```
pub struct Projection {
    /// [z as u8]: 128 × distance / (distance + z), at most 255.
    near: [u8; 256],
    middle: [u8; 2],
}

impl Projection {
    /// The eye `distance` in front of the middle (1 to 65,535: 30,000 is all but flat), the middle at
    /// `middle` on the canvas.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// // For a canvas of 104 × 104 dots.
    /// static VIEW: fx::Projection = fx::Projection::new(200, [52, 52]);
    /// ```
    pub const fn new(distance: u16, middle: [u8; 2]) -> Projection {
        let mut near = [0u8; 256];
        let mut i = 0;
        while i < 256 {
            let z = i as u8 as i8 as i32;
            let d = distance as i32;
            near[i] = if d + z <= 0 { 255 } else {
                let f = 128 * d / (d + z);
                if f > 255 { 255 } else { f as u8 }
            };
            i += 1;
        }
        Projection { near, middle }
    }

    /// Each point of `points` turned by `turn`, in perspective, into `out`: `[x, y]` on the canvas.
    /// Points are x (to the right), y (down), z (into the screen); no point should be further than 127
    /// from the middle (at most 73 in each direction), or its turn overflows.
    ///
    /// The places are where they fall: one off the canvas makes [`Lines::edges`](crate::Lines::edges)
    /// panic, so keep shapes small enough for their nearest point: `x × 128 / near` with near the table's
    /// value for their z.
    ///
    /// Panics if `out` is shorter than `points`, or with more than 255 points.
    ///
    /// ```ignore
    /// # use c64::prelude::*;
    /// static VIEW: fx::Projection = fx::Projection::new(200, [52, 52]);
    /// let points = [[0i8, 0, 0], [40, 0, 0]];
    /// let mut places = [[0u8; 2]; 2];
    /// VIEW.project(&fx::Matrix::NONE, &points, &mut places);
    /// assert_eq!(places[0], [52, 52]);
    /// ```
    pub fn project(&self, turn: &Matrix, points: &[[i8; 3]], out: &mut [[u8; 2]]) {
        assert!(out.len() >= points.len() && points.len() <= 255, "fx::Projection::project: a place for each point, 255 points at most");
        if points.is_empty() {
            return;
        }
        let job = Job {
            points: points.as_ptr(),
            out: out.as_mut_ptr(),
            near: &self.near,
            turn: turn.0,
            count: points.len() as u8,
            middle: self.middle,
        };
        // SAFETY: count points to read and places to write, checked above.
        unsafe { c64_fx_project(&job) }
    }
}
