//! What can be in a record.

use core::fmt::{self, Write};
use core::marker::PhantomData;
use core::ops::{Add, AddAssign, Deref, Mul, Neg, Sub, SubAssign};

use crate::store::{NUMBER, PAGE};

/// Types that the fields of a [`table!`](crate::table) can have.
///
/// There already are: `u8`, `u16`, `u32`, `i8`, `i16`, `i32`, `bool`, [`Text`], [`Date`], [`Money`] and other
/// [`Fixed`] numbers, and [`Id`] for a link to another record.
///
/// For a type of your own, say how many bytes it has and how to write and read them. Bytes that are greater in the
/// table should mean "comes later": then an index has the right order.
///
/// ```ignore
/// use core::fmt::{self, Write};
/// use c64::data::Field;
///
/// #[derive(Clone, Debug, Default, PartialEq)]
/// enum State { #[default] Ordered, Delivered, Paid }
///
/// impl Field for State {
///     const SIZE: usize = 1;
///     type Key<'a> = State;
///     fn store(&self, to: &mut [u8]) {
///         to[0] = self.clone() as u8;
///     }
///     fn load(from: &[u8]) -> State {
///         match from[0] { 0 => State::Ordered, 1 => State::Delivered, _ => State::Paid }
///     }
///     fn store_key(key: State, to: &mut [u8]) {
///         key.store(to);
///     }
///     // These two are for `export` and `import`.
///     fn show(&self, out: &mut dyn Write) -> fmt::Result {
///         write!(out, "{}", self.clone() as u8)
///     }
///     fn parse(text: &str) -> Option<State> {
///         Some(State::load(&[text.parse().ok()?]))
///     }
/// }
///
/// data::table! {
///     struct Order in "orders" {
///         #[index] state: State,
///         amount: u16,
///     }
/// }
/// ```
pub trait Field: Sized {
    /// The bytes it needs in a record.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// println!("{} bytes for a name", Text::<20>::SIZE); // 20
    /// println!("{} for a price", Money::SIZE); // 4
    /// ```
    const SIZE: usize;
    /// Tells types of the same size apart, so that a changed table is noticed. 0: a type of your own.
    #[doc(hidden)]
    const KIND: u8 = 0;
    /// Capital and small letters are the same in an index.
    #[doc(hidden)]
    const FOLD: bool = false;
    /// What you give to [`find`](crate::Database::find): mostly the type itself, for [`Text`] a `&str`.
    type Key<'a>;
    /// Writes the bytes; `to` has the length `SIZE`.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// let mut b = [0; 2];
    /// 1541u16.store(&mut b);
    /// assert!(b == [0x06, 0x05]); // the high byte first, so that greater numbers come later
    /// ```
    fn store(&self, to: &mut [u8]);
    /// Makes the value from the bytes again.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// assert!(u16::load(&[0x06, 0x05]) == 1541);
    /// ```
    fn load(from: &[u8]) -> Self;
    /// The same bytes as `store`, from a key.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// let mut b = [0; 4];
    /// // The key of a `Text` is a `&str`.
    /// Text::<4>::store_key("Ada", &mut b);
    /// assert!(b == *b"Ada\0");
    /// ```
    fn store_key(key: Self::Key<'_>, to: &mut [u8]);
    /// As text, for [`export`](crate::Database::export).
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// Money::new(59500).show(&mut screen::Screen).ok(); // 595.00
    /// ```
    fn show(&self, out: &mut dyn Write) -> fmt::Result;
    /// From a text, for [`import`](crate::Database::import). `None`: it can't be read.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// assert!(Money::parse("595.00") == Some(Money::new(59500)));
    /// assert!(Money::parse("cheap").is_none());
    /// ```
    fn parse(text: &str) -> Option<Self>;
}

/// The first `N` bytes.
fn bytes<const N: usize>(from: &[u8]) -> [u8; N] {
    from.first_chunk().copied().unwrap_or([0; N])
}

fn store_bytes(to: &mut [u8], from: &[u8]) {
    for (to, from) in to.iter_mut().zip(from) {
        *to = *from;
    }
}

/// "-2147483648" and a point, with any number of digits behind it.
type Digits = [u8; 12];

/// The digits of a number, with the last `behind` of them behind a point, and at least `least` in all. Gives where they
/// begin.
#[cfg(target_os = "none")]
fn digits(mut number: u32, behind: u8, least: u8, to: &mut Digits) -> usize {
    // SAFETY: assembly, asm/number.s; 12 bytes are enough for 10 digits and a point.
    unsafe { c64_data_digits(to.as_mut_ptr(), &raw mut number, behind, least) as usize }
}

/// The same for the tests on the PC.
#[cfg(not(target_os = "none"))]
fn digits(mut number: u32, behind: u8, least: u8, to: &mut Digits) -> usize {
    let mut at = to.len();
    let mut n = 0;
    while n < least || number != 0 {
        if n == behind && n != 0 {
            at -= 1;
            to[at % 12] = b'.';
        }
        at -= 1;
        to[at % 12] = b'0' + (number % 10) as u8;
        number /= 10;
        n += 1;
    }
    at
}

#[cfg(target_os = "none")]
unsafe extern "C" {
    fn c64_data_digits(to: *mut u8, number: *mut u32, behind: u8, least: u8) -> u8;
    fn c64_data_parse(text: *const u8, out: *mut u32, len: u8, behind: u8) -> u8;
}

fn text_of(b: &Digits, from: usize) -> &str {
    // SAFETY: `digits` writes nothing but ASCII.
    unsafe { core::str::from_utf8_unchecked(b.get(from..).unwrap_or(&[])) }
}

#[inline(never)]
pub(crate) fn show_number(minus: bool, number: u32, behind: u8, least: u8, out: &mut dyn Write) -> fmt::Result {
    let mut b = [0; 12];
    if minus {
        out.write_char('-')?;
    }
    let from = digits(number, behind, least, &mut b);
    out.write_str(text_of(&b, from))
}

/// Reads a number with up to `behind` digits behind a point: whether it is negative, and its digits without the point.
#[cfg(target_os = "none")]
#[inline(never)]
fn parse_number(text: &str, behind: u8) -> Option<(bool, u32)> {
    let len = u8::try_from(text.len()).ok()?;
    let mut value = 0;
    // SAFETY: assembly, asm/number.s; it reads `len` bytes.
    match unsafe { c64_data_parse(text.as_ptr(), &raw mut value, len, behind) } {
        0 => None,
        sign => Some((sign == 2, value)),
    }
}

/// The same for the tests on the PC.
#[cfg(not(target_os = "none"))]
fn parse_number(text: &str, behind: u8) -> Option<(bool, u32)> {
    let (minus, text) = match text.as_bytes() {
        [b'-', rest @ ..] => (true, rest),
        text => (false, text),
    };
    let (mut value, mut left, mut point, mut any) = (0u32, behind, false, false);
    for c in text {
        if *c == b'.' && !point && behind != 0 {
            point = true;
            continue;
        }
        if !c.is_ascii_digit() || point && left == 0 {
            return None;
        }
        any = true;
        left -= point as u8;
        value = times_ten(value)?.checked_add((*c - b'0') as u32)?;
    }
    // "12" means "12.00".
    while left != 0 {
        value = times_ten(value)?;
        left -= 1;
    }
    any.then_some((minus, value))
}

#[cfg(not(target_os = "none"))]
fn times_ten(n: u32) -> Option<u32> {
    if n > u32::MAX / 10 { None } else { Some(n * 10) }
}

macro_rules! numbers {
    ($($type:ident, $kind:literal, $flip:expr, $minus:expr;)*) => { $(
        impl Field for $type {
            const SIZE: usize = size_of::<$type>();
            const KIND: u8 = $kind;
            type Key<'a> = $type;
            fn store(&self, to: &mut [u8]) {
                // The high byte first, and negative numbers below the others: so comparing the bytes compares the numbers.
                store_bytes(to, &(*self ^ $flip).to_be_bytes());
            }
            fn load(from: &[u8]) -> $type {
                $type::from_be_bytes(bytes(from)) ^ $flip
            }
            fn store_key(key: $type, to: &mut [u8]) {
                key.store(to);
            }
            fn show(&self, out: &mut dyn Write) -> fmt::Result {
                // (`as` keeps the value: the negative ones are written as such.)
                #[allow(unused_comparisons)]
                let minus = *self < 0;
                let size = if minus { (*self as u32).wrapping_neg() } else { *self as u32 };
                show_number(minus, size, 0, 1, out)
            }
            fn parse(text: &str) -> Option<$type> {
                let (minus, size) = parse_number(text, 0)?;
                // The greatest one, and how far it goes below 0.
                if size > if minus { $minus } else { $type::MAX as u32 } {
                    return None;
                }
                Some(if minus { size.wrapping_neg() } else { size } as $type)
            }
        }
    )* };
}

numbers! {
    u8, 1, 0, 0;
    u16, 2, 0, 0;
    u32, 3, 0, 0;
    i8, 4, i8::MIN, 0x80;
    i16, 5, i16::MIN, 0x8000;
    i32, 6, i32::MIN, 0x8000_0000;
}

/// `yes` and `no` in text files.
impl Field for bool {
    const SIZE: usize = 1;
    const KIND: u8 = 7;
    type Key<'a> = bool;
    fn store(&self, to: &mut [u8]) {
        store_bytes(to, &[*self as u8]);
    }
    fn load(from: &[u8]) -> bool {
        from.first().is_some_and(|b| *b != 0)
    }
    fn store_key(key: bool, to: &mut [u8]) {
        key.store(to);
    }
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        out.write_str(if *self { "yes" } else { "no" })
    }
    fn parse(text: &str) -> Option<bool> {
        match text {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        }
    }
}

/// Writes a text, with zeros behind it. Once for all lengths of `Text`.
#[inline(never)]
fn write_text(text: &str, to: &mut [u8]) {
    let mut from = text.bytes();
    for to in to {
        *to = loop {
            match from.next() {
                None => break 0,
                Some(c @ 1..=0x7F) => break c,
                // Of a character that isn't ASCII, only the first byte counts.
                Some(0x80..=0xBF) => {}
                Some(_) => break b'?',
            }
        };
    }
}

/// Writes a text for a line of a text file.
#[inline(never)]
fn show_text(text: &[u8], out: &mut dyn Write) -> fmt::Result {
    // With a comma in it, it needs quotation marks, and those inside have to be doubled. Spaces at the edges would get lost
    // in some programs.
    let quotes = text.first() == Some(&b' ') || text.last() == Some(&b' ') || text.iter().any(|c| matches!(c, b',' | b'"' | b'\n'));
    if quotes {
        out.write_char('"')?;
    }
    for c in text {
        if *c == b'"' {
            out.write_char('"')?;
        }
        out.write_char(if *c == b'\n' { ' ' } else { *c as char })?;
    }
    if quotes { out.write_char('"') } else { Ok(()) }
}

#[inline(never)]
fn until_zero(b: &[u8]) -> &[u8] {
    let mut n = 0;
    while b.get(n).is_some_and(|c| *c != 0) {
        n += 1;
    }
    // `&b[..n]` would cost 5 KB in a program without `println!`: its error message has numbers in it.
    b.get(..n).unwrap_or(&[])
}

/// A text of up to `N` characters, kept in place: for names, towns, descriptions.
///
/// It behaves like a `&str`: print it, compare it, use all methods of `str`.
///
/// ```ignore
/// use c64::data::Text;
/// let town: Text<16> = "London".into();
/// println!("{town} has {} letters", town.len());
/// assert!(town == "London" && town.starts_with("Lon"));
/// ```
///
/// What is longer is cut off, and characters that ASCII doesn't have become `?`.
///
/// In an index, capital and small letters count as the same: `find(Customer::name, "ada")` finds `Ada`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text<const N: usize>([u8; N]);

impl<const N: usize> Text<N> {
    /// Makes one from a text. `"...".into()` does the same.
    ///
    /// ```ignore
    /// use c64::data::Text;
    /// let name = Text::<8>::new("Commodore"); // 9 letters
    /// assert!(name == "Commodor");
    /// ```
    #[inline(always)]
    pub fn new(text: &str) -> Self {
        const { assert!(N >= 1 && N <= 240, "Text: it can have 1 to 240 characters") };
        let mut b = [0; N];
        write_text(text, &mut b);
        Text(b)
    }


    /// The text.
    ///
    /// ```ignore
    /// use c64::data::Text;
    /// let name = Text::<20>::new("Ada");
    /// screen::print(name.as_str());
    /// ```
    pub fn as_str(&self) -> &str {
        // SAFETY: `write_text` and `load` leave only ASCII in it.
        unsafe { core::str::from_utf8_unchecked(until_zero(&self.0)) }
    }
}

impl<const N: usize> Default for Text<N> {
    fn default() -> Self {
        Text([0; N])
    }
}

impl<const N: usize> Deref for Text<N> {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl<const N: usize> From<&str> for Text<N> {
    fn from(text: &str) -> Self {
        Text::new(text)
    }
}

impl<const N: usize> PartialEq<&str> for Text<N> {
    fn eq(&self, other: &&str) -> bool {
        self.as_str().as_bytes() == other.as_bytes()
    }
}

impl<const N: usize> PartialEq<str> for Text<N> {
    fn eq(&self, other: &str) -> bool {
        self.as_str().as_bytes() == other.as_bytes()
    }
}

impl<const N: usize> fmt::Display for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// The text without quotation marks: those would bring 20 KB of tables into the program.
impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<const N: usize> Field for Text<N> {
    const SIZE: usize = N;
    const KIND: u8 = 8;
    const FOLD: bool = true;
    type Key<'a> = &'a str;
    fn store(&self, to: &mut [u8]) {
        store_bytes(to, &self.0);
    }
    fn load(from: &[u8]) -> Self {
        let mut b = [0; N];
        for (to, from) in b.iter_mut().zip(from) {
            *to = *from & 0x7F;
        }
        Text(b)
    }
    fn store_key(key: &str, to: &mut [u8]) {
        write_text(key, to);
    }
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        show_text(until_zero(&self.0), out)
    }
    fn parse(text: &str) -> Option<Self> {
        Some(Text::new(text))
    }
}

/// A day: year, month, day. `Date::default()` is "no date", and shows nothing.
///
/// ```ignore
/// use c64::data::Date;
/// let birthday = Date::new(1982, 8, 1).unwrap();
/// println!("The C64 was born on {birthday}"); // 1982-08-01
/// assert!(birthday < Date::new(1985, 1, 1).unwrap());
/// ```
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// `None`: there is no such day.
    ///
    /// ```ignore
    /// use c64::data::Date;
    /// assert!(Date::new(1984, 2, 29).is_some()); // a leap year
    /// assert!(Date::new(1985, 2, 29).is_none());
    /// ```
    pub fn new(year: u16, month: u8, day: u8) -> Option<Date> {
        let last = match month {
            2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        (year >= 1 && year <= 9999 && day >= 1 && day <= last).then_some(Date { year, month, day })
    }

    /// The year; 0 if it is no date.
    ///
    /// ```ignore
    /// let day = data::Date::new(1982, 8, 1).unwrap();
    /// assert_eq!(day.year(), 1982);
    /// ```
    pub fn year(self) -> u16 {
        self.year
    }

    /// The month, 1 to 12; 0 if it is no date.
    ///
    /// ```ignore
    /// let day = data::Date::new(1982, 8, 1).unwrap();
    /// assert_eq!(day.month(), 8);
    /// ```
    pub fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, 1 to 31; 0 if it is no date.
    ///
    /// ```ignore
    /// let day = data::Date::new(1982, 8, 1).unwrap();
    /// assert_eq!(day.day(), 1);
    /// ```
    pub fn day(self) -> u8 {
        self.day
    }
}

/// `1982-08-01`, in this order so that a list of texts is sorted, too.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.show(f)
    }
}

impl fmt::Debug for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Field for Date {
    const SIZE: usize = 4;
    const KIND: u8 = 9;
    type Key<'a> = Date;
    fn store(&self, to: &mut [u8]) {
        let [high, low] = self.year.to_be_bytes();
        store_bytes(to, &[high, low, self.month, self.day]);
    }
    fn load(from: &[u8]) -> Date {
        let [high, low, month, day] = bytes(from);
        Date { year: u16::from_be_bytes([high, low]), month, day }
    }
    fn store_key(key: Date, to: &mut [u8]) {
        key.store(to);
    }
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        if self.day == 0 {
            return Ok(());
        }
        show_number(false, self.year as u32, 0, 4, out)?;
        show_number(true, self.month as u32, 0, 2, out)?;
        show_number(true, self.day as u32, 0, 2, out)
    }
    fn parse(text: &str) -> Option<Date> {
        if text.is_empty() {
            return Some(Date::default());
        }
        // Year, month, day: each one begins anew behind a '-'.
        let (mut parts, mut part, mut any) = ([0u16; 3], 0, false);
        for c in text.bytes() {
            if c == b'-' && any && part < 2 {
                part += 1;
                any = false;
            } else if c.is_ascii_digit() && parts[part] < 1000 {
                parts[part] = parts[part] * 10 + (c - b'0') as u16;
                any = true;
            } else {
                return None;
            }
        }
        let [year, month, day] = parts;
        if part == 2 && any && month <= 12 && day <= 31 { Date::new(year, month as u8, day as u8) } else { None }
    }
}

/// An amount of money: two digits behind the point, up to 21 million.
///
/// The C64 calculates it as whole cents, so nothing is rounded: 0.10 + 0.20 is 0.30, which isn't true for
/// numbers with a floating point.
///
/// ```ignore
/// use c64::data::Money;
/// let price = Money::new(1999); // 19.99
/// println!("Three of them: {}", price * 3); // 59.97
/// ```
pub type Money = Fixed<2>;

/// A number with `D` digits behind the point, for amounts, weights and prices: exact, and much quicker than
/// decimals with a floating point. With two digits its name is [`Money`].
///
/// ```ignore
/// use c64::data::Fixed;
/// let weight = Fixed::<3>::new(1250); // 1.250
/// let both = weight + Fixed::new(500);
/// println!("{both} kg"); // 1.750 kg
/// ```
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fixed<const D: usize>(i32);

impl<const D: usize> Fixed<D> {
    /// Makes one from its digits without the point: 1999 is 19.99.
    ///
    /// ```ignore
    /// use c64::data::Money;
    /// let debt = Money::new(-250); // -2.50
    /// ```
    pub const fn new(digits: i32) -> Self {
        const { assert!(D >= 1 && D <= 9, "Fixed: it can have 1 to 9 digits behind the point") };
        Fixed(digits)
    }

    /// The digits without the point: 1999 for 19.99.
    ///
    /// ```ignore
    /// use c64::data::Money;
    /// // Half of it, rounded down.
    /// let price = Money::new(1999);
    /// let half = Money::new(price.digits() / 2); // 9.99
    /// ```
    pub const fn digits(self) -> i32 {
        self.0
    }

    /// Reads a number that somebody has typed: `12.34`, `12.3`, `12`, `-0.5`. `None`: it isn't one, has too many digits
    /// behind the point, or is too big.
    ///
    /// ```ignore
    /// use c64::data::Money;
    /// assert!(Money::parse("12.5") == Some(Money::new(1250)));
    /// assert!(Money::parse("12.345").is_none() && Money::parse("much").is_none());
    /// ```
    pub fn parse(text: &str) -> Option<Self> {
        let (minus, digits) = parse_number(text, D as u8)?;
        let value = i32::try_from(digits).ok()?;
        Some(Fixed(if minus { -value } else { value }))
    }
}

/// `19.99`
impl<const D: usize> fmt::Display for Fixed<D> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut b = [0; 12];
        let from = digits(self.0.unsigned_abs(), D as u8, D as u8 + 1, &mut b);
        // Right-aligned with `{:8}`, as all numbers.
        f.pad_integral(self.0 >= 0, "", text_of(&b, from))
    }
}

impl<const D: usize> fmt::Debug for Fixed<D> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl<const D: usize> Add for Fixed<D> {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Fixed(self.0 + other.0)
    }
}

impl<const D: usize> Sub for Fixed<D> {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Fixed(self.0 - other.0)
    }
}

impl<const D: usize> AddAssign for Fixed<D> {
    fn add_assign(&mut self, other: Self) {
        self.0 += other.0;
    }
}

impl<const D: usize> SubAssign for Fixed<D> {
    fn sub_assign(&mut self, other: Self) {
        self.0 -= other.0;
    }
}

impl<const D: usize> Neg for Fixed<D> {
    type Output = Self;
    fn neg(self) -> Self {
        Fixed(-self.0)
    }
}

/// A price times a number of pieces.
impl<const D: usize> Mul<i32> for Fixed<D> {
    type Output = Self;
    fn mul(self, times: i32) -> Self {
        Fixed(self.0 * times)
    }
}

impl<const D: usize> Field for Fixed<D> {
    const SIZE: usize = 4;
    const KIND: u8 = 16 + D as u8;
    type Key<'a> = Self;
    fn store(&self, to: &mut [u8]) {
        self.0.store(to);
    }
    fn load(from: &[u8]) -> Self {
        Fixed(i32::load(from))
    }
    fn store_key(key: Self, to: &mut [u8]) {
        key.store(to);
    }
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        show_number(self.0 < 0, self.0.unsigned_abs(), D as u8, D as u8 + 1, out)
    }
    fn parse(text: &str) -> Option<Self> {
        Fixed::parse(text)
    }
}

/// Tells which record of a table it is. You get one from [`add`](crate::Database::add) and
/// [`find`](crate::Database::find), and with it [`get`](crate::Database::get), [`update`](crate::Database::update) and
/// [`remove`](crate::Database::remove) go directly to the record.
///
/// It can be a field in another table: so an order knows its customer. `Id::default()` belongs to no record.
///
/// ```ignore
/// data::table! {
///     struct Customer in "customers" { #[index] name: Text<20>, }
/// }
/// data::table! {
///     struct Order in "orders" {
///         #[index] customer: Id<Customer>,
///         amount: u16,
///     }
/// }
///
/// fn order(shop: &mut Database, name: &str, amount: u16) -> Result<(), data::Error> {
///     if let Some((customer, _)) = shop.find(Customer::name, name)? {
///         shop.add(&Order { customer, amount })?;
///     }
///     shop.save()
/// }
/// ```
///
/// It stays the same as long as the record is there. After `remove`, a new record can get it: so don't keep the `Id` of
/// something you have removed.
pub struct Id<T> {
    page: u16,
    number: u8,
    of: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Of the record that `store` was just busy with.
    pub(crate) fn taken() -> Self {
        Id { page: PAGE.get(), number: NUMBER.get(), of: PhantomData }
    }

    /// The next action is about this record.
    pub(crate) fn take(self) {
        PAGE.set(self.page);
        NUMBER.set(self.number);
    }

    /// Of the record of the last step of an [`Untyped`](crate::database::Untyped) list.
    #[doc(hidden)]
    pub fn last() -> Self {
        Self::taken()
    }

    /// The same record, for a type that the caller knows to be its own.
    #[doc(hidden)]
    pub fn cast<U>(self) -> Id<U> {
        Id { page: self.page, number: self.number, of: PhantomData }
    }
}

// By hand: `derive` would ask for a `T` that can be copied.
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.page == other.page && self.number == other.number
    }
}

impl<T> Eq for Id<T> {}

impl<T> Default for Id<T> {
    fn default() -> Self {
        Id { page: 0, number: 0, of: PhantomData }
    }
}

/// For looking at it while you search for a mistake: page and place.
impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{}", self.page, self.number)
    }
}

/// In a text file, an `Id` has no meaning outside of this database: take a number or name of your own for that.
impl<T> Field for Id<T> {
    const SIZE: usize = 3;
    const KIND: u8 = 10;
    type Key<'a> = Self;
    fn store(&self, to: &mut [u8]) {
        let [high, low] = self.page.to_be_bytes();
        store_bytes(to, &[high, low, self.number]);
    }
    fn load(from: &[u8]) -> Self {
        let [high, low, number] = bytes(from);
        Id { page: u16::from_be_bytes([high, low]), number, of: PhantomData }
    }
    fn store_key(key: Self, to: &mut [u8]) {
        key.store(to);
    }
    fn show(&self, out: &mut dyn Write) -> fmt::Result {
        write!(out, "{self:?}")
    }
    fn parse(text: &str) -> Option<Self> {
        let (page, number) = text.split_once('/')?;
        Some(Id { page: page.parse().ok()?, number: number.parse().ok()?, of: PhantomData })
    }
}
