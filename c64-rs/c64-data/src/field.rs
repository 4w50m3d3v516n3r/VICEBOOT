//! What can be in a record.

use core::fmt::{self, Write};
use core::marker::PhantomData;
use core::ops::{Add, AddAssign, Deref, Mul, Neg, Sub, SubAssign};

use crate::store::{NUMBER, PAGE};

/// Types that the fields of a [`table!`](crate::table) can have.
///
/// There already are: `u8`, `u16`, `u32`, `i8`, `i16`, `i32`, `bool`, [`Text`], [`Date`], [`Money`] and other
/// [`Fixed`] numbers, and [`Id`] for a link to another record. You only need this trait for a type of your own.
///
/// **How a field is kept:** on the disk, a record is a row of bytes, and each field has its place in it, [`SIZE`]
/// bytes long. [`store`] writes those bytes, [`load`] reads them back. An index compares them byte by byte, from the
/// first one on, like words in a dictionary: so bytes that are greater should mean "comes later", and then a list sorted
/// by this field has the right order. That is why the numbers here are written with the high byte first.
///
/// [`show`] and [`parse`] turn the value into text and back: for [`export`](crate::Database::export) and
/// [`import`](crate::Database::import), and for the forms and lists of `c64-ui`, which show and read values with them.
///
/// [`SIZE`]: Field::SIZE
/// [`store`]: Field::store
/// [`load`]: Field::load
/// [`show`]: Field::show
/// [`parse`]: Field::parse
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
    /// The bytes it needs in a record. A whole record can have up to 240 bytes, and a field with `#[index]` or
    /// `#[unique]` up to 40: [`table!`](crate::table) checks both while compiling.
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
    /// What you give to [`find`](crate::Database::find), [`from`](crate::Database::from) and
    /// [`equal`](crate::Database::equal) to search by this field: mostly the type itself, for [`Text`] a `&str`, so that
    /// you can search for `"Ada"` without making a `Text` first.
    type Key<'a>;
    /// Writes the bytes; `to` has the length [`SIZE`](Field::SIZE). Greater bytes, compared from the first one on, must
    /// mean a value that comes later in a sorted list.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// let mut b = [0; 2];
    /// 1541u16.store(&mut b);
    /// assert!(b == [0x06, 0x05]); // the high byte first, so that greater numbers come later
    /// ```
    fn store(&self, to: &mut [u8]);
    /// Makes the value from the bytes again: the way back of [`store`](Field::store). `from` has the length
    /// [`SIZE`](Field::SIZE).
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// assert!(u16::load(&[0x06, 0x05]) == 1541);
    /// ```
    fn load(from: &[u8]) -> Self;
    /// The same bytes as [`store`](Field::store), from a [`Key`](Field::Key): what a search compares with the index.
    /// For most types it calls `key.store(to)`.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// let mut b = [0; 4];
    /// // The key of a `Text` is a `&str`.
    /// Text::<4>::store_key("Ada", &mut b);
    /// assert!(b == *b"Ada\0");
    /// ```
    fn store_key(key: Self::Key<'_>, to: &mut [u8]);
    /// Writes the value as text: for `c64-ui`'s forms and lists, and for [`export`](crate::Database::export), which
    /// puts a [`Text`] in quotation marks where a file needs them. What [`parse`](Field::parse) reads should be what
    /// this writes.
    ///
    /// ```ignore
    /// use c64::data::Field;
    /// Money::new(59500).show(&mut screen::Screen).ok(); // 595.00
    /// ```
    fn show(&self, out: &mut dyn Write) -> fmt::Result;
    /// The value in a line of a text file: as [`show`](Field::show) writes it; a [`Text`] in quotation marks where it
    /// has a comma, a quotation mark or a space at an end.
    #[doc(hidden)]
    fn show_in_file(&self, out: &mut dyn Write) -> fmt::Result {
        self.show(out)
    }
    /// Reads a value from a text: for [`import`](crate::Database::import), and for what people type into a field of a
    /// `c64-ui` form. `None`: it can't be read; `import` then says [`Error::BadLine`](crate::Error::BadLine), and a
    /// form asks again.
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

/// Writes a text for a line of a text file. Not for forms and lists: there the quotation marks would be part of what
/// people change.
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
/// It takes exactly `N` bytes, in memory and in the record, however long the text is: a text shorter than `N` has
/// zeros behind it. So choose `N` for the longest text you expect, and not much more: four records of 60 bytes share a
/// block of the disk. `N` can be 1 to 240.
///
/// What is longer is cut off, and characters that ASCII doesn't have become `?` (one `?` for each character).
///
/// In an index, capital and small letters count as the same: `find(Customer::name, "ada")` finds `Ada`.
///
/// See also [`Text::new`], and [`Field`] for the other types a record can have.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text<const N: usize>([u8; N]);

impl<const N: usize> Text<N> {
    /// Makes one from a text. `"...".into()` does the same.
    ///
    /// It copies the first `N` characters; what is longer is cut off, and each character that ASCII doesn't have
    /// becomes a `?`.
    ///
    /// ```ignore
    /// use c64::data::Text;
    /// let name = Text::<8>::new("Commodore"); // 9 letters
    /// assert!(name == "Commodor");
    /// let town = Text::<8>::new("Zürich");
    /// assert!(town == "Z?rich");
    /// ```
    ///
    /// With `N` 0 or above 240 the program doesn't compile.
    #[inline(always)]
    pub fn new(text: &str) -> Self {
        const { assert!(N >= 1 && N <= 240, "Text: it can have 1 to 240 characters") };
        let mut b = [0; N];
        write_text(text, &mut b);
        Text(b)
    }


    /// The text, without the zeros behind it, as a `&str` that points into the `Text`: nothing is copied. Mostly you
    /// don't need it, because a `Text` can be used as a `&str` already; take it where a function wants exactly a `&str`.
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
        out.write_str(self.as_str())
    }
    fn show_in_file(&self, out: &mut dyn Write) -> fmt::Result {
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
///
/// Dates compare and sort as days do: the earlier one is smaller, and "no date" comes before all others. In a record it
/// takes 4 bytes. It is printed, exported and typed into a form as `1982-08-01`, which also sorts right as text.
///
/// The C64 has no clock that knows the day, so your program asks for it or reads it from a file.
///
/// See also [`Date::new`].
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// The day with this year (1 to 9999), month (1 to 12) and day of the month. `None`: there is no such day, for
    /// example the 31st of April, or the 29th of February in a year that isn't a leap year.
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

    /// The year, 1 to 9999; 0 if it is no date (`Date::default()`).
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

/// An amount of money: two digits behind the point, from -21,474,836.48 to 21,474,836.47.
///
/// The C64 calculates it as whole cents, so nothing is rounded: 0.10 + 0.20 is 0.30, which isn't true for
/// numbers with a floating point.
///
/// ```ignore
/// use c64::data::Money;
/// let price = Money::new(1999); // 19.99
/// println!("Three of them: {}", price * 3); // 59.97
/// ```
///
/// It is a [`Fixed`] number with 2 digits: everything there is true for it, also when it panics.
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
///
/// **How it works:** it keeps all digits as one whole number, an `i32`: 1.250 is 1250. So adding and subtracting are
/// those of whole numbers, and only printing puts the point in. The range is that of an `i32`, -2,147,483,648 to
/// 2,147,483,647, counted in the last digit (cents for `Money`): for `Money` about 21 million either way. In a record it takes 4 bytes.
///
/// It can be added, subtracted, negated, and multiplied by an `i32` (a price times a number of pieces). For
/// anything else, calculate with [`digits`](Fixed::digits) and make a new one with [`new`](Fixed::new).
///
/// `{}` prints at least one digit before the point and all `D` behind it (`0.05`); `{:8}` puts it right-aligned into 8
/// places, as with all numbers.
///
/// Panics if a result goes beyond the range: a project made by `cargo c64 new` has Rust's checks for overflow
/// switched on (`overflow-checks = true` in its `Cargo.toml`).
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fixed<const D: usize>(i32);

impl<const D: usize> Fixed<D> {
    /// Makes one from its digits without the point: 1999 is 19.99. It is a `const fn`, so prices can be constants.
    ///
    /// ```ignore
    /// use c64::data::Money;
    /// let debt = Money::new(-250); // -2.50
    /// const SHIPPING: Money = Money::new(495); // 4.95
    /// ```
    ///
    /// For a text that somebody has typed, see [`parse`](Fixed::parse). With `D` 0 or above 9 the program doesn't
    /// compile.
    pub const fn new(digits: i32) -> Self {
        const { assert!(D >= 1 && D <= 9, "Fixed: it can have 1 to 9 digits behind the point") };
        Fixed(digits)
    }

    /// The digits without the point: 1999 for 19.99. The way back of [`new`](Fixed::new): for what the operators
    /// don't do, such as dividing.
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
    /// Missing digits behind the point count as zeros, so `"12.3"` is 12.30. A form of `c64-ui` reads a field of this
    /// type with it, and [`import`](crate::Database::import) a value of a text file.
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
///
/// **How it works:** an `Id` is the record's place: the number of its block in the database's file, and its place in
/// that block. That is why [`get`](crate::Database::get) goes straight to that block, without an index. In a record it takes 3 bytes.
/// `{:?}` prints the two numbers, as `27/3`, for looking at it while you search for a mistake. The type `T` says which
/// table it belongs to, so an `Id<Customer>` can't be given to a function that wants an `Id<Order>`.
///
/// In a text file of [`export`](crate::Database::export), an `Id` means nothing outside of this database: give the
/// records a number or name of your own when they leave it.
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

    /// A number of up to 24 bits in the shape of an `Id`: for lists that aren't in a database (`c64-ui`'s lists of
    /// `expansion::Records`).
    #[doc(hidden)]
    pub fn of_number(n: u32) -> Self {
        Id { page: (n >> 8) as u16, number: n as u8, of: PhantomData }
    }

    /// The number of [`of_number`](Id::of_number).
    #[doc(hidden)]
    pub fn as_number(self) -> u32 {
        (self.page as u32) << 8 | self.number as u32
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
