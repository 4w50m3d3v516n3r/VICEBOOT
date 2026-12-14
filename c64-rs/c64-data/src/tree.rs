//! Indexes: B+ trees. A search reads only a few pages, however many records there are.
//!
//! An **entry** of a leaf is a key with the three bytes of the record's [`Id`](crate::Id) behind it, so no two are the
//! same, even if two records have the same key. A node further up has in each entry also the page of a node one level
//! down, with all entries from this one on. Its first entry stands for "everything before the second one", whatever its
//! key.
//!
//! A page: level + 1 (a leaf is level 0), number of entries, then the **order**: the places of the entries, sorted by
//! key. Then the entries, unsorted. A new one goes to any free place, and only the order has to be moved: that makes the
//! journal short. The order has all places, and behind the used ones come the free ones.
//!
//! A tree keeps its first page: if that is full, its contents move to a new one below. Pages that get empty are given
//! back; half empty ones are not joined.

use core::cell::Cell;

use crate::pages::{Block, SIZE, Shared, allocate, byte, change, copy, damaged, free, note, number, page, set_word, word};

/// The longest key.
pub(crate) const MAX_KEY: usize = 40;
/// A key and the record's id.
pub(crate) const MAX_ENTRY: usize = MAX_KEY + 3;
const HEAD: u8 = 2;
/// More levels than a disk has room for.
const LEVELS: usize = 8;

/// The entry that all functions here are about: key and id. `LENGTH`: both together.
pub(crate) static KEY: Shared<[Cell<u8>; MAX_ENTRY]> = Shared([const { Cell::new(0) }; MAX_ENTRY]);
pub(crate) static LENGTH: Shared<Cell<u8>> = byte();
/// The first page of the tree.
pub(crate) static ROOT: Shared<Cell<u16>> = number();

/// What `node` has found: level, number of entries, the most it can have, the bytes of one, and where they begin.
static LEVEL: Shared<Cell<u8>> = byte();
static COUNT: Shared<Cell<u8>> = byte();
static ROOM: Shared<Cell<u8>> = byte();
static WIDTH: Shared<Cell<u8>> = byte();

/// The way from the first page to a leaf: pages, and which entry was taken in each. In the leaf: the place for the entry.
static PAGES: Shared<[Cell<u16>; LEVELS]> = Shared([const { Cell::new(0) }; LEVELS]);
static TAKEN: Shared<[Cell<u8>; LEVELS]> = Shared([const { Cell::new(0) }; LEVELS]);
static DEPTH: Shared<Cell<u8>> = byte();

/// An entry on its way to another page.
static MOVING: Shared<[Cell<u8>; MAX_ENTRY + 2]> = Shared([const { Cell::new(0) }; MAX_ENTRY + 2]);

/// Sets `ROOM` and `WIDTH` for a level.
fn measure(level: u8) {
    LEVEL.set(level);
    let width = LENGTH.get() + if level == 0 { 0 } else { 2 };
    WIDTH.set(width);
    ROOM.set((SIZE - HEAD) / (width + 1));
}

/// Looks at what the first bytes of a node say.
#[inline(never)]
fn inspect(b: &Block) {
    let (level, count) = (b[0].get().wrapping_sub(1), b[1].get());
    if level >= LEVELS as u8 {
        damaged();
    }
    measure(level);
    COUNT.set(count);
    if count > ROOM.get() {
        damaged();
    }
}

#[inline(never)]
fn node(number: u16) -> &'static Block {
    let b = page(number);
    inspect(b);
    b
}

/// Where place `i` for an entry is.
fn place(i: u8) -> u8 {
    (HEAD + ROOM.get()).wrapping_add(i.wrapping_mul(WIDTH.get()))
}

/// Where the entry is that is number `i` in the order.
#[inline(never)]
fn entry(b: &Block, i: u8) -> u8 {
    place(b[HEAD.wrapping_add(i) as usize].get())
}

/// The page that an entry of a higher node leads to.
fn child(b: &Block, i: u8) -> u16 {
    word(b, entry(b, i).wrapping_add(LENGTH.get()))
}

/// How many entries are smaller than `KEY`, or equal, if `equal` is set.
#[inline(never)]
fn rank(b: &Block, equal: bool) -> u8 {
    let (mut low, mut high) = (0, COUNT.get());
    while low < high {
        let middle = (low + high) / 2;
        let at = entry(b, middle);
        let mut i = 0;
        let before = loop {
            if i == LENGTH.get() {
                break equal;
            }
            let (a, b) = (b[at.wrapping_add(i) as usize].get(), KEY[i as usize % MAX_ENTRY].get());
            if a != b {
                break a < b;
            }
            i += 1;
        };
        if before { low = middle + 1 } else { high = middle }
    }
    low
}

fn pages(i: u8) -> &'static Cell<u16> {
    &PAGES[i as usize % LEVELS]
}

fn taken(i: u8) -> &'static Cell<u8> {
    &TAKEN[i as usize % LEVELS]
}

/// Notes a step on the way down.
fn push(page: u16, at: u8) {
    let d = DEPTH.get();
    pages(d).set(page);
    taken(d).set(at);
    DEPTH.set(d + 1);
}

/// One step back up. `false`: there is none.
fn pop() -> bool {
    let d = DEPTH.get();
    DEPTH.set(d.wrapping_sub(1));
    d != 0
}

/// Goes down to the leaf where `KEY` is or should be. `equal`: see `rank`, for the leaf.
#[inline(never)]
fn descend(equal: bool) {
    DEPTH.set(0);
    let mut number = ROOT.get();
    loop {
        let b = node(number);
        if LEVEL.get() == 0 {
            push(number, rank(b, equal));
            return;
        }
        // The first entry is for everything that is smaller, too.
        let i = rank(b, true).saturating_sub(1);
        push(number, i);
        if DEPTH.get() == LEVELS as u8 || COUNT.get() == 0 {
            damaged();
        }
        number = child(b, i);
    }
}

/// Makes a page an empty node.
#[inline(never)]
fn make(number: u16, level: u8) {
    let b = change(number, false);
    measure(level);
    b[0].set(level + 1);
    b[1].set(0);
    for i in 0..ROOM.get() {
        b[HEAD.wrapping_add(i) as usize].set(i);
    }
    note(number, b, 0, HEAD + ROOM.get())
}

/// A new tree for keys with the length in `LENGTH`: its first page.
pub(crate) fn create() -> u16 {
    let number = allocate(true);
    make(number, 0);
    number
}

/// Puts the entry in `MOVING` into a node as number `at`. `false`: it is full.
#[inline(never)]
fn put(number: u16, at: u8) -> bool {
    let b = node(number);
    let count = COUNT.get();
    if count == ROOM.get() {
        return false;
    }
    change(number, true);
    // The first free place, and the ones from `at` on move up.
    let mut i = HEAD + count;
    let free = b[i as usize].get();
    while i != HEAD + at {
        b[i as usize].set(b[i as usize - 1].get());
        i -= 1;
    }
    b[i as usize].set(free);
    b[1].set(count + 1);
    note(number, b, 1, HEAD + count);
    let to = place(free);
    copy(MOVING.as_ptr(), &b[to as usize], WIDTH.get());
    note(number, b, to, WIDTH.get());
    true
}

/// Adds `KEY`.
#[inline(never)]
pub(crate) fn insert() {
    descend(false);
    copy(KEY.as_ptr(), MOVING.as_ptr(), LENGTH.get());
    climb(true)
}

/// Splits one of the full nodes on the way to `KEY`, without putting anything in. `false`: there is none.
///
/// An `insert` that has to split on every level needs many pages in memory at once. After this, as often as it gives `true`,
/// it needs only one.
pub(crate) fn make_room() -> bool {
    descend(false);
    // The uppermost one of those that are full up from the leaf: the one above it has room for another entry.
    let mut full = 0;
    while pop() {
        node(pages(DEPTH.get()).get());
        if COUNT.get() != ROOM.get() {
            break;
        }
        full = DEPTH.get() + 1;
    }
    if full == 0 {
        return false;
    }
    DEPTH.set(full);
    climb(false);
    true
}

/// Puts the entry in `MOVING` into the last node of the way, and splits whatever is full. `new`: there is an entry; otherwise
/// the last node is only split.
#[inline(never)]
fn climb(mut new: bool) {
    while pop() {
        let d = DEPTH.get();
        let (mut number, at) = (pages(d).get(), taken(d).get());
        if new && put(number, at) {
            return;
        }
        // Full: half of it moves to a new page on the right, and the node above gets an entry for that.
        if d == 0 {
            // There is none above. Everything moves one level down, and the first page gets one entry, for all of it.
            let below = allocate(true);
            let to = change(below, false);
            copy(page(number).as_ptr(), to.as_ptr(), SIZE);
            note(below, to, 0, SIZE);
            make(number, LEVEL.get() + 1);
            let b = page(number);
            b[1].set(1);
            let first = place(0);
            set_word(b, first.wrapping_add(LENGTH.get()), below);
            note(number, b, 1, 1);
            note(number, b, first, WIDTH.get());
            push(number, 0);
            number = below;
        }
        split(number, at, new);
        new = true;
        // In the node above, the new page belongs behind the one that was taken.
        let up = taken(DEPTH.get().wrapping_sub(1));
        up.set(up.get() + 1);
    }
    damaged()
}

/// Splits a full node and puts the entry in `MOVING` into one of the halves, as number `at`, if there is one (`new`). `MOVING` is the
/// entry for the node above then.
#[inline(never)]
fn split(number: u16, at: u8, new: bool) {
    let right = allocate(true);
    node(number);
    let (count, width) = (COUNT.get(), WIDTH.get());
    // Records often come in order. Then the old page stays full.
    let keep = if new && at == count { at } else { count / 2 };
    make(right, LEVEL.get());
    let from = change(number, true);
    let to = change(right, true);
    for i in keep..count {
        // In a new node the places are in order already.
        copy(&from[entry(from, i) as usize], &to[place(i - keep) as usize], width);
    }
    to[1].set(count - keep);
    note(right, to, 1, 1);
    note(right, to, place(0), width.wrapping_mul(count - keep));
    from[1].set(keep);
    note(number, from, 1, 1);
    if new {
        if at > keep || keep == count { put(right, at - keep) } else { put(number, at) };
    }
    // For the node above: the new page, and its first key.
    let b = node(right);
    copy(&b[entry(b, 0) as usize], MOVING.as_ptr(), LENGTH.get());
    let n = LENGTH.get() as usize;
    MOVING[n % MOVING.len()].set((right >> 8) as u8);
    MOVING[(n + 1) % MOVING.len()].set(right as u8);
}

/// Takes `KEY` out.
#[inline(never)]
pub(crate) fn remove() {
    // With an entry that is equal, its number is one less.
    descend(true);
    let d = DEPTH.get().wrapping_sub(1);
    let b = page(pages(d).get());
    let at = taken(d);
    if at.get() == 0 || rank(b, false) == at.get() {
        damaged();
    }
    at.set(at.get() - 1);
    while pop() {
        let d = DEPTH.get();
        let (number, mut i) = (pages(d).get(), taken(d).get());
        node(number);
        let left = COUNT.get() - 1;
        if left == 0 {
            if d == 0 {
                return make(number, 0);
            }
            // Nothing in it any more: it goes, and so does its entry in the node above.
            free(number);
            continue;
        }
        // Its place becomes the first free one.
        let b = change(number, true);
        let place = b[(HEAD + i) as usize].get();
        while i != left {
            b[(HEAD + i) as usize].set(b[(HEAD + i + 1) as usize].get());
            i += 1;
        }
        b[(HEAD + i) as usize].set(place);
        b[1].set(left);
        return note(number, b, 1, HEAD + left);
    }
    damaged()
}

/// Replaces `KEY` by the next entry behind it, or the last one before it. `false`: there is none, and `KEY` is as before.
#[inline(never)]
pub(crate) fn step(forward: bool) -> bool {
    descend(forward);
    // In the leaf, `TAKEN` is the next one already. Further up, it is where we come from.
    let mut up = 0;
    while pop() {
        let d = DEPTH.get();
        let mut b = node(pages(d).get());
        let mut at = taken(d).get();
        if forward {
            at += up;
            up = 1;
            if at >= COUNT.get() {
                continue;
            }
        } else {
            if at == 0 {
                continue;
            }
            at -= 1;
        }
        // And down again, along the edge.
        while LEVEL.get() != 0 {
            let level = LEVEL.get();
            b = node(child(b, at));
            if LEVEL.get() >= level || COUNT.get() == 0 {
                damaged();
            }
            at = if forward { 0 } else { COUNT.get() - 1 };
        }
        copy(&b[entry(b, at) as usize], KEY.as_ptr(), LENGTH.get());
        return true;
    }
    false
}
