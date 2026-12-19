//! Pack pictures, maps and levels when the program is built, unpack them on the C64.
//!
//! A screen often has the same character many times in a row. Run-length encoding (RLE) stores
//! how often and which: 40 spaces become 2 bytes. It is the simplest packing there is, and the
//! fastest to unpack: 11 clock cycles per byte, and about 80 for each run, 30 to check it and 50 to write it
//! (`asm/rle.s` counts them). Data that changes all the time gets bigger with it, up to twice the size.
//!
//! ```ignore
//! // Packed by the compiler: only the packed bytes are in the program.
//! static ROW: &[u8] = rle::pack!(b"########################......##########");
//!
//! let mut row = [0; 40];
//! rle::unpack(ROW, &mut row);
//! ```
//!
//! # Which one?
//!
//! - [`pack!`] packs when the program is built: the program carries only the packed bytes. With
//!   a file it is `rle::pack!(include_bytes!("title.bin"))`.
//! - [`unpack`] writes into a slice of yours, [`unpack_to`] to a fixed address such as the
//!   screen at `$0400` or the colours at `$D800`.
//! - [`unpacked_len`] tells how big the slice must be, and checks the data on the way.
//!
//! RLE is good for screens, maps and levels with long rows of the same byte. For everything else
//! `c64::crunch` packs better (`cargo c64 pack`, ZX0), and it unpacks at 18 to 100 cycles a byte
//! instead of 11.
//!
//! The example `packed_picture` is a complete program: its picture of 720 bytes becomes 125.
//!
//! ```ignore
#![doc = include_str!("../examples/packed_picture.rs")]
//! ```
//!
//! # The format
//!
//! It is that of c64lib's `compressRLE`: pairs of a count (1 to 255) and a byte, and a 0 at the
//! end. 600 dots `.` are three pairs, 255, 255 and 90 of them, and the 0: 7 bytes. Each run
//! longer than 255 bytes is split like that.

unsafe extern "C" {
    fn c64_rle_len(packed: *const u8, limit: u16) -> u16;
    fn c64_rle_unpack(to: *mut u8, packed: *const u8);
}

#[doc(inline)]
pub use crate::__rle_pack as pack;

/// Packs bytes when the program is built, and gives a `&'static [u8; N]` with the packed bytes.
/// Only those are in the program; the C64 does no work until [`unpack`](crate::rle::unpack) or
/// [`unpack_to`](crate::rle::unpack_to).
///
/// It takes a reference to something constant, a `&[u8]` or `&[u8; N]` that the compiler can
/// work out: a `const`, a byte string `b"..."`, or a file with
/// `rle::pack!(include_bytes!("title.bin"))`. [`packed_len`](crate::rle::packed_len) and
/// [`pack_array`](crate::rle::pack_array) do the work; this macro puts the two together.
///
/// ```ignore
/// const EMPTY_LEVEL: [u8; 600] = [b'.'; 600];
/// static LEVEL: &[u8] = rle::pack!(&EMPTY_LEVEL); // 7 bytes
///
/// let mut level = [0; 600];
/// rle::unpack(LEVEL, &mut level);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __rle_pack {
    ($bytes:expr) => {{
        const BYTES: &[u8] = $bytes;
        const PACKED: [u8; $crate::rle::packed_len(BYTES)] = $crate::rle::pack_array(BYTES);
        &PACKED
    }};
}

/// How many equal bytes there are from place `i` on: at most 255.
const fn run(bytes: &[u8], i: usize) -> usize {
    let mut n = 1;
    while n < 255 && i + n < bytes.len() && bytes[i + n] == bytes[i] {
        n += 1;
    }
    n
}

/// How many bytes `bytes` will take when they are packed: 2 for each run of equal bytes (at most
/// 255 long), and 1 for the end. [`pack!`] uses it for the size of its array, and it tells you
/// what packing would save.
///
/// A `const fn`: in a `const` the compiler works it out, and it costs nothing on the C64.
///
/// ```ignore
/// const SIZE: usize = rle::packed_len(b"aaaaabbbbb");
/// assert_eq!(SIZE, 5); // 5 × a, 5 × b, the end
/// ```
pub const fn packed_len(bytes: &[u8]) -> usize {
    let (mut i, mut len) = (0, 1);
    while i < bytes.len() {
        i += run(bytes, i);
        len += 2;
    }
    len
}

/// Packs bytes into an array of exactly [`packed_len`] bytes. [`pack!`] is easier: it works out
/// `N` for you. Use this one when you want the array itself, in a `const` of your own.
///
/// Panics if `N` isn't `packed_len(bytes)`. In a `const` or `static` that is an error when you
/// build the program.
///
/// ```ignore
/// const PACKED: [u8; 5] = rle::pack_array(b"aaaaabbbbb");
/// assert_eq!(PACKED, [5, b'a', 5, b'b', 0]);
/// ```
pub const fn pack_array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let (mut i, mut at, mut packed) = (0, 0, [0; N]);
    while i < bytes.len() {
        let n = run(bytes, i);
        packed[at] = n as u8;
        packed[at + 1] = bytes[i];
        i += n;
        at += 2;
    }
    assert!(at + 1 == N, "rle::pack_array: the array must have rle::packed_len(bytes) elements");
    packed
}

/// How many bytes come out of packed data: the size the target of [`unpack`] needs. `None` if the
/// data is damaged: there is no end mark (a count of 0) inside the slice, or it would unpack to
/// more than 65,534 bytes.
///
/// It adds up the counts without writing anything: about 30 cycles for each pair (`asm/rle.s`).
/// [`unpack`] and [`unpack_to`] do the same check first.
///
/// ```ignore
/// assert_eq!(rle::unpacked_len(&[5, b'a', 5, b'b', 0]), Some(10));
/// assert_eq!(rle::unpacked_len(&[5, b'a', 5, b'b']), None); // the end is missing
/// ```
pub fn unpacked_len(packed: &[u8]) -> Option<usize> {
    // Slices are shorter than 32 KB, so rounding up doesn't overflow.
    let limit = packed.len().div_ceil(2) * 2;
    // SAFETY: reads counts only before `limit`, at even places: inside of the slice.
    match unsafe { c64_rle_len(packed.as_ptr(), limit as u16) } {
        0xFFFF => None,
        n => Some(n as usize),
    }
}

/// Unpacks into `to`, from its start, and returns how many bytes that were. What is behind them
/// in `to` stays as it was. For a fixed address such as the screen, [`unpack_to`] is shorter.
///
/// It first checks the data, like [`unpacked_len`], then writes: 11 cycles for each byte and about
/// 50 for each pair, after the check's 30 (`asm/rle.s`). The test `common_shape_rle` unpacks 1,000 equal bytes in less
/// than 12,500 cycles.
///
/// Panics if `to` is too small or the data damaged ([`unpacked_len`] says `None`).
///
/// ```ignore
/// static STARS: &[u8] = rle::pack!(b"****************....");
/// let mut line = [0; 40];
/// assert_eq!(rle::unpack(STARS, &mut line), 20);
/// ```
pub fn unpack(packed: &[u8], to: &mut [u8]) -> usize {
    let n = checked_len(packed);
    assert!(n <= to.len(), "rle::unpack: the target is too small. rle::unpacked_len() tells how many bytes it needs");
    // SAFETY: the data is whole, and there is room for all of it.
    unsafe { c64_rle_unpack(to.as_mut_ptr(), packed.as_ptr()) };
    n
}

/// Unpacks to a fixed address, such as the screen at `$0400` or the colours at `$D800`, and
/// returns how many bytes that were. It costs the same as [`unpack`].
///
/// Panics if the data is damaged, or if it would run past the last address, `$FFFF`, or write
/// over the program itself, its stack, what it keeps under the KERNAL
/// ([`under_kernal!`](macro@c64_mem::under_kernal)) or the first 512 bytes of memory (the zero page and
/// the processor's stack). Data that unpacks to nothing writes nothing.
///
/// ```ignore
/// static BORDER: &[u8] = rle::pack!(b"########################################");
/// rle::unpack_to(BORDER, 0x0400); // the first row of the screen
/// ```
pub fn unpack_to(packed: &[u8], to: u16) -> usize {
    let n = checked_len(packed);
    assert!(to as u32 + n as u32 <= 0x1_0000, "rle::unpack_to: that runs past the last address, $FFFF");
    if n > 0 {
        c64_mem::check_target(to, n as u16);
        // SAFETY: the data is whole, and nothing of the program is at the target.
        unsafe { c64_rle_unpack(to as *mut u8, packed.as_ptr()) };
    }
    n
}

fn checked_len(packed: &[u8]) -> usize {
    match unpacked_len(packed) {
        Some(n) => n,
        None => panic!("rle: this is not packed data, or its end is missing"),
    }
}
