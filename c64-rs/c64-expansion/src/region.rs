//! A part of the expansion's memory, and everything that moves bytes in and out of it.

use crate::{Kind, georam, reu};

/// A part of the expansion's memory: from [`Expansion::claim`](crate::Expansion::claim), or a part of another region
/// ([`part`](Region::part)).
///
/// Places in it count from 0 (`at`), up to [`len`](Region::len). Each method moves bytes between it and the C64:
///
/// | from the C64's | into the expansion | out of it | exchanged | compared |
/// |---|---|---|---|---|
/// | memory, by address (also under the ROMs and the chips) | [`stash`](Region::stash) | [`fetch`](Region::fetch) | [`swap`](Region::swap) | [`verify`](Region::verify) |
/// | Rust data | [`write`](Region::write) | [`read`](Region::read) | | |
/// | chips and colour RAM | [`stash_io`](Region::stash_io) | [`fetch_io`](Region::fetch_io) | | |
///
/// ```ignore
/// let mut found = expansion::find().expect("an REU or a GeoRAM");
/// let screens = found.claim("screens", 8 * 1024)?;
/// screens.stash(0, 0x0400, 1000);  // the text screen into the expansion
/// screen::clear();
/// screens.fetch(0, 0x0400, 1000);  // and back
/// # Ok::<(), expansion::Error>(())
/// ```
///
/// A region is only a description (where and how long): copying it is free, and two copies mean the same memory.
/// Moving bytes is not for interrupt handlers, and interrupts wait while it happens.
///
/// # How long it takes
///
/// Measured in the test programs `expansion_reu` and `expansion_georam`, with the screen off (the VIC takes some cycles
/// otherwise), for 4 KB at a time:
///
/// | | to start | stash, fetch | under the chips | swap | verify | fill |
/// |---|---|---|---|---|---|---|
/// | REU | 720 cycles | 1.1 a byte | 1.1 | 2.2 | 1.1 | 1.3 |
/// | GeoRAM | 1,460 cycles | 15.8 a byte | 26 | 29 | 16.8 | 11.2 |
///
/// So a text screen of 1,000 bytes comes back from an REU in about 2,000 cycles, a tenth of a picture; from a GeoRAM in
/// about 17,000, most of a picture. The start is mostly Rust: checking the range and computing the place.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub(crate) kind: Kind,
    pub(crate) start: u32,
    pub(crate) len: u32,
}

impl Region {
    /// How many bytes it has: always a multiple of 256.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let r = found.claim("notes", 1000)?;
    /// assert_eq!(r.len(), 1024); // rounded up to whole pages
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn len(&self) -> u32 {
        self.len
    }

    /// Never: a region has at least one page. (Clippy wants it beside [`len`](Region::len).)
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// assert!(!found.claim("notes", 1)?.is_empty());
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Where it begins in the expansion, in bytes from its first one. For experts who program the
    /// [`reu`](crate::reu) or [`georam`](crate::georam) registers themselves.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let r = found.claim("table", 256)?;
    /// let bank = (r.start() >> 16) as u8;
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn start(&self) -> u32 {
        self.start
    }

    /// A part of this region: `len` bytes from `at`, both rounded to pages (`at` down, the end up). For dividing one
    /// claim between several uses.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let all = found.claim("game", 64 * 1024)?;
    /// let levels = all.part(0, 48 * 1024);
    /// let music = all.part(48 * 1024, 16 * 1024);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics if the part doesn't lie inside the region.
    pub fn part(&self, at: u32, len: u32) -> Region {
        let first = at & !0xFF;
        let end = at.checked_add(len).map(|e| e.div_ceil(256) * 256);
        let Some(end) = end.filter(|&e| e <= self.len && e > first) else {
            panic!("expansion::Region::part: that part doesn't lie inside the region")
        };
        Region { kind: self.kind, start: self.start + first, len: end - first }
    }

    /// Copies `len` bytes of the C64's memory from `address` into the region at `at`. What it reads is always the RAM,
    /// also under BASIC, the KERNAL and the chips (`$A000`, `$D000`, `$E000`), where `c64-ui` keeps its desk's picture.
    /// Commodore's BASIC 7 called this STASH.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let keep = found.claim("screen", 1000)?;
    /// keep.stash(0, 0x0400, 1000);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// **How long:** an REU copies one byte per cycle, plus about 720 cycles to start; a GeoRAM about 16 cycles a byte (26
    /// under the chips) plus 1,460 (see [how long it takes](Region#how-long-it-takes)).
    ///
    /// Panics if `at + len` lies beyond the region, or `address + len` beyond `$FFFF`.
    pub fn stash(&self, at: u32, address: u16, len: u16) {
        self.go(at, address, len, STASH);
    }

    /// Copies `len` bytes from the region at `at` into the C64's memory at `address`. It always writes into the RAM,
    /// also under BASIC, the KERNAL and the chips (FETCH in BASIC 7).
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let keep = found.claim("screen", 1000)?;
    /// keep.stash(0, 0x0400, 1000);
    /// screen::clear();
    /// keep.fetch(0, 0x0400, 1000);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// As fast as [`stash`](Region::stash). Panics where `stash` does, and if `address` lies in the program itself, its
    /// stack or the first 512 bytes of memory (as [`mem::ram_copy_in`](c64_mem::ram_copy_in)).
    pub fn fetch(&self, at: u32, address: u16, len: u16) {
        c64_mem::check_target(address, len);
        self.go(at, address, len, FETCH);
    }

    /// Exchanges `len` bytes of the region at `at` with the C64's memory at `address` (also RAM under the ROMs and the
    /// chips): what was in the C64 is now in the region, and the other way round. For two screens that take turns.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let other = found.claim("other", 1000)?;
    /// other.swap(0, 0x0400, 1000); // the other screen in, this one out
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// An REU needs 2.2 cycles a byte, a GeoRAM 29. Panics as [`fetch`](Region::fetch).
    pub fn swap(&self, at: u32, address: u16, len: u16) {
        c64_mem::check_target(address, len);
        self.go(at, address, len, SWAP);
    }

    /// Whether `len` bytes of the region at `at` are the same as the C64's memory (RAM) at `address`.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let keep = found.claim("screen", 1000)?;
    /// keep.stash(0, 0x0400, 1000);
    /// assert!(keep.verify(0, 0x0400, 1000));
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// An REU compares about one byte a cycle, a GeoRAM one in 17 cycles; both stop at the first difference. Panics as
    /// [`stash`](Region::stash).
    pub fn verify(&self, at: u32, address: u16, len: u16) -> bool {
        self.go(at, address, len, VERIFY)
    }

    /// Copies Rust data into the region at `at`.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let names = found.claim("names", 4096)?;
    /// names.write(0, b"Commodore");
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// As fast as [`stash`](Region::stash). Panics if the data doesn't fit into the region from `at` on.
    pub fn write(&self, at: u32, data: &[u8]) {
        self.go(at, data.as_ptr() as u16, data.len() as u16, STASH);
    }

    /// Copies bytes from the region at `at` into Rust data: as many as `into` holds.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let names = found.claim("names", 4096)?;
    /// names.write(0, b"Commodore");
    /// let mut back = [0u8; 9];
    /// names.read(0, &mut back);
    /// assert!(&back == b"Commodore");
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn read(&self, at: u32, into: &mut [u8]) {
        self.go(at, into.as_mut_ptr() as u16, into.len() as u16, FETCH);
    }

    /// Copies `len` bytes from `address` as the processor sees it now, chips and colour RAM included, into the region.
    /// For the colour RAM at `$D800`, which [`stash`](Region::stash) can't reach (it reads the RAM below).
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let keep = found.claim("screen", 2048)?;
    /// keep.stash(0, 0x0400, 1000);
    /// keep.stash_io(1024, 0xD800, 1000); // the colours: only the low 4 bits of each byte mean something
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics as [`stash`](Region::stash).
    pub fn stash_io(&self, at: u32, address: u16, len: u16) {
        self.go(at, address, len, STASH | SEEN);
    }

    /// Copies `len` bytes from the region into `address` as the processor sees it now: into the colour RAM, or into
    /// the chips' registers.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let keep = found.claim("screen", 2048)?;
    /// keep.fetch(0, 0x0400, 1000);
    /// keep.fetch_io(1024, 0xD800, 1000);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics as [`fetch`](Region::fetch).
    pub fn fetch_io(&self, at: u32, address: u16, len: u16) {
        c64_mem::check_target(address, len);
        self.go(at, address, len, FETCH | SEEN);
    }

    /// Fills `len` bytes of the region from `at` with `value`. An REU needs 1.3 cycles a byte, a GeoRAM 11.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let r = found.claim("empty", 64 * 1024)?;
    /// r.fill(0, r.len(), 0);
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Panics if `at + len` lies beyond the region.
    pub fn fill(&self, at: u32, len: u32, value: u8) {
        let start = self.place(at, len);
        match self.kind {
            Kind::GeoRam => georam::fill(start, len, value),
            Kind::Reu => {
                let (mut at, mut len) = (start, len);
                while len > 0 {
                    // Its counter has 19 bits: it doesn't carry into the bank above 512 KB.
                    let n = len.min(0x8_0000 - (at & 0x7_FFFF)).min(0xFFFF);
                    reu::fill(at, n as u16, value);
                    at += n;
                    len -= n;
                }
            }
        }
    }

    /// The window of a GeoRAM, showing page `page` of this region: 256 bytes to read and write directly, with nothing
    /// copied. `None` on an REU, which has no window.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let mut r = found.claim("pages", 4096)?;
    /// if let Some(page) = r.window(3) {
    ///     page[0] = 42; // lands in the GeoRAM
    /// }
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// The window stays on this page until something else of this crate uses the GeoRAM. Panics if `page` is not
    /// below the region's number of pages (its length / 256).
    pub fn window(&mut self, page: u16) -> Option<&mut [u8; 256]> {
        let at = self.place(page as u32 * 256, 256);
        if self.kind != Kind::GeoRam {
            return None;
        }
        georam::select(at);
        // SAFETY: the window is 256 bytes of I/O memory that behave like RAM while a GeoRAM is there; the borrow of
        // `self` keeps this region from moving it meanwhile.
        Some(unsafe { &mut *(georam::WINDOW as *mut [u8; 256]) })
    }

    /// The place in the expansion, after checking the range.
    fn place(&self, at: u32, len: u32) -> u32 {
        if !at.checked_add(len).is_some_and(|end| end <= self.len) {
            beyond();
        }
        self.start + at
    }

    // Not inlined: one copy for all methods. Lean on purpose: a first version with a `u32` loop for both kinds in here
    // spent 1,400 cycles before an REU started (docs/c64-notes.md).
    #[inline(never)]
    pub(crate) fn go(&self, at: u32, address: u16, len: u16, op: u8) -> bool {
        let inside = at.checked_add(len as u32).is_some_and(|end| end <= self.len);
        if !inside {
            beyond();
        }
        // address + len <= $10000, in 16 bits.
        if address != 0 && len > 0u16.wrapping_sub(address) {
            past_ffff();
        }
        if len == 0 {
            return true;
        }
        // Calls at the end, with nothing to keep: the compiler saves no registers here.
        if self.kind == Kind::Reu { reu::moved(self.start + at, address, len, op) } else { georam::transfer(self.start + at, address, len, op) }
    }
}

#[cold]
#[inline(never)]
fn beyond() -> ! {
    panic!("expansion::Region: that lies beyond the region's end")
}

#[cold]
#[inline(never)]
fn past_ffff() -> ! {
    panic!("expansion::Region: that runs past the last address, $FFFF")
}

/// What to do (the REU's own numbers, bits 1-0), and bit 7: the C64's memory as the processor sees it now, not the RAM.
pub(crate) const STASH: u8 = 0;
pub(crate) const FETCH: u8 = 1;
pub(crate) const SWAP: u8 = 2;
pub(crate) const VERIFY: u8 = 3;
pub(crate) const SEEN: u8 = 0x80;
