//! Disks for the 1541: writes and reads `.d64` files, which hold the 683 blocks of a
//! floppy disk one after the other.
//!
//! A disk has 35 tracks, rings around the middle. The outer ones are longer and have more
//! blocks of 256 bytes. Track 18, in the middle of the way, holds the directory and the map
//! of the free blocks (BAM). Each block begins with the track and sector of the next one, so
//! a file is a chain with 254 bytes of data per link.
//!
//! The files are laid out as the drive itself would do it: as near to track 18 as possible,
//! and with 10 sectors between one block of a file and the next. The disk turns on while
//! the drive sends a block to the C64; with the next block right behind the first one, it
//! would have to wait for a whole turn every time.

use crate::R;

/// Blocks a program may use: all 683 but the 19 of track 18.
pub const BLOCKS: usize = 664;
const TRACKS: u8 = 35;
const DIR_TRACK: u8 = 18;
/// Sectors from one block to the next: of a file, and of the directory (as the 1541).
const FILE_INTERLEAVE: u8 = 10;
const DIR_INTERLEAVE: u8 = 3;

/// What kind of file the directory shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Data (`c64::file`'s files).
    Seq = 0x81,
    /// A program.
    Prg = 0x82,
    /// Your own kind of file.
    Usr = 0x83,
}

impl Kind {
    pub fn parse(s: &str) -> R<Kind> {
        match s.to_ascii_lowercase().as_str() {
            "seq" => Ok(Kind::Seq),
            "prg" => Ok(Kind::Prg),
            "usr" => Ok(Kind::Usr),
            _ => Err(format!("\"{s}\" is no file type of the C64; there are seq (data), prg (programs) and usr")),
        }
    }
}

/// Blocks on a track.
pub fn sectors(track: u8) -> u8 {
    match track {
        1..=17 => 21,
        18..=24 => 19,
        25..=30 => 18,
        _ => 17,
    }
}

/// Where a block is in the `.d64` file.
pub fn offset(track: u8, sector: u8) -> usize {
    let before: usize = (1..track).map(|t| sectors(t) as usize).sum();
    (before + sector as usize) * 256
}

/// A name as the disk stores it. Small letters become the codes the C64 shows as its normal
/// letters, as `c64::file` does: `file::load("scores", ..)` finds a file named `scores`.
pub fn petscii(name: &str) -> R<Vec<u8>> {
    name.chars()
        .map(|c| match c {
            'a'..='z' => Ok(c as u8 - 0x20),
            'A'..='Z' => Ok(c as u8 + 0x80),
            ' '..='_' => Ok(c as u8),
            _ => Err(format!("the name \"{name}\" has a character the C64 doesn't know: '{c}'")),
        })
        .collect()
}

/// A disk that is being filled.
pub struct Disk {
    image: Vec<u8>,
    /// Files so far, for the directory.
    files: Vec<Vec<u8>>,
}

impl Disk {
    /// An empty, formatted disk. The name has up to 16 characters, the ID two (it stands
    /// behind the name in the directory).
    pub fn new(name: &str, id: &str) -> R<Disk> {
        let (n, i) = (petscii(name)?, petscii(id)?);
        if n.len() > 16 {
            return Err(format!("the disk name \"{name}\" has {} characters, 16 fit", n.len()));
        }
        if i.len() != 2 {
            return Err(format!("the disk ID \"{id}\" must have 2 characters"));
        }
        let mut image = vec![0u8; offset(TRACKS + 1, 0)];
        let b = offset(DIR_TRACK, 0);
        image[b..b + 3].copy_from_slice(&[DIR_TRACK, 1, b'A']); // the directory, DOS version
        for t in 1..=TRACKS {
            let all = (1u32 << sectors(t)) - 1;
            image[b + 4 * t as usize] = sectors(t);
            image[b + 4 * t as usize + 1..][..3].copy_from_slice(&all.to_le_bytes()[..3]);
        }
        // Name, ID and "2A", with shifted spaces around them.
        image[b + 0x90..b + 0xAB].fill(0xA0);
        image[b + 0x90..][..n.len()].copy_from_slice(&n);
        image[b + 0xA2..][..2].copy_from_slice(&i);
        image[b + 0xA5..][..2].copy_from_slice(b"2A");
        image[offset(DIR_TRACK, 1) + 1] = 0xFF; // the last block of the directory, all of it used
        let mut d = Disk { image, files: Vec::new() };
        d.take(DIR_TRACK, 0);
        d.take(DIR_TRACK, 1);
        Ok(d)
    }

    fn is_free(&self, t: u8, s: u8) -> bool {
        self.image[offset(DIR_TRACK, 0) + 4 * t as usize + 1 + s as usize / 8] & (1 << (s % 8)) != 0
    }

    fn take(&mut self, t: u8, s: u8) {
        assert!(self.is_free(t, s), "block {t}/{s} twice");
        let e = offset(DIR_TRACK, 0) + 4 * t as usize;
        self.image[e] -= 1;
        self.image[e + 1 + s as usize / 8] &= !(1 << (s % 8));
    }

    /// Free blocks, as the directory shows them.
    pub fn free(&self) -> usize {
        let b = offset(DIR_TRACK, 0);
        (1..=TRACKS).filter(|t| *t != DIR_TRACK).map(|t| self.image[b + 4 * t as usize] as usize).sum()
    }

    /// The first free block of a track at `from` or behind it, then from the start.
    fn on_track(&self, t: u8, from: u8) -> Option<(u8, u8)> {
        let n = sectors(t);
        (0..n).map(|i| (from + i) % n).find(|s| self.is_free(t, *s)).map(|s| (t, s))
    }

    /// The next block of a file: on the same track, else on the nearest track to the
    /// directory that has one: 17, 19, 16, 20, ...
    fn next_block(&mut self, last: Option<(u8, u8)>) -> Option<(u8, u8)> {
        let same = last.and_then(|(t, s)| self.on_track(t, (s + FILE_INTERLEAVE) % sectors(t)));
        let found = same.or_else(|| (1..DIR_TRACK).flat_map(|d| [DIR_TRACK - d, DIR_TRACK + d]).filter(|t| *t <= TRACKS).find_map(|t| self.on_track(t, 0)))?;
        self.take(found.0, found.1);
        Some(found)
    }

    /// Writes a file and gives its length in blocks. A program (`Kind::Prg`) begins with
    /// its load address, as in a `.prg` file.
    pub fn add(&mut self, name: &str, kind: Kind, data: &[u8]) -> R<usize> {
        let n = petscii(name)?;
        if n.is_empty() || n.len() > 16 {
            return Err(format!("the file name \"{name}\" has {} characters; it needs 1 to 16", n.len()));
        }
        // The drive's commands give these a meaning.
        if let Some(c) = name.chars().find(|c| "*?,:=\"$@#".contains(*c)) {
            return Err(format!("the file name \"{name}\" has a '{c}' in it, which the disk drive takes for a command"));
        }
        if self.files.contains(&n) {
            return Err(format!("there are two files named \"{name}\" for the disk"));
        }
        let need = data.len().div_ceil(254).max(1);
        if need > self.free() {
            return Err(format!("the disk is full: \"{name}\" needs {need} blocks, {} of {BLOCKS} are free", self.free()));
        }
        // The directory first: it can be full, too.
        let entry = self.dir_entry().ok_or("the directory is full: a disk holds 144 files")?;
        let mut chunks = data.chunks(254).peekable();
        let first = self.next_block(None).expect("checked: enough blocks");
        let mut at = first;
        loop {
            let chunk = chunks.next().unwrap_or(&[]);
            let o = offset(at.0, at.1);
            self.image[o + 2..][..chunk.len()].copy_from_slice(chunk);
            if chunks.peek().is_none() {
                // The last block: no next track, then the index of the last byte.
                self.image[o] = 0;
                self.image[o + 1] = chunk.len() as u8 + 1;
                break;
            }
            let next = self.next_block(Some(at)).expect("checked: enough blocks");
            (self.image[o], self.image[o + 1]) = next;
            at = next;
        }
        let e = &mut self.image[entry..][..32];
        e[2] = kind as u8;
        (e[3], e[4]) = first;
        e[5..21].fill(0xA0);
        e[5..][..n.len()].copy_from_slice(&n);
        e[30..32].copy_from_slice(&(need as u16).to_le_bytes());
        self.files.push(n);
        Ok(need)
    }

    /// The place for one more directory entry: 8 per block, and a new block when the last
    /// one is full.
    fn dir_entry(&mut self) -> Option<usize> {
        let mut s = 1;
        loop {
            let o = offset(DIR_TRACK, s);
            if let Some(i) = (0..8).find(|i| self.image[o + 32 * i + 2] == 0) {
                return Some(o + 32 * i);
            }
            if self.image[o] == 0 {
                let next = self.on_track(DIR_TRACK, (s + DIR_INTERLEAVE) % sectors(DIR_TRACK))?;
                self.take(next.0, next.1);
                (self.image[o], self.image[o + 1]) = next;
                self.image[offset(next.0, next.1) + 1] = 0xFF;
            }
            s = self.image[o + 1];
        }
    }

    /// The contents of the `.d64` file.
    pub fn image(self) -> Vec<u8> {
        self.image
    }
}

/// Follows the links of a chain of blocks.
fn chain(img: &[u8], mut t: u8, mut s: u8) -> Vec<&[u8]> {
    let mut v = Vec::new();
    // At most all 683 blocks: a broken chain could be a circle.
    for _ in 0..683 {
        if t == 0 || t > TRACKS || s >= sectors(t) {
            break;
        }
        let b = &img[offset(t, s)..][..256];
        v.push(b);
        (t, s) = (b[0], b[1]);
    }
    v
}

/// A file on a disk: its type byte (`$81` SEQ, `$82` PRG; without bit 7 it was never
/// closed) and its contents. The name as the disk has it, in PETSCII.
pub fn read(img: &[u8], name: &[u8]) -> Option<(u8, Vec<u8>)> {
    let mut want = [0xA0u8; 16];
    want.get_mut(..name.len())?.copy_from_slice(name);
    for b in chain(img, DIR_TRACK, 1) {
        for e in b.as_chunks::<32>().0 {
            if e[2] != 0 && e[5..21] == want {
                let mut data = Vec::new();
                for d in chain(img, e[3], e[4]) {
                    data.extend_from_slice(if d[0] != 0 { &d[2..] } else { &d[2..(d[1] as usize + 1).max(2)] });
                }
                return Some((e[2], data));
            }
        }
    }
    None
}

/// Marks blocks as used until only `left` are free: a nearly full disk, for tests.
pub fn fill(img: &mut [u8], left: usize) {
    let bam = offset(DIR_TRACK, 0);
    let mut free = 0;
    for t in (1..=TRACKS).filter(|t| *t != DIR_TRACK) {
        let e = bam + 4 * t as usize;
        for s in 0..sectors(t) as usize {
            let bit = 1u8 << (s % 8);
            if img[e + 1 + s / 8] & bit != 0 {
                free += 1;
                if free > left {
                    img[e + 1 + s / 8] &= !bit;
                    img[e] -= 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What VALIDATE does: every block belongs to exactly one chain, and the map of the
    /// free blocks says the same.
    fn check(img: &[u8]) {
        let bam = offset(18, 0);
        let mut used = std::collections::HashSet::from([(18u8, 0u8)]);
        let mut follow = |mut t: u8, mut s: u8| {
            let mut n = 0u16;
            while t != 0 {
                assert!(used.insert((t, s)), "block {t}/{s} in two files");
                let b = &img[offset(t, s)..];
                (t, s) = (b[0], b[1]);
                n += 1;
            }
            n
        };
        follow(18, 1);
        for b in chain(img, 18, 1) {
            for e in b.as_chunks::<32>().0.iter().filter(|e| e[2] != 0) {
                assert_eq!(follow(e[3], e[4]), u16::from_le_bytes([e[30], e[31]]), "length in the directory");
            }
        }
        for t in 1..=35u8 {
            let e = bam + 4 * t as usize;
            let mut free = 0;
            for s in 0..24u8 {
                let bit = img[e + 1 + s as usize / 8] >> (s % 8) & 1 == 1;
                assert_eq!(bit, s < sectors(t) && !used.contains(&(t, s)), "map of {t}/{s}");
                free += bit as u8;
            }
            assert_eq!(img[e], free, "free blocks of track {t}");
        }
    }

    fn bytes(n: usize, seed: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 31 + i / 254 + seed) as u8).collect()
    }

    #[test]
    fn sizes_of_a_disk() {
        assert_eq!(offset(36, 0), 174_848);
        let d = Disk::new("empty", "01").unwrap();
        assert_eq!(d.free(), BLOCKS);
        let img = d.image();
        check(&img);
        assert_eq!(&img[offset(18, 0) + 0x90..][..6], b"EMPTY\xA0");
        assert_eq!(&img[offset(18, 0) + 0xA2..][..5], b"01\xA02A");
    }

    /// Lengths around the ends of blocks, read back.
    #[test]
    fn files_come_back() {
        let lengths = [0, 1, 253, 254, 255, 507, 508, 509, 5_334, 5_335, 40_000];
        let mut d = Disk::new("test", "ab").unwrap();
        for (i, n) in lengths.iter().enumerate() {
            assert_eq!(d.add(&format!("file {i}"), Kind::Seq, &bytes(*n, i)).unwrap(), n.div_ceil(254).max(1));
        }
        let img = d.image();
        check(&img);
        for (i, n) in lengths.iter().enumerate() {
            assert_eq!(read(&img, &petscii(&format!("file {i}")).unwrap()), Some((0x81, bytes(*n, i))), "{n} bytes");
        }
        assert_eq!(read(&img, b"FILE"), None);
        assert_eq!(read(&img, b"A NAME THAT IS TOO LONG"), None);
    }

    /// All 664 blocks and not one more.
    #[test]
    fn the_whole_disk() {
        let mut d = Disk::new("full", "ab").unwrap();
        let all = bytes(BLOCKS * 254, 7);
        let mut more = all.clone();
        more.push(0);
        assert!(d.add("big", Kind::Prg, &more).unwrap_err().contains("needs 665 blocks, 664 of 664 are free"));
        assert_eq!(d.add("big", Kind::Prg, &all).unwrap(), BLOCKS);
        assert!(d.add("one", Kind::Prg, &[0]).unwrap_err().contains("the disk is full"));
        let img = d.image();
        check(&img);
        assert_eq!(read(&img, &petscii("big").unwrap()).unwrap().1, all);
    }

    #[test]
    fn the_whole_directory() {
        let mut d = Disk::new("many", "ab").unwrap();
        for i in 0..144 {
            d.add(&format!("{i}"), Kind::Usr, &[i]).unwrap();
        }
        assert!(d.add("144", Kind::Usr, &[0]).unwrap_err().contains("144 files"));
        let img = d.image();
        check(&img);
        assert_eq!(read(&img, b"143"), Some((0x83, vec![143])));
    }

    #[test]
    fn the_layout_is_the_drives() {
        let mut d = Disk::new("x", "ab").unwrap();
        d.add("f", Kind::Prg, &bytes(254 * 3, 0)).unwrap();
        let img = d.image();
        let e = offset(18, 1);
        assert_eq!(&img[e + 2..e + 5], &[0x82, 17, 0]);
        assert_eq!(&img[offset(17, 0)..][..2], &[17, 10]);
        assert_eq!(&img[offset(17, 10)..][..2], &[17, 20]);
        assert_eq!(&img[offset(17, 20)..][..2], &[0, 255]);
    }

    #[test]
    fn names() {
        assert_eq!(petscii("Hi 5").unwrap(), [0xC8, b'I', b' ', b'5']);
        assert!(petscii("ä").is_err());
        let mut d = Disk::new("x", "ab").unwrap();
        d.add("a", Kind::Seq, &[]).unwrap();
        assert!(d.add("a", Kind::Prg, &[]).unwrap_err().contains("two files"));
        for bad in ["", "seventeen letters", "a*", "a:b", "ü"] {
            assert!(d.add(bad, Kind::Prg, &[]).is_err(), "{bad}");
        }
        assert!(Disk::new("seventeen letters", "ab").is_err());
        assert!(Disk::new("x", "abc").is_err());
        assert!(Kind::parse("rel").is_err());
    }

    #[test]
    fn filled_up_to_a_rest() {
        let mut d = Disk::new("x", "ab").unwrap();
        d.add("a", Kind::Seq, &bytes(600, 0)).unwrap();
        let mut img = d.image();
        fill(&mut img, 5);
        let b = offset(18, 0);
        let free: usize = (1..=35).filter(|t| *t != 18).map(|t| img[b + 4 * t] as usize).sum();
        let bits: u32 = (1..=35).filter(|t| *t != 18).flat_map(|t| img[b + 4 * t + 1..][..3].to_vec()).map(|b| b.count_ones()).sum();
        assert_eq!((free, bits), (5, 5));
    }
}
