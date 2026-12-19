//! PETSCII, the C64's own code for characters, and how it maps to the characters in
//! Rust texts.
//!
//! Computers agreed on ASCII in the sixties; Commodore had its own idea. In **PETSCII**
//! the small and the capital letters are swapped, and there are codes for colours and
//! cursor movements. You meet it in files written by other C64 programs and in the KERNAL's
//! routines, such as [`raw::chrout`](crate::raw::chrout) and [`raw::getin`](crate::raw::getin).
//! The rest of this SDK translates by itself: `println!`, [`File`](crate::file::File)'s
//! `write!` and `read_line`, [`keyboard`](crate::keyboard).
//!
//! | Character | in Rust (ASCII) | in PETSCII |
//! |---|---|---|
//! | `a` to `z` | `$61`–`$7A` | `$41`–`$5A` |
//! | `A` to `Z` | `$41`–`$5A` | `$C1`–`$DA` |
//! | digits, space, `! " # $ % & ' ( ) * + , - . / : ; < = > ? @ [ ]` | the same | the same |
//! | end of a line | `$0A` (`\n`) | `$0D` |
//! | `£` `↑` `←` | not in ASCII; here `\` `^` `_` | `$5C` `$5E` `$5F` |

/// The PETSCII code of an ASCII character, for the KERNAL's routines or a file other C64
/// programs read. It is a few comparisons, no table, and works in a `const`, too.
///
/// Small letters become `$41`–`$5A`, capitals `$C1`–`$DA`, `\n` becomes RETURN (`$0D`).
/// `\`, `^` and `_` become the C64's £, ↑ and ← (see the table [above](self)). Characters the
/// C64 doesn't have (`` ` ``, `{`, `|`, `}`, `~`, control characters other than `\n`, and
/// bytes from 128 on) become `?`.
///
/// ```ignore
/// use c64::kernal::petscii;
/// assert_eq!(petscii::from_ascii(b'a'), 0x41);
/// assert_eq!(petscii::from_ascii(b'A'), 0xC1);
/// assert_eq!(petscii::from_ascii(b'\n'), 0x0D);
/// ```
pub const fn from_ascii(c: u8) -> u8 {
    match c {
        b'a'..=b'z' => c - 0x20,
        b'A'..=b'Z' => c + 0x80,
        b'\n' => 0x0D,
        b' '..=b'_' => c,
        _ => b'?',
    }
}

/// The ASCII character of a PETSCII code, or `None` for colours, cursor movements and the
/// graphic characters. Usable in a `const`.
///
/// Both kinds of RETURN (`$0D`, and `$8D` with SHIFT) become `\n`, the space typed with
/// SHIFT (`$A0`) a space. Capitals have two codes in PETSCII, `$C1`–`$DA` and `$61`–`$7A`:
/// both become `A` to `Z`. The C64's £, ↑ and ← (`$5C`, `$5E`, `$5F`) become `\`, `^` and
/// `_`.
///
/// ```ignore
/// use c64::kernal::petscii;
/// assert_eq!(petscii::to_ascii(0x41), Some(b'a'));
/// assert_eq!(petscii::to_ascii(0x93), None); // "clear the screen"
/// ```
pub const fn to_ascii(c: u8) -> Option<u8> {
    Some(match c {
        0x41..=0x5A => c + 0x20,
        0xC1..=0xDA => c - 0x80,
        // Capital letters have a second set of codes.
        0x61..=0x7A => c - 0x20,
        // RETURN with and without SHIFT.
        0x0D | 0x8D => b'\n',
        // A space typed with SHIFT.
        0xA0 => b' ',
        0x20..=0x40 | 0x5B..=0x5F => c,
        _ => return None,
    })
}
