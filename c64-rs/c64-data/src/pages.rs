//! Pages of 254 bytes: one block of the disk each. Kept in memory as long as there is room, and protected by a journal.
//!
//! # What is where
//!
//! One relative file per drive ("volume"), with records of 254 bytes. A page's number: the volume in bits 15 and 14, the
//! record (from 0) in the others. On the first volume:
//!
//! - 0 and 1: the **catalogue**, twice. It is written in turns, so that one is always whole. The one with the higher
//!   epoch counts.
//! - 2 to 25: the **journal**.
//! - from 26: everything else.
//!
//! On the other volumes, page 0 says to which database they belong, and all others are free for use.
//!
//! On a RAM disk, one volume: a file whose block `n` is page `n` (see "On a RAM disk" below). The functions that touch
//! the files go through a [`Store`], chosen when the database is opened: so a program that only uses drives doesn't
//! carry the RAM disk's code, nor the other way round.
//!
//! # The journal
//!
//! Pages are changed in memory only. What changes is written down: page, place, number of bytes, the new bytes. `commit`
//! writes that into the next page of the journal, with a mark "until here". From then on it can't get lost, though the
//! pages themselves are still old on the disk. They get there when their place in the memory is needed, or at the next
//! `checkpoint`: that writes all of them, and then the catalogue with the next epoch. This one write makes everything in
//! the journal invalid.
//!
//! So after a power cut, the newer catalogue and the journal pages with its epoch up to the last mark are the whole
//! truth, whichever pages have made it to the disk: the bytes of the journal are written over them once more.
//!
//! # For the 6502
//!
//! The first version had a `struct Pages` with slices and `usize`, as one writes Rust for a PC: 42 KB of code for this
//! crate. Now everything has a fixed place in memory (so only one database can be open), places in a page are bytes, and
//! an error doesn't go back from function to function, but directly to the outermost one: see [`throw`].

use core::cell::{Cell, UnsafeCell};
use core::ops::Deref;

use c64_expansion::RamDisk;
use c64_expansion::ramdisk;
use c64_iec::Records;
use c64_kernal::disk::{self, select, selected};
use c64_kernal::file::File;

use crate::Error;

/// The bytes of a page. (The last two of a block in memory aren't used: 256 is quicker to calculate with.)
pub(crate) const SIZE: u8 = 254;
/// With cells, because everything in this crate looks at the same blocks.
pub(crate) type Block = [Cell<u8>; 256];

/// The catalogue's number in the journal. It has a place of its own in memory.
const CATALOGUE: u16 = 1;
const JOURNAL: u16 = 2;
/// More means that the pages are written to their places less often: adding 50 records took 128 writes with 12, 87 with 24,
/// 80 with 36. But after a power cut, they have to be read.
const JOURNAL_PAGES: u8 = 24;
/// What one change needs of it at most, more or less. (If it needs more, it is done again with an empty journal.)
pub(crate) const ONE_CHANGE: u8 = 6;
/// Where a new change begins at the latest, and several at once.
pub(crate) const FULL: u8 = JOURNAL_PAGES - ONE_CHANGE;
pub(crate) const HALF_FULL: u8 = JOURNAL_PAGES / 2;
const FIRST: u16 = JOURNAL + JOURNAL_PAGES as u16;

/// Places in the catalogue, all numbers with the high byte first.
static MAGIC: [u8; 5] = *b"C64D\x01";
const VOLUMES: u8 = 5;
const VOLUME: u8 = 6;
const ID: u8 = 7;
const EPOCH_AT: u8 = 9;
/// The first page that isn't used any more; each has the number of the next one.
const FREE: u8 = 11;
/// For each volume: the first record that was never used, and how many there are.
const NEXT: u8 = 13;
const MADE: u8 = 21;
/// The tables: 8 of 28 bytes.
pub(crate) const TABLES: u8 = 29;

/// A journal page: mark, epoch, "until here", bytes used; then entries: page, place, length, bytes.
const JOURNAL_HEAD: u8 = 5;
const ENTRY_HEAD: u8 = 4;

/// The first byte of each page says what it is. No page begins with 255: for the drive that would be an empty record.
pub(crate) const RECORDS: u8 = b'R';
const UNUSED: u8 = b'F';
const JOURNAL_MARK: u8 = b'J';

/// What a block in memory is.
const CLEAN: u8 = 0;
/// Changed, and the journal on the disk knows it.
const SAVED: u8 = 1;
/// Changed since the last commit: has to stay in memory.
const FRESH: u8 = 2;

/// The most blocks in memory.
const MOST: usize = 64;

/// The room in memory for a [`Database`](crate::Database): `N` blocks of the disk, 256 bytes each.
///
/// What is in it doesn't have to be read from the disk again. So more of it makes a database faster; a disk
/// access takes about a second. **12 is a good beginning**, 3 KB: that is enough for adding to and removing from
/// every table. If you change three or four fields with an index at once, take 16. With less, that can fail with
/// [`Error::TooMuch`].
///
/// It costs `N` × 256 bytes of your memory, and nothing else: the [`Database`](crate::Database) borrows it while it is
/// open, and you can use it again after [`close`](crate::Database::close). A program with `c64-ui`'s desk can take
/// the 1 KB of the text screen instead, which nobody sees then: `Desk::text_memory` gives a `Memory<4>` there.
///
/// ```ignore
/// let mut memory = data::Memory::<12>::new();
/// let mut shop = Database::open("shop", &mut memory)?;
/// shop.close()?;
/// # Ok::<(), data::Error>(())
/// ```
pub struct Memory<const N: usize>(pub(crate) [Block; N]);

impl<const N: usize> Memory<N> {
    /// Empty room, for 4 to 64 blocks. It is a `const fn`; `Memory::default()` does the same.
    ///
    /// ```ignore
    /// // For a program with much free memory: 8 KB.
    /// let memory = data::Memory::<32>::new();
    /// ```
    ///
    /// With `N` below 4 or above 64 the program doesn't compile.
    pub const fn new() -> Self {
        const { assert!(N >= 4 && N <= MOST, "data::Memory: take 4 to 64 blocks; 12 is a good beginning") };
        Memory([const { [const { Cell::new(0) }; 256] }; N])
    }
}

impl<const N: usize> Default for Memory<N> {
    fn default() -> Self {
        Self::new()
    }
}

// ---- When something goes wrong ----

#[cfg(target_os = "none")]
unsafe extern "C" {
    fn c64_data_try(f: unsafe extern "C" fn(*mut ()), p: *mut ()) -> bool;
    fn c64_data_throw() -> !;
}

/// The same for the tests on the PC.
#[cfg(not(target_os = "none"))]
mod pc {
    extern crate std;
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

    struct Thrown;

    pub(super) unsafe fn c64_data_try(f: unsafe extern "C-unwind" fn(*mut ()), p: *mut ()) -> bool {
        match catch_unwind(AssertUnwindSafe(|| unsafe { f(p) })) {
            Ok(()) => true,
            Err(e) if e.is::<Thrown>() => false,
            Err(e) => resume_unwind(e),
        }
    }

    pub(super) unsafe fn c64_data_throw() -> ! {
        resume_unwind(std::boxed::Box::new(Thrown))
    }
}
#[cfg(not(target_os = "none"))]
use pc::{c64_data_throw, c64_data_try};

/// Leaves all functions up to the innermost `catch`. `ERROR` says why.
///
/// Nothing is cleaned up on the way. So whoever calls something that can throw (nearly everything in this crate) must
/// not have an open `File` or anything else with a `Drop`.
#[inline(never)]
pub(crate) fn throw() -> ! {
    // SAFETY: everything that can throw is only called inside of `catch`; see above for the rest.
    unsafe { c64_data_throw() }
}

/// Does something that can throw. `false`: it has, and `ERROR` says why.
pub(crate) fn catch<F: FnMut()>(mut f: F) -> bool {
    #[cfg(target_os = "none")]
    unsafe extern "C" fn go<F: FnMut()>(f: *mut ()) {
        // SAFETY: it is the one from below.
        unsafe { (*(f as *mut F))() }
    }
    #[cfg(not(target_os = "none"))]
    unsafe extern "C-unwind" fn go<F: FnMut()>(f: *mut ()) {
        unsafe { (*(f as *mut F))() }
    }
    // SAFETY: assembly, asm/try.s.
    unsafe { c64_data_try(go::<F>, &raw mut f as *mut ()) }
}

/// A fixed place in memory.
pub(crate) struct Shared<T>(pub(crate) T);

// SAFETY: a C64 has one thread, and interrupt handlers have no `Database`. On the PC, the tests run one after the other.
unsafe impl<T> Sync for Shared<T> {}

impl<T> Deref for Shared<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}

type Byte = Shared<Cell<u8>>;
type Word = Shared<Cell<u16>>;
type Flag = Shared<Cell<bool>>;

pub(crate) const fn byte() -> Byte {
    Shared(Cell::new(0))
}
pub(crate) const fn number() -> Word {
    Shared(Cell::new(0))
}
const fn flag() -> Flag {
    Shared(Cell::new(false))
}

pub(crate) static ERROR: Shared<Cell<Error>> = Shared(Cell::new(Error::Damaged));
pub(crate) static CATALOG: Shared<Block> = Shared([const { Cell::new(0) }; 256]);
/// The journal page that is being filled.
static PAD: Shared<Block> = Shared([const { Cell::new(0) }; 256]);

/// A database is open.
pub(crate) static OPEN: Flag = flag();
/// Where its files are: set when it is opened, so that only `Database::open_on` brings the code for drives, and only
/// `Database::open_on_ram_disk` the code for a RAM disk.
static STORE: Shared<Cell<*const Store>> = Shared(Cell::new(core::ptr::null()));

fn store() -> &'static Store {
    // SAFETY: nothing touches a file before a database is opened, and that sets it.
    unsafe { &*STORE.get() }
}
static FILES: Shared<UnsafeCell<[Option<Records>; 4]>> = Shared(UnsafeCell::new([const { None }; 4]));
static DRIVES: Shared<[Cell<u8>; 4]> = Shared([const { Cell::new(0) }; 4]);
/// How many of them.
static COUNT: Byte = byte();
/// This drive may still have a page only in its own memory.
static WAITING: Shared<[Cell<bool>; 4]> = Shared([const { Cell::new(false) }; 4]);

/// The first block, and how many there are.
static BLOCKS: Shared<Cell<*const Block>> = Shared(Cell::new(core::ptr::null()));
static MANY: Byte = byte();
/// For each block: its page (0: none), what it is, and how many others were used since it was used.
static PAGE: Shared<[Cell<u16>; MOST]> = Shared([const { Cell::new(0) }; MOST]);
static STATE: Shared<[Cell<u8>; MOST]> = Shared([const { Cell::new(0) }; MOST]);
static AGE: Shared<[Cell<u8>; MOST]> = Shared([const { Cell::new(0) }; MOST]);

/// Of the valid catalogue, and of the journal that belongs to it.
static EPOCH: Word = number();
/// The journal goes to here: page and bytes used.
static AT: Byte = byte();
static USED: Byte = byte();
/// This many journal pages are valid.
static COMMITTED: Byte = byte();
/// The last journal page on the disk has the mark "until here", and nothing has changed since then.
static CLOSED: Flag = flag();
/// Something was changed since `begin`.
static TOUCHED: Flag = flag();
/// The pages in memory are wrong until everything up to this place is done again.
static BROKEN: Flag = flag();
static BROKEN_TO: Word = number();
/// A `checkpoint` didn't get to its end.
static MOVING: Flag = flag();
/// In `Database::together`.
pub(crate) static GROUPED: Flag = flag();

#[inline(never)]
pub(crate) fn fail(e: Error) -> ! {
    ERROR.set(e);
    throw()
}

#[inline(never)]
pub(crate) fn damaged() -> ! {
    fail(Error::Damaged)
}

/// Notes an error of the drive.
#[inline(never)]
fn set_error(v: u8, e: disk::Error) {
    ERROR.set(Error::Disk(drive(v), e));
}

fn disk_error(v: u8, e: disk::Error) -> ! {
    set_error(v, e);
    throw()
}

/// A number in a block, the high byte first.
#[inline(never)]
pub(crate) fn word(b: &Block, at: u8) -> u16 {
    (b[at as usize].get() as u16) << 8 | b[at.wrapping_add(1) as usize].get() as u16
}

#[inline(never)]
pub(crate) fn set_word(b: &Block, at: u8, value: u16) {
    b[at as usize].set((value >> 8) as u8);
    b[at.wrapping_add(1) as usize].set(value as u8);
}

/// Copies up to 255 bytes, beginning with the first. For `from` behind `to` they may overlap.
#[inline(never)]
pub(crate) fn copy(from: *const Cell<u8>, to: *const Cell<u8>, n: u8) {
    for i in 0..n {
        // SAFETY: the callers have buffers of this size, all made of cells.
        unsafe { (*to.add(i as usize)).set((*from.add(i as usize)).get()) };
    }
}

pub(crate) fn clear(b: &[Cell<u8>]) {
    for b in b {
        b.set(0);
    }
}

#[inline(always)]
fn nth<T>(list: &[T; MOST], i: u8) -> &T {
    &list[i as usize % MOST]
}

#[inline(always)]
fn of_volume<T>(list: &[T; 4], v: u8) -> &T {
    &list[v as usize % 4]
}

fn block(i: u8) -> &'static Block {
    // SAFETY: `Database` holds on to the `Memory`, and `i` is below `MANY`.
    unsafe { &*BLOCKS.get().add(i as usize) }
}

pub(crate) fn drive(v: u8) -> u8 {
    of_volume(&DRIVES, v).get()
}

fn volume(page: u16) -> u8 {
    // (`page >> 14` would be a loop.)
    (page >> 8) as u8 >> 6
}

// ---- The files ----

/// What touches the files, on drives or on a RAM disk. Each function as the one of the same name below.
pub(crate) struct Store {
    read: fn(u16, &Block) -> u8,
    write: fn(u16, &Block, u8) -> bool,
    turn_to: fn(u16),
    look: fn(u8, &str) -> bool,
    open: fn(u8, &str),
    close: fn() -> bool,
    forget: fn(),
}

/// Files on the drives of the serial bus: relative files, one in each drive.
static ON_BUS: Store = Store { read: bus_read, write: bus_write, turn_to: bus_turn_to, look: bus_look, open: bus_open, close: bus_close, forget: bus_forget };

/// What `read` has found.
const NOTHING: u8 = 0;
const THERE: u8 = 1;
const TORN: u8 = 2;

/// Reads a page: `NOTHING` if it was never written, `TORN` if it can't be read. A read error isn't thrown: after a power
/// cut, some callers expect one.
#[inline(never)]
fn read(page: u16, b: &Block) -> u8 {
    (store().read)(page, b)
}

/// Writes the first `n` bytes of a page, the others become 0.
fn write(page: u16, b: &Block, n: u8) {
    if !try_write(page, b, n) {
        throw();
    }
}

/// `false`: there is no room for it on the disk, and `ERROR` says that already.
#[inline(never)]
fn try_write(page: u16, b: &Block, n: u8) -> bool {
    (store().write)(page, b, n)
}

/// Positions the drive to a page. If it had to write another one, that is on the disk then.
#[inline(never)]
fn turn_to(page: u16) {
    (store().turn_to)(page)
}

/// Is there a file of a database with this name?
fn look(v: u8, name: &str) -> bool {
    (store().look)(v, name)
}

/// Opens the file, or makes it.
fn open_file(v: u8, name: &str) {
    (store().open)(v, name)
}

/// Closes all files. `false`: `ERROR` has the first error.
#[inline(never)]
pub(crate) fn close_files() -> bool {
    let good = (store().close)();
    OPEN.set(false);
    good
}

/// For tests, see `power_cut`: the files are gone, closing them now would close others.
pub(crate) fn forget_files() {
    if OPEN.get() {
        (store().forget)();
    }
    OPEN.set(false);
}

// ---- On the drives ----

#[allow(clippy::mut_from_ref)]
fn file(v: u8) -> &'static mut Option<Records> {
    // SAFETY: only the functions of this section use it, and none of them calls another one meanwhile.
    unsafe { &mut (*FILES.get())[v as usize % 4] }
}

/// A block as the file functions want it.
fn bytes(b: &Block, n: u8) -> &mut [u8] {
    // SAFETY: a `Cell<u8>` is a byte, nobody else uses the block meanwhile, and n is at most 254.
    unsafe { core::slice::from_raw_parts_mut(b.as_ptr() as *mut u8, n as usize) }
}

/// The file with a page.
fn open_file_of(page: u16) -> &'static mut Records {
    match file(volume(page)) {
        Some(f) => f,
        None => damaged(),
    }
}

fn bus_read(page: u16, b: &Block) -> u8 {
    match open_file_of(page).read((page & 0x3FFF) + 1, bytes(b, SIZE)) {
        Ok(there) => there as u8,
        Err(e) => {
            set_error(volume(page), e);
            if e != disk::Error::ReadError {
                throw();
            }
            TORN
        }
    }
}

fn bus_write(page: u16, b: &Block, n: u8) -> bool {
    match open_file_of(page).write((page & 0x3FFF) + 1, bytes(b, n)) {
        Ok(()) => true,
        Err(e) => {
            set_error(volume(page), e);
            if e != disk::Error::DiskFull {
                throw();
            }
            false
        }
    }
}

fn bus_turn_to(page: u16) {
    if let Err(e) = open_file_of(page).turn_to((page & 0x3FFF) + 1) {
        disk_error(volume(page), e);
    }
}

/// Is there a relative file with this name? `Records` would make one, and without its type the drive opens a relative file as
/// well: so this asks for another type.
fn bus_look(v: u8, name: &str) -> bool {
    select(drive(v));
    // (`drop`: it has to be closed before anything is thrown.)
    match disk::check_name(name, false).and_then(|()| File::special(b"", name, b",S,R").map(drop)) {
        Err(disk::Error::NotFound) => false,
        // Relative, or a program: `open_file` sees the difference.
        Err(disk::Error::WrongType) => true,
        Ok(()) => fail(Error::NoDatabase),
        Err(e) => disk_error(v, e),
    }
}

fn bus_open(v: u8, name: &str) {
    select(drive(v));
    match Records::open(name, SIZE) {
        Ok(f) => *file(v) = Some(f),
        Err(disk::Error::RecordSize | disk::Error::WrongType) => fail(Error::NoDatabase),
        Err(e) => disk_error(v, e),
    }
}

fn bus_close() -> bool {
    let mut good = true;
    for v in 0..4 {
        let Some(f) = file(v).take() else { continue };
        if let Err(e) = f.close() {
            if good {
                set_error(v, e);
            }
            good = false;
        }
    }
    good
}

fn bus_forget() {
    for v in 0..4 {
        core::mem::forget(file(v).take());
    }
}

// ---- On a RAM disk ----

/// The database's file on a RAM disk: page `p` is its block `p & 0x3FFF`, 254 bytes and two that say whether it was
/// written whole: the first of them is written before the page, the second after it, both with a new number. If they
/// differ, the program stopped in between: the page is torn, as a sector of a 1541 that lost its power.
static RAM: Shared<UnsafeCell<Option<ramdisk::File>>> = Shared(UnsafeCell::new(None));
static RAM_DISK: Shared<Cell<Option<RamDisk>>> = Shared(Cell::new(None));

static ON_RAM: Store = Store { read: ram_read, write: ram_write, turn_to: |_| {}, look: ram_look, open: ram_open, close: ram_close, forget: ram_forget };

#[allow(clippy::mut_from_ref)]
fn ram_slot() -> &'static mut Option<ramdisk::File> {
    // SAFETY: as in `file`.
    unsafe { &mut *RAM.get() }
}

#[inline(never)]
fn ram_file() -> &'static mut ramdisk::File {
    match ram_slot() {
        Some(f) => f,
        None => damaged(),
    }
}

#[inline(never)]
fn ram_disk() -> RamDisk {
    match RAM_DISK.get() {
        Some(d) => d,
        None => damaged(),
    }
}

/// The file's pages, the last one perhaps not whole.
fn ram_pages() -> u16 {
    (ram_file().len() >> 8) as u16
}

/// The file at byte `at` of page `n` (the page's number without its volume).
#[inline(never)]
fn ram_go(n: u16, at: u8) -> &'static mut ramdisk::File {
    let f = ram_file();
    f.seek((n as u32) << 8 | at as u32);
    f
}

/// Writes to byte `at` of page `n`. A RAM disk says no only if it is damaged, or full.
#[inline(never)]
fn ram_put(n: u16, at: u8, data: &[u8]) {
    if let Err(e) = ram_go(n, at).write(data) {
        disk_error(0, e)
    }
}

/// All 256 bytes of a block, the two marks included.
fn whole(b: &Block) -> &mut [u8] {
    // SAFETY: as in `bytes`.
    unsafe { core::slice::from_raw_parts_mut(b.as_ptr() as *mut u8, 256) }
}

fn ram_read(page: u16, b: &Block) -> u8 {
    match ram_go(page & 0x3FFF, 0).read(whole(b)) {
        Ok(256) if b[0].get() != 0xFF => {
            if b[254].get() == b[255].get() {
                return THERE;
            }
            set_error(0, disk::Error::ReadError);
            TORN
        }
        Ok(_) => NOTHING,
        Err(e) => disk_error(0, e),
    }
}

fn ram_write(page: u16, b: &Block, n: u8) -> bool {
    let p = page & 0x3FFF;
    if p >= ram_pages() && !ram_grow(p + 1) {
        return false;
    }
    let mut mark = [0u8; 2];
    if ram_go(p, 254).read(&mut mark).is_err() {
        damaged();
    }
    let mark = [mark[1].wrapping_add(1)];
    ram_put(p, 254, &mark);
    ram_put(p, 0, bytes(b, n));
    ram_put(p, 255, &mark);
    true
}

/// Empty pages up to page `to`, finished at once. `false`: the RAM disk has too few free blocks, and `ERROR` says that.
#[inline(never)]
fn ram_grow(to: u16) -> bool {
    let mut n = ram_pages();
    if ram_disk().free_blocks() < to - n {
        set_error(0, disk::Error::DiskFull);
        return false;
    }
    while n < to {
        // What is in a new page doesn't matter: 255 at its beginning says that it is empty, and its marks are equal.
        ram_put(n, 0, bytes(&CATALOG, SIZE));
        ram_put(n, 254, &[0, 0]);
        ram_put(n, 0, &[0xFF]);
        n += 1;
    }
    ram_file().flush();
    true
}

fn ram_look(_: u8, name: &str) -> bool {
    match ram_disk().open_file(name) {
        // Whole blocks, or it is another program's file.
        Ok(f) => f.len() as u8 == 0 || fail(Error::NoDatabase),
        Err(disk::Error::Unfinished) => true,
        Err(disk::Error::NotFound) => false,
        Err(e) => disk_error(0, e),
    }
}

/// Opens the file. A new one is made; one whose program stopped while it grew gets the length it had before.
fn ram_open(_: u8, name: &str) {
    let d = ram_disk();
    if d.finish(name).is_err() && let Err(e) = d.create(name) {
        disk_error(0, e)
    }
    match d.open_file(name) {
        Ok(f) => *ram_slot() = Some(f),
        Err(e) => disk_error(0, e),
    }
}

fn ram_close() -> bool {
    // Nothing is waiting: its pages are written as they come, and growing finishes the file.
    *ram_slot() = None;
    true
}

fn ram_forget() {
    core::mem::forget(ram_slot().take());
}

// ---- Opening ----

/// Opens the files on these drives, or makes them.
pub(crate) fn open(drives: &[u8], name: &str, blocks: &[Block]) -> bool {
    assert!(matches!(drives.len(), 1..=4), "Database::open_on: give 1 to 4 drives");
    open_in(&ON_BUS, drives, name, blocks)
}

/// Opens the file on a RAM disk, or makes it.
pub(crate) fn open_on_ram_disk(disk: RamDisk, name: &str, blocks: &[Block]) -> bool {
    RAM_DISK.set(Some(disk));
    open_in(&ON_RAM, &[0], name, blocks)
}

#[inline(never)]
fn open_in(store: &'static Store, drives: &[u8], name: &str, blocks: &[Block]) -> bool {
    assert!(!OPEN.get(), "Database: there is one open already. Close it first");
    STORE.set(store);
    BLOCKS.set(blocks.as_ptr());
    MANY.set(blocks.len() as u8);
    for i in 0..blocks.len() as u8 {
        nth(&PAGE, i).set(0);
        nth(&STATE, i).set(CLEAN);
        nth(&AGE, i).set(i);
    }
    for v in 0..drives.len() as u8 {
        of_volume(&DRIVES, v).set(drives.get(v as usize).copied().unwrap_or(0));
        of_volume(&WAITING, v).set(false);
    }
    COUNT.set(drives.len() as u8);
    CLOSED.set(false);
    TOUCHED.set(false);
    BROKEN.set(false);
    MOVING.set(false);
    GROUPED.set(false);
    AT.set(0);
    COMMITTED.set(0);
    USED.set(JOURNAL_HEAD);
    OPEN.set(true);
    let before = selected();
    let good = catch(|| start(name));
    select(before);
    if !good {
        // The reason stays: what closing says is less important.
        let e = ERROR.get();
        close_files();
        ERROR.set(e);
    }
    good
}

fn start(name: &str) {
    let count = COUNT.get();
    // The first disk knows everything about the others.
    let there = look(0, name);
    if !there {
        // A forgotten or exchanged disk should be noticed before anything is written.
        for v in 1..count {
            if look(v, name) {
                fail(Error::WrongDisk(drive(0)));
            }
        }
    }
    open_file(0, name);
    let torn = load_catalogue(there);
    let making = EPOCH.get() == 0;
    let made_for = CATALOG[VOLUMES as usize].get();
    if made_for != count {
        fail(Error::Drives(made_for));
    }
    for v in 1..count {
        // While the database is being made, there may be nothing yet.
        if !making && !look(v, name) {
            fail(Error::WrongDisk(drive(v)));
        }
        open_file(v, name);
        check_volume(v, making);
    }
    if !making {
        recover(torn);
        if COMMITTED.get() == 0 {
            return;
        }
    }
    checkpoint()
}

/// Brings the newer catalogue into the memory, or makes the first one. `EPOCH` is 0 then: the database isn't finished.
/// Gives whether one of them can't be read.
fn load_catalogue(there: bool) -> bool {
    let (mut first, mut second) = (NOTHING, NOTHING);
    let mut epoch = 0;
    if there {
        first = read_catalogue(0);
        epoch = word(&CATALOG, EPOCH_AT);
        second = read_catalogue(1);
    }
    if second == NOTHING && first != THERE {
        // The second one is written last: so the power went before anything was there, or the file is new.
        EPOCH.set(0);
        make_catalogue();
        return false;
    }
    let newer = word(&CATALOG, EPOCH_AT);
    // (The difference, because after 65535 comes 2.)
    if second == THERE && (first != THERE || (newer.wrapping_sub(epoch) as i16) > 0) {
        epoch = newer;
    } else if first != THERE || read_catalogue(0) != THERE {
        damaged();
    }
    EPOCH.set(epoch);
    first == TORN || second == TORN
}

#[inline(never)]
fn read_catalogue(which: u16) -> u8 {
    let found = read(which, &CATALOG);
    if found == THERE {
        let mut good = CATALOG[VOLUME as usize].get() == 0;
        for i in 0..VOLUMES {
            good &= CATALOG[i as usize].get() == MAGIC[i as usize];
        }
        if !good {
            fail(Error::NoDatabase);
        }
    }
    found
}

/// The first catalogue of a new database, with epoch 0: "not finished".
fn make_catalogue() {
    clear(&*CATALOG);
    // Room for the journal and a bit more. The drive makes all pages up to this one.
    write(FIRST + 9, &CATALOG, 1);
    for i in 0..VOLUMES {
        CATALOG[i as usize].set(MAGIC[i as usize]);
    }
    CATALOG[VOLUMES as usize].set(COUNT.get());
    // Nearly random: nobody is equally fast twice.
    set_word(&CATALOG, ID, c64_kernal::clock::ticks() as u16);
    for v in 0..4 {
        set_word(&CATALOG, NEXT + 2 * v, if v == 0 { FIRST } else { 1 });
        set_word(&CATALOG, MADE + 2 * v, if v == 0 { FIRST + 10 } else { 2 });
    }
    write_catalogue(0)
}

/// Writes the catalogue with this epoch to place 0 or 1, in turns.
fn write_catalogue(epoch: u16) {
    set_word(&CATALOG, EPOCH_AT, epoch);
    write(epoch & 1, &CATALOG, SIZE);
    // The drive still has it in its memory: it writes when it has to go to another page.
    turn_to(JOURNAL + 1)
}

/// Page 0 of another volume: the same database, and the right place in the row.
fn check_volume(v: u8, making: bool) {
    let page = (v as u16) << 14;
    let there = read(page, &PAD);
    if there == NOTHING && making {
        // Two pages, because the drive writes the first one only when it goes to another one.
        write(page + 1, &PAD, 1);
        copy(CATALOG.as_ptr(), PAD.as_ptr(), EPOCH_AT);
        PAD[VOLUME as usize].set(v);
        write(page, &PAD, EPOCH_AT);
        return turn_to(page + 1);
    }
    for i in 0..EPOCH_AT {
        if PAD[i as usize].get() != if i == VOLUME { v } else { CATALOG[i as usize].get() } {
            fail(Error::WrongDisk(drive(v)));
        }
    }
}

/// Is one of the files in this drive?
pub(crate) fn uses(d: u8) -> bool {
    (0..COUNT.get()).any(|v| drive(v) == d)
}

// ---- The pages in memory ----

/// The block with this page. `from_disk`: read it, if it isn't in memory; otherwise there can be anything in it.
#[inline(never)]
fn find(page: u16, from_disk: bool) -> u8 {
    let many = MANY.get();
    let mut i = 0;
    while i < many && nth(&PAGE, i).get() != page {
        i += 1;
    }
    if i == many {
        if page < FIRST || page & 0x3FFF == 0 || volume(page) >= COUNT.get() {
            damaged();
        }
        // The one that wasn't used for the longest time.
        let mut oldest = 0;
        for k in 0..many {
            let age = nth(&AGE, k).get();
            if nth(&STATE, k).get() != FRESH && age >= oldest {
                (i, oldest) = (k, age);
            }
        }
        if i == many {
            fail(Error::TooMuch);
        }
        write_back(i);
        nth(&PAGE, i).set(0);
        if from_disk && read(page, block(i)) == TORN {
            throw();
        }
        nth(&PAGE, i).set(page);
    }
    // All that were younger get older.
    let age = nth(&AGE, i).get();
    for k in 0..many {
        let a = nth(&AGE, k);
        if a.get() < age {
            a.set(a.get() + 1);
        }
    }
    nth(&AGE, i).set(0);
    i
}

/// Writes a block to its place on the disk, if it has changes that only the journal knows.
#[inline(never)]
fn write_back(i: u8) {
    if nth(&STATE, i).get() == SAVED {
        let page = nth(&PAGE, i).get();
        write(page, block(i), SIZE);
        nth(&STATE, i).set(CLEAN);
        of_volume(&WAITING, volume(page)).set(true);
    }
}

/// The bytes of a page.
#[inline(never)]
pub(crate) fn page(page: u16) -> &'static Block {
    block(find(page, true))
}

/// The bytes of a page that is going to be changed. Each change has to be told to `note`.
#[inline(never)]
pub(crate) fn change(page: u16, from_disk: bool) -> &'static Block {
    let i = find(page, from_disk);
    TOUCHED.set(true);
    nth(&STATE, i).set(FRESH);
    block(i)
}

/// A number in the catalogue.
pub(crate) fn entry(at: u8) -> u16 {
    word(&CATALOG, at)
}

#[inline(never)]
pub(crate) fn set_entry(at: u8, value: u16) {
    set_word(&CATALOG, at, value);
    note_catalogue(at, 2)
}

#[inline(never)]
pub(crate) fn note_catalogue(at: u8, n: u8) {
    TOUCHED.set(true);
    note(CATALOGUE, &CATALOG, at, n)
}

// ---- Free pages ----

/// A page to use, with anything in it. For an index: on the last drive, so that the heads of the others can stay with the
/// records.
#[inline(never)]
pub(crate) fn allocate(index: bool) -> u16 {
    let free = entry(FREE);
    if free != 0 {
        let b = page(free);
        if b[0].get() != UNUSED {
            damaged();
        }
        set_entry(FREE, word(b, 1));
        return free;
    }
    // The index on the last volume, the records in turns on the others.
    let last = COUNT.get() - 1;
    let mut first = last;
    if !index {
        for v in (0..last).rev() {
            if first == last || entry(NEXT + 2 * v) <= entry(NEXT + 2 * first) {
                first = v;
            }
        }
    }
    let mut v = first;
    loop {
        let next = entry(NEXT + 2 * v);
        if next < entry(MADE + 2 * v) || grow(v, 16) {
            set_entry(NEXT + 2 * v, next + 1);
            return (v as u16) << 14 | next;
        }
        // Full: perhaps there is room on another one.
        v = if v == last { 0 } else { v + 1 };
        if v == first {
            throw();
        }
    }
}

/// Makes the file bigger by this many pages, or as many as there is room for. `false`: the disk is full, and `ERROR` says
/// that already.
fn grow(v: u8, more: u16) -> bool {
    let made = entry(MADE + 2 * v);
    set_error(v, disk::Error::DiskFull);
    // A page's number has 14 bits for it: no more than up to there (a bigger wish failed at once, or overflowed).
    let mut more = more.min(0x3FFE_u16.saturating_sub(made));
    while more != 0 {
        // Writing the last record makes all the others. What is in it doesn't matter.
        if try_write((v as u16) << 14 | made + more - 1, &PAD, 1) {
            set_entry(MADE + 2 * v, made + more);
            return true;
        }
        more /= 2;
    }
    false
}

/// Makes sure that the next pages are there already, for records and for indexes.
pub(crate) fn reserve(records: u16, index: u16) {
    let last = COUNT.get() - 1;
    for v in 0..=last {
        let pages = if last == 0 {
            records.saturating_add(index)
        } else if v == last {
            index
        } else {
            (records / last as u16).saturating_add(1)
        };
        let spare = entry(MADE + 2 * v) - entry(NEXT + 2 * v);
        if spare < pages && !grow(v, pages - spare) {
            throw();
        }
    }
}

/// Gives a page back.
pub(crate) fn free(page: u16) {
    let b = change(page, false);
    b[0].set(UNUSED);
    set_word(b, 1, entry(FREE));
    note(page, b, 0, 3);
    set_entry(FREE, page)
}

/// Can there be something on this page?
pub(crate) fn exists(page: u16) -> bool {
    let (v, record) = (volume(page), page & 0x3FFF);
    page >= FIRST && v < COUNT.get() && record != 0 && record < entry(NEXT + 2 * v)
}

// ---- The journal ----

/// Adds a changed part of a page to the journal.
#[inline(never)]
pub(crate) fn note(page: u16, b: &Block, mut from: u8, mut n: u8) {
    while n != 0 {
        let used = USED.get();
        if used >= SIZE - ENTRY_HEAD {
            send(false);
            continue;
        }
        let part = n.min(SIZE - ENTRY_HEAD - used);
        set_word(&PAD, used, page);
        PAD[used.wrapping_add(2) as usize].set(from);
        PAD[used.wrapping_add(3) as usize].set(part);
        copy(&b[from as usize], &PAD[used.wrapping_add(ENTRY_HEAD) as usize], part);
        USED.set(used.wrapping_add(ENTRY_HEAD).wrapping_add(part));
        CLOSED.set(false);
        from = from.wrapping_add(part);
        n = n.wrapping_sub(part);
    }
}

/// Sends the journal page to the drive, and begins the next one. `until_here`: everything so far belongs together and is
/// valid now.
#[inline(never)]
fn send(until_here: bool) {
    // The last one is kept for a mark.
    let at = AT.get();
    if at >= JOURNAL_PAGES - !until_here as u8 {
        fail(Error::TooMuch);
    }
    send_as(at, until_here);
    AT.set(at + 1);
    USED.set(JOURNAL_HEAD);
    CLOSED.set(until_here);
}

#[inline(never)]
fn send_as(page: u8, until_here: bool) {
    PAD[0].set(JOURNAL_MARK);
    set_word(&PAD, 1, EPOCH.get());
    PAD[3].set(until_here as u8);
    PAD[4].set(USED.get());
    write(JOURNAL + page as u16, &PAD, USED.get())
}

/// Everything up to now can't get lost any more.
#[inline(never)]
pub(crate) fn commit() {
    if AT.get() != COMMITTED.get() || USED.get() != JOURNAL_HEAD {
        // All pages are full only if the last one has its mark.
        if !CLOSED.get() && AT.get() < JOURNAL_PAGES {
            send(true);
        }
        // The next commit goes there, so the drive saves this way then.
        turn_to(JOURNAL + AT.get() as u16);
        COMMITTED.set(AT.get());
    }
    // Also if there is nothing new: a page can be marked as changed although nobody has changed a byte of it. With that mark,
    // `checkpoint` would leave it out, and what it got before would be lost with the journal.
    for i in 0..MANY.get() {
        let s = nth(&STATE, i);
        if s.get() == FRESH {
            s.set(SAVED);
        }
    }
}

/// Brings all pages to their places, so that the journal can begin again. Only after `commit`.
#[inline(never)]
fn checkpoint() {
    let many = MANY.get();
    loop {
        // In order, so that the head has short ways.
        let mut next = many;
        for i in 0..many {
            if nth(&STATE, i).get() == SAVED && (next == many || nth(&PAGE, i).get() < nth(&PAGE, next).get()) {
                next = i;
            }
        }
        if next == many {
            break;
        }
        write_back(next);
    }
    // All of them have to be on their disks before the journal becomes invalid. (On the first one, the catalogue is
    // another page anyway.)
    for v in 1..COUNT.get() {
        let w = of_volume(&WAITING, v);
        if w.get() {
            turn_to((v as u16) << 14);
            w.set(false);
        }
    }
    MOVING.set(true);
    let epoch = EPOCH.get();
    // 0 means "not finished", and even and odd ones have to take turns.
    let epoch = if epoch == u16::MAX { 2 } else { epoch + 1 };
    write_catalogue(epoch);
    EPOCH.set(epoch);
    MOVING.set(false);
    AT.set(0);
    USED.set(JOURNAL_HEAD);
    COMMITTED.set(0);
    CLOSED.set(false);
}

/// What `read_journal` gives for a page that can't be read. `ERROR` says that already.
const UNREADABLE: u8 = 255;

/// Reads a journal page. Gives its used bytes, 0: it isn't valid.
#[inline(never)]
fn read_journal(page: u8) -> u8 {
    let found = read(JOURNAL + page as u16, &PAD);
    if found == TORN {
        return UNREADABLE;
    }
    let used = PAD[4].get();
    let valid = found == THERE && PAD[0].get() == JOURNAL_MARK && word(&PAD, 1) == EPOCH.get() && used >= JOURNAL_HEAD && used <= SIZE;
    if valid { used } else { 0 }
}

/// After opening: does the journal have something that the pages don't have yet? `torn`: one of the catalogues can't be
/// read.
fn recover(torn: bool) {
    for page in 0..JOURNAL_PAGES {
        match read_journal(page) {
            // The last one was being written when the power went.
            0 | UNREADABLE => break,
            _ if PAD[3].get() != 0 => COMMITTED.set(page + 1),
            _ => {}
        }
    }
    // Which one is lost? A newer one would have been written after a commit. So either the journal of this one is still
    // there, and nothing is lost, or the journal has begun again with the newer epoch: then this one is too old.
    if torn && COMMITTED.get() == 0 {
        PAD[0].set(0);
        if read_journal(0) == UNREADABLE || PAD[0].get() == JOURNAL_MARK && (word(&PAD, 1).wrapping_sub(EPOCH.get()) as i16) > 0 {
            disk_error(0, disk::Error::ReadError);
        }
    }
    redo(COMMITTED.get(), JOURNAL_HEAD);
}

/// Does again what is in the journal up to a place. That page is in `PAD` then.
#[inline(never)]
fn redo(to: u8, to_used: u8) {
    for page in 0..=to {
        if page == to && to_used == JOURNAL_HEAD {
            break;
        }
        let mut used = read_journal(page);
        if used == 0 {
            damaged();
        }
        if used == UNREADABLE {
            throw();
        }
        if page == to {
            used = to_used;
        }
        let state = if page < COMMITTED.get() { SAVED } else { FRESH };
        let mut at = JOURNAL_HEAD;
        while at < used {
            let number = word(&PAD, at);
            let from = PAD[at.wrapping_add(2) as usize].get();
            let n = PAD[at.wrapping_add(3) as usize].get();
            at = at.wrapping_add(ENTRY_HEAD);
            if n == 0 || at >= SIZE || n > SIZE - at || from >= SIZE || n > SIZE - from {
                damaged();
            }
            let to = if number == CATALOGUE {
                &*CATALOG
            } else {
                let i = find(number, true);
                nth(&STATE, i).set(state);
                block(i)
            };
            copy(&PAD[at as usize], &to[from as usize], n);
            at = at.wrapping_add(n);
        }
    }
}

/// Before anything else: finishes what didn't work before, and makes sure that there is room in memory.
#[inline(never)]
pub(crate) fn ready() {
    if BROKEN.get() {
        restore();
    }
    // Nobody knows whether the next catalogue is on the disk already. If it is, the journal isn't valid any more: so
    // nothing may be added to it.
    if MOVING.get() {
        checkpoint();
    }
    // What isn't in the journal yet has to stay in memory. Not more than half of it, or there is no room for the rest.
    let mut fresh = 0;
    for i in 0..MANY.get() {
        fresh += (nth(&STATE, i).get() == FRESH) as u8;
    }
    if !GROUPED.get() && fresh >= MANY.get() / 2 {
        commit();
    }
}

/// Before something is changed. Gives the place in the journal to go back to if that fails. `room`: this many pages of it may
/// be in use already.
#[inline(never)]
pub(crate) fn begin(room: u8) -> u16 {
    ready();
    if !GROUPED.get() && AT.get() > room {
        commit();
        checkpoint();
    }
    TOUCHED.set(false);
    here()
}

fn here() -> u16 {
    u16::from_be_bytes([AT.get(), USED.get()])
}

/// After something has failed: everything becomes as it was at `begin`. `ERROR` stays.
#[inline(never)]
pub(crate) fn back(before: u16) {
    if TOUCHED.get() || BROKEN.get() || here() != before {
        let e = ERROR.get();
        BROKEN.set(true);
        BROKEN_TO.set(before);
        // If that doesn't work either (no disk any more), `ready` tries it again.
        catch(restore);
        ERROR.set(e);
    }
}

#[inline(never)]
fn restore() {
    let [to, used] = BROKEN_TO.get().to_be_bytes();
    // What is needed of the journal has to be on the disk, because its page in memory is used for reading now. There is
    // a place for it: the one that is kept for the mark.
    if AT.get() == to && used > JOURNAL_HEAD {
        USED.set(used);
        send_as(to, false);
        AT.set(to + 1);
    }
    for i in 0..MANY.get() {
        if nth(&STATE, i).get() == FRESH {
            nth(&STATE, i).set(CLEAN);
            nth(&PAGE, i).set(0);
        }
    }
    // The catalogue as it was when the journal began.
    match read_catalogue(EPOCH.get() & 1) {
        TORN => throw(),
        THERE if word(&CATALOG, EPOCH_AT) == EPOCH.get() => {}
        _ => damaged(),
    }
    redo(to, used);
    AT.set(to);
    USED.set(used);
    CLOSED.set(false);
    TOUCHED.set(false);
    BROKEN.set(false);
}

/// Brings everything to its place and closes the files.
#[inline(never)]
pub(crate) fn close() -> bool {
    GROUPED.set(false);
    let good = catch(close_pages);
    let e = ERROR.get();
    let closed = close_files();
    if !good {
        ERROR.set(e);
    }
    good && closed
}

fn close_pages() {
    // `begin` also finishes what is broken.
    begin(0);
    commit();
    if COMMITTED.get() != 0 {
        checkpoint();
    }
}
