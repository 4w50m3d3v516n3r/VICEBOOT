//! GUID partition table reader (UEFI 2.10 §5.3), Phase 4b, ADR 0013.
//!
//! Strict: header and entry-array CRC32s are checked, LBAs are bounds-checked
//! against the disk. If the primary table (LBA 1) is damaged, the backup table
//! (last LBA) is used, as the UEFI spec requires of firmware.
//!
//! The reader is generic over the block size (512 or 4096 bytes: a GPT's "LBA"
//! is the device's logical block) and over the read function, so it runs on the
//! host (tests against `sgdisk`) and in the kernel (any block device).

#![no_std]

extern crate alloc;

pub mod mbr;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

/// A GUID in its on-disk byte order (first three fields little-endian).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Guid(pub [u8; 16]);

impl Guid {
    /// From the usual text fields (`a-b-c-d0d1-d2..d7`).
    pub const fn from_fields(a: u32, b: u16, c: u16, d: [u8; 8]) -> Guid {
        let a = a.to_le_bytes();
        let b = b.to_le_bytes();
        let c = c.to_le_bytes();
        Guid([a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]])
    }

    pub fn is_zero(&self) -> bool {
        self.0 == [0; 16]
    }
}

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let g = &self.0;
        write!(
            f,
            "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
            u32::from_le_bytes([g[0], g[1], g[2], g[3]]),
            u16::from_le_bytes([g[4], g[5]]),
            u16::from_le_bytes([g[6], g[7]]),
            g[8],
            g[9],
            g[10],
            g[11],
            g[12],
            g[13],
            g[14],
            g[15]
        )
    }
}

impl fmt::Debug for Guid {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// EFI system partition, C12A7328-F81F-11D2-BA4B-00A0C93EC93B.
pub const TYPE_ESP: Guid = Guid::from_fields(0xC12A7328, 0xF81F, 0x11D2, [0xBA, 0x4B, 0x00, 0xA0, 0xC9, 0x3E, 0xC9, 0x3B]);
/// Microsoft basic data, EBD0A0A2-B9E5-4433-87C0-68B6B72699C7.
pub const TYPE_BASIC_DATA: Guid = Guid::from_fields(0xEBD0A0A2, 0xB9E5, 0x4433, [0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7]);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    /// 1-based slot number in the entry array (what `sgdisk` and Limine call it).
    pub index: u32,
    pub type_guid: Guid,
    pub unique_guid: Guid,
    pub first_lba: u64,
    /// Inclusive.
    pub last_lba: u64,
    pub attributes: u64,
    pub name: String,
}

impl Partition {
    pub fn blocks(&self) -> u64 {
        self.last_lba - self.first_lba + 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gpt {
    pub disk_guid: Guid,
    pub partitions: Vec<Partition>,
    /// The primary table was damaged and the backup was used.
    pub used_backup: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The read function failed.
    Io(E),
    /// Neither table is valid; the reasons for primary and backup.
    Invalid { primary: Problem, backup: Problem },
    BadBlockSize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No "EFI PART" signature (no GPT at all).
    NoSignature,
    HeaderCrc,
    /// Header size, entry size, entry count or an LBA is out of range.
    BadHeader,
    EntriesCrc,
    /// A partition's LBAs are outside the usable area or reversed.
    BadEntry,
}

/// Reads the GPT of a disk with `blocks` blocks of `block_size` bytes.
/// `read(lba, buf)` fills `buf` (a whole number of blocks) starting at `lba`.
pub fn read<E: Clone>(block_size: usize, blocks: u64, mut read: impl FnMut(u64, &mut [u8]) -> Result<(), E>) -> Result<Gpt, Error<E>> {
    if !(512..=65536).contains(&block_size) || !block_size.is_power_of_two() || blocks < 3 {
        return Err(Error::BadBlockSize);
    }
    let primary = try_table(block_size, blocks, 1, &mut read)?;
    let primary = match primary {
        Ok(g) => return Ok(g),
        Err(p) => p,
    };
    match try_table(block_size, blocks, blocks - 1, &mut read)? {
        Ok(mut g) => {
            g.used_backup = true;
            Ok(g)
        }
        Err(backup) => Err(Error::Invalid { primary, backup }),
    }
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn le64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Outer Err: I/O. Inner Err: this copy of the table is invalid.
fn try_table<E>(bs: usize, blocks: u64, lba: u64, read: &mut impl FnMut(u64, &mut [u8]) -> Result<(), E>) -> Result<Result<Gpt, Problem>, Error<E>> {
    let mut h = vec![0u8; bs];
    read(lba, &mut h).map_err(Error::Io)?;
    if &h[0..8] != b"EFI PART" {
        return Ok(Err(Problem::NoSignature));
    }
    let hsize = le32(&h, 12) as usize;
    if !(92..=bs).contains(&hsize) {
        return Ok(Err(Problem::BadHeader));
    }
    let stored = le32(&h, 16);
    h[16..20].fill(0);
    if crc32(&h[..hsize]) != stored {
        return Ok(Err(Problem::HeaderCrc));
    }
    let (my_lba, first_usable, last_usable) = (le64(&h, 24), le64(&h, 40), le64(&h, 48));
    let (entries_lba, count, esize, entries_crc) = (le64(&h, 72), le32(&h, 80) as usize, le32(&h, 84) as usize, le32(&h, 88));
    let mut disk_guid = [0u8; 16];
    disk_guid.copy_from_slice(&h[56..72]);
    // Entry size: 128 * 2^n (spec); the count limit keeps a hostile header from
    // asking for gigabytes.
    let bytes = count.saturating_mul(esize);
    if my_lba != lba
        || esize < 128
        || !esize.is_power_of_two()
        || count > 16384
        || bytes > 4 << 20
        || first_usable > last_usable
        || last_usable >= blocks
    {
        return Ok(Err(Problem::BadHeader));
    }
    let nblocks = bytes.div_ceil(bs) as u64;
    if entries_lba < 2 || entries_lba.checked_add(nblocks).is_none_or(|end| end > blocks) {
        return Ok(Err(Problem::BadHeader));
    }
    let mut e = vec![0u8; nblocks as usize * bs];
    if !e.is_empty() {
        read(entries_lba, &mut e).map_err(Error::Io)?;
    }
    if crc32(&e[..bytes]) != entries_crc {
        return Ok(Err(Problem::EntriesCrc));
    }
    let mut partitions = Vec::new();
    for i in 0..count {
        let x = &e[i * esize..i * esize + 128];
        let mut type_guid = [0u8; 16];
        type_guid.copy_from_slice(&x[0..16]);
        if type_guid == [0; 16] {
            continue; // unused slot
        }
        let mut unique = [0u8; 16];
        unique.copy_from_slice(&x[16..32]);
        let (first, last) = (le64(x, 32), le64(x, 40));
        if first > last || first < first_usable || last > last_usable {
            return Ok(Err(Problem::BadEntry));
        }
        let units: Vec<u16> = x[56..128].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
        let name = char::decode_utf16(units).map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
        partitions.push(Partition {
            index: i as u32 + 1,
            type_guid: Guid(type_guid),
            unique_guid: Guid(unique),
            first_lba: first,
            last_lba: last,
            attributes: le64(x, 48),
            name,
        });
    }
    Ok(Ok(Gpt { disk_guid: Guid(disk_guid), partitions, used_backup: false }))
}

/// A new GPT for a disk of `blocks` blocks of `block_size` bytes: protective
/// MBR, primary header + 128-entry array, backup array + header at the end.
/// Returns (LBA, bytes) pieces to write. Partitions must lie inside the usable
/// area ([`usable`]); their `index` is ignored (slots are filled in order).
pub fn build(block_size: usize, blocks: u64, disk_guid: Guid, parts: &[Partition]) -> Vec<(u64, Vec<u8>)> {
    const ENTRIES: usize = 128;
    let eblocks = (ENTRIES * 128).div_ceil(block_size) as u64;
    let (first, last) = usable(block_size, blocks);
    let mut arr = vec![0u8; eblocks as usize * block_size];
    for (i, p) in parts.iter().enumerate().take(ENTRIES) {
        assert!(first <= p.first_lba && p.first_lba <= p.last_lba && p.last_lba <= last, "partition outside the usable area");
        let e = &mut arr[i * 128..i * 128 + 128];
        e[0..16].copy_from_slice(&p.type_guid.0);
        e[16..32].copy_from_slice(&p.unique_guid.0);
        e[32..40].copy_from_slice(&p.first_lba.to_le_bytes());
        e[40..48].copy_from_slice(&p.last_lba.to_le_bytes());
        e[48..56].copy_from_slice(&p.attributes.to_le_bytes());
        for (k, u) in p.name.encode_utf16().take(36).enumerate() {
            e[56 + k * 2..58 + k * 2].copy_from_slice(&u.to_le_bytes());
        }
    }
    let arr_crc = crc32(&arr[..ENTRIES * 128]);
    let header = |my: u64, alt: u64, entries: u64| {
        let mut h = vec![0u8; block_size];
        h[0..8].copy_from_slice(b"EFI PART");
        h[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        h[12..16].copy_from_slice(&92u32.to_le_bytes());
        h[24..32].copy_from_slice(&my.to_le_bytes());
        h[32..40].copy_from_slice(&alt.to_le_bytes());
        h[40..48].copy_from_slice(&first.to_le_bytes());
        h[48..56].copy_from_slice(&last.to_le_bytes());
        h[56..72].copy_from_slice(&disk_guid.0);
        h[72..80].copy_from_slice(&entries.to_le_bytes());
        h[80..84].copy_from_slice(&(ENTRIES as u32).to_le_bytes());
        h[84..88].copy_from_slice(&128u32.to_le_bytes());
        h[88..92].copy_from_slice(&arr_crc.to_le_bytes());
        let c = crc32(&h[..92]);
        h[16..20].copy_from_slice(&c.to_le_bytes());
        h
    };
    // Protective MBR: one partition of type EE over the whole disk.
    let mut mbr = vec![0u8; block_size];
    let size = (blocks - 1).min(u32::MAX as u64) as u32;
    mbr[446 + 1..446 + 4].copy_from_slice(&[0x00, 0x02, 0x00]);
    mbr[446 + 4] = 0xEE;
    mbr[446 + 5..446 + 8].copy_from_slice(&[0xFF, 0xFF, 0xFF]);
    mbr[446 + 8..446 + 12].copy_from_slice(&1u32.to_le_bytes());
    mbr[446 + 12..446 + 16].copy_from_slice(&size.to_le_bytes());
    mbr[510] = 0x55;
    mbr[511] = 0xAA;
    vec![
        (0, mbr),
        (1, header(1, blocks - 1, 2)),
        (2, arr.clone()),
        (blocks - 1 - eblocks, arr),
        (blocks - 1, header(blocks - 1, 1, blocks - 1 - eblocks)),
    ]
}

/// First and last usable LBA of a disk with a 128-entry GPT.
pub fn usable(block_size: usize, blocks: u64) -> (u64, u64) {
    let eblocks = (128 * 128usize).div_ceil(block_size) as u64;
    (2 + eblocks, blocks - 2 - eblocks)
}

/// CRC-32 (IEEE 802.3, reflected, as used by GPT).
pub fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    let mut c = !0u32;
    for &b in data {
        c = TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

/// A disk's partition table: GPT or MBR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Table {
    Gpt(Gpt),
    Mbr(mbr::Mbr),
}

/// Why [`read_table`] found no partition table: the GPT result and, if the
/// MBR was looked at, why it wasn't usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableError<E> {
    pub gpt: Error<E>,
    pub mbr: Option<mbr::MbrError<E>>,
}

/// Reads a disk's partition table. A valid primary GPT wins. Without a
/// primary GPT ("EFI PART" missing at LBA 1), a real MBR (not the protective
/// 0xEE kind) wins over a backup GPT at the end of the disk: the UEFI spec
/// uses the backup only for disks with a protective MBR. Such a stale backup
/// header is what a stick keeps when a small MBR image is written over a disk
/// that had a GPT (Windows moves the backup header to the disk's real end):
/// owner's stick, 2026-12-03.
pub fn read_table<E: Clone>(block_size: usize, blocks: u64, mut read: impl FnMut(u64, &mut [u8]) -> Result<(), E>) -> Result<Table, TableError<E>> {
    if !(512..=65536).contains(&block_size) || !block_size.is_power_of_two() || blocks < 3 {
        return Err(TableError { gpt: Error::BadBlockSize, mbr: None });
    }
    let primary = match try_table(block_size, blocks, 1, &mut read) {
        Ok(Ok(g)) => return Ok(Table::Gpt(g)),
        Ok(Err(p)) => p,
        Err(e) => return Err(TableError { gpt: e, mbr: None }),
    };
    let mut mbr_err = None;
    if primary == Problem::NoSignature {
        match mbr::read(block_size, blocks, &mut read) {
            Ok(m) => return Ok(Table::Mbr(m)),
            Err(e) => mbr_err = Some(e),
        }
    }
    match try_table(block_size, blocks, blocks - 1, &mut read) {
        Ok(Ok(mut g)) => {
            g.used_backup = true;
            Ok(Table::Gpt(g))
        }
        Ok(Err(backup)) => Err(TableError { gpt: Error::Invalid { primary, backup }, mbr: mbr_err }),
        Err(e) => Err(TableError { gpt: e, mbr: mbr_err }),
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::process::Command;
    use std::string::ToString;

    #[test]
    fn crc32_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn guid_text_form() {
        assert_eq!(TYPE_ESP.to_string(), "C12A7328-F81F-11D2-BA4B-00A0C93EC93B");
        assert_eq!(TYPE_ESP.0[0..4], [0x28, 0x73, 0x2A, 0xC1]);
    }

    /// A disk made by sgdisk (the tool xtask uses for the real image).
    fn sgdisk_disk(mib: u64) -> std::vec::Vec<u8> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(std::format!("gpt-test-{}-{n}-{mib}", std::process::id()));
        let _ = std::fs::remove_file(&dir);
        std::fs::write(&dir, vec![0u8; (mib << 20) as usize]).unwrap();
        let st = Command::new("sgdisk")
            .arg(&dir)
            .args(["-a=1", "-n=1:2048:+8M", "-t=1:ef00", "-c=1:VICEBOOT", "-n=2:34:2047", "-t=2:ef02", "-c=2:LIMINE-BIOS"])
            .args(["-u=1:01234567-89AB-CDEF-0123-456789ABCDEF", "-n=5:0:0", "-c=5:Dätä ✓"])
            .output()
            .expect("sgdisk must be installed (tools/check-setup.sh)");
        assert!(st.status.success(), "{}", std::string::String::from_utf8_lossy(&st.stderr));
        let d = std::fs::read(&dir).unwrap();
        std::fs::remove_file(&dir).unwrap();
        d
    }

    fn reader(d: &[u8]) -> impl FnMut(u64, &mut [u8]) -> Result<(), ()> + '_ {
        move |lba, buf| {
            let o = lba as usize * 512;
            buf.copy_from_slice(d.get(o..o + buf.len()).ok_or(())?);
            Ok(())
        }
    }

    #[test]
    fn reads_an_sgdisk_table() {
        let d = sgdisk_disk(16);
        let g = read(512, d.len() as u64 / 512, reader(&d)).unwrap();
        assert!(!g.used_backup);
        assert_eq!(g.partitions.len(), 3);
        let p = &g.partitions[0];
        assert_eq!((p.index, p.type_guid, p.name.as_str()), (1, TYPE_ESP, "VICEBOOT"));
        assert_eq!((p.first_lba, p.last_lba, p.blocks()), (2048, 2048 + 16384 - 1, 16384));
        assert_eq!(p.unique_guid.to_string(), "01234567-89AB-CDEF-0123-456789ABCDEF");
        assert_eq!((g.partitions[1].index, g.partitions[1].first_lba, g.partitions[1].last_lba), (2, 34, 2047));
        let last = &g.partitions[2];
        assert_eq!((last.index, last.name.as_str(), last.type_guid), (5, "Dätä ✓", Guid::from_fields(0x0FC63DAF, 0x8483, 0x4772, [0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4])));
        assert_eq!(last.last_lba, d.len() as u64 / 512 - 34);
    }

    #[test]
    fn damaged_primary_falls_back_to_backup() {
        let mut d = sgdisk_disk(16);
        let good = read(512, d.len() as u64 / 512, reader(&d)).unwrap();
        d[512 + 40] ^= 1; // first usable LBA: inside the header CRC range
        let g = read(512, d.len() as u64 / 512, reader(&d)).unwrap();
        assert!(g.used_backup);
        assert_eq!(g.partitions, good.partitions);
        assert_eq!(g.disk_guid, good.disk_guid);
        // Damaged primary entry array (header fine): backup again.
        let mut d = sgdisk_disk(16);
        let good = read(512, d.len() as u64 / 512, reader(&d)).unwrap();
        d[1024 + 5] ^= 0x80;
        let g = read(512, d.len() as u64 / 512, reader(&d)).unwrap();
        assert!(g.used_backup);
        assert_eq!(g.partitions, good.partitions);
    }

    /// An MBR disk (one FAT32 partition, like viceboot-mbr.img) of `mib` MiB.
    fn mbr_disk(mib: u64) -> std::vec::Vec<u8> {
        let mut d = vec![0u8; (mib << 20) as usize];
        d[440..444].copy_from_slice(&0x5649_4345u32.to_le_bytes());
        let e = &mut d[446..462];
        e[0] = 0x80;
        e[4] = 0x0C;
        e[8..12].copy_from_slice(&2048u32.to_le_bytes());
        e[12..16].copy_from_slice(&8192u32.to_le_bytes());
        d[510] = 0x55;
        d[511] = 0xAA;
        d
    }

    #[test]
    fn mbr_wins_over_a_stale_backup_gpt() {
        // The owner's stick: a GPT disk (backup table at its end), then an MBR
        // image written over the beginning only.
        let g = sgdisk_disk(16);
        let mut d = mbr_disk(16);
        let n = d.len();
        d[n - 33 * 512..].copy_from_slice(&g[n - 33 * 512..]);
        // Before: the backup GPT was taken (its partitions don't carry the MBR disk ID).
        assert!(read(512, n as u64 / 512, reader(&d)).unwrap().used_backup);
        match read_table(512, n as u64 / 512, reader(&d)) {
            Ok(Table::Mbr(m)) => assert_eq!((m.disk_id, m.partitions.len(), m.partitions[0].first_lba), (0x5649_4345, 1, 2048)),
            other => panic!("{other:?}"),
        }
        // A damaged stale backup: still the MBR (before: no table at all).
        d[n - 512 + 40] ^= 1;
        assert!(read(512, n as u64 / 512, reader(&d)).is_err());
        assert!(matches!(read_table(512, n as u64 / 512, reader(&d)), Ok(Table::Mbr(_))));
        // The last blocks can't be read (some sticks): still the MBR.
        assert!(matches!(read_table(512, n as u64 / 512, reader(&d[..n - 512])), Ok(Table::Mbr(_))));
    }

    #[test]
    fn read_table_keeps_gpt_rules() {
        // Valid primary: GPT, even if the MBR were a real one.
        let d = sgdisk_disk(16);
        let n = d.len() as u64 / 512;
        assert!(matches!(read_table(512, n, reader(&d)), Ok(Table::Gpt(g)) if !g.used_backup));
        // Damaged primary with a protective MBR: the backup GPT.
        let mut d = sgdisk_disk(16);
        d[512 + 40] ^= 1;
        assert!(matches!(read_table(512, n, reader(&d)), Ok(Table::Gpt(g)) if g.used_backup));
        // Primary signature gone, protective MBR: the backup GPT.
        let mut d = sgdisk_disk(16);
        d[512..520].fill(0);
        assert!(matches!(read_table(512, n, reader(&d)), Ok(Table::Gpt(g)) if g.used_backup));
        // Nothing at all: both reasons.
        let d = vec![0u8; 1 << 20];
        assert_eq!(
            read_table(512, 2048, reader(&d)),
            Err(TableError { gpt: Error::Invalid { primary: Problem::NoSignature, backup: Problem::NoSignature }, mbr: Some(mbr::MbrError::NotMbr) })
        );
        // Plain MBR disk: the MBR.
        let d = mbr_disk(16);
        assert!(matches!(read_table(512, d.len() as u64 / 512, reader(&d)), Ok(Table::Mbr(_))));
    }

    #[test]
    fn rejects_broken_disks() {
        let d = vec![0u8; 1 << 20];
        assert_eq!(read(512, 2048, reader(&d)), Err(Error::Invalid { primary: Problem::NoSignature, backup: Problem::NoSignature }));
        let mut d = sgdisk_disk(16);
        let n = d.len();
        d[512 + 40] ^= 1;
        d[n - 512 + 40] ^= 1;
        assert_eq!(read(512, n as u64 / 512, reader(&d)), Err(Error::Invalid { primary: Problem::HeaderCrc, backup: Problem::HeaderCrc }));
        // Disk smaller than the table claims: reads past the end are refused, not attempted.
        let d = sgdisk_disk(16);
        assert!(matches!(read(512, 1024, reader(&d[..1024 * 512])), Err(Error::Invalid { primary: Problem::BadHeader, .. })));
        // I/O error is passed through.
        assert_eq!(read(512, 100, |_, _| Err::<(), u8>(7)), Err(Error::Io(7)));
        assert_eq!(read(500, 100, |_, _| Ok::<(), ()>(())), Err(Error::BadBlockSize));
    }

    fn image(pieces: &[(u64, std::vec::Vec<u8>)], bs: usize, blocks: u64) -> std::vec::Vec<u8> {
        let mut d = vec![0u8; bs * blocks as usize];
        for (lba, b) in pieces {
            d[*lba as usize * bs..*lba as usize * bs + b.len()].copy_from_slice(b);
        }
        d
    }

    fn sample(first: u64) -> std::vec::Vec<Partition> {
        std::vec![
            Partition { index: 1, type_guid: TYPE_BASIC_DATA, unique_guid: Guid([7; 16]), first_lba: first, last_lba: first + 999, attributes: 0, name: "VBTEST-Ä".into() },
            Partition { index: 2, type_guid: TYPE_ESP, unique_guid: Guid([9; 16]), first_lba: first + 1000, last_lba: first + 1999, attributes: 1, name: "two".into() },
        ]
    }

    #[test]
    fn written_tables_read_back_and_sgdisk_accepts_them() {
        for bs in [512usize, 4096] {
            let blocks = (16 << 20) / bs as u64;
            let (first, _) = usable(bs, blocks);
            let d = image(&build(bs, blocks, Guid([3; 16]), &sample(first)), bs, blocks);
            let g = read(bs, blocks, |lba, buf: &mut [u8]| -> Result<(), ()> {
                buf.copy_from_slice(&d[lba as usize * bs..lba as usize * bs + buf.len()]);
                Ok(())
            })
            .unwrap();
            assert!(!g.used_backup);
            assert_eq!((g.disk_guid, g.partitions), (Guid([3; 16]), sample(first)));
            // The backup alone is valid too.
            let mut d2 = d.clone();
            d2[bs..2 * bs].fill(0);
            let g = read(bs, blocks, |lba, buf: &mut [u8]| -> Result<(), ()> {
                buf.copy_from_slice(&d2[lba as usize * bs..lba as usize * bs + buf.len()]);
                Ok(())
            })
            .unwrap();
            assert!(g.used_backup);
            assert_eq!(g.partitions, sample(first));
            if bs == 512 {
                static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                let f = std::env::temp_dir().join(std::format!("gpt-w-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
                std::fs::write(&f, &d).unwrap();
                let o = Command::new("sgdisk").arg("-v").arg(&f).output().unwrap();
                let p = Command::new("sgdisk").arg("-i=1").arg(&f).output().unwrap();
                std::fs::remove_file(&f).unwrap();
                let text = std::string::String::from_utf8_lossy(&o.stdout).to_string();
                assert!(text.contains("No problems found"), "{text}");
                let info = std::string::String::from_utf8_lossy(&p.stdout).to_string();
                assert!(info.contains("'VBTEST-Ä'") && info.contains("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7"), "{info}");
            }
        }
    }
}
