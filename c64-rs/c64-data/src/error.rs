//! What can go wrong.

use core::fmt;

use c64_kernal::disk;

/// Why something with a [`Database`](crate::Database) didn't work.
///
/// Print it with `{}`: the text says what is wrong and, where possible, what to do.
///
/// ```ignore
/// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
/// # let mut memory = data::Memory::<12>::new();
/// # let mut shop = Database::open("shop", &mut memory)?;
/// use c64::data::Error;
/// match shop.save() {
///     Ok(()) => println!("Saved."),
///     // What people can change, with the number of the drive:
///     Err(Error::Disk(drive, disk::Error::WriteProtected)) => println!("Drive {drive}: please take the sticker off"),
///     Err(Error::Disk(drive, e)) => println!("Drive {drive}: {e}"),
///     Err(Error::WrongDisk(drive)) => println!("That is another disk in drive {drive}"),
///     Err(Error::Exists) => println!("There is one with this number already"),
///     Err(Error::BadLine(line)) => println!("Line {line} of the list can't be read"),
///     // Mistakes in the program:
///     Err(Error::OtherFields | Error::TooManyTables | Error::Drives(_) | Error::TooMuch) => println!("That can't work"),
///     // Not our file, or it is destroyed:
///     Err(Error::NoDatabase | Error::Damaged) => println!("This disk isn't right"),
/// }
/// # Ok::<(), data::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Something with a disk: the drive's number, and what it says, for example
    /// [`disk::Error::DiskFull`] or [`disk::Error::WriteProtected`]. Mostly people can fix it (put a disk in, take the
    /// sticker off) and try again: the database is as it was before the change that failed.
    Disk(u8, disk::Error),
    /// The disk in this drive doesn't belong to the others of the database: it is missing, or a disk of another one.
    /// Only for a database on several drives ([`Database::open_on`](crate::Database::open_on)).
    WrongDisk(u8),
    /// The database was made with this number of drives, and opened with another one. Open it with as many.
    Drives(u8),
    /// There is a file with this name, but it is no database: another program's file.
    NoDatabase,
    /// The table on the disk was made with other fields: the `struct` has changed since then. See "When you change it
    /// later" in [`table!`](crate::table).
    OtherFields,
    /// A database can have 8 tables, and this would be the ninth.
    TooManyTables,
    /// A field marked `#[unique]`: there is a record with this value already. Nothing was changed.
    Exists,
    /// More changes than fit into the [`Memory`](crate::Memory) or the journal before they can be saved: in
    /// [`together`](crate::Database::together), or with a small `Memory`. Take a bigger `Memory`, or do fewer changes
    /// together. Nothing was changed.
    TooMuch,
    /// [`import`](crate::Database::import): this line of the text file doesn't fit the table. The first line is 1; a
    /// line after 65,535 is reported as 65,535.
    BadLine(u16),
    /// What is on the disk contradicts itself: a disk that has gone bad, or a file that another program has
    /// changed. Use your copy of the disk.
    Damaged,
}

/// What stands before and behind the number; the first four have one.
static TEXTS: [(&str, &str); 10] = [
    ("drive ", ": "),
    ("the disk in drive ", " doesn't belong to this database"),
    ("this database was made for ", " drives: open it with as many"),
    ("line ", " of the text file doesn't fit the table"),
    ("the file with this name is no database", ""),
    ("this table was saved with other fields: give the new one another name", ""),
    ("a database can have 8 tables", ""),
    ("there is a record with this value already", ""),
    ("too many changes at once: use a bigger data::Memory, or do fewer together", ""),
    ("the database is damaged: use your copy of the disk", ""),
];

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (text, number) = match *self {
            Error::Disk(drive, _) => (0, drive as u16),
            Error::WrongDisk(drive) => (1, drive as u16),
            Error::Drives(n) => (2, n as u16),
            Error::BadLine(n) => (3, n),
            Error::NoDatabase => (4, 0),
            Error::OtherFields => (5, 0),
            Error::TooManyTables => (6, 0),
            Error::Exists => (7, 0),
            Error::TooMuch => (8, 0),
            Error::Damaged => (9, 0),
        };
        let (before, behind) = TEXTS[text];
        f.write_str(before)?;
        if text < 4 {
            fmt::Display::fmt(&number, f)?;
            f.write_str(behind)?;
        }
        if let Error::Disk(_, e) = self { fmt::Display::fmt(e, f) } else { Ok(()) }
    }
}

/// The same text: that is what you see when you `unwrap()`.
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl core::error::Error for Error {}

/// For `?` in functions that also use `file` and `disk`: the error of the selected drive.
impl From<disk::Error> for Error {
    fn from(e: disk::Error) -> Error {
        Error::Disk(disk::selected(), e)
    }
}
