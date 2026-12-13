//! Numbers with decimals, calculated by BASIC's ROM.

use core::fmt;
use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use c64_mem::without_irqs;

use crate::{read, with_kernal_here, write};

unsafe extern "C" {
    fn c64_basic(routine: u16, x: *mut Float, mem: *const Float) -> u8;
}

/// A number with decimals, such as 3.14159: 9 digits, from about 10⁻³⁸ to 10³⁸. With square
/// root, sine, cosine and the rest.
///
/// BASIC, in the C64's ROM, has all of this, written by Microsoft in the seventies. `Float`
/// lets your program use it, so it costs hardly any memory.
///
/// ```ignore
/// let radius = Float::from(2.5);
/// let area = radius * radius * Float::PI;
/// println!("{area}"); // 19.6349541
/// println!("{area:.2}"); // 19.63
/// ```
///
/// Calculate with other `Float`s and directly with numbers: `x * 2`, `x + 0.5`. This
/// program draws a sine wave:
///
/// ```ignore
#[doc = include_str!("../examples/sine_wave.rs")]
/// ```
///
/// # How fast
///
/// Slow: an addition takes about 3,700 clock cycles, a multiplication 5,600, a sine 30,000
/// and a square root 54,000. That is 260 additions or 32 sines in a second. In a game,
/// calculate a table once at the start, and use whole numbers afterwards.
///
/// Rust's own `f32` is much faster for `+ - * /` (530, 1,750 and 2,170 cycles for adding,
/// multiplying, dividing), with 7 digits. But on the C64 it has no roots and sines, and it
/// can't be printed: `println!("{}", 2.5f32)` makes today's compiler crash. So use both,
/// with `Float::from(x)` and [`to_f32`](Float::to_f32):
///
/// ```ignore
/// let mut height = 100.0f32;
/// let mut speed = 0.0f32;
/// for _ in 0..10 {
///     speed += 0.2;
///     height -= speed;
/// }
/// println!("{:.1}", Float::from(height)); // 89.0
/// ```
///
/// Interrupts wait during each calculation, because BASIC needs the fastest part of the
/// memory, where the variables of interrupt handlers are. Raster effects flicker meanwhile.
/// (An NMI handler can't be stopped: it must not use [`zero_page!`](c64_mem::zero_page)
/// variables while the main program calculates.)
///
/// # When something can't be calculated
///
/// Dividing by zero, the square root of a negative number and results above 10³⁸ stop the
/// program with a message, as it happens with whole numbers.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Float([u8; 5]);

/// Text for and from BASIC: the far end of the processor's stack.
const TEXT: u16 = 0x0100;

// Addresses in the ROM (c64-rom-src/basic). "mem" is the second number.
const ADD: u16 = 0xB867; // FADD: mem + FAC
const SUBTRACT: u16 = 0xB850; // FSUB: mem - FAC
const MULTIPLY: u16 = 0xBA28; // FMULT: mem * FAC
const DIVIDE: u16 = 0xBB0F; // FDIV: mem / FAC
const POWER: u16 = 0xBF78; // FPWR: ARG ^ mem
const SQR: u16 = 0xBF71;
const LOG: u16 = 0xB9EA;
const EXP: u16 = 0xBFED;
const COS: u16 = 0xE264;
const SIN: u16 = 0xE26B;
const TAN: u16 = 0xE2B4;
const ATN: u16 = 0xE30E;
const INT: u16 = 0xBCCC;
const FOUT: u16 = 0xBDDD;
/// Not an address: c64_basic reads the text at TEXT.
const FIN: u16 = 0;

/// Runs a routine on one or two numbers.
#[inline(never)]
fn basic(routine: u16, x: Float, mem: Float) -> Result<Float, u8> {
    let mut r = x;
    with_kernal_here(|| {
        without_irqs(|| {
            // An NMI during the calculation must find its handler.
            let nmi = crate::read16(crate::NMI);
            assert!(!(0xA000..0xC000).contains(&nmi), "Float: your NMI handler lies at $A000 or above, where BASIC's ROM covers it meanwhile. The program is too big for both");
            // SAFETY: IRQs are blocked, the KERNAL is in, both numbers are on the stack, which
            // is always visible.
            match unsafe { c64_basic(routine, &mut r, &mem) } {
                0 => Ok(()),
                error => Err(error),
            }
        })
    })?;
    // Zero has many forms in BASIC, here only one (for ==).
    Ok(if r.0[0] == 0 { Float::ZERO } else { r })
}

/// As [`basic`], with BASIC's errors as messages.
fn calculate(routine: u16, x: Float, mem: Float) -> Float {
    match basic(routine, x, mem) {
        Ok(r) => r,
        // The only ones these routines have.
        Err(15) => panic!("Float: the result is too big (more than 1.7E38)"),
        Err(20) => panic!("Float: division by zero"),
        Err(_) => panic!("Float: this can't be calculated: the root or logarithm of a negative number, or of zero"),
    }
}

/// Exponent and mantissa (bit 31 set) as a `Float`.
const fn pack(negative: bool, exponent: u8, mantissa: u32) -> Float {
    let m = mantissa.to_be_bytes();
    Float([exponent, m[0] & 0x7F | (negative as u8) << 7, m[1], m[2], m[3]])
}

impl Float {
    /// 0
    ///
    /// ```ignore
    /// let mut sum = Float::ZERO;
    /// for n in 1..=10u8 {
    ///     sum = sum + Float::ONE / Float::from(n); // 1 + 1/2 + 1/3 ...
    /// }
    /// println!("{sum}");
    /// ```
    pub const ZERO: Float = Float([0; 5]);
    /// 1
    ///
    /// ```ignore
    /// let third = Float::ONE / Float::from(3u8);
    /// ```
    pub const ONE: Float = Float([0x81, 0, 0, 0, 0]);
    /// π, the circumference of a circle with diameter 1. Half a turn in radians. (The value
    /// in BASIC's ROM: the next bigger `Float` is a little closer, but prints as
    /// 3.14159266.)
    ///
    /// ```ignore
    /// let radius = Float::from(5u8);
    /// println!("The area of this circle is {}", Float::PI * radius * radius);
    /// ```
    pub const PI: Float = Float([0x82, 0x49, 0x0F, 0xDA, 0xA1]);

    /// A `Float` for a constant, worked out by the compiler.
    ///
    /// ```ignore
    /// const GRAVITY: Float = Float::new(9.81);
    /// ```
    ///
    /// Panics if the number is too big; in a `const` that is an error when you build the
    /// program.
    #[inline(always)]
    pub const fn new(value: f64) -> Float {
        let bits = value.to_bits();
        let exponent = (bits >> 52) as u16 & 0x7FF;
        // 1.xxx with 52 bits behind the point: the 32 highest, rounded.
        let rounded = ((bits & ((1 << 52) - 1)) >> 20 | 1 << 32) + 1;
        let (mantissa, carry) = if rounded >> 33 != 0 { (1 << 31, 1) } else { ((rounded >> 1) as u32, 0) };
        // BASIC counts from 0.1xxx and adds 128; f64 from 1.xxx and adds 1023.
        let e = exponent + carry;
        assert!(e < 1023 + 127, "Float::new: the number is too big (more than 1.7E38)");
        if e <= 1023 - 129 {
            return Float::ZERO;
        }
        pack(bits >> 63 != 0, (e - (1023 - 129)) as u8, mantissa)
    }

    /// Reads a number from text, such as `"3.5"`, `"-12"` or `"1E6"`. `None` if it isn't one.
    ///
    /// ```ignore
    /// let mut buffer = [0; 12];
    /// match Float::parse(screen::read_line(&mut buffer)) {
    ///     Some(x) => println!("Twice that is {}", x * 2),
    ///     None => println!("That is not a number"),
    /// }
    /// ```
    #[inline(never)]
    pub fn parse(text: &str) -> Option<Float> {
        let t = text.trim_ascii().as_bytes();
        if !is_number(t) || t.len() > 30 {
            return None;
        }
        // First onto the stack: the text can lie under the KERNAL.
        let mut copy = [0u8; 31];
        for (to, from) in copy.iter_mut().zip(t) {
            *to = from.to_ascii_uppercase();
        }
        let copy = core::hint::black_box(&copy);
        with_kernal_here(|| {
            // Nobody may use this end of the stack before BASIC has read it. (It is far
            // away: 200 bytes from where the stack is now.)
            for (i, c) in copy.iter().enumerate().take(t.len() + 1) {
                write(TEXT + i as u16, *c);
            }
        });
        basic(FIN, Float::ZERO, Float::ZERO).ok()
    }

    /// The square root.
    ///
    /// ```ignore
    /// println!("{}", Float::from(2).sqrt()); // 1.41421356
    /// ```
    pub fn sqrt(self) -> Float {
        calculate(SQR, self, Float::ZERO)
    }

    /// This number to the power of `exponent`.
    ///
    /// ```ignore
    /// let cube = Float::from(1.5).pow(3); // 3.375
    /// ```
    pub fn pow(self, exponent: impl Into<Float>) -> Float {
        calculate(POWER, self, exponent.into())
    }

    /// e (2.71828183) to the power of this number.
    ///
    /// ```ignore
    /// println!("{}", Float::ONE.exp());
    /// ```
    pub fn exp(self) -> Float {
        calculate(EXP, self, Float::ZERO)
    }

    /// The natural logarithm (base e).
    ///
    /// ```ignore
    /// // How many binary digits has a million?
    /// let digits = Float::from(1_000_000).ln() / Float::from(2).ln();
    /// ```
    pub fn ln(self) -> Float {
        calculate(LOG, self, Float::ZERO)
    }

    /// The sine of an angle in radians: a full turn is 2π.
    ///
    /// ```ignore
    /// let degrees = 30;
    /// let height = (Float::PI * degrees / 180).sin(); // 0.5
    /// ```
    pub fn sin(self) -> Float {
        calculate(SIN, self, Float::ZERO)
    }

    /// The cosine of an angle in radians.
    ///
    /// ```ignore
    /// # let angle = Float::ZERO;
    /// let x = Float::from(160) + angle.cos() * 50; // on a circle around 160
    /// ```
    pub fn cos(self) -> Float {
        calculate(COS, self, Float::ZERO)
    }

    /// The tangent of an angle in radians.
    ///
    /// ```ignore
    /// let slope = (Float::PI / 8).tan();
    /// ```
    pub fn tan(self) -> Float {
        calculate(TAN, self, Float::ZERO)
    }

    /// The angle (in radians, from -π/2 to π/2) with this tangent.
    ///
    /// ```ignore
    /// println!("{}", Float::ONE.atan() * 4); // 3.14159265
    /// ```
    pub fn atan(self) -> Float {
        calculate(ATN, self, Float::ZERO)
    }

    /// The next whole number below (or the number itself). BASIC's `INT`.
    ///
    /// ```ignore
    /// assert_eq!(Float::from(-2.5).floor(), Float::from(-3));
    /// ```
    pub fn floor(self) -> Float {
        calculate(INT, self, Float::ZERO)
    }

    /// The number without its sign.
    ///
    /// ```ignore
    /// assert_eq!(Float::from(-2.5).abs(), Float::from(2.5));
    /// ```
    pub const fn abs(self) -> Float {
        let Float([e, m, b, c, d]) = self;
        Float([e, m & 0x7F, b, c, d])
    }

    /// Below 0?
    ///
    /// ```ignore
    /// assert!(Float::from(-1).is_negative());
    /// ```
    pub const fn is_negative(self) -> bool {
        self.0[1] & 0x80 != 0
    }

    /// The whole number without what is behind the point: 2.9 gives 2, -2.9 gives -2.
    /// Add 0.5 first to round a positive number.
    ///
    /// Panics if it doesn't fit into an `i32` (about 2,000 million).
    ///
    /// ```ignore
    /// # let angle = Float::ZERO;
    /// let row = (Float::from(12) + angle.sin() * 10).to_i32() as u8;
    /// ```
    pub const fn to_i32(self) -> i32 {
        let Float([e, m, b, c, d]) = self;
        if e <= 0x80 {
            return 0;
        }
        assert!(e < 0xA0, "Float::to_i32: the number is too big for an i32");
        let n = (u32::from_be_bytes([m | 0x80, b, c, d]) >> (0xA0 - e)) as i32;
        if m & 0x80 != 0 { -n } else { n }
    }

    /// As an `f32`, to calculate faster: about 7 digits instead of 9.
    ///
    /// ```ignore
    /// # let angle = Float::ONE;
    /// let speed: f32 = angle.sin().to_f32() * 2.5;
    /// ```
    pub const fn to_f32(self) -> f32 {
        let Float([e, m, b, c, d]) = self;
        // 24 bits are left, rounded.
        let (r, carry) = u32::from_be_bytes([m | 0x80, b, c, d]).overflowing_add(0x80);
        let e = e.saturating_sub(2) + carry as u8;
        if e == 0 {
            return 0.0;
        }
        f32::from_bits(((m & 0x80) as u32) << 24 | (e as u32) << 23 | r >> 8 & 0x7F_FFFF)
    }
}

/// 1, 10, 100 ... for the digits of a number.
static POWERS: [u32; 10] = [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000, 10_000_000, 100_000_000, 1_000_000_000];

/// Sign, digits with at most one point, and perhaps an exponent of one or two digits.
fn is_number(t: &[u8]) -> bool {
    let t = t.strip_prefix(b"-").or(t.strip_prefix(b"+")).unwrap_or(t);
    let end = t.iter().position(|c| c.to_ascii_uppercase() == b'E').unwrap_or(t.len());
    let (Some(mantissa), Some(exponent)) = (t.get(..end), t.get(end..)) else { return false };
    let points = mantissa.iter().filter(|c| **c == b'.').count();
    if points > 1 || mantissa.len() == points || !mantissa.iter().all(|c| c.is_ascii_digit() || *c == b'.') {
        return false;
    }
    match exponent {
        [] | [_, b'0'..=b'9'] | [_, b'0'..=b'9', b'0'..=b'9'] => true,
        [_, b'+' | b'-', b'0'..=b'9'] | [_, b'+' | b'-', b'0'..=b'9', b'0'..=b'9'] => true,
        _ => false,
    }
}

/// A whole number without its sign.
#[inline(never)]
fn whole(negative: bool, n: u32) -> Float {
    if n == 0 {
        return Float::ZERO;
    }
    let shift = n.leading_zeros();
    pack(negative, 0xA0 - shift as u8, n << shift)
}

impl From<i32> for Float {
    fn from(n: i32) -> Float {
        whole(n < 0, n.unsigned_abs())
    }
}

impl From<u32> for Float {
    fn from(n: u32) -> Float {
        whole(false, n)
    }
}

impl From<i16> for Float {
    fn from(n: i16) -> Float {
        Float::from(n as i32)
    }
}

impl From<u16> for Float {
    fn from(n: u16) -> Float {
        Float::from(n as i32)
    }
}

impl From<u8> for Float {
    fn from(n: u8) -> Float {
        Float::from(n as i32)
    }
}

/// Panics if it is "infinite" or "not a number".
impl From<f32> for Float {
    fn from(value: f32) -> Float {
        let bits = value.to_bits();
        let e = (bits >> 23) as u8;
        assert!(e < 254, "Float: the f32 is too big (more than 1.7E38)");
        // The f32 counts its exponent from 1.xxx and adds 127, BASIC from 0.1xxx and 128.
        if e == 0 { Float::ZERO } else { pack(bits >> 31 != 0, e + 2, bits << 8 | 1 << 31) }
    }
}

impl From<f64> for Float {
    #[inline(always)]
    fn from(value: f64) -> Float {
        Float::new(value)
    }
}

macro_rules! operator {
    ($($trait:ident $fn:ident $assign:ident $assign_fn:ident $routine:ident;)+) => { $(
        impl<T: Into<Float>> $trait<T> for Float {
            type Output = Float;
            #[inline]
            fn $fn(self, other: T) -> Float {
                calculate($routine, other.into(), self)
            }
        }
        impl<T: Into<Float>> $assign<T> for Float {
            #[inline]
            fn $assign_fn(&mut self, other: T) {
                *self = calculate($routine, other.into(), *self);
            }
        }
    )+ };
}

operator! {
    Add add AddAssign add_assign ADD;
    Sub sub SubAssign sub_assign SUBTRACT;
    Mul mul MulAssign mul_assign MULTIPLY;
    Div div DivAssign div_assign DIVIDE;
}

impl Neg for Float {
    type Output = Float;
    fn neg(self) -> Float {
        let Float([e, m, b, c, d]) = self;
        if e == 0 { self } else { Float([e, m ^ 0x80, b, c, d]) }
    }
}

impl PartialOrd for Float {
    fn partial_cmp(&self, other: &Float) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Float {
    fn cmp(&self, other: &Float) -> core::cmp::Ordering {
        match (self.is_negative(), other.is_negative()) {
            (false, true) => core::cmp::Ordering::Greater,
            (true, false) => core::cmp::Ordering::Less,
            // Exponent first, then the mantissa: the bytes are in this order.
            (false, false) => self.0.cmp(&other.0),
            (true, true) => other.0.cmp(&self.0),
        }
    }
}

/// `{}`: as BASIC prints it, with up to 9 digits; from a thousand million on, and below 0.01,
/// as `1.5E+20`. `{:.2}`: with two digits behind the point, rounded (if the number has
/// 9 digits at most then).
impl fmt::Display for Float {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut digits = [0u8; 20];
        let n = core::cell::Cell::new(0);
        let mut put = |c: u8| {
            if let Some(d) = digits.get_mut(n.get()) {
                *d = c;
                n.set(n.get() + 1);
            }
        };
        if let Some(places) = f.precision() {
            let places = places.min(9);
            let limit = Float::from(i32::MAX);
            let unit = Float::from(POWERS.get(places).map_or(1, |p| *p as i32));
            // Compared first: the product could be too big for a Float.
            if self.abs() < limit {
                let scaled = self.abs() * unit + const { Float::new(0.5) };
                if scaled < limit {
                    let mut rest = scaled.to_i32() as u32;
                    let mut started = false;
                    for (place, power) in POWERS.iter().enumerate().rev() {
                        let mut digit = b'0';
                        while rest >= *power {
                            rest -= *power;
                            digit += 1;
                        }
                        started |= digit != b'0' || place <= places;
                        if started {
                            put(digit);
                        }
                        if place == places && places > 0 {
                            put(b'.');
                        }
                    }
                }
            }
        }
        if n.get() == 0 {
            let _ = basic(FOUT, self.abs(), Float::ZERO);
            // A space for the sign, the digits, 0 at the end.
            let mut at = TEXT + 1;
            if read(at) == b'.' {
                put(b'0');
            }
            while read(at) != 0 {
                put(read(at));
                at += 1;
            }
        }
        let text = core::str::from_utf8(digits.get(..n.get()).unwrap_or(&[])).unwrap_or("");
        f.pad_integral(!self.is_negative(), "", text)
    }
}

impl fmt::Debug for Float {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
