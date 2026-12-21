//! The database as programs see it.

use core::cell::Cell;
use core::marker::PhantomData;

use c64_expansion::RamDisk;
use c64_kernal::disk;
use c64_kernal::file::File;

use crate::pages::{self, Memory, copy};
use crate::store::{self, Action, NUMBER, PAGE};
use crate::table::{Column, Info, is_names, parse_record, show_names, show_record};
use crate::tree::{KEY, MAX_KEY, MAX_ENTRY};
use crate::{Error, Field, Id, Index, Table};

/// Tables on disk, in one file per drive. See the [beginning of this module](crate) for a whole program.
///
/// ```ignore
/// data::table! {
///     struct Friend in "friends" {
///         #[index] name: Text<20>,
///         born: Date,
///     }
/// }
///
/// // Makes the database if there is none yet.
/// let mut memory = data::Memory::<12>::new();
/// let mut book = Database::open("addresses", &mut memory)?;
///
/// book.add(&Friend { name: "Ada".into(), born: Date::new(1815, 12, 10).unwrap() })?;
/// if let Some((_, friend)) = book.find(Friend::name, "ada")? {
///     println!("{} was born on {}", friend.name, friend.born);
/// }
/// book.close()?;
/// # Ok::<(), data::Error>(())
/// ```
///
/// # When is it on the disk?
///
/// - After [`save`](Database::save) or [`close`](Database::close). Until then, changes may be only in the memory.
/// - Each change is there completely or not at all, even if somebody pulls the plug in the middle of it. For several that belong together, see
///   [`together`](Database::together).
/// - Between two `save`s, the database saves by itself when its memory gets full. So after a power cut you can find more than
///   you have saved, never less.
///
/// When something goes wrong (disk full, no disk in the drive), everything is as before that one change. You can let somebody
/// fix it and try again.
///
/// # How long does it take?
///
/// Measured with a 1541, 60 records of 63 bytes with two indexes, and `Memory::<12>`; and the same on a RAM disk
/// ([`open_on_ram_disk`](Database::open_on_ram_disk)) in an REU and in a GeoRAM:
///
/// | Seconds | 1541 | REU | GeoRAM |
/// |---|---|---|---|
/// | making a new database, once | 27 | 0.4 | 0.7 |
/// | opening it later | 3 | 0.04 | 0.06 |
/// | `find` | 1.5; again, from the memory: 0.03 | 0.07 | 0.08 |
/// | a list, for each record on the screen | 0.9 | 0.04 | 0.05 |
/// | `add`, on average | 0.7 at first, about 3 when the memory is full | 0.08 to 0.15 | 0.08 to 0.17 |
/// | `save` | 1.5 | 0.02 | 0.03 |
/// | `close`, after many changes | 17 | 0.16 | 0.23 |
///
/// So, with a drive, tell people what is going on: "Making the database, half a minute ...". A search or a new address
/// is quick enough to work with. For many records at once, get a cup of coffee: 100 take about five minutes. On a RAM
/// disk, the 6502 itself is what takes the time: the pages come in a moment.
///
/// Only one database can be open at a time, otherwise the program stops. It can have 8 tables.
///
/// The `Database` itself takes no memory: everything it needs lies at fixed places of the crate, and in the
/// [`Memory`] you give to [`open`](Database::open). It borrows that `Memory` until it is closed.
pub struct Database<'a> {
    /// Everything has a fixed place in memory: see `pages`.
    memory: PhantomData<&'a mut ()>,
}

/// Does something that can throw. `Err`: it has.
#[inline(always)]
fn tried(f: impl FnMut()) -> Result<(), Error> {
    good(pages::catch(f))
}

/// `false`: `ERROR` says why.
fn good(good: bool) -> Result<(), Error> {
    if good { Ok(()) } else { Err(pages::ERROR.get()) }
}

/// Something that only reads.
#[inline(never)]
fn look(action: Action, info: &Info) -> Result<bool, Error> {
    store::choose(info);
    let mut found = false;
    tried(|| {
        pages::ready();
        found = action();
    })?;
    Ok(found)
}

/// Something that changes pages: completely, or not at all.
#[inline(never)]
fn attempt(action: Action, room: u8) -> Result<bool, Error> {
    let mut before = 0;
    tried(|| before = pages::begin(room))?;
    let mut found = false;
    if pages::catch(|| found = action()) {
        return Ok(found);
    }
    pages::back(before);
    Err(pages::ERROR.get())
}

/// The same, and if it is too much for the memory, the things around it are done first. `keys`: `RECORD` is going to be written.
#[inline(never)]
fn change(action: Action, info: &Info, keys: bool) -> Result<bool, Error> {
    store::choose(info);
    let place = (PAGE.get(), NUMBER.get());
    let mut room = pages::FULL;
    for more in [true, keys, false] {
        let r = attempt(action, room);
        if !more || r != Err(Error::TooMuch) || pages::GROUPED.get() {
            return r;
        }
        // Perhaps only because of what was there before. That can go to the disk now.
        tried(pages::commit)?;
        let mut again = room == 0;
        room = 0;
        loop {
            PAGE.set(place.0);
            NUMBER.set(place.1);
            if !again {
                break;
            }
            // That wasn't enough. So the indexes make room for the record first, step by step.
            again = attempt(store::make_room, pages::FULL)?;
            tried(pages::commit)?;
        }
    }
    Err(Error::TooMuch)
}

fn save() -> Result<(), Error> {
    tried(|| {
        pages::ready();
        if !pages::GROUPED.get() {
            pages::commit();
        }
    })
}

impl<'a> Database<'a> {
    /// Opens a database on the [selected](disk::select) drive, or makes a new one. `name`: 1 to 16 characters; the directory shows
    /// it as a REL file.
    ///
    /// It has to be the first file you open in this drive: a 1541 has too little memory of its own for anything else
    /// before it. One normal [`File`] fits beside it.
    ///
    /// ```ignore
    /// let mut memory = data::Memory::<12>::new();
    /// match Database::open("shop", &mut memory) {
    ///     Ok(mut shop) => println!("{:?}", shop.save()),
    ///     Err(e) => println!("It can't be opened: {e}"),
    /// }
    /// ```
    ///
    /// **How long it takes:** making a new database took 27 seconds with a 1541, opening it later 3 (see
    /// [how long things take](Database#how-long-does-it-take)). If the power went while it was last used, opening
    /// finishes the changes that the journal has, first.
    ///
    /// Errors: [`Error::NoDatabase`] if a file with this name is something else; [`Error::Disk`] with what the drive
    /// says; [`Error::Damaged`] if the file contradicts itself.
    ///
    /// Panics if another `Database` is open: close it first, with [`close`](Database::close) or by letting it go.
    ///
    /// See also [`open_on`](Database::open_on) for several drives, and [`Memory`] for how much memory to give.
    pub fn open<const N: usize>(name: &str, memory: &'a mut Memory<N>) -> Result<Database<'a>, Error> {
        Database::open_on(&[disk::selected()], name, memory)
    }

    /// Opens a database that is spread over the disks in up to four drives, or makes a new one.
    ///
    /// Two drives have twice the room. The indexes go to the last one, the records to the others in turns; when a disk is full, the others
    /// take what is left. It isn't much faster than one drive: the C64 can talk to only one at a time, and the bytes
    /// on the cable take longer than the ways of the heads.
    ///
    /// The disks belong together from then on. If one is missing or in the wrong drive, you get [`Error::WrongDisk`].
    /// [`Error::Drives`]: the database was made with another number of drives.
    ///
    /// ```ignore
    /// // Records in drives 8 and 9, indexes in drive 10.
    /// let mut memory = data::Memory::<12>::new();
    /// let mut shop = Database::open_on(&[8, 9, 10], "shop", &mut memory)?;
    /// # shop.close()?;
    /// # Ok::<(), data::Error>(())
    /// ```
    ///
    /// Afterwards the drive that was [selected](disk::select) before is selected again.
    ///
    /// Panics if `drives` has none or more than four, or if another `Database` is open.
    pub fn open_on<const N: usize>(drives: &[u8], name: &str, memory: &'a mut Memory<N>) -> Result<Database<'a>, Error> {
        good(pages::open(drives, name, &memory.0))?;
        Ok(Database { memory: PhantomData })
    }

    /// Opens a database on a RAM disk, in an REU or a GeoRAM, or makes a new one: everything as with
    /// [`open`](Database::open), without a drive, and 10 to 100 times as fast (see
    /// [how long things take](Database#how-long-does-it-take)).
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// let mut found = expansion::find().expect("an REU or a GeoRAM");
    /// let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    /// let mut memory = data::Memory::<12>::new();
    /// let mut book = Database::open_on_ram_disk(&ram, "addresses", &mut memory)?;
    /// book.add(&Friend { name: "Ada".into() })?;
    /// book.close()?;
    /// # Ok::<(), data::Error>(())
    /// ```
    ///
    /// The database is one file there, of the type SEQ: page `n` of the database is its block `n`, 254 bytes and two
    /// that show whether the page was written whole. If the program stops while it writes one, the page counts as
    /// unreadable, as a sector of a 1541 does when its power goes: the journal protects the database against that as
    /// on a disk. [`Error::Disk`] has the number 0 for the RAM disk: [`disk::Error::DiskFull`] if it has no room
    /// any more; [`Error::NoDatabase`] for a file of this name that isn't a database.
    ///
    /// Copy the file to a disk with [`RamDisk::copy_to_drive`](c64_expansion::RamDisk::copy_to_drive) to keep it:
    /// an REU forgets everything when the C64 is switched off.
    ///
    /// Panics if another `Database` is open.
    pub fn open_on_ram_disk<const N: usize>(ram: &RamDisk, name: &str, memory: &'a mut Memory<N>) -> Result<Database<'a>, Error> {
        good(pages::open_on_ram_disk(*ram, name, &memory.0))?;
        Ok(Database { memory: PhantomData })
    }

    /// Adds a record, and gives its [`Id`]. The table is made when its first record comes.
    ///
    /// [`Error::Exists`]: a field marked `#[unique]` has a value that another record has already. Then, as with every
    /// other error, the record isn't there.
    ///
    /// It goes into the first free place of the table, and into each of its indexes. That took 0.7 seconds on average
    /// with a 1541, and about 3 once the [`Memory`] was full (see [how long things take](Database#how-long-does-it-take)).
    /// It is on the disk after the next [`save`](Database::save).
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// let ada = book.add(&Friend { name: "Ada".into(), town: "London".into() })?;
    /// # book.remove(ada)?;
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn add<T: Table>(&mut self, record: &T) -> Result<Id<T>, Error> {
        record.store();
        // For `make_room`: it has no place yet.
        PAGE.set(0);
        change(store::add, T::INFO, true).map(|_| Id::taken())
    }

    /// The record with this [`Id`]. `None`: it has been removed.
    ///
    /// The `Id` says where the record is, so this needs no index: it reads the record's block, if that isn't in the
    /// [`Memory`] already.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// # let ada = book.add(&Friend { name: "Ada".into(), town: "London".into() })?;
    /// if let Some(friend) = book.get(ada)? {
    ///     println!("{} lives in {}", friend.name, friend.town);
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn get<T: Table>(&mut self, id: Id<T>) -> Result<Option<T>, Error> {
        id.take();
        Ok(if look(store::get, T::INFO)? { Some(T::load()) } else { None })
    }

    /// Writes a record again after you have changed it. Indexes are only touched if their field has changed. `false`: there is
    /// no record with this [`Id`] any more.
    ///
    /// [`Error::Exists`]: a field marked `#[unique]` now has a value that another record has; the record stays as it was.
    /// The `Id` stays the same.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// if let Some((id, mut friend)) = book.find(Friend::name, "Ada")? {
    ///     friend.town = "Paris".into();
    ///     book.update(id, &friend)?;
    ///     book.save()?;
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn update<T: Table>(&mut self, id: Id<T>, record: &T) -> Result<bool, Error> {
        record.store();
        id.take();
        change(store::update, T::INFO, true)
    }

    /// Removes a record, and its entries in all indexes. The next ones that are added get its room, and perhaps its
    /// [`Id`]. `false`: it wasn't there any more.
    ///
    /// The file on the disk doesn't get smaller: the room waits for new records.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// if let Some((id, _)) = book.find(Friend::name, "Ada")? {
    ///     book.remove(id)?;
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn remove<T: Table>(&mut self, id: Id<T>) -> Result<bool, Error> {
        id.take();
        change(store::remove, T::INFO, false)
    }

    /// Finds the first record whose field has this value, with its [`Id`]. In texts, capital and small letters are the same.
    /// `None`: there is none.
    ///
    /// For all that have it, see [`equal`](Database::equal); for "begins with ...", [`from`](Database::from).
    ///
    /// It goes through the index from its top block down to the entry, then reads the record ("How it works" at the
    /// [beginning of the crate](crate)). That took 1.5 seconds with a 1541, and 0.03 when the blocks were still in the
    /// [`Memory`] (see [how long things take](Database#how-long-does-it-take)).
    ///
    /// ```ignore
    /// # data::table! { struct Item in "items" { #[unique] number: u16, #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut shop = Database::open("shop", &mut memory)?;
    /// match shop.find(Item::number, 4711)? {
    ///     Some((_, item)) => println!("That is {}", item.name),
    ///     None => println!("We don't have that"),
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn find<T: Table, F: Field>(&mut self, index: Index<T, F>, key: F::Key<'_>) -> Result<Option<(Id<T>, T)>, Error> {
        self.equal(index, key).next(self)
    }

    /// All records, sorted by this field. Nothing is read yet: that does [`List::next`], one record at a time.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, town: Text<16>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// let mut list = book.all(Friend::name);
    /// while let Some((_, friend)) = list.next(&mut book)? {
    ///     println!("{:20} {}", friend.name, friend.town);
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn all<T: Table, F: Field>(&self, index: Index<T, F>) -> List<T> {
        List { cursor: Cursor { index: index.number, at: [0; MAX_ENTRY], only: false }, of: PhantomData }
    }

    /// All records from this value on, sorted by this field. [`List::previous`] gives those before it.
    ///
    /// The value doesn't have to exist: the list begins where it would be. For a text, a beginning is enough, and
    /// capital and small letters are the same. Nothing is read yet.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// // Everybody whose name begins with M.
    /// let mut list = book.from(Friend::name, "m");
    /// while let Some((_, friend)) = list.next(&mut book)? {
    ///     if !friend.name.starts_with(['m', 'M']) {
    ///         break;
    ///     }
    ///     println!("{}", friend.name);
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn from<T: Table, F: Field>(&self, index: Index<T, F>, key: F::Key<'_>) -> List<T> {
        let mut list = self.all(index);
        // `table!` has checked the size.
        F::store_key(key, list.cursor.at.get_mut(..F::SIZE.min(MAX_KEY)).unwrap_or(&mut []));
        if F::FOLD {
            list.cursor.at.make_ascii_uppercase();
        }
        list
    }

    /// Only the records whose field has this value: all orders of one customer, for example. The list ends after the
    /// last one of them. Nothing is read yet.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, #[index] town: Text<16>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// let mut list = book.equal(Friend::town, "London");
    /// while let Some((_, friend)) = list.next(&mut book)? {
    ///     println!("{} lives in London", friend.name);
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn equal<T: Table, F: Field>(&self, index: Index<T, F>, key: F::Key<'_>) -> List<T> {
        let mut list = self.from(index, key);
        list.cursor.only = true;
        list
    }

    /// How many records the table has; 0 for a table that has none yet. The number is kept in the database's catalogue,
    /// so nothing is counted.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// println!("You have {} friends", book.count::<Friend>()?);
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn count<T: Table>(&mut self) -> Result<u16, Error> {
        look(store::count, T::INFO).map(|_| PAGE.get())
    }

    /// Writes all changes to the disk. After that, not even a power cut can take them away.
    ///
    /// It writes only a journal, mostly a single block. The changes get to their final place later, all together: that makes some changes slower,
    /// and [`close`](Database::close). A `save` took 1.5 seconds with a 1541. Call it when a piece of work is done:
    /// after a form, not after each field.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// book.add(&Friend { name: "Grace".into() })?;
    /// book.save()?;
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn save(&mut self) -> Result<(), Error> {
        // In `together`, everything waits for its end.
        save()
    }

    /// Makes several changes one: all of them happen, or none. If the function gives an error, or the power goes before the next
    /// [`save`](Database::save), everything is as before.
    ///
    /// ```ignore
    /// # data::table! { struct Item in "items" { #[unique] number: u16, pieces: u16, } }
    /// # data::table! { struct Order in "orders" { #[index] item: Id<Item>, pieces: u16, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut shop = Database::open("shop", &mut memory)?;
    /// if let Some((id, mut item)) = shop.find(Item::number, 4711)? {
    ///     // Never an order without its pieces taken from the stock.
    ///     item.pieces -= 1;
    ///     shop.together(|shop| {
    ///         shop.update(id, &item)?;
    ///         shop.add(&Order { item: id, pieces: 1 })
    ///     })?;
    ///     shop.save()?;
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    ///
    /// There is room for about ten records of 60 bytes. If it is too much, you get [`Error::TooMuch`], and nothing has changed.
    /// `save` inside of the function does nothing, and `together` inside of it is the same as calling the function.
    ///
    /// It saves what came before it first, so it can take as long as a [`save`](Database::save).
    pub fn together<R>(&mut self, f: impl FnOnce(&mut Self) -> Result<R, Error>) -> Result<R, Error> {
        if pages::GROUPED.get() {
            return f(self);
        }
        let mut before = 0;
        // What came before goes to the disk: how much has room here must not depend on it.
        save()?;
        tried(|| before = pages::begin(pages::HALF_FULL))?;
        pages::GROUPED.set(true);
        let r = f(self);
        pages::GROUPED.set(false);
        if r.is_err() {
            pages::back(before);
        }
        r
    }

    /// Makes room for this many more records. You don't need it, but adding then goes on without the pauses in which the
    /// file grows.
    ///
    /// It makes the file on the disk bigger: by the blocks for the records, and for their entries in the indexes. If
    /// the disk has too little room for all of them, it takes half of that, or a quarter, and so on, as much as fits. So
    /// `Ok` doesn't promise room for all the records. Only if not even one more block fits, you get [`Error::Disk`] with
    /// [`disk::Error::DiskFull`].
    ///
    /// However large `records` is, it reserves what the disks and the file can hold (a file has room for 16,382
    /// blocks on each drive).
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// book.reserve::<Friend>(200)?;
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn reserve<T: Table>(&mut self, records: u16) -> Result<(), Error> {
        PAGE.set(records);
        change(store::reserve, T::INFO, false).map(|_| ())
    }

    /// Writes all records into a text file on the [selected](disk::select) drive, sorted by this field: for a spreadsheet, for another
    /// program, or to keep them when the table gets other fields.
    ///
    /// The first line has the names of the fields, then there is one line per record, with commas between the values:
    ///
    /// ```text
    /// number,name,town,owes
    /// 1,Ada,London,12.50
    /// 2,"Babbage, Charles",London,0.00
    /// ```
    ///
    /// Texts with a comma, a quotation mark or a space at either end get quotation marks, and a quotation mark inside
    /// is doubled, as spreadsheets expect. [`Date`](crate::Date) is written as `1982-08-01`, `bool` as `yes` or `no`,
    /// and [`Id`] as two numbers that mean nothing outside of this database. Gives the number of records written.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// let lines = book.export(Friend::name, "friends.csv")?;
    /// println!("{lines} friends written");
    /// # Ok::<(), data::Error>(())
    /// ```
    ///
    /// The file is a sequential file (SEQ), made with [`File::create`]: if there is one with this name already, you get
    /// [`Error::Disk`] with [`disk::Error::FileExists`]; [`disk::delete`] it first. See also
    /// [`import`](Database::import), the way back.
    pub fn export<T: Table, F: Field>(&mut self, index: Index<T, F>, file: &str) -> Result<u16, Error> {
        export(T::INFO, T::COLUMNS, self.all(index).cursor, file)
    }

    /// Adds the records from a text file on the [selected](disk::select) drive, as [`export`](Database::export) writes it.
    /// A first line with the names of the fields is skipped. Gives the number of records.
    ///
    /// [`Error::BadLine`]: this line has too few or too many values, or one that doesn't fit, or it has 255 characters
    /// or more. [`Error::Exists`]: a field marked `#[unique]` has a value another record has already. The lines before it are in the table then.
    /// Empty lines are skipped. Each value is read with its type's [`Field::parse`]: a number like `12.50`, a day like
    /// `1982-08-01`, `yes` or `no`.
    ///
    /// Each record is added as with [`add`](Database::add), so it takes as long: for 100, about five minutes with a
    /// 1541.
    ///
    /// If the text file is on one of the database's own disks, it is read twice: a 1541 can't make the database bigger while
    /// another file is open, so the lines are counted first.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// match book.import::<Friend>("friends.csv") {
    ///     Ok(n) => println!("{n} new friends"),
    ///     Err(data::Error::BadLine(n)) => println!("Please look at line {n}"),
    ///     Err(e) => println!("{e}"),
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn import<T: Table>(&mut self, file: &str) -> Result<u16, Error> {
        import(T::INFO, T::COLUMNS, file)
    }

    /// Saves everything and closes the files. If the variable just goes away, the same happens, but you don't hear about problems.
    ///
    /// It brings all changes from the journal to their final place on the disk first: after many changes that took 17
    /// seconds with a 1541. Then another database can be opened, and the [`Memory`] is free again.
    ///
    /// ```ignore
    /// let mut memory = data::Memory::<12>::new();
    /// let book = Database::open("addresses", &mut memory)?;
    /// book.close()?;
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn close(self) -> Result<(), Error> {
        core::mem::forget(self);
        good(pages::close())
    }
}

impl Drop for Database<'_> {
    fn drop(&mut self) {
        pages::close();
    }
}

/// For tests: the power goes. Forget the `Database` first. Nothing is sent to the drives any more.
#[doc(hidden)]
pub fn power_cut() {
    pages::forget_files();
}

/// The longest line that `import` can read.
const LINE: usize = 255;

#[inline(never)]
fn export(info: &Info, columns: &[Column], mut cursor: Cursor, file: &str) -> Result<u16, Error> {
    let mut out = File::create(file)?;
    // What goes wrong with writing, the file remembers until `close`.
    let mut fine = show_names(columns, &mut out).is_ok();
    let mut lines = 0;
    while fine && cursor.go(info, true)? {
        fine = show_record(columns, &mut out).is_ok();
        lines += 1;
    }
    out.close()?;
    Ok(lines)
}

#[inline(never)]
fn import(info: &Info, columns: &[Column], file: &str) -> Result<u16, Error> {
    // A 1541 has room in its memory for one relative file and one other, but the relative one must not grow then. So all the
    // pages have to be there before.
    if pages::uses(disk::selected()) {
        let lines = read_file(info, columns, file, true)?;
        PAGE.set(lines);
        change(store::reserve, info, false)?;
        save()?;
    }
    read_file(info, columns, file, false)
}

#[inline(never)]
fn read_file(info: &Info, columns: &[Column], file: &str, only_count: bool) -> Result<u16, Error> {
    let mut f = File::open(file)?;
    // In a function of its own, so that the code for closing the file is there only once.
    let r = read_lines(info, columns, &mut f, only_count);
    drop(f);
    r
}

#[inline(never)]
fn read_lines(info: &Info, columns: &[Column], f: &mut File, only_count: bool) -> Result<u16, Error> {
    let mut buffer = [0; LINE];
    // Saturating: a file may have more lines than a u16 counts (they overflowed once); more records than that never
    // fit, and a line after 65,535 is reported as 65,535.
    let (mut number, mut added) = (0u16, 0u16);
    while let Some(text) = f.read_line(&mut buffer)? {
        number = number.saturating_add(1);
        let length = text.len();
        if only_count {
            added = added.saturating_add(1);
        } else if length != 0 && !(number == 1 && is_names(columns, text)) {
            if length == LINE || !parse_record(columns, buffer.get_mut(..length).unwrap_or(&mut [])) {
                return Err(Error::BadLine(number));
            }
            PAGE.set(0);
            change(store::add, info, true)?;
            added = added.saturating_add(1);
        }
    }
    Ok(added)
}

/// A place in a sorted table, to go on from there: what [`all`](Database::all), [`from`](Database::from) and
/// [`equal`](Database::equal) give you.
///
/// It doesn't hold on to the database. So in the middle of a list you can look for something else, and change or remove records.
///
/// **How it works:** a list keeps only its place in the index, the last entry it gave, in 45 bytes. Each step looks for
/// the entry behind (or before) that one, and reads its record: so it finds its way even when records were added or
/// removed meanwhile. A copy ([`Clone`]) goes on from the same place.
///
/// ```ignore
/// # data::table! { struct Item in "items" { #[unique] number: u16, pieces: u16, } }
/// # let mut memory = data::Memory::<12>::new();
/// # let mut shop = Database::open("shop", &mut memory)?;
/// // Away with everything that is sold out.
/// let mut list = shop.all(Item::number);
/// while let Some((id, item)) = list.next(&mut shop)? {
///     if item.pieces == 0 {
///         shop.remove(id)?;
///     }
/// }
/// # Ok::<(), data::Error>(())
/// ```
pub struct List<T> {
    cursor: Cursor,
    of: PhantomData<fn() -> T>,
}

// By hand: `derive` would ask for a `T` that can be copied. A copy goes on from the same place.
impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        List { cursor: self.cursor.clone(), of: PhantomData }
    }
}

#[derive(Clone, Copy)]
struct Cursor {
    index: u8,
    /// The entry in the index that was given last, or a place between two.
    at: [u8; MAX_ENTRY],
    /// Only records with this key.
    only: bool,
}

impl<T: Table> List<T> {
    /// The next record, with its [`Id`]. `None`: that was the last one. [`previous`](List::previous) goes back to it then.
    ///
    /// A record whose blocks aren't in the [`Memory`] takes about a second to read with a 1541 (0.9 seconds for each
    /// record in the measurement at [how long things take](Database#how-long-does-it-take)). Give it the same
    /// `Database` that made the list.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// let mut list = book.all(Friend::name);
    /// if let Some((_, friend)) = list.next(&mut book)? {
    ///     println!("The first one is {}", friend.name);
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn next(&mut self, database: &mut Database) -> Result<Option<(Id<T>, T)>, Error> {
        self.go(database, true)
    }

    /// The record before the one you got last, with its [`Id`]. `None`: that was the first one. [`next`](List::next)
    /// gives it again then. For a list from [`from`](Database::from), the first `previous` gives the last record before
    /// the value.
    ///
    /// ```ignore
    /// # data::table! { struct Friend in "friends" { #[index] name: Text<20>, } }
    /// # let mut memory = data::Memory::<12>::new();
    /// # let mut book = Database::open("addresses", &mut memory)?;
    /// // Who comes before M in the alphabet?
    /// let mut list = book.from(Friend::name, "m");
    /// if let Some((_, friend)) = list.previous(&mut book)? {
    ///     println!("{}", friend.name);
    /// }
    /// # Ok::<(), data::Error>(())
    /// ```
    pub fn previous(&mut self, database: &mut Database) -> Result<Option<(Id<T>, T)>, Error> {
        self.go(database, false)
    }

    fn go(&mut self, _: &mut Database, forward: bool) -> Result<Option<(Id<T>, T)>, Error> {
        Ok(if self.cursor.go(T::INFO, forward)? { Some((Id::taken(), T::load())) } else { None })
    }

    /// The same list without its type: for code that exists only once for all tables, as `c64-ui`'s lists.
    #[doc(hidden)]
    pub fn untyped(self) -> Untyped {
        Untyped { cursor: self.cursor, info: T::INFO }
    }
}

/// A [`List`] without its type. After a step, `Table::load` gets the record and [`Id::last`] its `Id`. Whoever uses it has
/// borrowed the `Database`.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Untyped {
    cursor: Cursor,
    info: &'static Info,
}

impl Untyped {
    /// `false`: the list is at its end.
    pub fn go(&mut self, forward: bool) -> Result<bool, Error> {
        self.cursor.go(self.info, forward)
    }
}

impl Cursor {
    /// Goes on, and gets the record. `false`: the list is at its end.
    #[inline(never)]
    fn go(&mut self, info: &Info, forward: bool) -> Result<bool, Error> {
        store::choose(info);
        let mut found = false;
        tried(|| {
            pages::ready();
            found = self.step(forward);
        })?;
        Ok(found)
    }

    fn step(&mut self, forward: bool) -> bool {
        copy(cells(&mut self.at), KEY.as_ptr(), MAX_ENTRY as u8);
        // All entries belong to it, or only those with this key.
        let same = if self.only { store::key_size(self.index) } else { 0 };
        let found = store::step(self.index, forward, &self.at, same);
        if found {
            copy(KEY.as_ptr(), cells(&mut self.at), MAX_ENTRY as u8);
        } else {
            // Behind the last one or before the first one: from there, the way back begins with exactly that one.
            for i in same..MAX_ENTRY as u8 {
                self.at[i as usize % MAX_ENTRY] = if forward { 0xFF } else { 0 };
            }
        }
        found
    }
}

/// For `copy`.
fn cells(b: &mut [u8; MAX_ENTRY]) -> *const Cell<u8> {
    b.as_mut_ptr() as *const Cell<u8>
}
