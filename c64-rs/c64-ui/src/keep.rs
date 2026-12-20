//! What boxes cover, and whole screens, kept in an expansion (ADR 0081, U1): [`Desk::use_expansion`](crate::Desk::use_expansion),
//! [`Terminal::use_expansion`](crate::Terminal::use_expansion).
//!
//! Both looks keep what a box covers at an offset of 16 bits: in RAM the address under the I/O chips, here the offset
//! in the UI's part of the expansion. So their arithmetic stays the same, and only the copying differs. That goes
//! through a function pointer which only `use_expansion` sets: a program that never calls it links none of this.

use core::cell::Cell;

use c64_expansion::{Error, Expansion, Region};

use crate::line::Shared;

/// The name of the UI's part of the expansion.
const NAME: &str = "c64-ui";
/// Where the layers end: 52 KB from offset 0 on. A box keeps at most 9,000 bytes, so an offset below this plus a
/// box's size never overflows 16 bits.
pub(crate) const LAYERS: u16 = 0xD000;
/// A whole screen: 8,000 dots and 1,000 colours on the desk and in 80 columns, 1,000 + 1,000 in 40. 36 pages.
const PANEL: u32 = 9216;
/// At most this many panels.
pub(crate) const MOST_PANELS: u8 = 16;

/// For a [`Mover`]: back from the expansion, instead of into it.
pub(crate) const BACK: u8 = 1;
/// For a [`Mover`]: the memory as the processor sees it, with the colour RAM (`stash_io`, `fetch_io`); else the RAM.
pub(crate) const SEEN: u8 = 2;

/// Copies `len` bytes at `address` to the UI's part of the expansion at `at`, or back ([`BACK`], [`SEEN`]).
pub(crate) type Mover = fn(at: u32, address: u16, len: u16, how: u8);

static REGION: Shared<Cell<Option<Region>>> = Shared(Cell::new(None));
static MOVER: Shared<Cell<Option<Mover>>> = Shared(Cell::new(None));
static PANELS: Shared<Cell<u8>> = Shared(Cell::new(0));
/// Bit `n`: panel `n` was kept.
static KEPT: Shared<Cell<u16>> = Shared(Cell::new(0));

/// The copying, once the program has given the UI an expansion.
#[inline(always)]
pub(crate) fn mover() -> Option<Mover> {
    MOVER.get()
}

#[inline(never)]
fn move_bytes(at: u32, address: u16, len: u16, how: u8) {
    let Some(region) = REGION.get() else { return };
    match how {
        0 => region.stash(at, address, len),
        BACK => region.fetch(at, address, len),
        SEEN => region.stash_io(at, address, len),
        _ => region.fetch_io(at, address, len),
    }
}

/// The UI's part of the expansion: the layers and `panels` whole screens. A claim of the same name with another
/// length, from another program, is given back first: what the UI keeps there is never needed after a reset.
pub(crate) fn claim(expansion: &mut Expansion, panels: u8) -> Result<(), Error> {
    let panels = panels.min(MOST_PANELS);
    let len = LAYERS as u32 + panels as u32 * PANEL;
    let region = match expansion.claim(NAME, len) {
        Err(Error::OtherLength { .. }) => {
            expansion.release(NAME);
            expansion.claim(NAME, len)?
        }
        other => other?,
    };
    REGION.set(Some(region));
    PANELS.set(panels);
    KEPT.set(0);
    MOVER.set(Some(move_bytes));
    Ok(())
}

/// The whole screen into panel `n`, or back from it (`back`): two parts, each an address, a length and [`SEEN`] or 0.
/// `false` if there is no such panel, or (`back`) it wasn't kept.
#[inline(never)]
pub(crate) fn panel(n: u8, parts: [(u16, u16, u8); 2], back: bool) -> bool {
    let bit = 1u16 << (n & 15);
    if n >= PANELS.get() || (back && KEPT.get() & bit == 0) {
        return false;
    }
    let Some(go) = mover() else { return false };
    let mut at = LAYERS as u32 + n as u32 * PANEL;
    for (address, len, how) in parts {
        go(at, address, len, how | if back { BACK } else { 0 });
        at += len as u32;
    }
    KEPT.set(KEPT.get() | bit);
    true
}
