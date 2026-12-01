//! MBR (DOS) partition tables, Phase 4b: many USB sticks use them (e.g. written
//! by Rufus in ISO mode, or formatted by Windows). Primary partitions are 1-4,
//! logical partitions in an extended partition 5, 6, ... (the numbering Linux and
//! Limine use).

use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MbrPartition {
    pub index: u32,
    /// Partition type byte (0x0B/0x0C FAT32, 0xEF EFI system, ...).
    pub kind: u8,
    pub bootable: bool,
    pub first_lba: u64,
    pub blocks: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mbr {
    /// Disk signature at byte 440 (what Limine reports as `mbr_disk_id`).
    pub disk_id: u32,
    pub partitions: Vec<MbrPartition>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MbrError<E> {
    Io(E),
    /// No 0x55AA signature, or the entries don't look like a partition table
    /// (e.g. a filesystem boot sector on an unpartitioned stick).
    NotMbr,
    /// A protective MBR (type 0xEE): the disk uses GPT.
    Protective,
    /// A partition lies outside the disk, or the extended chain is broken.
    Bad,
}

fn is_extended(kind: u8) -> bool {
    matches!(kind, 0x05 | 0x0F | 0x85)
}

struct Entry {
    status: u8,
    kind: u8,
    lba: u64,
    count: u64,
}

fn entries(s: &[u8]) -> [Entry; 4] {
    core::array::from_fn(|i| {
        let e = &s[446 + i * 16..462 + i * 16];
        Entry {
            status: e[0],
            kind: e[4],
            lba: u32::from_le_bytes(e[8..12].try_into().unwrap()) as u64,
            count: u32::from_le_bytes(e[12..16].try_into().unwrap()) as u64,
        }
    })
}

/// Reads the MBR of a disk with `blocks` blocks of `block_size` bytes.
pub fn read<E>(block_size: usize, blocks: u64, mut read: impl FnMut(u64, &mut [u8]) -> Result<(), E>) -> Result<Mbr, MbrError<E>> {
    let mut s = vec![0u8; block_size];
    read(0, &mut s).map_err(MbrError::Io)?;
    if s[510] != 0x55 || s[511] != 0xAA {
        return Err(MbrError::NotMbr);
    }
    let disk_id = u32::from_le_bytes(s[440..444].try_into().unwrap());
    let es = entries(&s);
    // Status must be 0x00 or 0x80 and used entries must be inside the disk; a
    // filesystem boot sector has code/text there instead.
    let used: Vec<&Entry> = es.iter().filter(|e| e.kind != 0 && e.count != 0).collect();
    if es.iter().any(|e| e.status & 0x7F != 0) || used.is_empty() {
        return Err(MbrError::NotMbr);
    }
    if used.iter().any(|e| e.kind == 0xEE) {
        return Err(MbrError::Protective);
    }
    let inside = |lba: u64, n: u64| lba >= 1 && lba.checked_add(n).is_some_and(|end| end <= blocks);
    let mut partitions = Vec::new();
    let mut extended = None;
    for (i, e) in es.iter().enumerate() {
        if e.kind == 0 || e.count == 0 {
            continue;
        }
        if !inside(e.lba, e.count) {
            return Err(MbrError::Bad);
        }
        if is_extended(e.kind) {
            if extended.is_some() {
                return Err(MbrError::Bad); // only one extended partition is allowed
            }
            extended = Some((e.lba, e.count));
            continue;
        }
        partitions.push(MbrPartition { index: i as u32 + 1, kind: e.kind, bootable: e.status == 0x80, first_lba: e.lba, blocks: e.count });
    }
    // Logical partitions: a chain of EBRs, each with the partition (relative to
    // this EBR) and a link to the next EBR (relative to the extended partition).
    if let Some((ext, ext_count)) = extended {
        let mut ebr = ext;
        let mut index = 5;
        for _ in 0..128 {
            read(ebr, &mut s).map_err(MbrError::Io)?;
            if s[510] != 0x55 || s[511] != 0xAA {
                return Err(MbrError::Bad);
            }
            let es = entries(&s);
            let (p, next) = (&es[0], &es[1]);
            if p.kind != 0 && p.count != 0 {
                let lba = ebr + p.lba;
                if !inside(lba, p.count) || lba + p.count > ext + ext_count {
                    return Err(MbrError::Bad);
                }
                partitions.push(MbrPartition { index, kind: p.kind, bootable: p.status == 0x80, first_lba: lba, blocks: p.count });
                index += 1;
            }
            if next.kind == 0 || next.lba == 0 {
                return Ok(Mbr { disk_id, partitions });
            }
            let n = ext + next.lba;
            if n <= ebr || n >= ext + ext_count {
                return Err(MbrError::Bad); // must move forward, inside the extended partition
            }
            ebr = n;
        }
        return Err(MbrError::Bad);
    }
    Ok(Mbr { disk_id, partitions })
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::process::{Command, Stdio};
    use std::io::Write;

    fn sfdisk(script: &str) -> std::vec::Vec<u8> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let f = std::env::temp_dir().join(std::format!("mbr-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        std::fs::write(&f, vec![0u8; 32 << 20]).unwrap();
        let mut c = Command::new("sfdisk").arg("-q").arg(&f).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("sfdisk (util-linux)");
        c.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        assert!(o.status.success(), "{}", std::string::String::from_utf8_lossy(&o.stderr));
        let d = std::fs::read(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        d
    }

    fn rd(d: &[u8]) -> impl FnMut(u64, &mut [u8]) -> Result<(), ()> + '_ {
        move |lba, buf| {
            let o = lba as usize * 512;
            buf.copy_from_slice(d.get(o..o + buf.len()).ok_or(())?);
            Ok(())
        }
    }

    #[test]
    fn primary_and_logical_partitions_from_sfdisk() {
        let d = sfdisk("label: dos\nlabel-id: 0x1234abcd\nstart=2048, size=8192, type=c, bootable\nstart=10240, size=4096, type=ef\nstart=16384, type=5\nstart=18432, size=2048, type=83\nstart=22528, size=4096, type=7\n");
        let m = read(512, d.len() as u64 / 512, rd(&d)).unwrap();
        assert_eq!(m.disk_id, 0x1234_abcd);
        let got: std::vec::Vec<(u32, u8, bool, u64, u64)> = m.partitions.iter().map(|p| (p.index, p.kind, p.bootable, p.first_lba, p.blocks)).collect();
        assert_eq!(got, [(1, 0x0c, true, 2048, 8192), (2, 0xef, false, 10240, 4096), (5, 0x83, false, 18432, 2048), (6, 0x07, false, 22528, 4096)]);
    }

    #[test]
    fn not_an_mbr() {
        // Empty disk, a protective MBR, and a FAT boot sector (unpartitioned stick).
        assert_eq!(read(512, 100, rd(&[0u8; 512 * 100])), Err(MbrError::NotMbr));
        let mut d = vec![0u8; 512 * 100];
        d[446 + 4] = 0xEE;
        d[446 + 8] = 1;
        d[446 + 12] = 99;
        d[510] = 0x55;
        d[511] = 0xAA;
        assert_eq!(read(512, 100, rd(&d)), Err(MbrError::Protective));
        let mut v = vec![0u8; 512 * 100];
        v[0] = 0xEB;
        v[446..510].copy_from_slice(&[b'N'; 64]); // boot code / message text
        v[510] = 0x55;
        v[511] = 0xAA;
        assert_eq!(read(512, 100, rd(&v)), Err(MbrError::NotMbr));
        // A partition beyond the end of the disk.
        let d = sfdisk("label: dos\nstart=2048, size=8192, type=c\n");
        assert_eq!(read(512, 4096, rd(&d[..4096 * 512])), Err(MbrError::Bad));
        assert_eq!(read(512, 100, |_, _| Err::<(), u8>(3)), Err(MbrError::Io(3)));
    }
}
