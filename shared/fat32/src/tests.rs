//! Host tests against the reference tools: `mkfs.fat` makes the volumes,
//! `mcopy`/`mtype`/`mdir` (mtools) put files in and read ours back, and
//! `fsck.fat -n` must find nothing wrong after our writes. Plus a crash test
//! that cuts the power after every single sector write of a safe replace.

extern crate std;

use super::*;
use alloc::string::ToString;
use alloc::vec::Vec;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn clock() -> DateTime {
    DateTime { year: 2026, month: 12, day: 1, hour: 12, minute: 34, second: 56 }
}

/// A disk in memory. `crash_after`: writes after this many are dropped (power cut).
#[derive(Clone)]
struct Mem {
    data: Vec<u8>,
    bs: usize,
    writes: usize,
    crash_after: Option<usize>,
}

impl Disk for Mem {
    fn block_size(&self) -> usize {
        self.bs
    }
    fn blocks(&self) -> u64 {
        (self.data.len() / self.bs) as u64
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> core::result::Result<(), DiskError> {
        assert_eq!(buf.len() % self.bs, 0);
        let o = block as usize * self.bs;
        buf.copy_from_slice(self.data.get(o..o + buf.len()).ok_or(DiskError)?);
        Ok(())
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> core::result::Result<(), DiskError> {
        assert_eq!(buf.len() % self.bs, 0);
        // One call may cover several sectors; count them one by one, as a real
        // disk may stop between any two.
        for (k, chunk) in buf.chunks(self.bs).enumerate() {
            self.writes += 1;
            if self.crash_after.is_some_and(|n| self.writes > n) {
                continue;
            }
            let o = (block as usize + k) * self.bs;
            self.data.get_mut(o..o + self.bs).ok_or(DiskError)?.copy_from_slice(chunk);
        }
        Ok(())
    }
    fn flush(&mut self) -> core::result::Result<(), DiskError> {
        Ok(())
    }
}

fn mem(data: Vec<u8>, bs: usize) -> Mem {
    Mem { data, bs, writes: 0, crash_after: None }
}

static N: AtomicUsize = AtomicUsize::new(0);

struct Tmp(PathBuf);
impl Tmp {
    fn new(tag: &str) -> Tmp {
        let n = N.fetch_add(1, Ordering::SeqCst);
        Tmp(std::env::temp_dir().join(std::format!("fat32-test-{}-{n}-{tag}", std::process::id())))
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn tool(cmd: &str) -> Command {
    let mut c = Command::new(cmd);
    c.env("MTOOLS_SKIP_CHECK", "1");
    c
}

fn ok(c: &mut Command) -> std::string::String {
    let o = c.output().unwrap_or_else(|e| panic!("{c:?}: {e} (dosfstools/mtools must be installed)"));
    let text = std::string::String::from_utf8_lossy(&o.stdout).to_string() + &std::string::String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{c:?} failed:\n{text}");
    text
}

/// A fresh FAT32 volume made by mkfs.fat.
fn mkfs(mib: usize, sector: usize, spc: usize) -> Tmp {
    let t = Tmp::new("img");
    std::fs::write(&t.0, vec![0u8; mib << 20]).unwrap();
    ok(tool("mkfs.fat").args(["-F", "32", "-n", "VBTEST", "-S", &sector.to_string(), "-s", &spc.to_string()]).arg(&t.0));
    t
}

fn fsck_clean(img: &Path) {
    let o = tool("fsck.fat").arg("-n").arg("-v").arg(img).output().expect("fsck.fat");
    let text = std::string::String::from_utf8_lossy(&o.stdout).to_string() + &std::string::String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "fsck.fat found problems:\n{text}");
    for bad in ["Dirty bit", "lost", "Free cluster summary wrong", "cross-linked", "differ"] {
        assert!(!text.contains(bad), "fsck.fat: {bad}:\n{text}");
    }
}

/// File content via mtools.
fn mread(img: &Path, path: &str) -> Vec<u8> {
    let out = Tmp::new("out");
    ok(tool("mcopy").arg("-n").arg("-i").arg(img).arg(std::format!("::{path}")).arg(&out.0));
    std::fs::read(&out.0).unwrap()
}

fn mput(img: &Path, data: &[u8], path: &str) {
    let src = Tmp::new("src");
    std::fs::write(&src.0, data).unwrap();
    ok(tool("mcopy").arg("-i").arg(img).arg(&src.0).arg(std::format!("::{path}")));
}

fn pattern(len: usize, seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(2654435761).wrapping_add(1);
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

fn read_all(fs: &mut Fs<Mem>, path: &str) -> Vec<u8> {
    let h = fs.open(path, false, false, false).unwrap();
    let mut v = vec![0u8; fs.size(h).unwrap() as usize];
    assert_eq!(fs.read_at(h, 0, &mut v).unwrap(), v.len());
    fs.close(h).unwrap();
    v
}

fn write_all(fs: &mut Fs<Mem>, path: &str, data: &[u8]) {
    let h = fs.open(path, true, true, true).unwrap();
    assert_eq!(fs.write_at(h, 0, data).unwrap(), data.len());
    fs.close(h).unwrap();
}

fn save(fs: Fs<Mem>, img: &Path) {
    std::fs::write(img, fs.into_disk().unwrap().data).unwrap();
}

fn load(img: &Path, bs: usize) -> Fs<Mem> {
    Fs::mount(mem(std::fs::read(img).unwrap(), bs), clock).unwrap()
}

#[test]
fn reads_what_mtools_wrote() {
    let img = mkfs(64, 512, 1);
    ok(tool("mmd").arg("-i").arg(&img.0).args(["::/disks", "::/disks/sub dir", "::/config"]));
    let files: [(&str, usize); 6] = [
        ("/config/vicerc", 1234),
        ("/disks/GAME.D64", 174848),
        ("/disks/Giana Sisters (1987).d64", 174848),
        ("/disks/sub dir/Ärger mit Umlauten.prg", 3000),
        ("/disks/empty", 0),
        ("/A very long file name that needs several LFN entries to be stored.txt", 600),
    ];
    for (i, (p, len)) in files.iter().enumerate() {
        mput(&img.0, &pattern(*len, i as u32), p);
    }
    let mut fs = load(&img.0, 512);
    let info = fs.info();
    assert_eq!(info.label, "VBTEST");
    // An 11-character label is not an 8.3 name (found by the kernel storage test).
    ok(tool("mlabel").arg("-i").arg(&img.0).arg("::LONG-LABEL"));
    assert_eq!(load(&img.0, 512).info().label, "LONG-LABEL");
    assert!(!info.was_dirty);
    assert_eq!(info.bytes_per_cluster, 512);
    for (i, (p, len)) in files.iter().enumerate() {
        let rel = p.trim_start_matches('/');
        let st = fs.metadata(rel).unwrap();
        assert_eq!((st.is_dir, st.size as usize), (false, *len), "{p}");
        assert_eq!(read_all(&mut fs, rel), pattern(*len, i as u32), "{p}");
    }
    // Case-insensitive, long and short names.
    assert_eq!(fs.metadata("DISKS/game.d64").unwrap().size, 174848);
    assert_eq!(fs.metadata("disks/GIANAS~1.D64").unwrap().size, 174848);
    let names: Vec<_> = fs.read_dir("disks").unwrap().into_iter().map(|e| (e.name, e.is_dir)).collect();
    assert_eq!(
        names,
        [
            ("GAME.D64".to_string(), false),
            ("Giana Sisters (1987).d64".to_string(), false),
            ("empty".to_string(), false),
            ("sub dir".to_string(), true)
        ]
    );
    // Reads at odd offsets across cluster boundaries.
    let h = fs.open("disks/GAME.D64", false, false, false).unwrap();
    let want = pattern(174848, 1);
    let mut buf = vec![0u8; 1500];
    assert_eq!(fs.read_at(h, 511, &mut buf).unwrap(), 1500);
    assert_eq!(buf[..], want[511..2011]);
    assert_eq!(fs.read_at(h, 174848 - 10, &mut buf).unwrap(), 10);
    assert_eq!(fs.read_at(h, 174848, &mut buf).unwrap(), 0);
    fs.close(h).unwrap();
    assert_eq!(fs.metadata("nope"), Err(Error::NotFound));
    assert_eq!(fs.metadata("config/vicerc/x"), Err(Error::NotADirectory));
    assert_eq!(fs.open("disks", false, false, false), Err(Error::IsADirectory));
}

#[test]
fn writes_that_fsck_and_mtools_accept() {
    for (sector, spc) in [(512, 1), (512, 8), (4096, 1)] {
        let img = mkfs(64, sector, spc);
        let mut fs = load(&img.0, 512);
        fs.create_dir("config").unwrap();
        fs.create_dir("disks").unwrap();
        fs.create_dir("disks/Spiele (alt)").unwrap();
        write_all(&mut fs, "config/vicerc", b"[C64SC]\nSidModel=1\n");
        write_all(&mut fs, "config/VICEBOOT.CFG", b"upper");
        let big = pattern(1_000_003, 7);
        write_all(&mut fs, "disks/Spiele (alt)/Größe übertrifft alles.d64", &big);
        // Overwrite in the middle, across cluster borders, then append.
        let h = fs.open("disks/Spiele (alt)/Größe übertrifft alles.d64", true, false, false).unwrap();
        fs.write_at(h, 4000, &[0xAB; 9000]).unwrap();
        fs.write_at(h, 1_000_003, b"tail").unwrap();
        fs.close(h).unwrap();
        let mut want = big.clone();
        want[4000..13000].fill(0xAB);
        want.extend_from_slice(b"tail");
        // A write far past the end leaves zeros in between.
        let h = fs.open("disks/sparse.bin", true, true, false).unwrap();
        fs.write_at(h, 70000, b"end").unwrap();
        fs.close(h).unwrap();
        // Shrink.
        write_all(&mut fs, "disks/shrink.bin", &pattern(50000, 3));
        let h = fs.open("disks/shrink.bin", true, false, false).unwrap();
        fs.set_len(h, 1000).unwrap();
        fs.close(h).unwrap();
        save(fs, &img.0);

        fsck_clean(&img.0);
        assert_eq!(mread(&img.0, "/config/vicerc"), b"[C64SC]\nSidModel=1\n");
        assert_eq!(mread(&img.0, "/config/VICEBOOT.CFG"), b"upper");
        assert_eq!(mread(&img.0, "/disks/Spiele (alt)/Größe übertrifft alles.d64"), want);
        let sparse = mread(&img.0, "/disks/sparse.bin");
        assert_eq!(sparse.len(), 70003);
        assert!(sparse[..70000].iter().all(|&b| b == 0));
        assert_eq!(mread(&img.0, "/disks/shrink.bin"), pattern(1000, 3));
        let listing = ok(tool("mdir").arg("-i").arg(&img.0).args(["-b", "::/config"]));
        assert!(listing.contains("::/config/vicerc"), "{listing}");
        assert!(listing.contains("::/config/VICEBOOT.CFG"), "{listing}");
        // And our reader agrees after a remount.
        let mut fs = load(&img.0, 512);
        assert_eq!(read_all(&mut fs, "disks/spiele (ALT)/größe übertrifft alles.d64"), want);
    }
}

#[test]
fn rename_remove_and_directories() {
    let img = mkfs(32, 512, 1);
    let mut fs = load(&img.0, 512);
    fs.create_dir("a").unwrap();
    fs.create_dir("a/b").unwrap();
    write_all(&mut fs, "a/b/file.txt", b"hello");
    assert_eq!(fs.create_dir("a"), Err(Error::AlreadyExists));
    assert_eq!(fs.create_dir("A"), Err(Error::AlreadyExists));
    assert_eq!(fs.remove("a"), Err(Error::NotEmpty));
    assert_eq!(fs.rename("a", "a/b/inside"), Err(Error::InvalidName));
    assert_eq!(fs.create_dir("bad:name"), Err(Error::InvalidName));
    // Move a directory to another parent: its ".." must follow.
    fs.create_dir("c").unwrap();
    fs.rename("a/b", "c/moved B").unwrap();
    assert_eq!(read_all(&mut fs, "c/moved B/file.txt"), b"hello");
    assert_eq!(fs.metadata("a/b"), Err(Error::NotFound));
    // Case-only rename.
    fs.rename("c/moved B/file.txt", "c/moved B/FILE.txt").unwrap();
    assert_eq!(fs.read_dir("c/moved B").unwrap()[0].name, "FILE.txt");
    // Replace an existing file.
    write_all(&mut fs, "c/target", b"old contents");
    write_all(&mut fs, "c/source", b"new");
    fs.rename("c/source", "c/target").unwrap();
    assert_eq!(read_all(&mut fs, "c/target"), b"new");
    assert_eq!(fs.metadata("c/source"), Err(Error::NotFound));
    // Open files can't be removed or renamed.
    let h = fs.open("c/target", false, false, false).unwrap();
    assert_eq!(fs.remove("c/target"), Err(Error::Busy));
    assert_eq!(fs.rename("c/target", "c/t2"), Err(Error::Busy));
    fs.close(h).unwrap();
    assert_eq!(fs.rename("c/target", "c/moved B"), Err(Error::IsADirectory));
    fs.remove("c/target").unwrap();
    fs.remove("a").unwrap();
    save(fs, &img.0);
    fsck_clean(&img.0);
    let listing = ok(tool("mdir").arg("-i").arg(&img.0).args(["-b", "-/", "::/"]));
    assert!(listing.contains("::/c/moved B/FILE.txt"), "{listing}");
    assert!(!listing.contains("::/a"), "{listing}");
    assert_eq!(mread(&img.0, "/c/moved B/FILE.txt"), b"hello");
}

#[test]
fn directories_grow_and_space_runs_out() {
    let img = mkfs(34, 512, 1);
    let mut fs = load(&img.0, 512);
    fs.create_dir("many").unwrap();
    // 300 long names * 3 slots: the directory grows over many clusters.
    for i in 0..300 {
        write_all(&mut fs, &std::format!("many/Disk image number {i:04} with a long name.d64"), &pattern(i, i as u32));
    }
    let list = fs.read_dir("many").unwrap();
    assert_eq!(list.len(), 300);
    for i in (0..300).step_by(37) {
        assert_eq!(read_all(&mut fs, &std::format!("many/disk IMAGE number {i:04} with a long name.d64")), pattern(i, i as u32));
    }
    // Fill the volume.
    let free = fs.free_clusters().unwrap() as usize;
    let h = fs.open("full.bin", true, true, true).unwrap();
    let chunk = vec![0x5A; 64 * 1024];
    let mut written = 0usize;
    let err = loop {
        match fs.write_at(h, written as u64, &chunk) {
            Ok(n) => written += n,
            Err(e) => break e,
        }
    };
    assert_eq!(err, Error::NoSpace);
    assert!(written >= (free - 200) * 512, "{written} of {free} clusters");
    assert_eq!(fs.free_clusters().unwrap(), 0);
    fs.close(h).unwrap();
    assert_eq!(fs.create_dir("one-more"), Err(Error::NoSpace));
    fs.remove("full.bin").unwrap();
    assert_eq!(fs.free_clusters().unwrap() as usize, free);
    save(fs, &img.0);
    fsck_clean(&img.0);
    let listing = ok(tool("mdir").arg("-i").arg(&img.0).args(["-b", "::/many"]));
    assert_eq!(listing.lines().filter(|l| l.contains("with a long name.d64")).count(), 300);
}

/// "Write temp file, then rename over the old one", with the power cut after
/// every possible sector write. After each cut the volume must mount and the
/// file must be complete: either the old or the new version.
#[test]
fn safe_replace_survives_a_power_cut_anywhere() {
    let img = mkfs(32, 512, 1);
    let mut fs = load(&img.0, 512);
    fs.create_dir("config").unwrap();
    let old = pattern(3000, 1);
    write_all(&mut fs, "config/vicerc", &old);
    let base = fs.into_disk().unwrap();
    let new = pattern(5000, 2);
    let replace = |fs: &mut Fs<Mem>| -> Result<()> {
        if fs.metadata("config/vicerc.tmp").is_ok() {
            fs.remove("config/vicerc.tmp")?;
        }
        let h = fs.open("config/vicerc.tmp", true, true, true)?;
        fs.write_at(h, 0, &new)?;
        fs.close(h)?;
        fs.rename("config/vicerc.tmp", "config/vicerc")
    };
    // How many sector writes the whole replace takes.
    let mut d = base.clone();
    d.writes = 0;
    let mut fs = Fs::mount(d, clock).unwrap();
    replace(&mut fs).unwrap();
    let total = fs.disk().writes;
    assert!(total > 10, "{total}");
    let (mut saw_old, mut saw_new) = (0, 0);
    for cut in 0..=total {
        let mut d = base.clone();
        d.writes = 0;
        d.crash_after = Some(cut);
        let mut fs = Fs::mount(d, clock).unwrap();
        let _ = replace(&mut fs);
        let mut after = fs.disk().clone();
        after.crash_after = None;
        let mut fs = Fs::mount(after, clock).unwrap_or_else(|e| panic!("cut after {cut}: mount: {e:?}"));
        let got = read_all(&mut fs, "config/vicerc");
        if got == old {
            saw_old += 1;
        } else if got == new {
            saw_new += 1;
        } else {
            panic!("cut after {cut} of {total}: vicerc is neither old nor new ({} bytes)", got.len());
        }
        // The next replace cleans up whatever the cut left and works.
        replace(&mut fs).unwrap_or_else(|e| panic!("cut after {cut}: replace again: {e:?}"));
        assert_eq!(read_all(&mut fs, "config/vicerc"), new);
        assert_eq!(fs.metadata("config/vicerc.tmp"), Err(Error::NotFound));
        // A cut in the middle may leave the volume dirty: then fsck is expected
        // to have something to say; otherwise it must be clean.
        if cut == total {
            let t = Tmp::new("cut");
            std::fs::write(&t.0, fs.into_disk().unwrap().data).unwrap();
            fsck_clean(&t.0);
        }
    }
    std::eprintln!("safe replace: {total} cut points, old {saw_old}, new {saw_new}");
    assert!(saw_old > 0 && saw_new > 0, "old {saw_old}, new {saw_new}");
}

#[test]
fn dirty_flag_follows_sync() {
    let img = mkfs(32, 512, 1);
    let mut fs = load(&img.0, 512);
    let h = fs.open("x", true, true, false).unwrap();
    fs.write_at(h, 0, b"data").unwrap();
    // Power cut with the handle still open: the clean bit is off on disk.
    let d = fs.disk().clone();
    let fs2 = Fs::mount(d, clock).unwrap();
    assert!(fs2.info().was_dirty);
    fs.close(h).unwrap();
    let d = fs.disk().clone();
    assert!(!Fs::mount(d, clock).unwrap().info().was_dirty);
    // fsck sees the dirty bit too.
    let t = Tmp::new("dirty");
    std::fs::write(&t.0, fs2.into_disk().unwrap().data).unwrap();
    let o = tool("fsck.fat").arg("-n").arg(&t.0).output().unwrap();
    let text = std::string::String::from_utf8_lossy(&o.stdout).to_string() + &std::string::String::from_utf8_lossy(&o.stderr);
    assert!(text.contains("Dirty bit"), "{text}");
}

#[test]
fn rejects_what_it_cannot_mount_and_survives_corruption() {
    // Not a filesystem.
    assert!(matches!(Fs::mount(mem(vec![0; 1 << 20], 512), clock), Err(Error::NotFat32(_))));
    // FAT16.
    let t = Tmp::new("f16");
    std::fs::write(&t.0, vec![0u8; 32 << 20]).unwrap();
    ok(tool("mkfs.fat").args(["-F", "16"]).arg(&t.0));
    assert!(matches!(Fs::mount(mem(std::fs::read(&t.0).unwrap(), 512), clock), Err(Error::NotFat32(_))));
    // Partition smaller than the volume.
    let img = mkfs(32, 512, 1);
    let mut d = std::fs::read(&img.0).unwrap();
    assert!(matches!(Fs::mount(mem(d[..16 << 20].to_vec(), 512), clock), Err(Error::NotFat32(_))));
    // A FAT chain that loops back on itself: an error, not a hang.
    mput(&img.0, &pattern(5000, 9), "/loop.bin");
    d = std::fs::read(&img.0).unwrap();
    let mut fs = Fs::mount(mem(d.clone(), 512), clock).unwrap();
    let e = fs.lookup("loop.bin").unwrap();
    let (s, o) = fs.fat_pos(e.cluster + 3);
    d[(s as usize) * 512 + o..(s as usize) * 512 + o + 4].copy_from_slice(&e.cluster.to_le_bytes());
    let mut fs = Fs::mount(mem(d.clone(), 512), clock).unwrap();
    assert_eq!(fs.open("loop.bin", false, false, false), Err(Error::Corrupt("cluster chain loops")));
    // A link out of range.
    d[(s as usize) * 512 + o..(s as usize) * 512 + o + 4].copy_from_slice(&0x0FFF_FFF0u32.to_le_bytes());
    let mut fs = Fs::mount(mem(d, 512), clock).unwrap();
    assert_eq!(fs.open("loop.bin", false, false, false), Err(Error::Corrupt("cluster link out of range")));
}

#[test]
fn big_sectors_on_small_blocks_and_4k_devices() {
    // 4096-byte FAT sectors on a 4096-byte-block device and on a 512 one.
    for bs in [4096, 512] {
        let img = mkfs(64, 4096, 1);
        let mut fs = load(&img.0, bs);
        assert_eq!(fs.info().bytes_per_sector, 4096);
        write_all(&mut fs, "f.bin", &pattern(30000, 5));
        save(fs, &img.0);
        fsck_clean(&img.0);
        assert_eq!(mread(&img.0, "/f.bin"), pattern(30000, 5));
    }
    // 512-byte FAT sectors can't live on a 4096-byte-block device.
    let img = mkfs(64, 512, 8);
    assert!(matches!(Fs::mount(mem(std::fs::read(&img.0).unwrap(), 4096), clock), Err(Error::NotFat32(_))));
}
