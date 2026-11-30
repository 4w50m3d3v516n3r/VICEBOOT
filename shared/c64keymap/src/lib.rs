//! PC keyboard → C64 keyboard (Phase 3d). Keys come in as USB HID usage IDs
//! (page 0x07), whatever the hardware (PS/2 or USB), see `kernel::input`.
//!
//! - **Positional** (default): a PC key presses the C64 key at the same physical
//!   place. Independent of the PC layout. Documented in `docs/keymap.md`.
//! - **Symbolic**: the character printed on the PC key (per layout: US, German)
//!   is typed on the C64, with whatever Shift state the C64 needs for it.
//!   Non-character keys (cursor, F-keys, RETURN, ...) use the positional map.
//!
//! The C64 matrix (row = CIA1 port A line, column = port B line) is checked by
//! host tests against the KERNAL's own decode tables in `c64-rom-src`.

#![no_std]

/// A position in the C64 keyboard matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub row: u8,
    pub col: u8,
}

const fn k(row: u8, col: u8) -> Key {
    Key { row, col }
}

/// Names of the 64 matrix positions, `MATRIX[row][col]`.
pub const MATRIX: [[&str; 8]; 8] = [
    ["INST/DEL", "RETURN", "CRSR RIGHT", "F7", "F1", "F3", "F5", "CRSR DOWN"],
    ["3", "W", "A", "4", "Z", "S", "E", "LEFT SHIFT"],
    ["5", "R", "D", "6", "C", "F", "T", "X"],
    ["7", "Y", "G", "8", "B", "H", "U", "V"],
    ["9", "I", "J", "0", "M", "K", "O", "N"],
    ["+", "P", "L", "-", ".", ":", "@", ","],
    ["£", "*", ";", "CLR/HOME", "RIGHT SHIFT", "=", "UP ARROW", "/"],
    ["1", "LEFT ARROW", "CTRL", "2", "SPACE", "C=", "Q", "RUN/STOP"],
];

pub const LEFT_SHIFT: Key = k(1, 7);
pub const RIGHT_SHIFT: Key = k(6, 4);

/// What a PC key does on the C64.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Matrix(Key),
    /// RESTORE is not in the matrix: it pulls the NMI line.
    Restore,
    /// SHIFT LOCK latches left shift.
    ShiftLock,
}

/// Required shift state while the key is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// Leave the C64 shift keys as the user holds them.
    AsIs,
    /// Press C64 shift together with the key (e.g. cursor up = shift + CRSR DOWN).
    On,
    /// Release C64 shift for this key (symbolic: a PC-shifted character that is unshifted on the C64).
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub target: Target,
    pub shift: Shift,
}

const fn m(row: u8, col: u8) -> Option<Mapping> {
    Some(Mapping { target: Target::Matrix(k(row, col)), shift: Shift::AsIs })
}
const fn ms(row: u8, col: u8) -> Option<Mapping> {
    Some(Mapping { target: Target::Matrix(k(row, col)), shift: Shift::On })
}

/// Positional mapping of a HID usage (None: key unused by the C64).
pub fn positional(usage: u8) -> Option<Mapping> {
    match usage {
        // Letters (HID usage = position of the US-labelled key).
        0x04 => m(1, 2), // A
        0x05 => m(3, 4), // B
        0x06 => m(2, 4), // C
        0x07 => m(2, 2), // D
        0x08 => m(1, 6), // E
        0x09 => m(2, 5), // F
        0x0A => m(3, 2), // G
        0x0B => m(3, 5), // H
        0x0C => m(4, 1), // I
        0x0D => m(4, 2), // J
        0x0E => m(4, 5), // K
        0x0F => m(5, 2), // L
        0x10 => m(4, 4), // M
        0x11 => m(4, 7), // N
        0x12 => m(4, 6), // O
        0x13 => m(5, 1), // P
        0x14 => m(7, 6), // Q
        0x15 => m(2, 1), // R
        0x16 => m(1, 5), // S
        0x17 => m(2, 6), // T
        0x18 => m(3, 6), // U
        0x19 => m(3, 7), // V
        0x1A => m(1, 1), // W
        0x1B => m(2, 7), // X
        0x1C => m(3, 1), // Y
        0x1D => m(1, 4), // Z
        // Digit row.
        0x1E => m(7, 0), // 1
        0x1F => m(7, 3), // 2
        0x20 => m(1, 0), // 3
        0x21 => m(1, 3), // 4
        0x22 => m(2, 0), // 5
        0x23 => m(2, 3), // 6
        0x24 => m(3, 0), // 7
        0x25 => m(3, 3), // 8
        0x26 => m(4, 0), // 9
        0x27 => m(4, 3), // 0
        0x35 => m(7, 1), // ` → LEFT ARROW (left of 1, like on the C64)
        0x2D => m(5, 0), // - → +
        0x2E => m(5, 3), // = → -
        0x49 => m(6, 0), // Insert → £
        0x4A => m(6, 3), // Home → CLR/HOME
        0x2A => m(0, 0), // Backspace → INST/DEL
        // Second row.
        0x2B => m(7, 2), // Tab → CTRL
        0x2F => m(5, 6), // [ → @
        0x30 => m(6, 1), // ] → *
        0x31 => m(6, 6), // \ → UP ARROW
        0x4B => Some(Mapping { target: Target::Restore, shift: Shift::AsIs }), // Page Up → RESTORE
        // Third row.
        0x29 => m(7, 7), // Escape → RUN/STOP
        0x39 => Some(Mapping { target: Target::ShiftLock, shift: Shift::AsIs }), // Caps Lock → SHIFT LOCK
        0x33 => m(5, 5), // ; → :
        0x34 => m(6, 2), // ' → ;
        0x32 => m(6, 5), // ISO # (left of Enter) → =
        0x4D => m(6, 5), // End → = (keyboards without the ISO # key)
        0x28 => m(0, 1), // Enter → RETURN
        0x58 => m(0, 1), // keypad Enter → RETURN
        // Fourth row.
        0xE0 => m(7, 5), // left Ctrl → C=
        0xE1 => m(1, 7), // left Shift
        0xE5 => m(6, 4), // right Shift
        0x36 => m(5, 7), // ,
        0x37 => m(5, 4), // .
        0x38 => m(6, 7), // /
        0x2C => m(7, 4), // Space
        // Cursor keys: the C64 has two; up/left are shifted.
        0x51 => m(0, 7),  // Down
        0x4F => m(0, 2),  // Right
        0x52 => ms(0, 7), // Up = shift + CRSR DOWN
        0x50 => ms(0, 2), // Left = shift + CRSR RIGHT
        // Function keys: F2/F4/F6/F8 are shifted on the C64.
        0x3A => m(0, 4),  // F1
        0x3B => ms(0, 4), // F2
        0x3C => m(0, 5),  // F3
        0x3D => ms(0, 5), // F4
        0x3E => m(0, 6),  // F5
        0x3F => ms(0, 6), // F6
        0x40 => m(0, 3),  // F7
        0x41 => ms(0, 3), // F8
        _ => None,
    }
}

// ---------------------------------------------------------------- symbolic

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Us,
    German,
}

/// The character a PC key produces (only characters the C64 can type matter).
pub fn pc_char(layout: Layout, usage: u8, shift: bool, altgr: bool) -> Option<char> {
    let letter = |c: u8| {
        let c = c as char;
        Some(if shift { c.to_ascii_uppercase() } else { c })
    };
    match (layout, usage) {
        // Letters (German swaps Y and Z).
        (Layout::German, 0x1C) if !altgr => letter(b'z'),
        (Layout::German, 0x1D) if !altgr => letter(b'y'),
        (Layout::German, 0x14) if altgr => Some('@'),
        (_, 0x04..=0x1D) if !altgr => letter(b'a' + usage - 0x04),
        (_, 0x2C) => Some(' '),
        (Layout::Us, _) if !altgr => us(usage, shift),
        (Layout::German, _) => de(usage, shift, altgr),
        _ => None,
    }
}

fn us(usage: u8, shift: bool) -> Option<char> {
    const N: &[u8; 10] = b"1234567890";
    const S: &[u8; 10] = b"!@#$%^&*()";
    Some(match (usage, shift) {
        (0x1E..=0x27, false) => N[(usage - 0x1E) as usize] as char,
        (0x1E..=0x27, true) => S[(usage - 0x1E) as usize] as char,
        (0x2D, false) => '-',
        (0x2D, true) => '_',
        (0x2E, false) => '=',
        (0x2E, true) => '+',
        (0x2F, false) => '[',
        (0x30, false) => ']',
        (0x33, false) => ';',
        (0x33, true) => ':',
        (0x34, false) => '\'',
        (0x34, true) => '"',
        (0x36, false) => ',',
        (0x36, true) => '<',
        (0x37, false) => '.',
        (0x37, true) => '>',
        (0x38, false) => '/',
        (0x38, true) => '?',
        _ => return None,
    })
}

fn de(usage: u8, shift: bool, altgr: bool) -> Option<char> {
    const N: &[u8; 10] = b"1234567890";
    // German shifted digit row: ! " § $ % & / ( ) =. § is reported as a character
    // (the C64 has none, so `symbolic` ignores the key instead of falling back to
    // the positional "3").
    const S: [char; 10] = ['!', '"', '§', '$', '%', '&', '/', '(', ')', '='];
    if altgr {
        return match usage {
            0x25 => Some('['), // AltGr+8
            0x26 => Some(']'), // AltGr+9
            _ => None,
        };
    }
    match (usage, shift) {
        (0x1E..=0x27, false) => Some(N[(usage - 0x1E) as usize] as char),
        (0x1E..=0x27, true) => Some(S[(usage - 0x1E) as usize]),
        (0x2D, true) => Some('?'),  // ß key, shifted
        (0x30, false) => Some('+'), // + key
        (0x30, true) => Some('*'),
        (0x32, false) => Some('#'), // # key (ISO)
        (0x32, true) => Some('\''),
        (0x35, false) => Some('^'), // ^ key (dead key on Windows; plain here)
        (0x36, false) => Some(','),
        (0x36, true) => Some(';'),
        (0x37, false) => Some('.'),
        (0x37, true) => Some(':'),
        (0x38, false) => Some('-'),
        (0x38, true) => Some('_'),
        (0x64, false) => Some('<'), // ISO <> key
        (0x64, true) => Some('>'),
        _ => None,
    }
}

/// Where a character is on the C64 keyboard, and whether it needs shift.
pub fn c64_char(c: char) -> Option<(Key, bool)> {
    let pos = |name: &str| {
        for (r, row) in MATRIX.iter().enumerate() {
            for (col, n) in row.iter().enumerate() {
                if *n == name {
                    return Some(k(r as u8, col as u8));
                }
            }
        }
        None
    };
    let mut buf = [0u8; 4];
    Some(match c {
        'a'..='z' => (pos(c.to_ascii_uppercase().encode_utf8(&mut buf))?, false),
        'A'..='Z' => (pos(c.encode_utf8(&mut buf))?, true),
        '0'..='9' => (pos(c.encode_utf8(&mut buf))?, false),
        '!' => (pos("1")?, true),
        '"' => (pos("2")?, true),
        '#' => (pos("3")?, true),
        '$' => (pos("4")?, true),
        '%' => (pos("5")?, true),
        '&' => (pos("6")?, true),
        '\'' => (pos("7")?, true),
        '(' => (pos("8")?, true),
        ')' => (pos("9")?, true),
        '+' | '-' | '.' | ':' | '@' | ',' | '*' | ';' | '=' | '/' => (pos(c.encode_utf8(&mut buf))?, false),
        '£' => (pos("£")?, false),
        '<' => (pos(",")?, true),
        '>' => (pos(".")?, true),
        '?' => (pos("/")?, true),
        '[' => (pos(":")?, true),
        ']' => (pos(";")?, true),
        '^' => (pos("UP ARROW")?, false),
        '_' => (pos("LEFT ARROW")?, false),
        ' ' => (pos("SPACE")?, false),
        _ => return None,
    })
}

/// Symbolic mapping: the PC character, typed on the C64. Keys that don't produce
/// a C64 character (cursor, F-keys, RETURN, shifts, ...) fall back to positional.
pub fn symbolic(layout: Layout, usage: u8, shift: bool, altgr: bool) -> Option<Mapping> {
    if let Some(c) = pc_char(layout, usage, shift, altgr) {
        if let Some((key, need_shift)) = c64_char(c) {
            return Some(Mapping { target: Target::Matrix(key), shift: if need_shift { Shift::On } else { Shift::Off } });
        }
        return None; // a character the C64 doesn't have (e.g. German §)
    }
    if altgr {
        return None;
    }
    positional(usage)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::string::String;
    use std::vec::Vec;

    use super::*;

    /// The KERNAL's 64-byte decode tables `mode1` (unshifted) and `mode2` (shifted),
    /// read from the ROM source (c64-rom-src/kernal/editor.3.s).
    fn kernal_table(label: &str) -> Vec<u8> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../c64-rom-src/kernal/editor.3.s");
        let src = std::fs::read_to_string(path).expect("c64-rom-src submodule missing (git submodule update --init)");
        let mut out = Vec::new();
        let mut inside = false;
        for line in src.lines() {
            let l = line.trim();
            if l.starts_with(label) {
                inside = true;
                continue;
            }
            if inside {
                if let Some(rest) = l.strip_prefix(".byt") {
                    for v in rest.split(';').next().unwrap().split(',') {
                        let v = v.trim().trim_start_matches('$');
                        if !v.is_empty() {
                            out.push(u8::from_str_radix(v, 16).unwrap());
                        }
                    }
                    if out.len() >= 64 {
                        out.truncate(64);
                        return out;
                    }
                }
            }
        }
        panic!("table {label} not found");
    }

    /// PETSCII the KERNAL produces (unshifted) for each key name.
    fn petscii_unshifted(name: &str) -> u8 {
        match name {
            "INST/DEL" => 0x14,
            "RETURN" => 0x0D,
            "CRSR RIGHT" => 0x1D,
            "CRSR DOWN" => 0x11,
            "F1" => 0x85,
            "F3" => 0x86,
            "F5" => 0x87,
            "F7" => 0x88,
            "LEFT SHIFT" | "RIGHT SHIFT" => 0x01,
            "C=" => 0x02,
            "RUN/STOP" => 0x03,
            "CTRL" => 0x04,
            "CLR/HOME" => 0x13,
            "SPACE" => 0x20,
            "£" => 0x5C,
            "UP ARROW" => 0x5E,
            "LEFT ARROW" => 0x5F,
            s => {
                assert_eq!(s.chars().count(), 1, "unknown key name {s}");
                s.as_bytes()[0]
            }
        }
    }

    #[test]
    fn matrix_matches_the_kernal_decode_table() {
        let t = kernal_table("mode1");
        for (r, row) in MATRIX.iter().enumerate() {
            for (c, name) in row.iter().enumerate() {
                assert_eq!(t[r * 8 + c], petscii_unshifted(name), "row {r} col {c} ({name})");
            }
        }
    }

    /// PETSCII for a character (what the KERNAL puts in the keyboard buffer).
    fn petscii(c: char) -> u8 {
        match c {
            'a'..='z' => c.to_ascii_uppercase() as u8, // unshifted letters
            'A'..='Z' => c as u8 + 0x80,               // shifted letters
            '£' => 0x5C,
            '^' => 0x5E,
            '_' => 0x5F,
            _ => c as u8,
        }
    }

    #[test]
    fn every_symbolic_character_is_where_the_kernal_says() {
        let (t1, t2) = (kernal_table("mode1"), kernal_table("mode2"));
        let chars: String = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!\"#$%&'()+-.:@,*;=/£<>?[]^_ ".into();
        for c in chars.chars() {
            let (key, shift) = c64_char(c).unwrap_or_else(|| panic!("no C64 key for {c:?}"));
            let t = if shift { &t2 } else { &t1 };
            assert_eq!(t[(key.row * 8 + key.col) as usize], petscii(c), "{c:?} -> {key:?} shift {shift}");
        }
    }

    #[test]
    fn positional_covers_every_c64_key() {
        let mut hit = [[false; 8]; 8];
        for u in 0..=255u8 {
            if let Some(Mapping { target: Target::Matrix(key), .. }) = positional(u) {
                hit[key.row as usize][key.col as usize] = true;
            }
        }
        for (r, row) in hit.iter().enumerate() {
            for (c, h) in row.iter().enumerate() {
                assert!(*h, "C64 key {} unreachable", MATRIX[r][c]);
            }
        }
        assert!((0..=255u8).any(|u| matches!(positional(u), Some(Mapping { target: Target::Restore, .. }))));
    }

    #[test]
    fn symbolic_german_examples() {
        let s = |u, sh, ag| symbolic(Layout::German, u, sh, ag);
        let pos = |n: &str| c64_char(n.chars().next().unwrap()).unwrap().0;
        // Shift+0 is '=' on German keyboards: C64 '=' is unshifted, so shift must be released.
        assert_eq!(s(0x27, true, false), Some(Mapping { target: Target::Matrix(pos("=")), shift: Shift::Off }));
        // Key labelled Z on a German keyboard (HID usage of US Y) types Z.
        assert_eq!(s(0x1C, false, false), Some(Mapping { target: Target::Matrix(pos("z")), shift: Shift::Off }));
        // Shift+2 = '"' (same as C64), AltGr+Q = '@', AltGr+8 = '['.
        assert_eq!(s(0x1F, true, false).unwrap().shift, Shift::On);
        assert_eq!(s(0x14, false, true).unwrap().target, Target::Matrix(pos("@")));
        assert_eq!(s(0x25, false, true), Some(Mapping { target: Target::Matrix(pos(":")), shift: Shift::On }));
        // § doesn't exist on the C64.
        assert_eq!(s(0x20, true, false), None);
        // Non-character keys fall back to positional.
        assert_eq!(s(0x52, false, false), positional(0x52));
    }

    #[test]
    fn symbolic_us_examples() {
        let s = |u, sh| symbolic(Layout::Us, u, sh, false);
        // US Shift+' = '"' = C64 shift+2; US Shift+; = ':' = C64 ':' unshifted.
        assert_eq!(s(0x34, true).unwrap().shift, Shift::On);
        assert_eq!(s(0x33, true).unwrap().shift, Shift::Off);
        assert_eq!(s(0x2E, true).unwrap().target, Target::Matrix(c64_char('+').unwrap().0));
    }
}
