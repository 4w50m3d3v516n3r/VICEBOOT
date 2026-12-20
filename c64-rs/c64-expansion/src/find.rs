//! Finding the expansion and its size, without changing what is in it.

use core::cell::Cell;

use crate::region::{FETCH, STASH};
use crate::{Kind, georam, reu};

/// What `find` found: 0 nothing yet looked for, 1 none, 2 an REU, 3 a GeoRAM; and how many units (64 KB banks of an
/// REU, 16 KB blocks of a GeoRAM), 0 meaning 256.
pub(crate) struct Found {
    what: Cell<u8>,
    units: Cell<u8>,
}

// SAFETY: a C64 has one thread, and interrupt handlers don't look for expansions.
unsafe impl Sync for Found {}

pub(crate) static FOUND: Found = Found { what: Cell::new(0), units: Cell::new(0) };

/// The banks or blocks whose first bytes the size test writes: the last one of each size it can tell.
const PROBES: [u8; 9] = [0, 1, 3, 7, 15, 31, 63, 127, 255];

pub(crate) fn forget() {
    FOUND.what.set(0);
}

pub(crate) fn find() -> Option<(Kind, u16)> {
    if FOUND.what.get() == 0 {
        let (what, units) = if let Some(n) = look(Kind::Reu) {
            (2, n)
        } else if let Some(n) = look(Kind::GeoRam) {
            (3, n)
        } else {
            (1, 0)
        };
        FOUND.what.set(what);
        FOUND.units.set(units as u8);
    }
    let units = match FOUND.units.get() {
        0 => 256,
        n => n as u16,
    };
    match FOUND.what.get() {
        2 => Some((Kind::Reu, units)),
        3 => Some((Kind::GeoRam, units)),
        _ => None,
    }
}

/// Whether one of this kind is there, and how many units it has.
fn look(kind: Kind) -> Option<u16> {
    if !there(kind) {
        return None;
    }
    let unit = |p: u8| -> u32 {
        match kind {
            Kind::Reu => (p as u32) << 16,
            Kind::GeoRam => (p as u32) << 14,
        }
    };
    let get = |at: u32| -> [u8; 2] {
        let mut b = [0u8; 2];
        move_bytes(kind, at, b.as_mut_ptr() as u16, false);
        b
    };
    let put = |at: u32, b: [u8; 2]| move_bytes(kind, at, b.as_ptr() as u16, true);
    // Kept, to be put back at the end.
    let mut saved = [[0u8; 2]; PROBES.len()];
    for (i, &p) in PROBES.iter().enumerate() {
        saved[i] = get(unit(p));
    }
    // The highest first: where a smaller expansion wraps round, the lower one writes last and wins.
    for &p in PROBES.iter().rev() {
        put(unit(p), [p, !p]);
    }
    let mut units = 0u16;
    for &p in PROBES.iter() {
        if get(unit(p)) != [p, !p] {
            break;
        }
        units = p as u16 + 1;
    }
    for (i, &p) in PROBES.iter().enumerate().rev() {
        put(unit(p), saved[i]);
    }
    // A GeoRAM must have at least 512 KB (32 blocks), an REU 128 KB (2 banks): anything less is something else.
    let least = if kind == Kind::Reu { 2 } else { 32 };
    if units >= least { Some(units) } else { None }
}

/// Two bytes between the expansion and Rust data.
fn move_bytes(kind: Kind, at: u32, c64: u16, to_expansion: bool) {
    match kind {
        Kind::Reu => {
            reu::moved(at, c64, 2, if to_expansion { STASH } else { FETCH });
        }
        Kind::GeoRam => {
            georam::transfer(at, c64, 2, if to_expansion { STASH } else { FETCH });
        }
    }
}

/// Whether the registers or the window behave like memory.
fn there(kind: Kind) -> bool {
    match kind {
        // `$DF02`-`$DF05` keep what is written into them; without an REU the reads give whatever the VIC fetched last.
        Kind::Reu => {
            let regs = [reu::C64_LOW, reu::C64_HIGH, reu::REU_LOW, reu::REU_HIGH];
            [0x55u8, 0xAA].iter().all(|&first| {
                let mut v = first;
                for r in regs {
                    r.write(v);
                    v = v.rotate_left(1) ^ 0x0F;
                }
                let mut v = first;
                regs.iter().all(|r| {
                    let ok = r.read() == v;
                    v = v.rotate_left(1) ^ 0x0F;
                    ok
                })
            })
        }
        // Two pages of block 0 keep two patterns each, and give them back after the other page was chosen.
        Kind::GeoRam => c64_mem::without_irqs(|| {
            let window = georam::WINDOW as *mut u8;
            // SAFETY: the window: memory of a GeoRAM, or nothing at all.
            let (read, write) = (|| unsafe { core::ptr::read_volatile(window) }, |v| unsafe { core::ptr::write_volatile(window, v) });
            georam::BLOCK.write(0);
            georam::PAGE.write(0);
            let first = read();
            georam::PAGE.write(1);
            let second = read();
            let mut ok = true;
            for (a, b) in [(0xA5u8, 0x5Au8), (0x3C, 0xC3)] {
                georam::PAGE.write(0);
                write(a);
                georam::PAGE.write(1);
                write(b);
                georam::PAGE.write(0);
                ok &= read() == a;
                georam::PAGE.write(1);
                ok &= read() == b;
            }
            georam::PAGE.write(0);
            write(first);
            georam::PAGE.write(1);
            write(second);
            ok
        }),
    }
}
