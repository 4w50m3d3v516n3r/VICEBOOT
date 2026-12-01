//! FAT names: 8.3 short names, long file names (VFAT LFN entries), and the
//! rules for when a name needs an LFN (Microsoft FAT spec 1.03, §6–7).

use alloc::string::String;
use alloc::vec::Vec;

/// Characters allowed in a short name besides A-Z and 0-9.
const SHORT_SPECIAL: &[u8] = b"!#$%&'()-@^_`{}~";
/// Characters never allowed in a long name.
const LONG_FORBIDDEN: &[char] = &['"', '*', '/', ':', '<', '>', '?', '\\', '|'];

/// NT case flags in byte 12 of a short entry: base / extension stored in
/// upper case but shown in lower case (Windows NT and Linux use these).
pub const CASE_LOWER_BASE: u8 = 0x08;
pub const CASE_LOWER_EXT: u8 = 0x10;

pub const MAX_LONG: usize = 255;

/// Is `name` acceptable as a file name at all?
pub fn valid_long(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.ends_with('.')
        && !name.ends_with(' ')
        && !name.starts_with(' ')
        && name.encode_utf16().count() <= MAX_LONG
        && !name.chars().any(|c| (c as u32) < 0x20 || c == '\u{7F}' || LONG_FORBIDDEN.contains(&c))
}

fn short_char_ok(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit() || SHORT_SPECIAL.contains(&b)
}

/// If `name` can be stored exactly as an 8.3 entry (possibly with the NT
/// lower-case flags), returns (short name, case flags).
pub fn exact_short(name: &str) -> Option<([u8; 11], u8)> {
    let (base, ext) = match name.rsplit_once('.') {
        Some((b, e)) => (b, Some(e)),
        None => (name, None),
    };
    let ext = ext.unwrap_or("");
    if base.is_empty() || base.len() > 8 || ext.len() > 3 || base.contains('.') {
        return None;
    }
    if name.ends_with('.') {
        return None;
    }
    let part = |s: &str, lower_flag: u8| -> Option<u8> {
        let lower = s.bytes().any(|b| b.is_ascii_lowercase());
        let upper = s.bytes().any(|b| b.is_ascii_uppercase());
        if lower && upper {
            return None; // mixed case needs an LFN
        }
        if !s.bytes().all(|b| short_char_ok(b.to_ascii_uppercase())) {
            return None;
        }
        Some(if lower { lower_flag } else { 0 })
    };
    let flags = part(base, CASE_LOWER_BASE)? | part(ext, CASE_LOWER_EXT)?;
    let mut sn = [b' '; 11];
    for (i, b) in base.bytes().enumerate() {
        sn[i] = b.to_ascii_uppercase();
    }
    for (i, b) in ext.bytes().enumerate() {
        sn[8 + i] = b.to_ascii_uppercase();
    }
    if sn[0] == 0xE5 {
        sn[0] = 0x05;
    }
    Some((sn, flags))
}

/// A short name for a name that needs an LFN: `BASIS~N.EXT` (numeric tail),
/// the lowest N for which `taken` says no.
pub fn generate_short(name: &str, mut taken: impl FnMut(&[u8; 11]) -> bool) -> Option<[u8; 11]> {
    let conv = |s: &str| -> Vec<u8> {
        s.chars()
            .filter(|&c| c != ' ' && c != '.')
            .map(|c| {
                let u = c.to_ascii_uppercase();
                if u.is_ascii() && short_char_ok(u as u8) { u as u8 } else { b'_' }
            })
            .collect()
    };
    let trimmed = name.trim_start_matches('.');
    let (base, ext) = match trimmed.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (conv(b), conv(e)),
        _ => (conv(trimmed), Vec::new()),
    };
    let base = if base.is_empty() { alloc::vec![b'_'] } else { base };
    for n in 1u32..1_000_000 {
        let tail = alloc::format!("~{n}");
        let keep = (8 - tail.len()).min(base.len());
        let mut sn = [b' '; 11];
        sn[..keep].copy_from_slice(&base[..keep]);
        sn[keep..keep + tail.len()].copy_from_slice(tail.as_bytes());
        for (i, &b) in ext.iter().take(3).enumerate() {
            sn[8 + i] = b;
        }
        if !taken(&sn) {
            return Some(sn);
        }
    }
    None
}

/// The name shown for a short entry.
pub fn display_short(sn: &[u8; 11], case: u8) -> String {
    let mut s = String::new();
    let map = |b: u8, lower: bool| -> char {
        let c = if b.is_ascii() { b as char } else { '_' };
        if lower { c.to_ascii_lowercase() } else { c }
    };
    let mut base = sn[..8].to_vec();
    if base[0] == 0x05 {
        base[0] = 0xE5;
    }
    for &b in base.iter().take_while(|&&b| b != b' ') {
        s.push(map(b, case & CASE_LOWER_BASE != 0));
    }
    let ext: Vec<u8> = sn[8..].iter().copied().take_while(|&b| b != b' ').collect();
    if !ext.is_empty() {
        s.push('.');
        for b in ext {
            s.push(map(b, case & CASE_LOWER_EXT != 0));
        }
    }
    s
}

/// A volume label: 11 bytes, no 8.3 split (unlike a short name), trailing
/// spaces removed.
pub fn display_label(l: &[u8; 11]) -> String {
    let mut b = *l;
    if b[0] == 0x05 {
        b[0] = 0xE5;
    }
    let s: String = b.iter().map(|&c| if c.is_ascii() { c as char } else { '_' }).collect();
    String::from(s.trim_end())
}

pub fn lfn_checksum(sn: &[u8; 11]) -> u8 {
    sn.iter().fold(0u8, |sum, &c| ((sum & 1) << 7).wrapping_add(sum >> 1).wrapping_add(c))
}

/// UTF-16 positions of the 13 characters inside an LFN entry.
const LFN_SLOTS: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

/// The LFN entries for `name`, in on-disk order (last part first).
pub fn lfn_entries(name: &str, checksum: u8) -> Vec<[u8; 32]> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let n = units.len().div_ceil(13);
    let mut out = Vec::with_capacity(n);
    for seq in (1..=n).rev() {
        let mut e = [0u8; 32];
        e[0] = seq as u8 | if seq == n { 0x40 } else { 0 };
        e[11] = 0x0F;
        e[13] = checksum;
        for (k, &pos) in LFN_SLOTS.iter().enumerate() {
            let i = (seq - 1) * 13 + k;
            let u = match i.cmp(&units.len()) {
                core::cmp::Ordering::Less => units[i],
                core::cmp::Ordering::Equal => 0x0000,
                core::cmp::Ordering::Greater => 0xFFFF,
            };
            e[pos..pos + 2].copy_from_slice(&u.to_le_bytes());
        }
        out.push(e);
    }
    out
}

/// The 13 UTF-16 units of one LFN entry (including terminator/padding).
pub fn lfn_units(e: &[u8]) -> [u16; 13] {
    let mut u = [0u16; 13];
    for (k, &pos) in LFN_SLOTS.iter().enumerate() {
        u[k] = u16::from_le_bytes([e[pos], e[pos + 1]]);
    }
    u
}

/// Case-insensitive name comparison (FAT is case-preserving, case-insensitive).
pub fn same(a: &str, b: &str) -> bool {
    a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names() {
        assert_eq!(exact_short("KERNAL.ROM"), Some((*b"KERNAL  ROM", 0)));
        assert_eq!(exact_short("vicerc"), Some((*b"VICERC     ", CASE_LOWER_BASE)));
        assert_eq!(exact_short("game.d64"), Some((*b"GAME    D64", CASE_LOWER_BASE | CASE_LOWER_EXT)));
        assert_eq!(exact_short("GAME.d64"), Some((*b"GAME    D64", CASE_LOWER_EXT)));
        assert_eq!(exact_short("Game.d64"), None);
        assert_eq!(exact_short("longername.txt"), None);
        assert_eq!(exact_short("a.b.c"), None);
        assert_eq!(exact_short("with space"), None);
        assert_eq!(exact_short("x.long"), None);
        assert_eq!(display_short(b"GAME    D64", CASE_LOWER_BASE), "game.D64");
        assert_eq!(display_short(b"README     ", 0), "README");
        assert_eq!(display_label(b"VBTEST-MBR "), "VBTEST-MBR");
        assert_eq!(display_label(b"MY DISK    "), "MY DISK");
    }

    #[test]
    fn generated_short_names() {
        assert_eq!(&generate_short("Giana Sisters.d64", |_| false).unwrap(), b"GIANAS~1D64");
        let mut seen = 0;
        let sn = generate_short("Giana Sisters.d64", |s| {
            seen += 1;
            s[7] == b'1' || s[7] == b'2'
        });
        assert_eq!(&sn.unwrap(), b"GIANAS~3D64");
        assert_eq!(seen, 3);
        assert_eq!(&generate_short(".hidden", |_| false).unwrap(), b"HIDDEN~1   ");
        assert_eq!(&generate_short("ü.prg", |_| false).unwrap(), b"_~1     PRG");
        // Past ~9 the tail grows and the basis gets shorter.
        let sn = generate_short("GianaSisters.d64", |s| s[7] != b'0').unwrap();
        assert_eq!(&sn, b"GIANA~10D64");
    }

    #[test]
    fn lfn_round_trip_and_checksum() {
        // Checksum reference: Microsoft's algorithm applied to "FOO     BAR".
        let mut sum: u8 = 0;
        for &c in b"FOO     BAR" {
            sum = (if sum & 1 != 0 { 0x80u8 } else { 0 }).wrapping_add(sum >> 1).wrapping_add(c);
        }
        assert_eq!(lfn_checksum(b"FOO     BAR"), sum);
        let name = "A name with 27 chars + äöü";
        let es = lfn_entries(name, 0x42);
        assert_eq!(es.len(), 2);
        assert_eq!(es[0][0], 0x42);
        assert_eq!(es[1][0], 0x01);
        let mut units = alloc::vec::Vec::new();
        for e in es.iter().rev() {
            units.extend(lfn_units(e).iter().copied().take_while(|&u| u != 0 && u != 0xFFFF));
        }
        assert_eq!(String::from_utf16(&units).unwrap(), name);
    }

    #[test]
    fn validity_and_matching() {
        assert!(valid_long("Giana Sisters (1987).d64"));
        for bad in ["", ".", "..", "a:b", "a/b", "trailing.", "trailing ", " lead", "tab\t"] {
            assert!(!valid_long(bad), "{bad:?}");
        }
        assert!(same("VICERC", "vicerc"));
        assert!(same("Ärger.D64", "ärger.d64"));
        assert!(!same("a", "ab"));
    }
}
