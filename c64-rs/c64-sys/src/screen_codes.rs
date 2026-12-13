//! The numbers of the characters in the C64's character sets. For `c64::screen` and `c64::gfx`.

/// The screen code of an ASCII character; `capitals_only`: in the set without small letters.
#[doc(hidden)]
pub const fn ascii(c: u8, capitals_only: bool) -> u8 {
    match c {
        b'a'..=b'z' => c - 0x60,
        b'A'..=b'Z' if capitals_only => c - 0x40,
        b' '..=b'?' | b'A'..=b'Z' => c,
        // \ is a pound sign, ^ an arrow: as on the C64's keyboard.
        b'@' | b'['..=b'^' => c - 0x40,
        b'_' => 0x64,
        b'|' => 0x5D,
        _ => b'?',
    }
}

/// The screen code of a character with more than one byte, from its bytes on.
#[doc(hidden)]
pub fn special(rest: &[u8]) -> u8 {
    match rest {
        [0xC2, 0xA3, ..] => 0x1C,       // £
        [0xE2, 0x86, 0x91, ..] => 0x1E, // ↑
        [0xE2, 0x86, 0x90, ..] => 0x1F, // ←
        _ => b'?',
    }
}
