//! From a `struct` to a table: the macro, and what it makes.

use core::fmt::{self, Write};
use core::marker::PhantomData;

use crate::Field;
use crate::store::RECORD;
use crate::tree::MAX_KEY;

/// The bytes a record can have.
pub(crate) const MAX_RECORD: usize = 240;
pub(crate) const MAX_INDEXES: usize = 4;
/// The bytes of a table's name.
pub(crate) const MAX_NAME: usize = 14;

/// Describes what a table's records look like: a `struct` that can be saved, searched, and sorted.
///
/// ```ignore
/// data::table! {
///     /// Somebody who buys from us.
///     pub struct Customer in "customers" {
///         #[unique] number: u16,
///         #[index] name: Text<20>,
///         town: Text<16>,
///         owes: Money,
///     }
/// }
///
/// let mut ada = Customer { number: 1, name: "Ada".into(), town: "London".into(), owes: Money::new(0) };
/// ada.owes += Money::new(1250);
/// println!("{} owes us {}", ada.name, ada.owes);
/// ```
///
/// It looks like a `struct`, and it is one. In addition:
///
/// - **`in "customers"`**: the table's name on the disk, up to 14 characters.
/// - **`#[index]`** before a field: the table can be searched and sorted by it. At least one field needs it, and up to four can have
///   it; each costs about a second when a record is added. In the index, a field can have up to 40 bytes.
/// - **`#[unique]`**: the same, and no two records can have the same value. [`add`](crate::Database::add) and
///   [`update`](crate::Database::update) give [`Error::Exists`](crate::Error::Exists) then.
/// - For each of these fields there is a constant with the same name: `Customer::name`. That is what you give to
///   [`find`](crate::Database::find), [`all`](crate::Database::all) and the others.
/// - The `struct` can be cloned, compared, and printed with `{:?}`, and `Customer::default()` is an empty one. So you can leave out fields:
///   `Customer { number: 7, ..Default::default() }`.
///
/// Which types a field can have: [`Field`]. A record can have up to 240 bytes; four of 60 share a block of the disk.
///
/// # Checked while compiling
///
/// When a program uses the table with a [`Database`](crate::Database), the compiler checks it, and stops with a
/// message that says what is wrong:
///
/// - the name behind `in` has 1 to 14 characters;
/// - at least one field, and at most four, have `#[index]` or `#[unique]`;
/// - each of those fields has at most 40 bytes;
/// - the whole record has at most 240 bytes.
///
/// # When you change it later
///
/// Then the table on the disk has other fields than your program, and you get
/// [`Error::OtherFields`](crate::Error::OtherFields) instead of nonsense. To keep the data: let the old program
/// [`export`](crate::Database::export) it, and the new one [`import`](crate::Database::import) it into a table with
/// another name.
#[macro_export]
macro_rules! table {
    ($(#[$outer:meta])* $vis:vis struct $name:ident in $file:literal { $($fields:tt)* }) => {
        $crate::__table!(@read [$(#[$outer])* $vis struct $name in $file] [] [] 0 $($fields)*);
    };
}

/// Reads the fields one after the other: attributes, then the field itself. The number: 1 with an index, 2 if unique.
#[doc(hidden)]
#[macro_export]
macro_rules! __table {
    (@read $head:tt $done:tt $docs:tt $flag:tt #[index] $($rest:tt)*) => {
        $crate::__table!(@read $head $done $docs 1 $($rest)*);
    };
    (@read $head:tt $done:tt $docs:tt $flag:tt #[unique] $($rest:tt)*) => {
        $crate::__table!(@read $head $done $docs 2 $($rest)*);
    };
    (@read $head:tt $done:tt [$($docs:tt)*] $flag:tt #[$doc:meta] $($rest:tt)*) => {
        $crate::__table!(@read $head $done [$($docs)* #[$doc]] $flag $($rest)*);
    };
    (@read $head:tt [$($done:tt)*] $docs:tt $flag:tt $vis:vis $field:ident : $type:ty, $($rest:tt)*) => {
        $crate::__table!(@read $head [$($done)* { $docs $flag [$vis] $field [$type] }] [] 0 $($rest)*);
    };
    (@read $head:tt [$($done:tt)*] $docs:tt $flag:tt $vis:vis $field:ident : $type:ty) => {
        $crate::__table!(@read $head [$($done)* { $docs $flag [$vis] $field [$type] }] [] 0);
    };
    (@read
        [$(#[$outer:meta])* $vis:vis struct $name:ident in $file:literal]
        [$({ [$($docs:tt)*] $flag:tt [$fvis:vis] $field:ident [$type:ty] })*]
        [] 0
    ) => {
        $(#[$outer])*
        #[derive(Clone, Debug, Default, PartialEq)]
        $vis struct $name {
            $($($docs)* $fvis $field: $type,)*
        }

        #[allow(non_upper_case_globals, dead_code)]
        impl $name {
            $($crate::__table!(@constant $flag $vis $field $type);)*
        }

        impl $crate::Table for $name {
            const COLUMNS: &'static [$crate::Column] = &[$($crate::Column::new::<$type>(stringify!($field), $flag),)*];
            const INFO: &'static $crate::Info = &$crate::Info::new($file, Self::COLUMNS);

            fn store(&self) {
                $($crate::store(&self.$field, const { $crate::place_of(Self::COLUMNS, stringify!($field)) });)*
            }

            fn load() -> Self {
                Self { $($field: $crate::load(const { $crate::place_of(Self::COLUMNS, stringify!($field)) })),* }
            }
        }
    };
    (@constant 0 $vis:vis $field:ident $type:ty) => {};
    (@constant $flag:tt $vis:vis $field:ident $type:ty) => {
        /// The index for this field.
        $vis const $field: $crate::Index<Self, $type> = $crate::Index::new($crate::index_of(<Self as $crate::Table>::COLUMNS, stringify!($field)));
    };
}

/// What [`table!`](crate::table) makes of a `struct`: how its fields become the bytes of a record and back, and its
/// name on the disk. The macro writes all of it; don't implement it yourself. You need the name only for functions that
/// work with any table:
///
/// ```ignore
/// use c64::data::Table;
///
/// fn print_count<T: Table>(shop: &mut Database, what: &str) -> Result<(), data::Error> {
///     println!("{} {what}", shop.count::<T>()?);
///     Ok(())
/// }
/// ```
pub trait Table: Sized {
    /// Only for calculating while compiling, and for `export` and `import`: other programs don't have it in memory.
    #[doc(hidden)]
    const COLUMNS: &'static [Column];
    #[doc(hidden)]
    const INFO: &'static Info;
    #[doc(hidden)]
    fn store(&self);
    #[doc(hidden)]
    fn load() -> Self;
}

/// An index of the table `T`, for a field of type `F`: the constants with a field's name that [`table!`](crate::table)
/// makes, `Item::name` for a field `name` with `#[index]` or `#[unique]`.
///
/// It is only a small number that says which of the table's indexes is meant; the index itself is on the disk. Give it
/// to [`find`](crate::Database::find), [`all`](crate::Database::all), [`from`](crate::Database::from),
/// [`equal`](crate::Database::equal) and [`export`](crate::Database::export). Its two types let the compiler check that
/// the index belongs to the table you mean, and that a key has the field's type. It can be copied.
///
/// ```ignore
/// data::table! {
///     struct Friend in "friends" {
///         #[index] name: Text<20>,
///         #[index] born: Date,
///     }
/// }
///
/// fn print_by_age(shop: &mut Database) -> Result<(), data::Error> {
///     // `Friend::born` is an `Index<Friend, Date>`.
///     let mut list = shop.all(Friend::born);
///     while let Some((_, friend)) = list.next(shop)? {
///         println!("{} {}", friend.born, friend.name);
///     }
///     Ok(())
/// }
/// ```
pub struct Index<T, F> {
    pub(crate) number: u8,
    of: PhantomData<fn() -> (T, F)>,
}

impl<T, F> Index<T, F> {
    #[doc(hidden)]
    pub const fn new(number: u8) -> Self {
        Index { number, of: PhantomData }
    }
}

// By hand: `derive` would ask for types that can be copied.
impl<T, F> Clone for Index<T, F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, F> Copy for Index<T, F> {}

// ---- For the macro's code only ----

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Column {
    pub(crate) name: &'static str,
    size: usize,
    kind: u8,
    fold: bool,
    flag: u8,
    /// Writes the field as text, from its bytes in the record, and the way back. `false`: it can't be read.
    show: fn(u8, &mut dyn Write) -> fmt::Result,
    parse: fn(u8, &str) -> bool,
}

fn show<F: Field>(at: u8, out: &mut dyn Write) -> fmt::Result {
    load::<F>(at).show_in_file(out)
}

fn parse<F: Field>(at: u8, text: &str) -> bool {
    let field = F::parse(text);
    if let Some(field) = &field {
        store(field, at);
    }
    field.is_some()
}

impl Column {
    pub const fn new<F: Field>(name: &'static str, flag: u8) -> Column {
        Column { name, size: F::SIZE, kind: F::KIND, fold: F::FOLD, flag, show: show::<F>, parse: parse::<F> }
    }
}

/// A table, as the functions in `store` want it. For the 6502: arrays of bytes instead of an array of structs.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Info {
    /// With zeros behind it.
    pub(crate) name: [u8; MAX_NAME],
    /// Different if the fields are different.
    pub(crate) mark: u16,
    /// Of a record.
    pub(crate) size: u8,
    /// A bit for each record on a page.
    pub(crate) full: u16,
    /// The indexes: their number, and for each one where its field is in the record.
    pub(crate) count: u8,
    pub(crate) key_at: [u8; MAX_INDEXES],
    pub(crate) key_size: [u8; MAX_INDEXES],
    /// Small letters count as capital ones.
    pub(crate) fold: [bool; MAX_INDEXES],
    pub(crate) unique: [bool; MAX_INDEXES],
}

const fn mix(mark: u16, byte: u8) -> u16 {
    (mark ^ byte as u16).wrapping_mul(0x6255).rotate_left(5)
}

impl Info {
    pub(crate) const NONE: Info = Info { name: [0; MAX_NAME], mark: 0x64, size: 0, full: 0, count: 0, key_at: [0; 4], key_size: [0; 4], fold: [false; 4], unique: [false; 4] };

    pub const fn new(name: &'static str, columns: &'static [Column]) -> Info {
        assert!(name.len() >= 1 && name.len() <= MAX_NAME, "table!: the name behind `in` needs 1 to 14 characters");
        let mut info = Info::NONE;
        let mut i = 0;
        while i < name.len() {
            info.name[i] = name.as_bytes()[i];
            i += 1;
        }
        let (mut size, mut count, mut i) = (0, 0, 0);
        while i < columns.len() {
            let c = &columns[i];
            let mut k = 0;
            while k < c.name.len() {
                info.mark = mix(info.mark, c.name.as_bytes()[k]);
                k += 1;
            }
            info.mark = mix(mix(mix(info.mark, c.size as u8), c.kind), c.flag);
            if c.flag != 0 {
                assert!(count < MAX_INDEXES, "table!: up to 4 fields can have #[index] or #[unique]");
                assert!(c.size <= MAX_KEY, "table!: a field with #[index] or #[unique] can have up to 40 bytes");
                info.key_at[count] = size as u8;
                info.key_size[count] = c.size as u8;
                info.fold[count] = c.fold;
                info.unique[count] = c.flag == 2;
                count += 1;
            }
            size += c.size;
            assert!(size <= MAX_RECORD, "table!: a record can have up to 240 bytes");
            i += 1;
        }
        assert!(count > 0, "table!: put #[index] or #[unique] before at least one field, to find the records again");
        info.size = size as u8;
        info.count = count as u8;
        // What has room on a page behind its 5 bytes, but a page has only 16 bits for it.
        let places = 249 / size;
        info.full = if places > 15 { 0xFFFF } else { (1 << places) - 1 };
        info
    }
}

/// Which of the indexes belongs to this field.
#[doc(hidden)]
pub const fn index_of(columns: &[Column], name: &str) -> u8 {
    let (mut number, mut i) = (0, 0);
    while !same(columns[i].name, name) {
        if columns[i].flag != 0 {
            number += 1;
        }
        i += 1;
    }
    number
}

/// Where a field begins in the record.
#[doc(hidden)]
pub const fn place_of(columns: &[Column], name: &str) -> u8 {
    let (mut at, mut i) = (0, 0);
    while !same(columns[i].name, name) {
        at += columns[i].size;
        i += 1;
    }
    at as u8
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut i = 0;
    while i < a.len() && i < b.len() && a[i] == b[i] {
        i += 1;
    }
    i == a.len() && i == b.len()
}

/// The bytes of a field in the record that is on its way.
fn place<F: Field>(at: u8) -> &'static mut [u8] {
    // SAFETY: the table's fields are inside of the record. It has cells because all of this crate looks at it, but while a field
    // is written or read, nobody else does.
    unsafe { core::slice::from_raw_parts_mut((RECORD.as_ptr() as *mut u8).add(at as usize), F::SIZE) }
}

#[doc(hidden)]
pub fn store<F: Field>(field: &F, at: u8) {
    field.store(place::<F>(at));
}

#[doc(hidden)]
pub fn load<F: Field>(at: u8) -> F {
    F::load(place::<F>(at))
}

// ---- Text files ----

/// The line with the names of the fields.
pub(crate) fn show_names(columns: &[Column], out: &mut dyn Write) -> fmt::Result {
    for (i, c) in columns.iter().enumerate() {
        if i != 0 {
            out.write_char(',')?;
        }
        out.write_str(c.name)?;
    }
    out.write_char('\n')
}

/// Is this that line?
pub(crate) fn is_names(columns: &[Column], text: &str) -> bool {
    let mut rest = text.as_bytes();
    for (i, c) in columns.iter().enumerate() {
        if i != 0 {
            let [b',', behind @ ..] = rest else { return false };
            rest = behind;
        }
        let Some(behind) = rest.strip_prefix(c.name.as_bytes()) else { return false };
        rest = behind;
    }
    rest.is_empty()
}

/// Writes the record in `RECORD` as a line.
pub(crate) fn show_record(columns: &[Column], out: &mut dyn Write) -> fmt::Result {
    let mut at = 0;
    for (i, c) in columns.iter().enumerate() {
        if i != 0 {
            out.write_char(',')?;
        }
        (c.show)(at, out)?;
        at = at.wrapping_add(c.size as u8);
    }
    out.write_char('\n')
}

/// Makes `RECORD` from the text of a line. `false`: it doesn't fit the table.
#[inline(never)]
pub(crate) fn parse_record(columns: &[Column], line: &mut [u8]) -> bool {
    let mut at = 0;
    let mut from = 0;
    for (i, c) in columns.iter().enumerate() {
        let start = from;
        // The quotation marks go, and what is behind them moves.
        let (mut to, mut quoted, mut more) = (from, false, false);
        while let Some(b) = line.get(from).copied() {
            from += 1;
            if b == b',' && !quoted {
                more = true;
                break;
            }
            if b == b'"' {
                if quoted && line.get(from) == Some(&b'"') {
                    from += 1;
                } else {
                    quoted = !quoted;
                    continue;
                }
            }
            if let Some(to) = line.get_mut(to) {
                *to = b;
            }
            to += 1;
        }
        // A comma behind each one, but not behind the last one.
        // SAFETY: the line was a `str`, and it was only cut at ASCII characters.
        let text = unsafe { core::str::from_utf8_unchecked(line.get(start..to).unwrap_or(&[])) };
        if more != (i + 1 < columns.len()) || !(c.parse)(at, text) {
            return false;
        }
        at = at.wrapping_add(c.size as u8);
    }
    true
}
