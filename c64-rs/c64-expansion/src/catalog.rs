//! The catalogue in the expansion's first page: who has claimed which part.
//!
//! Bytes 0–5: `C64RS` and the version, 1. Then 15 entries of 16 bytes from byte 16: the name (8 bytes, zeros after it;
//! a first byte 0 is a free entry), the first page (2 bytes), the number of pages (2 bytes), 4 bytes unused.

use crate::{Error, Kind, Region};

const SIGNATURE: [u8; 6] = *b"C64RS\x01";
pub(crate) const ENTRIES: u8 = 15;
const NAME: usize = 8;

/// The whole expansion as one region, for the catalogue itself.
pub(crate) fn all(kind: Kind, size: u32) -> Region {
    Region { kind, start: 0, len: size }
}

#[derive(Clone, Copy)]
struct Entry {
    name: [u8; NAME],
    first: u16,
    pages: u16,
}

impl Entry {
    fn free(&self) -> bool {
        self.name[0] == 0
    }
    fn end(&self) -> u32 {
        self.first as u32 + self.pages as u32
    }
}

fn at(i: u8) -> u32 {
    16 + i as u32 * 16
}

fn get(all: &Region, i: u8) -> Entry {
    let mut b = [0u8; 12];
    all.read(at(i), &mut b);
    let mut name = [0u8; NAME];
    name.copy_from_slice(b.get(..NAME).unwrap_or(&[0; NAME]));
    Entry { name, first: u16::from_le_bytes([b[8], b[9]]), pages: u16::from_le_bytes([b[10], b[11]]) }
}

fn set(all: &Region, i: u8, e: &Entry) {
    let mut b = [0u8; 16];
    b[..NAME].copy_from_slice(&e.name);
    b[8..10].copy_from_slice(&e.first.to_le_bytes());
    b[10..12].copy_from_slice(&e.pages.to_le_bytes());
    all.write(at(i), &b);
}

/// The name as 8 bytes: 1 to 8 printable ASCII characters.
fn name_of(name: &str) -> Result<[u8; NAME], Error> {
    let b = name.as_bytes();
    if b.is_empty() || b.len() > NAME || !b.iter().all(|c| (0x21..0x7F).contains(c)) {
        return Err(Error::Name);
    }
    let mut n = [0u8; NAME];
    n[..b.len()].copy_from_slice(b);
    Ok(n)
}

/// Makes a new, empty catalogue if there is none.
fn ready(all: &Region) {
    let mut head = [0u8; 6];
    all.read(0, &mut head);
    if head != SIGNATURE {
        all.fill(0, 256, 0);
        all.write(0, &SIGNATURE);
    }
}

fn lookup(all: &Region, name: &[u8; NAME]) -> Option<(u8, Entry)> {
    (0..ENTRIES).map(|i| (i, get(all, i))).find(|(_, e)| !e.free() && e.name == *name)
}

fn region(all: &Region, e: &Entry) -> Region {
    Region { kind: all.kind, start: e.first as u32 * 256, len: e.pages as u32 * 256 }
}

pub(crate) fn claim(all: &Region, name: &str, len: u32) -> Result<Region, Error> {
    let name = name_of(name)?;
    ready(all);
    let pages = len.div_ceil(256).max(1);
    if let Some((_, e)) = lookup(all, &name) {
        return if e.pages as u32 == pages { Ok(region(all, &e)) } else { Err(Error::OtherLength { len: e.pages as u32 * 256 }) };
    }
    let Some(slot) = (0..ENTRIES).find(|&i| get(all, i).free()) else { return Err(Error::TooMany) };
    let total = all.len / 256;
    let first = place(all, pages, total).ok_or(Error::Full)?;
    let e = Entry { name, first: first as u16, pages: pages as u16 };
    set(all, slot, &e);
    Ok(region(all, &e))
}

/// The lowest page from which `pages` are free, after page 0 (the catalogue).
fn place(all: &Region, pages: u32, total: u32) -> Option<u32> {
    let mut first = 1u32;
    'again: loop {
        if first + pages > total {
            return None;
        }
        for i in 0..ENTRIES {
            let e = get(all, i);
            if !e.free() && (e.first as u32) < first + pages && e.end() > first {
                first = e.end();
                continue 'again;
            }
        }
        return Some(first);
    }
}

pub(crate) fn claimed(all: &Region, name: &str) -> Option<Region> {
    let name = name_of(name).ok()?;
    let mut head = [0u8; 6];
    all.read(0, &mut head);
    if head != SIGNATURE {
        return None;
    }
    lookup(all, &name).map(|(_, e)| region(all, &e))
}

pub(crate) fn release(all: &Region, name: &str) -> bool {
    let Ok(name) = name_of(name) else { return false };
    let mut head = [0u8; 6];
    all.read(0, &mut head);
    if head != SIGNATURE {
        return false;
    }
    match lookup(all, &name) {
        Some((i, _)) => {
            set(all, i, &Entry { name: [0; NAME], first: 0, pages: 0 });
            true
        }
        None => false,
    }
}

/// The largest piece still free, in bytes.
pub(crate) fn largest_free(all: &Region) -> u32 {
    let total = all.len / 256;
    let mut head = [0u8; 6];
    all.read(0, &mut head);
    if head != SIGNATURE {
        return (total - 1) * 256;
    }
    // Each free piece begins at page 1 or at the end of a claim.
    let mut best = 0u32;
    let mut starts = [1u32; ENTRIES as usize + 1];
    for i in 0..ENTRIES {
        let e = get(all, i);
        starts[i as usize + 1] = if e.free() { 1 } else { e.end() };
    }
    for &s in starts.iter() {
        // Up to the next claim that begins at or after it.
        let mut end = total;
        for i in 0..ENTRIES {
            let e = get(all, i);
            if !e.free() {
                if e.first as u32 <= s && e.end() > s {
                    end = s; // inside a claim: nothing free here
                    break;
                }
                if e.first as u32 > s {
                    end = end.min(e.first as u32);
                }
            }
        }
        best = best.max(end.saturating_sub(s));
    }
    best * 256
}

/// The names of all claims, for `Expansion::claims`.
pub(crate) fn entry(all: &Region, i: u8) -> Option<([u8; NAME], Region)> {
    let mut head = [0u8; 6];
    all.read(0, &mut head);
    if head != SIGNATURE {
        return None;
    }
    let e = get(all, i);
    if e.free() { None } else { Some((e.name, region(all, &e))) }
}
