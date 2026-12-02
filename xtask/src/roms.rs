//! ROM images for the ramdisk (Phase 4a). ROMs are copyrighted and git-ignored
//! (`roms/README.md`); the owner puts them into `roms/`. Files with a known name
//! must match the original Commodore revision exactly: a wrong or damaged ROM
//! would give a C64 that misbehaves in subtle ways, so the build stops instead.

use std::path::Path;
use std::process::Command;

use crate::util::{R, output};

/// (file name, size, SHA-1). Values from the ROM files of VICE 3.10 (`vice/data`);
/// their CRC32s (KERNAL dbe3e7c7, BASIC f833d117, CHARGEN ec4272ee,
/// 1541 57224cde, 1541-II 899fa3c5) are the commonly published ones for these revisions.
pub const KNOWN: &[(&str, u64, &str)] = &[
    ("kernal-901227-03.bin", 8192, "1d503e56df85a62fee696e7618dc5b4e781df1bb"),
    ("basic-901226-01.bin", 8192, "79015323128650c742a3694c9429aa91f355905e"),
    ("chargen-901225-01.bin", 4096, "adc7c31e18c7c7413d54802ef2f4193da14711aa"),
    ("dos1541-325302-01+901229-05.bin", 16384, "ab16f56989b27d89babe5f89c5a8cb3da71a82f0"),
    ("dos1541ii-251968-03.bin", 16384, "d3b78c3dbac55f5199f33f3fe0036439811f7fb3"),
    // Other drives (added 2026-12-02, docs/vice-features.md §6): the files of
    // VICE 3.10's data/DRIVES as shipped; not cross-checked against other sources.
    ("dos1540-325302+3-01.bin", 16384, "3477c14e0c79faa445224dad16534f04ed143e44"),
    ("dos1570-315090-01.bin", 32768, "5fc06dc82ff6840f183bd43a4d9b8a16956b2f56"),
    ("dos1571-310654-05.bin", 32768, "f1be619c106641a685f6609e4d43d6fc9eac1e70"),
    ("dos1581-318045-02.bin", 32768, "01228eae6f066bd9b7b2b6a7fa3f667e41dad393"),
    ("dos2031-901484-03+05.bin", 16384, "c53e180a96649ceb3f421739e8dc66faba7cba44"),
    ("dos2040-901468-06+07.bin", 8192, "e37b3bfd801eb19dea50cf8b4a6af8613c3520d3"),
    ("dos3040-901468-11-13.bin", 12288, "02bd4b0c8508b3874b95799a9a63caf369c837de"),
    ("dos4040-901468-14-16.bin", 12288, "245abbe76581558d270cdbb6fe55f56748403d8e"),
    ("dos1001-901887+8-01.bin", 16384, "d50b093828888146596f17ae0df9ef3dfde71b05"),
    ("dos9000-300516+7-revC.bin", 16384, "c48df2cbb0eea656c3243df7ea8bfefcd171b8e8"),
];

/// Checks a file from `roms/`. Ok(true): known and verified; Ok(false): unknown
/// name (included as is); Err: known name, wrong content.
pub fn verify(path: &Path) -> R<bool> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(&(_, size, sha)) = KNOWN.iter().find(|k| k.0 == name) else { return Ok(false) };
    let len = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    if len != size {
        return Err(format!("roms/{name}: {len} bytes, the original is {size} bytes"));
    }
    let out = output(Command::new("sha1sum").arg(path))?;
    let got = out.split_whitespace().next().unwrap_or("");
    if got != sha {
        return Err(format!("roms/{name}: SHA-1 {got}, the original revision is {sha} (wrong or damaged ROM)"));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VICE's own copies (local only, git-ignored) must pass; a one-byte change must not.
    #[test]
    fn vice_roms_verify_and_damaged_copies_fail() {
        let root = crate::util::root();
        let dirs = [root.join("vice/data/C64"), root.join("vice/data/DRIVES")];
        let tmp = std::env::temp_dir().join(format!("viceboot-romtest-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let mut checked = 0;
        for &(name, _, _) in KNOWN {
            let Some(src) = dirs.iter().map(|d| d.join(name)).find(|p| p.exists()) else { continue };
            assert_eq!(verify(&src), Ok(true), "{name}");
            let mut data = std::fs::read(&src).unwrap();
            data[100] ^= 1;
            let bad = tmp.join(name);
            std::fs::write(&bad, &data).unwrap();
            assert!(verify(&bad).unwrap_err().contains("wrong or damaged"), "{name}");
            data.pop();
            std::fs::write(&bad, &data).unwrap();
            assert!(verify(&bad).unwrap_err().contains("bytes"), "{name}");
            checked += 1;
        }
        assert_eq!(verify(&tmp.join("something-else.bin")), Ok(false));
        let _ = std::fs::remove_dir_all(&tmp);
        eprintln!("checked {checked} ROMs from vice/data");
    }
}
