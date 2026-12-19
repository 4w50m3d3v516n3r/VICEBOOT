//! 3D for vector graphics: fast multiplication, turns and perspective (`asm/vectors.s`,
//! `docs/sdk/en/effects/lines.md`).

unsafe extern "C" {
    fn c64_fx_mul(a: i8, b: i8) -> i16;
    fn c64_fx_project(job: *const Job);
    fn c64_fx_turn(out: *mut [i8; 9], sine: *const [u8; 256], x: u8, y: u8, z: u8);
    fn c64_fx_facing(points: *const [u8; 2], faces: *const [u8; 3], count: u8, points_len: u8) -> u16;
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

/// `a × b`, exactly: 61 to 69 cycles in assembly (counted), 108 with the call from Rust (measured:
/// `fx_vectors`). Rust's own `*` for `u16` is a 32-bit multiplication with its overflow check, 590
/// cycles (ADR 0045). With tables of squares (2 KB): a × b = f(a + b) − f(a − b), f(x) = x² / 4. The
/// article *Vectors* in the guide explains the trick.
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
/// `(row 0 · p, row 1 · p, row 2 · p) / 127`, each product within 1 ([`Projection::project`] does
/// that). The entries are public: `m.0[3 × row + column]`. [`turn`](Matrix::turn) makes one from
/// three angles.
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
    /// g(a + b) − g(a − b) with g(x) = x² / 508 from a table (1 KB), within 1: 1,155 cycles.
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

/// Which faces of a shape look at the eye, from its points on the canvas: bit `i` is set when face `i`'s
/// corners `[a, b, c]` turn clockwise on the canvas (with y going down: the cross product
/// `(b − a) × (c − a)` is above 0). List each face's corners clockwise as seen from outside, and a convex
/// shape (a cube, a pyramid, a ship without dents) shows exactly the faces whose bits are set: the others
/// are behind it. The way of Codebase64's `base:backface_culling`, with exact products while the corners
/// are less than 128 dots apart (else halved), in assembly: about 340 cycles a face.
///
/// Panics with more than 15 faces, or if a face names a point that isn't there.
///
/// ```ignore
/// # use c64::prelude::*;
/// // A square, clockwise on the canvas: it faces the eye. The same corners the other way round don't.
/// let points = [[10, 10], [50, 10], [50, 50], [10, 50]];
/// assert_eq!(fx::facing(&points, &[[0, 1, 2], [0, 2, 1]]), 0b01);
/// ```
pub fn facing(points: &[[u8; 2]], faces: &[[u8; 3]]) -> u16 {
    assert!(faces.len() <= 15 && points.len() <= 255, "fx::facing: 15 faces and 255 points at most");
    if faces.is_empty() {
        return 0;
    }
    // SAFETY: reads the faces and the points they name, which the routine checks against points.len().
    let bits = unsafe { c64_fx_facing(points.as_ptr(), faces.as_ptr(), faces.len() as u8, points.len() as u8) };
    assert!(bits & 0x8000 == 0, "fx::facing: a face names a point that isn't there");
    bits
}

/// Perspective: puts turned 3D points on a canvas of [`Lines`](crate::Lines). The eye is `distance`
/// in front of the middle, so a point further away comes nearer to the middle of the picture:
/// `middle + x × distance / (distance + z)`. Made at compile time (a `const fn`): a table of 256 bytes.
///
/// [`project`](Projection::project) turns and projects a list of points: about 280 cycles a point.
///
/// The table is the `Projection`'s 256 bytes (and 2 for the middle): a `static` costs no time. The
/// article *Vectors* in the guide explains the arithmetic and its measured accuracy.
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
    /// [z + 128]: 64 × distance / (distance + z), rounded, at most 127 (asm/vectors.s: q × near / 64).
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
            let z = i as i32 - 128;
            let d = distance as i32;
            near[i] = if d + z <= 0 { 127 } else {
                let f = (64 * d + (d + z) / 2) / (d + z);
                if f > 127 { 127 } else { f as u8 }
            };
            i += 1;
        }
        Projection { near, middle }
    }

    /// Each point of `points` turned by `turn`, in perspective, into `out`: `[x, y]` on the canvas.
    /// Points are x (to the right), y (down), z (into the screen); no point should be further than 120
    /// from the middle (at most 69 in each direction), or its turn overflows. Each coordinate is a sum of
    /// three products from a table, each within 1, and the perspective is one more: a place is within
    /// about 2 dots of the exact one. Nearer than half the distance, things don't grow any more (a factor
    /// of 2 at most).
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
