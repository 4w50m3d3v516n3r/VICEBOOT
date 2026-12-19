//! Copying, filling and rotating memory.

use crate::check_target;

/// `n` kilobytes in bytes: `kb(4)` is 4096.
///
/// Panics for more than 63: the C64 has 64 KB, and a `u16` ends one byte earlier. In a
/// `const` the program then doesn't compile.
///
/// ```ignore
/// let level = mem::claim(mem::kb(2)).into_slice(0); // 2048 bytes
/// ```
pub const fn kb(n: u16) -> u16 {
    assert!(n < 64, "mem::kb: the C64 has only 64 KB");
    n * 1024
}

/// Copies `len` bytes from address `from` to address `to`: for the screen, the colours and
/// everything else that has a fixed place. The two areas may overlap.
///
/// Takes 17 to 18 clock cycles per byte, so a screen (1000 bytes) is most of a frame.
///
/// It copies what the processor sees there: from `$D000` on that is the chips, and from
/// `$E000` on the KERNAL's ROM, unless the program switched it off. For the memory under them
/// use [`ram_copy_in`](crate::ram_copy_in) and [`ram_copy_out`](crate::ram_copy_out). For your
/// own arrays Rust has `copy_from_slice` and `copy_within`, which are as fast.
///
/// Panics if it would run past the last address, $FFFF, or write over the program itself (also
/// what [`under_kernal!`](macro@crate::under_kernal) put there), its stack or the first 512 bytes
/// of memory. Copying 0 bytes does nothing.
///
/// ```ignore
/// // Scroll the screen up by one row: rows 1 to 24 move to rows 0 to 23.
/// mem::copy(0x0400 + 40, 0x0400, 24 * 40);
/// mem::copy(0xD800 + 40, 0xD800, 24 * 40); // and their colours
/// ```
pub fn copy(from: u16, to: u16, len: u16) {
    assert!(from as u32 + len as u32 <= 0x1_0000 && to as u32 + len as u32 <= 0x1_0000, "mem::copy: that runs past the last address, $FFFF");
    if len > 0 {
        check_target(to, len);
        // SAFETY: inside the 64 KB, and nothing of the program is there.
        unsafe { core::ptr::copy(from as *const u8, to as *mut u8, len as usize) }
    }
}

/// Fills `len` bytes from address `to` on with `value`: for the screen, the colours, a bitmap.
///
/// Takes 9 to 11 clock cycles per byte. For your own arrays Rust has `fill`, which is as fast.
///
/// Panics in the same cases as [`copy`].
///
/// ```ignore
/// mem::fill(0x0400, 1000, b'*'); // stars everywhere
/// mem::fill(0x2000, mem::kb(8), 0); // an empty bitmap
/// ```
pub fn fill(to: u16, len: u16, value: u8) {
    assert!(to as u32 + len as u32 <= 0x1_0000, "mem::fill: that runs past the last address, $FFFF");
    if len > 0 {
        check_target(to, len);
        // SAFETY: as above.
        unsafe { (to as *mut u8).write_bytes(value, len as usize) }
    }
}

/// Moves every byte one place towards the beginning; the first goes to the end. Turn a row of
/// the screen, or the bytes of a character, and they run in a circle.
///
/// The same as Rust's `bytes.rotate_left(1)`, but 4 times faster: 18 cycles per byte, Rust's
/// 84. An empty slice stays as it is. For an array of up to 256 bytes that must be faster still,
/// [`rotate_left_fast`].
///
/// ```ignore
/// let mut text = *b"HELLO ";
/// mem::rotate_left(&mut text);
/// assert!(text == *b"ELLO H");
/// ```
#[inline(never)]
pub fn rotate_left(bytes: &mut [u8]) {
    if let Some(&first) = bytes.first() {
        let last = bytes.len() - 1;
        bytes.copy_within(1.., 0);
        if let Some(b) = bytes.get_mut(last) {
            *b = first;
        }
    }
}

/// Moves every byte one place towards the end; the last comes to the beginning.
///
/// The same as Rust's `bytes.rotate_right(1)`, but 3 times faster: 18 cycles per byte, Rust's
/// 62. An empty slice stays as it is. The other way round: [`rotate_left`].
///
/// ```ignore
/// let mut text = *b"HELLO ";
/// mem::rotate_right(&mut text);
/// assert!(text == *b" HELLO");
/// ```
#[inline(never)]
pub fn rotate_right(bytes: &mut [u8]) {
    if let Some(&last) = bytes.last() {
        bytes.copy_within(..bytes.len() - 1, 1);
        if let Some(b) = bytes.first_mut() {
            *b = last;
        }
    }
}

/// Runs its body for 0 to 255, as 256 statements. Those that aren't needed cost nothing.
macro_rules! unrolled {
    ($i:ident, $body:expr) => {
        unrolled!(@high $i, $body, 0x00 0x10 0x20 0x30 0x40 0x50 0x60 0x70 0x80 0x90 0xA0 0xB0 0xC0 0xD0 0xE0 0xF0)
    };
    (@high $i:ident, $body:expr, $($h:literal)*) => {
        $( unrolled!(@low $i, $body, $h, 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15); )*
    };
    (@low $i:ident, $body:expr, $h:literal, $($l:literal)*) => {
        $( { const $i: usize = $h + $l; $body } )*
    };
}

/// Copies an array as fast as the processor can: 8 clock cycles per byte if both are `static`,
/// half of what a loop takes. For the few moments when every cycle counts, such as sprites or
/// colours that must change while the picture is drawn.
///
/// The price is memory: 6 bytes of program for each byte, at every place where you call it.
/// Up to 256 bytes; everywhere else take `copy_from_slice` or [`copy`].
///
/// How it works: it is one `lda` and one `sta` for each byte, with the addresses written into
/// the instructions, and no loop: 4 + 4 cycles for arrays at fixed addresses (`static`), more for
/// arrays that the compiler reaches through a pointer.
///
/// For more than 256 bytes the program doesn't compile.
///
/// ```ignore
/// static NEXT: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
/// let mut now = [0; 8];
/// mem::copy_fast(&NEXT, &mut now);
/// ```
#[inline(always)]
pub fn copy_fast<const N: usize>(from: &[u8; N], to: &mut [u8; N]) {
    const { assert!(N <= 256, "mem::copy_fast: 256 bytes at most. For more use copy_from_slice") };
    let (from, to) = (from.as_ptr(), to.as_mut_ptr());
    unrolled!(I, {
        if I < N {
            // SAFETY: I is inside of both arrays. Volatile, or the compiler makes a loop of it.
            unsafe { to.add(I).write_volatile(from.add(I).read_volatile()) }
        }
    });
}

/// [`rotate_left`] as fast as the processor can: 8 clock cycles per byte for a `static`, and 6
/// bytes of program for each byte, at every place where you call it. See [`copy_fast`]. For
/// colours that run along a line of text, every picture.
///
/// For an empty array, or one of more than 256 bytes, the program doesn't compile.
///
/// ```ignore
/// let mut colors = [2, 8, 7, 5, 6, 4];
/// mem::rotate_left_fast(&mut colors); // the rainbow moves
/// ```
#[inline(always)]
pub fn rotate_left_fast<const N: usize>(bytes: &mut [u8; N]) {
    const { assert!(N > 0 && N <= 256, "mem::rotate_left_fast: 1 to 256 bytes. For more use rotate_left") };
    let p = bytes.as_mut_ptr();
    // SAFETY: I + 1 < N, and N is at least 1. Volatile as above.
    unsafe {
        let first = p.read_volatile();
        unrolled!(I, {
            if I + 1 < N {
                p.add(I).write_volatile(p.add(I + 1).read_volatile())
            }
        });
        p.add(N - 1).write_volatile(first);
    }
}
