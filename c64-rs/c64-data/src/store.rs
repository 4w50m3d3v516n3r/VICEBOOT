//! Records as bytes: adding, finding, changing, with all indexes of their table.
//!
//! The catalogue has 28 bytes for each table: name (14), mark (2), number of records (2), first page with free places (2),
//! and the first page of each index (4 times 2).
//!
//! A page with records: `R`, next page with free places (2), which places are taken (2, a bit each), then the records. If
//! all are taken, the page isn't in that chain.

use core::cell::{Cell, UnsafeCell};

use crate::Error;
use crate::pages::{self, Block, CATALOG, RECORDS, SIZE, Shared, TABLES, allocate, byte, change, copy, damaged, entry, fail, note, note_catalogue, number, page, set_entry, set_word, word};
use crate::table::{Info, MAX_NAME, MAX_RECORD};
use crate::tree::{self, KEY, LENGTH, MAX_KEY, ROOT};

const TABLE: u8 = 28;
const MARK: u8 = MAX_NAME as u8;
const COUNT: u8 = 16;
const OPEN: u8 = 18;
const ROOTS: u8 = 20;

const NEXT: u8 = 1;
const TAKEN: u8 = 3;
const HEAD: u8 = 5;

/// What all functions here are about. The table:
static INFO: Shared<UnsafeCell<Info>> = Shared(UnsafeCell::new(Info::NONE));
/// where it is in the catalogue, 0: not there yet;
static AT: Shared<Cell<u8>> = byte();
/// the record on its way between a program and the pages;
pub(crate) static RECORD: Shared<[Cell<u8>; MAX_RECORD]> = Shared([const { Cell::new(0) }; MAX_RECORD]);
/// and its place: a page, 0 for none, and the number on it. `count` and `reserve` use the first one for their number.
pub(crate) static PAGE: Shared<Cell<u16>> = number();
pub(crate) static NUMBER: Shared<Cell<u8>> = byte();

/// What can be done with a table. All in the same form, so that a program with many tables needs the code around it only
/// once. `false`: there is no such record.
pub(crate) type Action = fn() -> bool;

fn info() -> &'static Info {
    // SAFETY: only `choose` writes it, when nobody has this reference.
    unsafe { &*INFO.get() }
}

/// From now on, everything is about this table.
#[inline(never)]
pub(crate) fn choose(new: &Info) {
    // SAFETY: see `info`.
    unsafe { *INFO.get() = *new };
}

/// Looks for the table in the catalogue. `false`: not there yet.
#[inline(never)]
pub(crate) fn table() -> bool {
    let mut at = TABLES;
    loop {
        // The bytes behind the name are zeros.
        let mut i = 0;
        while i < MAX_NAME as u8 && CATALOG[at.wrapping_add(i) as usize].get() == info().name[i as usize] {
            i += 1;
        }
        if i == MAX_NAME as u8 {
            AT.set(at);
            return entry(at.wrapping_add(MARK)) == info().mark || fail(Error::OtherFields);
        }
        at = at.wrapping_add(TABLE);
        if at == TABLES.wrapping_add(8 * TABLE) {
            AT.set(0);
            return false;
        }
    }
}

/// The same; a new table is made.
#[inline(never)]
fn table_or_new() {
    if table() {
        return;
    }
    let mut at = TABLES;
    while CATALOG[at as usize].get() != 0 {
        at = at.wrapping_add(TABLE);
        if at == TABLES.wrapping_add(8 * TABLE) {
            fail(Error::TooManyTables);
        }
    }
    AT.set(at);
    for i in 0..info().count {
        LENGTH.set(key_size(i) + 3);
        set_word(&CATALOG, root(i), tree::create());
    }
    for i in 0..MAX_NAME as u8 {
        CATALOG[at.wrapping_add(i) as usize].set(info().name[i as usize]);
    }
    set_word(&CATALOG, at.wrapping_add(MARK), info().mark);
    // Number of records and first page are 0 already.
    note_catalogue(at, TABLE)
}

/// A number of this table in the catalogue.
fn of_table(what: u8) -> u16 {
    entry(AT.get().wrapping_add(what))
}

fn set_of_table(what: u8, value: u16) {
    set_entry(AT.get().wrapping_add(what), value)
}

/// Where the catalogue has the first page of an index.
fn root(index: u8) -> u8 {
    AT.get().wrapping_add(ROOTS).wrapping_add(index).wrapping_add(index)
}

pub(crate) fn key_size(index: u8) -> u8 {
    info().key_size[index as usize % 4]
}

fn key_at(index: u8) -> u8 {
    info().key_at[index as usize % 4]
}

pub(crate) fn count() -> bool {
    PAGE.set(if table() { of_table(COUNT) } else { 0 });
    true
}

/// Prepares `KEY`, `LENGTH` and `ROOT` for an index, from the bytes of a record and its place.
#[inline(never)]
fn take_key(index: u8, record: *const Cell<u8>) {
    let size = key_size(index);
    // SAFETY: the key is a part of the record.
    copy(unsafe { record.add(key_at(index) as usize) }, KEY.as_ptr(), size);
    select(index);
    set_place(PAGE.get(), NUMBER.get());
    if info().fold[index as usize % 4] {
        for i in 0..size {
            let c = &KEY[i as usize % MAX_KEY];
            if c.get() >= b'a' && c.get() <= b'z' {
                c.set(c.get() - 32);
            }
        }
    }
}

fn select(index: u8) {
    LENGTH.set(key_size(index) + 3);
    ROOT.set(entry(root(index)));
}

/// The place of the record in `KEY`, behind the key.
fn place_byte(i: u8) -> &'static Cell<u8> {
    &KEY[(LENGTH.get().wrapping_sub(3).wrapping_add(i)) as usize % 64 % KEY.len()]
}

#[inline(never)]
fn set_place(page: u16, number: u8) {
    place_byte(0).set((page >> 8) as u8);
    place_byte(1).set(page as u8);
    place_byte(2).set(number);
}

/// Sets `PAGE` and `NUMBER` from the place in `KEY`.
#[inline(never)]
fn take_place() {
    PAGE.set(u16::from_be_bytes([place_byte(0).get(), place_byte(1).get()]));
    NUMBER.set(place_byte(2).get());
}

/// Goes on to the next or previous entry of an index, from `KEY`, and gets its record, if its key has the same first `same`
/// bytes as `like`. `false`: there is none.
pub(crate) fn step(index: u8, forward: bool, like: &[u8; tree::MAX_ENTRY], same: u8) -> bool {
    if !table() {
        return false;
    }
    select(index);
    if !tree::step(forward) {
        return false;
    }
    for i in 0..same {
        if KEY[i as usize % MAX_KEY].get() != like[i as usize % MAX_KEY] {
            return false;
        }
    }
    take_place();
    get() || damaged()
}

/// Refuses the record in `RECORD` if one of its unique keys belongs to another one already.
#[inline(never)]
fn refuse_doubles() {
    for index in 0..info().count {
        if !info().unique[index as usize % 4] {
            continue;
        }
        take_key(index, RECORD.as_ptr());
        // The first one with this key, or a later one.
        let own = (PAGE.get(), NUMBER.get());
        set_place(0, 0);
        if !tree::step(true) {
            continue;
        }
        take_place();
        let other = (PAGE.get(), NUMBER.get());
        PAGE.set(own.0);
        NUMBER.set(own.1);
        if other == own {
            continue;
        }
        let found = KEY.clone();
        take_key(index, RECORD.as_ptr());
        let mut i = 0;
        while i < key_size(index) && found[i as usize % MAX_KEY] == KEY[i as usize % MAX_KEY] {
            i += 1;
        }
        if i == key_size(index) {
            fail(Error::Exists);
        }
    }
}

/// Puts `RECORD` into an index.
fn enter(index: u8) {
    take_key(index, RECORD.as_ptr());
    tree::insert()
}

/// Where a record is on its page.
fn start() -> u8 {
    HEAD.wrapping_add(NUMBER.get().wrapping_mul(info().size))
}

/// Changes a number on the page of the record.
#[inline(never)]
fn set_note(b: &Block, at: u8, value: u16) {
    set_word(b, at, value);
    note(PAGE.get(), b, at, 2)
}

/// Sets `PAGE` and `NUMBER` to the next free place for a record. `true`: there was none, so there is a new page now.
#[inline(never)]
fn free_place() -> bool {
    PAGE.set(of_table(OPEN));
    let new = PAGE.get() == 0;
    if new {
        PAGE.set(allocate(false));
        let b = change(PAGE.get(), false);
        for i in 0..HEAD {
            b[i as usize].set(0);
        }
        b[0].set(RECORDS);
        note(PAGE.get(), b, 0, HEAD);
        set_of_table(OPEN, PAGE.get());
    }
    let b = page(PAGE.get());
    let taken = word(b, TAKEN);
    if b[0].get() != RECORDS || taken == info().full {
        damaged();
    }
    NUMBER.set(0);
    while taken & bit() != 0 {
        NUMBER.set(NUMBER.get() + 1);
    }
    new
}

/// If `RECORD` is too much for the memory: does a part of the work that can be saved on its own, because it changes nothing in
/// what is in the table. `PAGE` 0: the record is new. `false`: there is nothing more to do.
pub(crate) fn make_room() -> bool {
    table_or_new();
    if PAGE.get() == 0 && free_place() {
        return true;
    }
    for index in 0..info().count {
        take_key(index, RECORD.as_ptr());
        if tree::make_room() {
            return true;
        }
    }
    false
}

/// Adds the record in `RECORD`.
pub(crate) fn add() -> bool {
    table_or_new();
    // First what can be refused.
    PAGE.set(0);
    refuse_doubles();
    free_place();
    let b = change(PAGE.get(), true);
    let to = start();
    copy(RECORD.as_ptr(), &b[to as usize], info().size);
    note(PAGE.get(), b, to, info().size);
    let taken = word(b, TAKEN) | bit();
    set_note(b, TAKEN, taken);
    // With the last free place taken, the page leaves the chain.
    if taken == info().full {
        set_of_table(OPEN, word(b, NEXT));
    }
    set_of_table(COUNT, of_table(COUNT) + 1);
    for i in 0..info().count {
        enter(i);
    }
    true
}

/// The bit of the record's place on its page. 0: there can't be one.
#[inline(never)]
fn bit() -> u16 {
    let mut bit = 1u16;
    for _ in 0..NUMBER.get() {
        bit <<= 1;
    }
    bit & info().full
}

/// Is there a record at this place?
#[inline(never)]
fn look() -> bool {
    if !table() || !pages::exists(PAGE.get()) {
        return false;
    }
    let b = page(PAGE.get());
    b[0].get() == RECORDS && word(b, TAKEN) & bit() != 0
}

/// The record on its page.
#[inline(never)]
fn old() -> *const Cell<u8> {
    &page(PAGE.get())[start() as usize]
}

/// Copies a record to `RECORD`.
#[inline(never)]
pub(crate) fn get() -> bool {
    if !look() {
        return false;
    }
    copy(old(), RECORD.as_ptr(), info().size);
    true
}

/// Writes `RECORD` in the place of another record.
pub(crate) fn update() -> bool {
    if !look() {
        return false;
    }
    refuse_doubles();
    for i in 0..info().count {
        let old = old();
        let mut k = key_at(i);
        let end = k + key_size(i);
        // SAFETY: both records have this many bytes.
        while k != end && unsafe { (*old.add(k as usize)).get() } == RECORD[k as usize % MAX_RECORD].get() {
            k += 1;
        }
        if k != end {
            take_key(i, old);
            tree::remove();
            enter(i);
        }
    }
    // Only from the first to the last byte that is different: the journal has to know them.
    let b = change(PAGE.get(), true);
    let from = start();
    let (mut first, mut last) = (info().size, 0);
    for i in 0..info().size {
        let (old, new) = (&b[from.wrapping_add(i) as usize], RECORD[i as usize % MAX_RECORD].get());
        if old.get() != new {
            old.set(new);
            if first == info().size {
                first = i;
            }
            last = i;
        }
    }
    if first != info().size {
        note(PAGE.get(), b, from.wrapping_add(first), last - first + 1);
    }
    true
}

/// Removes a record.
pub(crate) fn remove() -> bool {
    if !look() {
        return false;
    }
    for i in 0..info().count {
        take_key(i, old());
        tree::remove();
    }
    let b = change(PAGE.get(), true);
    let taken = word(b, TAKEN);
    if taken == info().full {
        // It has a free place again: back into the chain.
        set_note(b, NEXT, of_table(OPEN));
        set_of_table(OPEN, PAGE.get());
    }
    set_note(b, TAKEN, taken & !bit());
    set_of_table(COUNT, of_table(COUNT) - 1);
    true
}

/// Makes room for more records: as many as `PAGE` says.
pub(crate) fn reserve() -> bool {
    table_or_new();
    let records = PAGE.get();
    // After many changes in any order, the pages of an index are at least half full.
    let mut index = 0u16;
    for i in 0..info().count {
        index = index.saturating_add(records / ((SIZE - 2) / (key_size(i) + 4) / 2) as u16 + 2);
    }
    // Saturating: a huge wish gets as much as the file and the disks hold (pages::grow).
    pages::reserve((records / info().full.count_ones() as u16).saturating_add(1), index);
    true
}
