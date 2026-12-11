//! The Commodore ROM files VICE 3.10 uses for x64sc, recognised by their
//! content (ADR 0035). VICEBOOT does not ship them: the user copies the `C64`
//! and `DRIVES` folders of VICE for Windows into `roms` on the stick, and the
//! kernel puts every file it recognises where VICE looks for it.
//!
//! Recognised by SHA-1, not by name: a file renamed on the way (8.3 names,
//! `kernal.rom`) still counts, and a file with a known name but other content
//! is reported as damaged instead of giving a C64 that misbehaves.

#![no_std]

/// Where VICE looks for a ROM: `<system dir>/C64/` or `<system dir>/DRIVES/`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    C64,
    Drives,
}

impl Dir {
    pub fn name(self) -> &'static str {
        match self {
            Dir::C64 => "C64",
            Dir::Drives => "DRIVES",
        }
    }
}

#[derive(PartialEq, Eq, Debug)]
pub struct Rom {
    /// VICE's file name.
    pub name: &'static str,
    pub size: usize,
    /// SHA-1 as lower-case hex.
    pub sha1: &'static str,
    pub dir: Dir,
}

const fn rom(name: &'static str, size: usize, sha1: &'static str, dir: Dir) -> Rom {
    Rom { name, size, sha1, dir }
}

/// Every ROM file of VICE 3.10's `data/C64` and `data/DRIVES` (which VICE's
/// Windows zips contain as `C64\` and `DRIVES\`, `make-bindist_win32.sh`).
/// The CRC32s of the first five (KERNAL dbe3e7c7, BASIC f833d117, CHARGEN
/// ec4272ee, 1541 57224cde, 1541-II 899fa3c5) are the commonly published ones
/// for these revisions; the others are VICE's files as shipped.
pub const KNOWN: &[Rom] = &[
    rom("kernal-901227-03.bin", 8192, "1d503e56df85a62fee696e7618dc5b4e781df1bb", Dir::C64),
    rom("basic-901226-01.bin", 8192, "79015323128650c742a3694c9429aa91f355905e", Dir::C64),
    rom("chargen-901225-01.bin", 4096, "adc7c31e18c7c7413d54802ef2f4193da14711aa", Dir::C64),
    rom("dos1541-325302-01+901229-05.bin", 16384, "ab16f56989b27d89babe5f89c5a8cb3da71a82f0", Dir::Drives),
    rom("dos1541ii-251968-03.bin", 16384, "d3b78c3dbac55f5199f33f3fe0036439811f7fb3", Dir::Drives),
    // Other C64 models (x64sc's model menu): old KERNALs, SX-64, Japanese, ...
    rom("chargen-906143-02.bin", 4096, "0fad19dbcdb12461c99657b2979dbb5c2e47b527", Dir::C64),
    rom("kernal-251104-04.bin", 8192, "aa136e91ecf3c5ac64f696b3dbcbfc5ba0871c98", Dir::C64),
    rom("kernal-390852-01.bin", 8192, "3ad6cc1837c679a11f551ad1cf1a32dd84ace719", Dir::C64),
    rom("kernal-901227-01.bin", 8192, "87cc04d61fc748b82df09856847bb5c2754a2033", Dir::C64),
    rom("kernal-901227-02.bin", 8192, "0e2e4ee3f2d41f00bed72f9ab588b83e306fdb13", Dir::C64),
    rom("kernal-901246-01.bin", 8192, "6c4fa9465f6091b174df27dfe679499df447503c", Dir::C64),
    rom("kernal-906145-02.bin", 8192, "4ff0f11e80f4b57430d8f0c3799ed0f0e0f4565d", Dir::C64),
    // Other drives.
    rom("dos1001-901887+8-01.bin", 16384, "d50b093828888146596f17ae0df9ef3dfde71b05", Dir::Drives),
    rom("dos1540-325302+3-01.bin", 16384, "3477c14e0c79faa445224dad16534f04ed143e44", Dir::Drives),
    rom("dos1551-318008-01.bin", 16384, "fae3c788ad9a6cc2dbdfbcf6c0264b2ca921d55e", Dir::Drives),
    rom("dos1570-315090-01.bin", 32768, "5fc06dc82ff6840f183bd43a4d9b8a16956b2f56", Dir::Drives),
    rom("dos1571-310654-05.bin", 32768, "f1be619c106641a685f6609e4d43d6fc9eac1e70", Dir::Drives),
    rom("dos1571cr-318047-01.bin", 32768, "14ee7a0fb7e1c59c51fbf781f944387037daa3ee", Dir::Drives),
    rom("dos1581-318045-02.bin", 32768, "01228eae6f066bd9b7b2b6a7fa3f667e41dad393", Dir::Drives),
    rom("dos2031-901484-03+05.bin", 16384, "c53e180a96649ceb3f421739e8dc66faba7cba44", Dir::Drives),
    rom("dos2040-901468-06+07.bin", 8192, "e37b3bfd801eb19dea50cf8b4a6af8613c3520d3", Dir::Drives),
    rom("dos3040-901468-11-13.bin", 12288, "02bd4b0c8508b3874b95799a9a63caf369c837de", Dir::Drives),
    rom("dos4040-901468-14-16.bin", 12288, "245abbe76581558d270cdbb6fe55f56748403d8e", Dir::Drives),
    rom("dos9000-300516+7-revC.bin", 16384, "c48df2cbb0eea656c3243df7ea8bfefcd171b8e8", Dir::Drives),
];

/// What x64sc needs to start (its default C64 PAL model).
pub const REQUIRED: [&str; 3] = ["kernal-901227-03.bin", "basic-901226-01.bin", "chargen-901225-01.bin"];
/// The drive VICE emulates by default on unit 8.
pub const DRIVE_DEFAULT: &str = "dos1541-325302-01+901229-05.bin";
/// Larger files are not ROMs VICE loads for x64sc (the biggest is 32 KiB;
/// own drive ROMs such as JiffyDOS variants are at most this).
pub const MAX_SIZE: usize = 64 * 1024;

/// What a file is.
#[derive(PartialEq, Eq, Debug)]
pub enum Kind {
    /// One of `KNOWN`, by content (whatever its name).
    Known(&'static Rom),
    /// The name of one of `KNOWN`, but other content: wrong revision or damaged.
    Damaged(&'static Rom),
    /// Not one of VICE's files, but a `.bin` in a `C64`/`DRIVES` folder or
    /// named like a C64 or drive ROM (the user's own ROMs, e.g. JiffyDOS):
    /// used as is under its own name.
    Other(Dir),
    /// Not a ROM (palettes, keymaps, documents, ...): ignored.
    Ignored,
}

fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).all(|(x, y)| x.eq_ignore_ascii_case(&y))
}

fn starts_ignore_case(s: &str, p: &str) -> bool {
    s.len() >= p.len() && eq_ignore_case(&s[..p.len()], p)
}

fn ends_ignore_case(s: &str, p: &str) -> bool {
    s.len() >= p.len() && s.is_char_boundary(s.len() - p.len()) && eq_ignore_case(&s[s.len() - p.len()..], p)
}

/// Classifies a file found in the stick's `roms` folder: `name` is its file
/// name, `folder` the name of the folder it is in (`C64`, `DRIVES`, ...), or
/// `""` for files directly in `roms`.
///
/// A VICE ROM is recognised by its content wherever it is. The rules by name
/// (damaged copy, other ROM) apply only in `C64`, `DRIVES` and `roms` itself:
/// a whole VICE folder copied into `roms` also has `C128`, `PLUS4`, `VIC20`
/// ..., whose `kernal-*.bin` and `basic-*.bin` are not C64 ROMs.
pub fn classify(name: &str, folder: &str, data: &[u8]) -> Kind {
    if data.len() > MAX_SIZE {
        return Kind::Ignored;
    }
    let digest = hex(&sha1(data));
    if let Some(r) = KNOWN.iter().find(|r| r.size == data.len() && r.sha1 == digest.as_str()) {
        return Kind::Known(r);
    }
    if !(folder.is_empty() || eq_ignore_case(folder, "C64") || eq_ignore_case(folder, "DRIVES")) {
        return Kind::Ignored;
    }
    if let Some(r) = KNOWN.iter().find(|r| eq_ignore_case(r.name, name)) {
        return Kind::Damaged(r);
    }
    if !ends_ignore_case(name, ".bin") {
        return Kind::Ignored;
    }
    if eq_ignore_case(folder, "C64") || starts_ignore_case(name, "kernal") || starts_ignore_case(name, "basic") || starts_ignore_case(name, "chargen") {
        Kind::Other(Dir::C64)
    } else if eq_ignore_case(folder, "DRIVES") || starts_ignore_case(name, "dos") {
        Kind::Other(Dir::Drives)
    } else {
        Kind::Ignored
    }
}

/// SHA-1 as 40 lower-case hex digits.
pub struct Hex([u8; 40]);

impl Hex {
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0).unwrap()
    }
}

pub fn hex(d: &[u8; 20]) -> Hex {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut out = [0u8; 40];
    for (i, b) in d.iter().enumerate() {
        out[2 * i] = H[(b >> 4) as usize];
        out[2 * i + 1] = H[(b & 15) as usize];
    }
    Hex(out)
}

/// SHA-1 (FIPS 180-4). Used only to recognise files, not for security.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut block = [0u8; 64];
    let bits = (data.len() as u64).wrapping_mul(8);
    let mut chunks = data.chunks_exact(64);
    for c in &mut chunks {
        block.copy_from_slice(c);
        compress(&mut h, &block);
    }
    let rest = chunks.remainder();
    block = [0u8; 64];
    block[..rest.len()].copy_from_slice(rest);
    block[rest.len()] = 0x80;
    if rest.len() >= 56 {
        compress(&mut h, &block);
        block = [0u8; 64];
    }
    block[56..].copy_from_slice(&bits.to_be_bytes());
    compress(&mut h, &block);
    let mut out = [0u8; 20];
    for (i, w) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&w.to_be_bytes());
    }
    out
}

fn compress(h: &mut [u32; 5], block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *h;
    for (i, wi) in w.iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
            20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
            _ => (b ^ c ^ d, 0xCA62_C1D6),
        };
        let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = t;
    }
    for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
        *x = x.wrapping_add(y);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    #[test]
    fn sha1_matches_the_fips_examples() {
        assert_eq!(hex(&sha1(b"abc")).as_str(), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&sha1(b"")).as_str(), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(&sha1(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")).as_str(),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        let million = std::vec![b'a'; 1_000_000];
        assert_eq!(hex(&sha1(&million)).as_str(), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
        // lengths around the padding boundary
        for n in 54..=66 {
            let d: Vec<u8> = (0..n as u8).collect();
            assert_eq!(sha1(&d).len(), 20);
        }
    }

    #[test]
    fn files_are_recognised_by_content_not_name() {
        // No ROMs in the repository: a fake table entry can't be built, so check
        // the rules with what doesn't need one.
        let junk = [0u8; 8192];
        assert_eq!(classify("kernal-901227-03.bin", "C64", &junk), Kind::Damaged(&KNOWN[0]));
        assert_eq!(classify("KERNAL-901227-03.BIN", "", &junk), Kind::Damaged(&KNOWN[0]));
        // Other machines' folders of a whole VICE folder: only content counts.
        assert_eq!(classify("basic-318006-01.bin", "PLUS4", &junk), Kind::Ignored);
        assert_eq!(classify("kernal-901227-03.bin", "C64DTV", &junk), Kind::Ignored);
        assert_eq!(classify("kernal-318020-05.bin", "c128", &junk), Kind::Ignored);
        assert_eq!(classify("jiffydos-c64.bin", "C64", &junk), Kind::Other(Dir::C64));
        assert_eq!(classify("jiffydos1541.bin", "DRIVES", &junk), Kind::Other(Dir::Drives));
        assert_eq!(classify("dos1541-jiffy.bin", "", &junk), Kind::Other(Dir::Drives));
        assert_eq!(classify("jiffydos-c64.bin", "c64", &junk), Kind::Other(Dir::C64));
        assert_eq!(classify("default.vpl", "C64", &junk), Kind::Ignored);
        assert_eq!(classify("readme.bin", "", &junk), Kind::Ignored);
        assert_eq!(classify("kernal-901227-03.bin", "C64", &[0u8; MAX_SIZE + 1]), Kind::Ignored);
    }

    /// The real files when the checkout has them (VICE's source tree carries
    /// them in `vice/data`, git-ignored): each one is recognised under any name.
    #[test]
    fn the_table_matches_vices_files() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vice/data");
        let mut seen = 0;
        for r in KNOWN {
            let Ok(data) = std::fs::read(root.join(r.dir.name()).join(r.name)) else { continue };
            assert_eq!(classify("renamed.rom", "PLUS4", &data), Kind::Known(r), "{}", r.name);
            seen += 1;
        }
        std::eprintln!("checked {seen} of {} ROMs from vice/data", KNOWN.len());
    }

    /// A whole VICE folder copied into `roms` (README: "you can copy the whole
    /// folder"): every file of `vice/data`, all machines, with its folder.
    /// The C64 and DRIVES ROMs are recognised, nothing is "damaged", and no
    /// other machine's ROM is taken for a C64 one.
    #[test]
    fn a_whole_vice_folder_gives_exactly_the_c64_and_drive_roms() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vice/data");
        let Ok(machines) = std::fs::read_dir(&root) else { return };
        let mut known = std::collections::BTreeSet::new();
        let mut files = 0;
        for m in machines.flatten().filter(|e| e.path().is_dir()) {
            let folder = m.file_name().to_string_lossy().into_owned();
            for f in std::fs::read_dir(m.path()).unwrap().flatten().filter(|e| e.path().is_file()) {
                let name = f.file_name().to_string_lossy().into_owned();
                let data = std::fs::read(f.path()).unwrap();
                files += 1;
                match classify(&name, &folder, &data) {
                    Kind::Known(r) => {
                        known.insert(r.name);
                    }
                    Kind::Ignored => {}
                    k => panic!("{folder}/{name}: {k:?}"),
                }
            }
        }
        if known.is_empty() {
            return; // no ROMs in this checkout
        }
        let all: std::collections::BTreeSet<_> = KNOWN.iter().map(|r| r.name).collect();
        assert_eq!(known, all, "of {files} files");
    }
}
