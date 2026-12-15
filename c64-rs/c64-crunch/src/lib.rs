//! Packed data: made smaller on the PC, unpacked by the C64 when it is needed.
//!
//! With the crate `c64` you have it as `c64::crunch`.
//!
//! A picture, a level, a long text: data takes room on the disk, time to load, and memory while it waits. Packed, it often
//! needs half of that. `cargo c64 pack` packs a file on the PC; your program carries the packed bytes and unpacks them
//! into memory when it needs them.
//!
//! # Packing and unpacking
//!
//! On the PC, in your project's folder:
//!
//! ```text
//! cargo c64 pack level1.dat
//! level1.dat.packed: 1,422 instead of 4,000 bytes (35%)
//! ```
//!
//! In the program:
//!
//! ```ignore
//! # static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
//! # use c64::crunch::Packed;
//! // In your program: static LEVEL: Packed = Packed::new(include_bytes!("level1.dat.packed"));
//! static LEVEL: Packed = Packed::new(&FILE);
//! let mut level = [0u8; 23];
//! LEVEL.unpack(&mut level);
//! ```
//!
//! `include_bytes!` puts the file into the program when it is compiled, and [`Packed::new`] lets the compiler check it.
//!
//! # Good to know
//!
//! - Unpacking takes 18 to 100 cycles for each byte, measured: long repeats are fastest, text with its many short
//!   repeats the slowest. A Koala picture of 10 KB comes out in a quarter of a second to a second.
//! - Packing takes the PC a while for large files: it tries every way to say the data, and keeps the shortest.
//!   `cargo c64 pack --quick` takes a second, and gives a little more.
//! - Some data can't be packed: what is already packed, or noise. It then grows by a few bytes.
//! - Interrupts go on while the C64 unpacks.
//!
//! # For experts
//!
//! The format is ZX0 (version 2, forward) by Einar Saukas, <https://github.com/einar-saukas/ZX0>: a row of blocks of
//! bytes as they are and copies of bytes that came before, from up to 32,640 bytes back. `cargo c64 pack` writes its
//! unpacked length in front, in 2 bytes, low byte first; other ZX0 packers give the same data without them. The C64
//! unpacks with 6502 code of this crate (`asm/unpack.s`), written from the description of the format. It checks nothing;
//! that was done before, by the compiler for [`Packed::new`] and by more 6502 code for [`Packed::check`] (`asm/check.s`):
//! that the data doesn't end too early, that every copy reads only bytes already unpacked, and that the data unpacks to
//! its length exactly. So damaged data can't write beyond the memory you give it.

#![no_std]
#![warn(missing_docs)]

unsafe extern "C" {
    fn c64_crunch_unpack(packed: *const u8, to: *mut u8);
    fn c64_crunch_check(packed: *const u8, end: *const u8, size_low: u8, size_high: u8) -> u8;
}

/// Packed data, checked: made by `cargo c64 pack`.
///
/// ```ignore
/// # static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
/// # use c64::crunch::Packed;
/// // In your program: static GREETING: Packed = Packed::new(include_bytes!("greeting.txt.packed"));
/// static GREETING: Packed = Packed::new(&FILE);
/// let mut text = [0u8; 100];
/// let text = GREETING.unpack(&mut text);
/// println!("{} bytes", text.len());
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Packed<'a> {
    file: &'a [u8],
}

/// Reads the bits and bytes of packed data, as the 6502 code does, to check it.
struct Reader<'a> {
    file: &'a [u8],
    at: usize,
    bits: u8,
    mask: u8,
    /// The next bit is the lowest bit of the last byte.
    backtrack: bool,
}

const SHORT: &str = "Packed: the data ends too early. Is it a file of cargo c64 pack, and all of it?";

impl Reader<'_> {
    const fn byte(&mut self) -> Result<u8, &'static str> {
        if self.at >= self.file.len() {
            return Err(SHORT);
        }
        self.at += 1;
        Ok(self.file[self.at - 1])
    }

    const fn bit(&mut self) -> Result<bool, &'static str> {
        if self.backtrack {
            self.backtrack = false;
            return Ok(self.file[self.at - 1] & 1 != 0);
        }
        self.mask >>= 1;
        if self.mask == 0 {
            self.mask = 0x80;
            self.bits = match self.byte() {
                Ok(b) => b,
                Err(e) => return Err(e),
            };
        }
        Ok(self.bits & self.mask != 0)
    }

    /// An interlaced Elias gamma code: 1, and while the next bit is 0, one more bit (inverted if `invert`). At most 16
    /// bits, as the 6502 code reads them.
    const fn gamma(&mut self, invert: bool) -> Result<usize, &'static str> {
        let mut value = 1usize;
        loop {
            match self.bit() {
                Ok(true) => return Ok(value),
                Ok(false) => {}
                Err(e) => return Err(e),
            }
            // `usize` has 16 bits on the C64: one more would be lost.
            if value > 0x7FFF {
                return Err(DAMAGED);
            }
            let bit = match self.bit() {
                Ok(b) => b,
                Err(e) => return Err(e),
            };
            value = value << 1 | (bit != invert) as usize;
        }
    }
}

const DAMAGED: &str = "Packed: the data is damaged. Make it again with cargo c64 pack";
const MORE: &str = "Packed: the data unpacks to more than it says. Make it again with cargo c64 pack";
const OTHER: &str = "Packed: the data unpacks to another length than it says. Make it again with cargo c64 pack";
const BEHIND: &str = "Packed: there is more behind the end of the data. Is it a file of cargo c64 pack?";
const NOTHING: &str = "Packed: this data unpacks to nothing. Is it a file of cargo c64 pack?";

/// `?` for `const fn`.
macro_rules! tri {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) => return Err(e),
        }
    };
}

impl<'a> Packed<'a> {
    /// Packed data from the bytes of a file that `cargo c64 pack` made. In a `static` or a `const` the compiler checks
    /// it, and says what is wrong.
    ///
    /// ```text
    /// static LEVEL: Packed = Packed::new(include_bytes!("level1.dat.packed"));
    /// ```
    ///
    /// ```ignore
    /// # use c64::crunch::Packed;
    /// // "HELLO HELLO HELLO, C64!", packed: 20 bytes instead of 23.
    /// static HELLO: Packed = Packed::new(&[0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80]);
    /// assert!(HELLO.unpacked_len() == 23);
    /// ```
    pub const fn new(file: &'a [u8]) -> Packed<'a> {
        match walk(file) {
            Ok(()) => Packed { file },
            Err(why) => panic!("{}", why),
        }
    }

    /// Checks packed data that the program has only when it runs, from a disk for example: `Err` with the reason if it
    /// isn't right. It reads all of it, a little faster than unpacking it. (For a file in the program, use
    /// [`new`](Self::new): there the compiler checks it, and the program has nothing to do.)
    ///
    /// ```ignore
    /// # use c64::crunch::Packed;
    /// let file = [0x17, 0x00, 0x68, 0x48]; // too short
    /// match Packed::check(&file) {
    ///     Ok(packed) => println!("{} bytes", packed.unpacked_len()),
    ///     Err(why) => println!("{why}"),
    /// }
    /// ```
    pub fn check(file: &'a [u8]) -> Result<Packed<'a>, &'static str> {
        let size = match header(file) {
            Ok(size) => size,
            Err(e) => return Err(e),
        };
        let packed = file[2..].as_ptr_range();
        // SAFETY: it only reads, from `packed.start` up to `packed.end`.
        match unsafe { c64_crunch_check(packed.start, packed.end, size as u8, (size >> 8) as u8) } {
            0 => Ok(Packed { file }),
            1 => Err(SHORT),
            3 => Err(MORE),
            4 => Err(OTHER),
            5 => Err(BEHIND),
            _ => Err(DAMAGED),
        }
    }

    /// [`check`](Self::check) in Rust, as the compiler does it for [`new`](Self::new): for tests, which compare the two.
    /// About 70 times slower on the C64.
    #[doc(hidden)]
    pub const fn check_in_rust(file: &'a [u8]) -> Result<Packed<'a>, &'static str> {
        match walk(file) {
            Ok(()) => Ok(Packed { file }),
            Err(e) => Err(e),
        }
    }

    /// How many bytes it unpacks to.
    ///
    /// ```ignore
    /// # static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
    /// # use c64::crunch::Packed;
    /// // A `const`, so that the compiler knows the length.
    /// const TEXT: Packed = Packed::new(&FILE);
    /// let mut buffer = [0u8; TEXT.unpacked_len()];
    /// TEXT.unpack(&mut buffer);
    /// ```
    pub const fn unpacked_len(&self) -> usize {
        self.file[0] as usize | (self.file[1] as usize) << 8
    }

    /// Unpacks into `to`, and gives the part of it that was filled. Stops the program if `to` is too short: it needs
    /// [`unpacked_len`](Self::unpacked_len) bytes.
    ///
    /// ```ignore
    /// # static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
    /// # use c64::crunch::Packed;
    /// static TEXT: Packed = Packed::new(&FILE);
    /// let mut buffer = [0u8; 100];
    /// let text = TEXT.unpack(&mut buffer);
    /// assert!(text == b"HELLO HELLO HELLO, C64!");
    /// ```
    pub fn unpack<'b>(&self, to: &'b mut [u8]) -> &'b mut [u8] {
        let len = self.unpacked_len();
        assert!(to.len() >= len, "Packed::unpack: the data needs more room than it gets. unpacked_len() says how much");
        // SAFETY: `check` made sure that it writes `len` bytes from `to` on, and reads only those and the packed data.
        unsafe { c64_crunch_unpack(self.file.as_ptr().add(2), to.as_mut_ptr()) };
        &mut to[..len]
    }

    /// Unpacks to an address in memory: for the C64's own places, a bitmap at `$E000` for example, or the screen.
    ///
    /// # Safety
    ///
    /// The [`unpacked_len`](Self::unpacked_len) bytes from `to` on must be memory that nothing else needs at the
    /// moment, and RAM: under ROM or I/O the C64 writes into the RAM, but reads the ROM, and copies would be wrong.
    ///
    /// ```ignore
    /// # static FILE: [u8; 20] = [0x17, 0x00, 0x68, 0x48, 0x45, 0x4C, 0xE4, 0x4F, 0x20, 0xF4, 0x93, 0x2C, 0x20, 0x43, 0x36, 0x34, 0x21, 0x55, 0x55, 0x80];
    /// # use c64::crunch::Packed;
    /// static TEXT: Packed = Packed::new(&FILE);
    /// // Into the text screen's first line (as screen codes these are other letters).
    /// unsafe { TEXT.unpack_to(0x0400 as *mut u8) };
    /// ```
    pub unsafe fn unpack_to(&self, to: *mut u8) {
        // SAFETY: as for `unpack`; the caller gives the room.
        unsafe { c64_crunch_unpack(self.file.as_ptr().add(2), to) };
    }
}

/// The unpacked length, if the data is long enough for a header and some data, and it isn't 0.
const fn header(file: &[u8]) -> Result<usize, &'static str> {
    if file.len() < 3 {
        return Err(SHORT);
    }
    match file[0] as usize | (file[1] as usize) << 8 {
        0 => Err(NOTHING),
        size => Ok(size),
    }
}

/// The check of [`Packed::new`], in Rust for the compiler; `check.s` does the same on the C64.
const fn walk(file: &[u8]) -> Result<(), &'static str> {
    let size = match header(file) {
        Ok(size) => size,
        Err(e) => return Err(e),
    };
    let mut r = Reader { file, at: 2, bits: 0, mask: 0, backtrack: false };
    // Nothing is added before it is compared with what is left: `usize` has 16 bits on the C64, and a sum could wrap.
    let mut out = 0usize;
    let mut offset = 1usize;
    // The first block: bytes as they are, without its bit.
    let mut kind = 0;
    loop {
        if kind == 0 {
            // Bytes as they are; then a copy from the last place (0) or a new one (1).
            let length = tri!(r.gamma(false));
            if length > file.len() - r.at {
                return Err(SHORT);
            }
            if length > size - out {
                return Err(MORE);
            }
            r.at += length;
            out += length;
            kind = if tri!(r.bit()) { 2 } else { 1 };
        } else if kind == 1 {
            // A copy from the last place; then bytes (0) or a new place (1).
            let length = tri!(r.gamma(false));
            if offset > out {
                return Err(DAMAGED);
            }
            if length > size - out {
                return Err(MORE);
            }
            out += length;
            kind = if tri!(r.bit()) { 2 } else { 0 };
        } else {
            // A copy from a new place; then bytes (0) or a new place (1).
            let high = tri!(r.gamma(true));
            if high == 256 {
                return if out != size {
                    Err(OTHER)
                } else if r.at != file.len() {
                    Err(BEHIND)
                } else {
                    Ok(())
                };
            }
            if high > 256 {
                return Err(DAMAGED);
            }
            let low = tri!(r.byte());
            offset = high * 128 - (low >> 1) as usize;
            if offset > out {
                return Err(DAMAGED);
            }
            r.backtrack = true;
            // The length is one more.
            let length = tri!(r.gamma(false));
            if length >= size - out {
                return Err(MORE);
            }
            out += length + 1;
            kind = if tri!(r.bit()) { 2 } else { 0 };
        }
    }
}
