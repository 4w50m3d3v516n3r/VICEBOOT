//! More memory for the C64: an REU or a GeoRAM, found, shared by name, and switched in.
//!
//! **New to the C64?** 64 KB is all a C64 has, and your program, its data and the screen share them. An
//! **expansion** plugs into the port at the back and adds much more: an **REU** (RAM Expansion Unit, Commodore's 1700,
//! 1764 and 1750 had 128, 256 and 512 KB; clones and the Ultimate cartridges up to 16 MB) or a **GeoRAM** (512 KB, clones
//! up to 4 MB). The processor can't see that memory directly: bytes are brought in and out, and that is what this crate
//! does, with one API for both.
//!
//! ```ignore
#![doc = include_str!("../examples/screens.rs")]
//! ```
//!
//! # Where to find what
//!
//! | You want to | Look at |
//! |---|---|
//! | know whether there is an expansion, and how big | [`find`], [`Expansion`] |
//! | get a part of it for your program, by name | [`Expansion::claim`], [`Region`] |
//! | copy memory in and out | [`Region::stash`], [`Region::fetch`], [`Region::swap`] |
//! | put Rust data there and get it back | [`Region::write`], [`Region::read`] |
//! | keep many values of one type there, by number: rows of a list, a table | [`Records`] |
//! | a RAM disk: files with names, load and save, copied to and from disk drives | [`RamDisk`], [`ramdisk`] |
//! | switch parts of the expansion into a window of the C64's memory | [`Banks`] |
//! | use a GeoRAM's page directly | [`Region::window`] |
//! | program the chips yourself | [`reu`], [`georam`] |
//!
//! # How it works
//!
//! **An REU copies by itself.** Its chip takes the bus from the processor and moves one byte in every cycle: a whole text
//! screen of 1,000 bytes comes back in about 2,000 cycles with the start, a tenth of a picture. The processor just
//! waits. That is what makes an REU so good for a user interface: what a window covers is saved and put back in a
//! blink.
//!
//! **A GeoRAM shows one page.** 256 bytes of its memory appear at `$DE00`–`$DEFF`; two registers choose which. To copy, the
//! processor reads and writes, about 16 cycles a byte: much slower than an REU, thousands of times faster than a disk.
//! And the window is real bank switching: what is there can be used directly ([`Region::window`]).
//!
//! **The memory is shared by name.** Your program, the UI's saved screens and a RAM disk may all want some. The first
//! page of the expansion holds a small catalogue: [`Expansion::claim`]`("levels", 64 * 1024)` gives a part that nobody
//! else gets, and the same part again to whoever asks with that name, also after a reset. That is how a RAM disk
//! survives from one program to the next: as long as the power stays on.
//!
//! # Good to know
//!
//! - **Finding it doesn't destroy anything.** [`find`] writes a few test bytes, and puts back what was there.
//! - **Interrupts wait** while bytes move: with an REU about one cycle a byte, so keep single moves below a few KB in
//!   a program with raster interrupts. Nothing here may be called from an interrupt handler. All the numbers:
//!   [how long it takes](Region#how-long-it-takes).
//! - **One at a time.** An REU and a GeoRAM can't share the port; if there is an REU, a GeoRAM isn't looked for.
//! - **VICE** has both: `-reu -reusize 512` or `-georam -georamsize 512` (in the menu: Settings → Cartridge → RAM
//!   Expansion Module, GEO-RAM). `-reuimage <file>` keeps the contents in a file.
#![no_std]
#![warn(missing_docs)]

mod banks;
mod catalog;
mod find;
pub mod georam;
mod records;
pub mod ramdisk;
mod region;
pub mod reu;

pub use banks::Banks;
pub use ramdisk::RamDisk;
pub use records::Records;
pub use region::Region;

use core::fmt;

/// Which kind of expansion.
///
/// ```ignore
/// match expansion::find().map(|e| e.kind()) {
///     Some(expansion::Kind::Reu) => println!("an REU: fast copies"),
///     Some(expansion::Kind::GeoRam) => println!("a GeoRAM: a window at $DE00"),
///     None => println!("no expansion"),
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A RAM Expansion Unit: Commodore 1700, 1764, 1750, and clones up to 16 MB. Copies by DMA.
    Reu,
    /// A GeoRAM or a clone (NeoRAM, ...): 512 KB to 4 MB, one page at a time at `$DE00`.
    GeoRam,
}

/// An expansion that is plugged in: what [`find`] gives.
///
/// ```ignore
/// if let Some(found) = expansion::find() {
///     println!("{} KB", found.size() / 1024);
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Expansion {
    kind: Kind,
    size: u32,
}

/// Looks for an REU, then for a GeoRAM, and finds out how much memory it has. `None` without one.
///
/// ```ignore
/// match expansion::find() {
///     Some(found) => println!("{:?} with {} KB", found.kind(), found.size() / 1024),
///     None => println!("no expansion: the program works without"),
/// }
/// ```
///
/// What was in the expansion stays: the test writes two bytes at a few places and puts back what was there. It takes a
/// few thousand cycles the first time; after that the answer is kept.
///
/// For experts: an REU is there when `$DF02`–`$DF05` keep what is written into them; a GeoRAM when two pages of its
/// window keep two patterns. The size: two bytes into the first bytes of the banks (64 KB) or blocks (16 KB) 255, 127,
/// ..., 3, 1, 0, in that order, then read back from 0 up; the first that doesn't come back is the end. Smaller
/// expansions repeat their memory higher up, or have none there, and both show.
pub fn find() -> Option<Expansion> {
    find::find().map(|(kind, units)| Expansion {
        kind,
        size: match kind {
            Kind::Reu => units as u32 * 0x1_0000,
            Kind::GeoRam => units as u32 * 0x4000,
        },
    })
}

/// Forgets what [`find`] found, so that the next call looks again. For the tests: an expansion can't come or go
/// while the C64 runs.
#[doc(hidden)]
pub fn forget() {
    find::forget();
}

impl Expansion {
    /// An REU or a GeoRAM.
    ///
    /// ```ignore
    /// let fast = expansion::find().is_some_and(|e| e.kind() == expansion::Kind::Reu);
    /// ```
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// How many bytes of memory it has: 131,072 for a 1700, 524,288 for a 1750 or a GeoRAM, up to 16,777,216.
    ///
    /// ```ignore
    /// if let Some(e) = expansion::find() {
    ///     println!("{} KB", e.size() / 1024);
    /// }
    /// ```
    pub fn size(&self) -> u32 {
        self.size
    }

    /// A part of `len` bytes for your program, found by its name (1 to 8 characters): the same part again for whoever
    /// asks with the same name and length, also another program after a reset. `len` is rounded up to whole pages of
    /// 256 bytes.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let levels = found.claim("levels", 32 * 1024)?;
    /// # Ok::<(), expansion::Error>(())
    /// ```
    ///
    /// Errors: [`Error::Full`] if no free piece is that long, [`Error::TooMany`] with 15 claims already,
    /// [`Error::OtherLength`] if the name was claimed with another length (take [`claimed`](Expansion::claimed) to get
    /// it as it is), [`Error::Name`] for an empty, too long or unprintable name.
    ///
    /// The first claim in an expansion without our catalogue writes a new one into its first page: whatever was
    /// there before (from another program) is not looked at any more.
    pub fn claim(&mut self, name: &str, len: u32) -> Result<Region, Error> {
        catalog::claim(&self.all(), name, len)
    }

    /// The part claimed with this name, however long it is; `None` if there is none.
    ///
    /// ```ignore
    /// let found = expansion::find().expect("an expansion");
    /// if let Some(r) = found.claimed("levels") {
    ///     println!("still there from before: {} bytes", r.len());
    /// }
    /// ```
    pub fn claimed(&self, name: &str) -> Option<Region> {
        catalog::claimed(&self.all(), name)
    }

    /// Gives a claimed part back: from now on another claim may get its memory. `false` if there was no claim of that
    /// name. The bytes in it stay until somebody else writes there.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// found.release("levels");
    /// ```
    pub fn release(&mut self, name: &str) -> bool {
        catalog::release(&self.all(), name)
    }

    /// The largest part that a [`claim`](Expansion::claim) could still get, in bytes.
    ///
    /// ```ignore
    /// let mut found = expansion::find().expect("an expansion");
    /// let all = found.free();
    /// let disk = found.claim("disk", all)?;
    /// # Ok::<(), expansion::Error>(())
    /// ```
    pub fn free(&self) -> u32 {
        catalog::largest_free(&self.all())
    }

    /// Claim number `n` (0 to 14) of the catalogue: its name and its part, or `None` for a free entry. For a program
    /// that shows what is in the expansion.
    ///
    /// ```ignore
    /// let found = expansion::find().expect("an expansion");
    /// for n in 0..15 {
    ///     if let Some((name, part)) = found.claim_number(n) {
    ///         println!("{:8} {:7} bytes", core::str::from_utf8(&name).unwrap_or("?"), part.len());
    ///     }
    /// }
    /// ```
    pub fn claim_number(&self, n: u8) -> Option<([u8; 8], Region)> {
        if n >= catalog::ENTRIES { None } else { catalog::entry(&self.all(), n) }
    }

    fn all(&self) -> Region {
        catalog::all(self.kind, self.size)
    }
}

/// What went wrong when claiming memory.
///
/// ```ignore
/// let mut found = expansion::find().expect("an expansion");
/// match found.claim("levels", 32 * 1024) {
///     Ok(levels) => println!("{} bytes for the levels", levels.len()),
///     Err(expansion::Error::Full) => println!("not that much"),
///     Err(expansion::Error::TooMany) => println!("too many claims: release one"),
///     Err(expansion::Error::OtherLength { len }) => println!("claimed before with {len} bytes"),
///     Err(expansion::Error::Name) => println!("a name of 1 to 8 characters"),
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// No free piece of the expansion is that long: [`Expansion::free`] says how much is.
    Full,
    /// 15 parts are claimed already: [`Expansion::release`] one.
    TooMany,
    /// The name was claimed before with another length, `len` bytes: take [`Expansion::claimed`], or release it first.
    OtherLength {
        /// The length it has.
        len: u32,
    },
    /// A name must have 1 to 8 printable ASCII characters, without spaces.
    Name,
}

impl fmt::Display for Error {
    /// The message, in words.
    ///
    /// ```ignore
    /// println!("{}", expansion::Error::Full);
    /// ```
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Full => f.write_str("the expansion has no free part that long"),
            Error::TooMany => f.write_str("the expansion has 15 claims already: release one"),
            Error::OtherLength { len } => write!(f, "that name is claimed with another length, {len} bytes"),
            Error::Name => f.write_str("a name needs 1 to 8 printable characters, without spaces"),
        }
    }
}
