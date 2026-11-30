//! POSIX ustar (IEEE 1003.1-1988 "ustar" interchange format), the subset VICEBOOT
//! needs for its ramdisk (Phase 4a, ADR 0012): regular files and directories,
//! names up to 255 bytes (name + prefix field). Written by xtask, read by the
//! kernel without copying (entries borrow from the archive).
//!
//! The reader is strict: every header checksum is verified and every size is
//! bounds-checked against the archive, because the archive is input data.

#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

pub const BLOCK: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    /// Path inside the archive, without leading "./" or "/", without trailing "/".
    pub path: String,
    pub kind: Kind,
    pub data: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Header at this byte offset has a bad checksum.
    Checksum(usize),
    /// Header at this offset: a numeric field isn't octal.
    BadNumber(usize),
    /// Entry at this offset extends past the end of the archive.
    Truncated(usize),
    /// Header at this offset: not a ustar header (magic).
    NotUstar(usize),
    /// Header at this offset: name isn't UTF-8.
    BadName(usize),
    /// Header at this offset: type flag we don't support (links, devices, ...).
    Unsupported(usize, u8),
}

fn octal(field: &[u8]) -> Option<u64> {
    let mut v: u64 = 0;
    let mut seen = false;
    for &c in field {
        match c {
            b'0'..=b'7' => {
                v = v.checked_mul(8)?.checked_add((c - b'0') as u64)?;
                seen = true;
            }
            b' ' if !seen => {}
            0 | b' ' => break,
            _ => return None,
        }
    }
    Some(v)
}

fn cstr(field: &[u8]) -> &[u8] {
    let n = field.iter().position(|&c| c == 0).unwrap_or(field.len());
    &field[..n]
}

fn checksum(h: &[u8]) -> u64 {
    h.iter().enumerate().map(|(i, &c)| if (148..156).contains(&i) { b' ' as u64 } else { c as u64 }).sum()
}

fn normalize(p: &str) -> String {
    let mut out = String::new();
    for part in p.split('/').filter(|s| !s.is_empty() && *s != ".") {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
    }
    out
}

/// All entries of an archive, in archive order.
pub fn parse(ar: &[u8]) -> Result<Vec<Entry<'_>>, Error> {
    let mut out = Vec::new();
    let mut off = 0;
    while off + BLOCK <= ar.len() {
        let h = &ar[off..off + BLOCK];
        if h.iter().all(|&c| c == 0) {
            break; // end-of-archive marker
        }
        if &h[257..262] != b"ustar" {
            return Err(Error::NotUstar(off));
        }
        let sum = octal(&h[148..156]).ok_or(Error::BadNumber(off))?;
        if sum != checksum(h) {
            return Err(Error::Checksum(off));
        }
        let size = octal(&h[124..136]).ok_or(Error::BadNumber(off))? as usize;
        let name = core::str::from_utf8(cstr(&h[0..100])).map_err(|_| Error::BadName(off))?;
        let prefix = core::str::from_utf8(cstr(&h[345..500])).map_err(|_| Error::BadName(off))?;
        let full = if prefix.is_empty() { String::from(name) } else { alloc::format!("{prefix}/{name}") };
        let start = off + BLOCK;
        let end = start.checked_add(size).ok_or(Error::Truncated(off))?;
        if end > ar.len() {
            return Err(Error::Truncated(off));
        }
        let kind = match h[156] {
            b'0' | 0 => Kind::File,
            b'5' => Kind::Dir,
            t => return Err(Error::Unsupported(off, t)),
        };
        out.push(Entry { path: normalize(&full), kind, data: if kind == Kind::File { &ar[start..end] } else { &[] } });
        off = start + size.div_ceil(BLOCK) * BLOCK;
    }
    // A partial header block with data in it is a cut-off archive, not the end.
    if off < ar.len() && off + BLOCK > ar.len() && ar[off..].iter().any(|&c| c != 0) {
        return Err(Error::Truncated(off));
    }
    Ok(out)
}

/// Archive writer (used by xtask on the host).
#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WriteError {
    NameTooLong(String),
    TooLarge(String),
}

impl Writer {
    pub fn new() -> Writer {
        Writer::default()
    }

    fn header(&mut self, path: &str, kind: Kind, size: usize) -> Result<(), WriteError> {
        let p = normalize(path);
        let p = if kind == Kind::Dir { alloc::format!("{p}/") } else { p };
        // Split into prefix (≤155) / name (≤100) at a '/'.
        let (prefix, name) = if p.len() <= 100 {
            ("", p.as_str())
        } else {
            let split = p
                .char_indices()
                .filter(|&(i, c)| c == '/' && i <= 155 && p.len() - i - 1 <= 100 && i + 1 < p.len())
                .map(|(i, _)| i)
                .next()
                .ok_or_else(|| WriteError::NameTooLong(p.clone()))?;
            (&p[..split], &p[split + 1..])
        };
        if size as u64 >= 8u64.pow(11) {
            return Err(WriteError::TooLarge(p.clone()));
        }
        let mut h = [0u8; BLOCK];
        h[..name.len()].copy_from_slice(name.as_bytes());
        let num = |h: &mut [u8; BLOCK], at: usize, len: usize, v: u64| {
            let s = alloc::format!("{:0w$o}", v, w = len - 1);
            h[at..at + len - 1].copy_from_slice(s.as_bytes());
        };
        num(&mut h, 100, 8, if kind == Kind::Dir { 0o755 } else { 0o644 });
        num(&mut h, 108, 8, 0);
        num(&mut h, 116, 8, 0);
        num(&mut h, 124, 12, size as u64);
        num(&mut h, 136, 12, 0); // mtime 0: reproducible archives
        h[156] = if kind == Kind::Dir { b'5' } else { b'0' };
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
        let sum = checksum(&h);
        let s = alloc::format!("{sum:06o}\0 ");
        h[148..156].copy_from_slice(s.as_bytes());
        self.buf.extend_from_slice(&h);
        Ok(())
    }

    pub fn dir(&mut self, path: &str) -> Result<(), WriteError> {
        self.header(path, Kind::Dir, 0)
    }

    pub fn file(&mut self, path: &str, data: &[u8]) -> Result<(), WriteError> {
        self.header(path, Kind::File, data.len())?;
        self.buf.extend_from_slice(data);
        let pad = data.len().div_ceil(BLOCK) * BLOCK - data.len();
        self.buf.resize(self.buf.len() + pad, 0);
        Ok(())
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.buf.resize(self.buf.len() + 2 * BLOCK, 0);
        self.buf
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::vec;

    fn sample() -> Vec<u8> {
        let mut w = Writer::new();
        w.dir("roms").unwrap();
        w.file("roms/kernal.bin", &[1, 2, 3]).unwrap();
        w.file("/config/empty", &[]).unwrap();
        w.file("exact", &[7u8; 512]).unwrap();
        let long = alloc::format!("{}/{}", "d".repeat(120), "f".repeat(90));
        w.file(&long, b"long").unwrap();
        w.finish()
    }

    #[test]
    fn round_trip() {
        let ar = sample();
        assert_eq!(ar.len() % BLOCK, 0);
        let e = parse(&ar).unwrap();
        assert_eq!(e.len(), 5);
        assert_eq!((e[0].path.as_str(), e[0].kind), ("roms", Kind::Dir));
        assert_eq!((e[1].path.as_str(), e[1].data), ("roms/kernal.bin", &[1u8, 2, 3][..]));
        assert_eq!((e[2].path.as_str(), e[2].data.len()), ("config/empty", 0));
        assert_eq!(e[3].data, &[7u8; 512][..]);
        assert_eq!(e[4].path.len(), 211);
        assert_eq!(e[4].data, b"long");
    }

    #[test]
    fn gnu_tar_reads_our_archives() {
        // Cross-check with the system tar where available (host only).
        let dir = std::env::temp_dir().join(alloc::format!("ustar-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ar = dir.join("a.tar");
        std::fs::write(&ar, sample()).unwrap();
        let Ok(out) = std::process::Command::new("tar").arg("-tf").arg(&ar).output() else { return };
        let list = std::string::String::from_utf8(out.stdout).unwrap();
        assert!(out.status.success(), "{list}");
        assert!(list.contains("roms/kernal.bin") && list.contains(&"f".repeat(90)), "{list}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_archives_are_rejected_not_misread() {
        let ar = sample();
        let mut bad = ar.clone();
        bad[0] ^= 1; // name byte: checksum no longer matches
        assert_eq!(parse(&bad), Err(Error::Checksum(0)));
        let mut bad = ar.clone();
        bad[257] = b'x';
        assert_eq!(parse(&bad), Err(Error::NotUstar(0)));
        // Truncated in the middle of a header, and in the middle of file data.
        assert_eq!(parse(&ar[..4 * BLOCK + 100]), Err(Error::Truncated(4 * BLOCK)));
        assert_eq!(parse(&ar[..5 * BLOCK + 100]), Err(Error::Truncated(4 * BLOCK)));
        // Size field claims more than the archive holds.
        let mut bad = ar.clone();
        let off = BLOCK; // header of roms/kernal.bin
        bad[off + 124..off + 135].copy_from_slice(b"77777777777");
        let sum = checksum(&bad[off..off + BLOCK]);
        bad[off + 148..off + 156].copy_from_slice(alloc::format!("{sum:06o}\0 ").as_bytes());
        assert_eq!(parse(&bad), Err(Error::Truncated(off)));
        // Symlink type: unsupported, reported.
        let mut bad = ar.clone();
        bad[off + 156] = b'2';
        let sum = checksum(&bad[off..off + BLOCK]);
        bad[off + 148..off + 156].copy_from_slice(alloc::format!("{sum:06o}\0 ").as_bytes());
        assert_eq!(parse(&bad), Err(Error::Unsupported(off, b'2')));
        // Empty archive / just the end marker: no entries.
        assert_eq!(parse(&[]), Ok(vec![]));
        assert_eq!(parse(&[0u8; 1024]), Ok(vec![]));
    }

    #[test]
    fn names_that_cannot_be_split_are_refused() {
        let mut w = Writer::new();
        assert!(matches!(w.file(&"x".repeat(101), b""), Err(WriteError::NameTooLong(_))));
    }
}
