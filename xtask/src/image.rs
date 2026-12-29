//! Bootable images (Phase 0/1):
//! - raw GPT disk image: one FAT32 partition (type EF00 = ESP, name VICEBOOT),
//!   Limine BIOS stage installed into the GPT gap (`limine bios-install` without a
//!   partition number, as in the Limine template), so BIOS and UEFI both boot it.
//! - hybrid ISO (El Torito BIOS + UEFI), the xorriso call from Limine's USAGE.md.

use std::path::Path;
use std::process::Command;

use crate::util::{R, cache, copy, mkdirs, root, run};

const IMG_MIB: u64 = 128;
const SECTOR: u64 = 512;
const PART_START: u64 = 2048; // 1 MiB

/// Everything that goes into the boot filesystem.
pub struct Payload<'a> {
    pub kernel: &'a Path,
    pub limine: &'a Path,
    /// Phase 1 selftest module (`/boot/selftest.bin`, see shared/testpattern).
    pub selftest: &'a Path,
    /// Phase 4a ramdisk (`/boot/ramdisk.tar`, see `write_ramdisk`).
    pub ramdisk: &'a Path,
    /// The limine.conf to put on the image (normally boot/limine.conf, see `limine_conf`).
    pub conf: &'a Path,
}

/// boot/limine.conf, optionally with a kernel command line added to the VICEBOOT
/// entry. Written to the cache; returns its path.
pub fn limine_conf(cmdline: Option<&str>) -> R<std::path::PathBuf> {
    limine_conf_with(cmdline.map(|c| format!("cmdline: {c}")))
}

/// boot/limine.conf with a fixed framebuffer resolution (Limine protocol
/// per-entry option `resolution: WxH`, CONFIG.md v12.11.3).
pub fn limine_conf_resolution(w: u32, h: u32) -> R<std::path::PathBuf> {
    limine_conf_with(Some(format!("resolution: {w}x{h}")))
}

/// boot/limine.conf with one extra line in the VICEBOOT entry.
fn limine_conf_with(extra: Option<String>) -> R<std::path::PathBuf> {
    let src = std::fs::read_to_string(root().join("boot/limine.conf")).map_err(|e| e.to_string())?;
    let Some(cmd) = extra else { return Ok(root().join("boot/limine.conf")) };
    let mut out = String::new();
    let mut added = false;
    for line in src.lines() {
        out.push_str(line);
        out.push('\n');
        if !added && line.trim_start().starts_with("path:") {
            out.push_str(&format!("{cmd}\n"));
            added = true;
        }
    }
    if !added {
        return Err("boot/limine.conf has no `path:` line to attach an option to".into());
    }
    let dst = cache().join(format!("limine-{}.conf", cmd.replace(|c: char| !c.is_ascii_alphanumeric(), "_")));
    std::fs::write(&dst, out).map_err(|e| e.to_string())?;
    Ok(dst)
}

/// Write the selftest module file (content from `testpattern::selftest_byte`).
pub fn write_selftest_module(path: &Path) -> R<()> {
    let data: Vec<u8> = (0..testpattern::SELFTEST_MODULE_LEN).map(testpattern::selftest_byte).collect();
    std::fs::write(path, data).map_err(|e| format!("write {}: {e}", path.display()))
}

/// The ramdisk archive (ADR 0012): the `/selftest` fixture (always) and the ROM
/// images from `roms/` (git-ignored; whatever the owner put there). Returns the
/// list of ROM files included.
pub fn write_ramdisk(path: &Path) -> R<Vec<String>> {
    let mut w = ustar::Writer::new();
    let wr = |e: ustar::WriteError| format!("ramdisk: {e:?}");
    w.dir("selftest").map_err(wr)?;
    for (n, &(name, len)) in testpattern::RAMDISK_FIXTURE.iter().enumerate() {
        let data: Vec<u8> = (0..len).map(|i| testpattern::ramdisk_fixture_byte(n, i)).collect();
        w.file(name, &data).map_err(wr)?;
    }
    // Phase 8: user test programs and their expected results (xtask/src/userland.rs).
    w.dir("bin").map_err(wr)?;
    w.dir("bin/tests").map_err(wr)?;
    for t in crate::userland::tests()? {
        w.file(&format!("bin/tests/{}", t.name), &t.elf).map_err(wr)?;
        w.file(&format!("bin/tests/{}.expected", t.name), t.expected.as_bytes()).map_err(wr)?;
    }
    w.dir("bin/nettests").map_err(wr)?;
    for t in crate::userland::net_tests()? {
        w.file(&format!("bin/nettests/{}", t.name), &t.elf).map_err(wr)?;
        w.file(&format!("bin/nettests/{}.expected", t.name), t.expected.as_bytes()).map_err(wr)?;
    }
    // Phase 11.1: the program that talks to a real drive's adapter (ADR 0031).
    w.dir("bin/iectests").map_err(wr)?;
    for (name, elf) in crate::userland::iec_tests()? {
        w.file(&format!("bin/iectests/{name}"), elf).map_err(wr)?;
    }
    // Phase 9: VICE x64sc and its data files (ADR 0018).
    let x64sc = crate::vice::x64sc()?;
    w.file("bin/x64sc", &std::fs::read(&x64sc).map_err(|e| format!("read {}: {e}", x64sc.display()))?).map_err(wr)?;
    w.dir("vice").map_err(wr)?;
    w.dir("vice/C64").map_err(wr)?;
    w.dir("vice/DRIVES").map_err(wr)?;
    for (name, data) in crate::vice::data_files()? {
        w.file(&format!("vice/{name}"), &data).map_err(wr)?;
    }
    // The Linux reference run for ktest-vice: its arguments (one per line) and frame.
    if let Some(frame) = crate::vice::reference_frame(&x64sc)? {
        w.dir("vice-test").map_err(wr)?;
        w.file("vice-test/args", crate::vice::REFERENCE_ARGS.join("\n").as_bytes()).map_err(wr)?;
        w.file("vice-test/last.frame", &frame).map_err(wr)?;
        // Phase 10 (ktest-vice): the settings menu screens as on Linux; `list`
        // has one `name<TAB>key script` per line, the arguments come first.
        w.dir("vice-test/ui").map_err(wr)?;
        let mut list = format!("{}
", crate::vice::UI_ARGS.join("	"));
        for (name, script, f) in crate::vice::ui_reference_frames(&x64sc)? {
            w.file(&format!("vice-test/ui/{name}.frame"), &f).map_err(wr)?;
            list += &format!("{name}	{script}
");
        }
        w.file("vice-test/ui/list", list.as_bytes()).map_err(wr)?;
        // Phase 9c (ktest-vicemedia): a disk image, a cartridge, a SID tone.
        w.dir("vice-test/media").map_err(wr)?;
        w.file("vice-test/media/test.d64", &crate::c64media::d64("VICEBOOT", "TEST", &crate::c64media::exit_prg(42))).map_err(wr)?;
        w.file("vice-test/media/test.crt", &crate::c64media::crt_exit("VICEBOOT TEST", 43)).map_err(wr)?;
        w.file("vice-test/media/tone.prg", &crate::c64media::tone_prg(440.0)).map_err(wr)?;
        w.file("vice-test/media/joy.prg", &crate::c64media::joystick_prg()).map_err(wr)?;
        w.file("vice-test/media/mouse.prg", &crate::c64media::mouse_prg()).map_err(wr)?;
        w.file("vice-test/media/wic64.prg", &crate::wic64test::program()).map_err(wr)?;
        w.file("vice-test/media/wic64-offline.prg", &crate::wic64test::offline_program()).map_err(wr)?;
        w.file("vice-test/media/printer.prg", &crate::c64media::printer_prg()).map_err(wr)?;
        w.file("vice-test/media/rs232.prg", &crate::c64media::rs232_prg()).map_err(wr)?;
        w.file("vice-test/media/iec.prg", &crate::c64media::iec_prg(false)).map_err(wr)?;
        w.file("vice-test/media/iec-wait.prg", &crate::c64media::iec_prg(true)).map_err(wr)?;
        w.file("vice-test/media/iec-none.prg", &crate::c64media::iec_none_prg()).map_err(wr)?;
        w.file("vice-test/media/iec-direct.prg", &crate::c64media::iec_direct_prg()).map_err(wr)?;
        w.file("vice-test/media/real.d64", &crate::c64media::real_d64()).map_err(wr)?;
        w.file("vice-test/media/real.prg", &crate::c64media::real_prg()).map_err(wr)?;
        // The testprogs accuracy check (ktest-testprogs): the programs and, per
        // test, the Linux exit code and the arguments (tab-separated).
        let progs = crate::testprogs::fetch()?;
        let (sys, home) = crate::vice::stage_linux()?;
        let codes = crate::testprogs::reference(&x64sc, &progs, &sys, &home)?;
        let mut list = String::new();
        let mut dirs = std::collections::BTreeSet::new();
        w.dir("testprogs").map_err(wr)?;
        for (t, code) in crate::testprogs::TESTS.iter().zip(&codes) {
            let mut d = String::from("testprogs");
            for part in t.dir.split('/') {
                d = format!("{d}/{part}");
                if dirs.insert(d.clone()) {
                    w.dir(&d).map_err(wr)?;
                }
            }
            let path = format!("testprogs/{}/{}", t.dir, t.prg);
            let data = std::fs::read(progs.join(t.dir).join(t.prg)).map_err(|e| e.to_string())?;
            w.file(&path, &data).map_err(wr)?;
            let args = crate::testprogs::args(t);
            list.push_str(&format!("{code}\t{}/{}\t/{path}\t{}\n", t.dir, t.prg, args.join("\t")));
        }
        w.file("testprogs/list", list.as_bytes()).map_err(wr)?;
    }
    let mut roms = Vec::new();
    let dir = root().join("roms");
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for f in files {
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            if name == "README.md" {
                continue;
            }
            if !crate::roms::verify(&f)? {
                eprintln!("xtask: note: roms/{name} is not a known ROM revision; included unchecked");
            }
            let data = std::fs::read(&f).map_err(|e| format!("read {}: {e}", f.display()))?;
            w.file(&format!("roms/{name}"), &data).map_err(wr)?;
            roms.push(name);
        }
    }
    std::fs::write(path, w.finish()).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(roms)
}

/// The ramdisk of a release image (ADR 0035): the `/selftest` fixture, VICE
/// and its data files, and nothing else: no ROMs, no test programs, no
/// reference frames (rendered with the ROMs).
pub fn write_ramdisk_release(path: &Path) -> R<()> {
    let mut w = ustar::Writer::new();
    let wr = |e: ustar::WriteError| format!("ramdisk: {e:?}");
    w.dir("selftest").map_err(wr)?;
    for (n, &(name, len)) in testpattern::RAMDISK_FIXTURE.iter().enumerate() {
        let data: Vec<u8> = (0..len).map(|i| testpattern::ramdisk_fixture_byte(n, i)).collect();
        w.file(name, &data).map_err(wr)?;
    }
    w.dir("bin").map_err(wr)?;
    let x64sc = crate::vice::x64sc()?;
    w.file("bin/x64sc", &std::fs::read(&x64sc).map_err(|e| format!("read {}: {e}", x64sc.display()))?).map_err(wr)?;
    w.dir("vice").map_err(wr)?;
    w.dir("vice/C64").map_err(wr)?;
    w.dir("vice/DRIVES").map_err(wr)?;
    for (name, data) in crate::vice::data_files_without_roms()? {
        w.file(&format!("vice/{name}"), &data).map_err(wr)?;
    }
    std::fs::write(path, w.finish()).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn build_img(p: &Payload, out: &Path) -> R<()> {
    build_img_as(p, out, false)
}

/// The same boot filesystem on an **MBR** disk: one bootable FAT32 partition
/// (type 0x0C), like a stick prepared by Rufus in ISO mode or formatted by
/// Windows. Delivered as `out/viceboot-mbr.img` (ADR 0022: Windows gives the
/// partition a drive letter); also the test that VICEBOOT finds its boot
/// partition on such sticks (Phase 4b, found on LAPTOP-VEGA).
pub fn build_img_mbr(p: &Payload, out: &Path) -> R<()> {
    build_img_as(p, out, true)
}

/// MBR disk signature of `build_img_mbr` images.
pub const MBR_DISK_ID: u32 = 0x5649_4345;

fn build_img_as(p: &Payload, out: &Path, mbr: bool) -> R<()> {
    if let Some(d) = out.parent() {
        mkdirs(d)?;
    }
    let _ = std::fs::remove_file(out);
    let total = IMG_MIB * 1024 * 1024 / SECTOR;
    let last_usable = if mbr { total - 1 } else { total - 34 }; // GPT: 33 sectors backup + 1 header
    let part_sectors = last_usable - PART_START + 1;
    {
        let f = std::fs::File::create(out).map_err(|e| format!("create {}: {e}", out.display()))?;
        f.set_len(total * SECTOR).map_err(|e| e.to_string())?;
    }
    // Partition 1: the FAT32 filesystem (ESP type, name VICEBOOT).
    // Partition 2: Limine's BIOS stage 2 (type EF02, no filesystem), in the gap
    // between the GPT entries (LBA 2..33) and partition 1. Limine v12 refuses a
    // BIOS install on GPT without one (ADR 0001).
    if mbr {
        let script = format!("label: dos\nlabel-id: {MBR_DISK_ID:#010x}\nstart={PART_START}, size={part_sectors}, type=c, bootable\n");
        let mut c = Command::new("sfdisk")
            .arg("-q")
            .arg(out)
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("sfdisk: {e}"))?;
        std::io::Write::write_all(&mut c.stdin.take().unwrap(), script.as_bytes()).map_err(|e| e.to_string())?;
        let o = c.wait_with_output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(format!("sfdisk failed: {}", String::from_utf8_lossy(&o.stderr)));
        }
        run(Command::new(p.limine.join("limine")).arg("bios-install").arg(out))?;
    } else {
    run(Command::new("sgdisk")
        .arg(out)
        .arg("-a=1")
        .arg(format!("-n=1:{PART_START}:{last_usable}"))
        .arg("-t=1:ef00")
        .arg("-c=1:VICEBOOT")
        .arg(format!("-n=2:34:{}", PART_START - 1))
        .arg("-t=2:ef02")
        .arg("-c=2:LIMINE-BIOS"))?;
    run(Command::new(p.limine.join("limine")).arg("bios-install").arg(out).arg("2"))?;
    }

    let fs = format!("{}@@{}", out.display(), PART_START * SECTOR);
    let mt = |c: &str| {
        let mut cmd = Command::new(c);
        cmd.env("MTOOLS_SKIP_CHECK", "1");
        cmd
    };
    run(mt("mformat").args(["-i", &fs, "-F", "-v", "VICEBOOT", "-T", &part_sectors.to_string(), "::"]))?;
    run(mt("mmd").args(["-i", &fs, "::/EFI", "::/EFI/BOOT", "::/boot", "::/boot/limine", "::/config", "::/disks", "::/logs", "::/output"]))?;
    let put = |src: &Path, dst: &str| run(mt("mcopy").args(["-i", &fs]).arg(src).arg(dst));
    put(p.kernel, "::/boot/kernel")?;
    put(p.selftest, "::/boot/selftest.bin")?;
    put(p.ramdisk, "::/boot/ramdisk.tar")?;
    put(p.conf, "::/boot/limine/limine.conf")?;
    put(&p.limine.join("limine-bios.sys"), "::/boot/limine/limine-bios.sys")?;
    put(&p.limine.join("BOOTX64.EFI"), "::/EFI/BOOT/BOOTX64.EFI")?;
    put(&p.limine.join("BOOTIA32.EFI"), "::/EFI/BOOT/BOOTIA32.EFI")?;
    // Limine's license and third-party notices must accompany its binaries.
    put(&p.limine.join("LICENSE"), "::/boot/limine/LICENSE")?;
    put(&p.limine.join("3RDPARTY.md"), "::/boot/limine/3RDPARTY.md")?;
    Ok(())
}

pub fn build_iso(p: &Payload, out: &Path) -> R<()> {
    let stage = cache().join("iso_root");
    let _ = std::fs::remove_dir_all(&stage);
    mkdirs(&stage.join("boot/limine"))?;
    mkdirs(&stage.join("EFI/BOOT"))?;
    copy(p.kernel, &stage.join("boot/kernel"))?;
    copy(p.selftest, &stage.join("boot/selftest.bin"))?;
    copy(p.ramdisk, &stage.join("boot/ramdisk.tar"))?;
    copy(p.conf, &stage.join("boot/limine/limine.conf"))?;
    for f in ["limine-bios.sys", "limine-bios-cd.bin", "limine-uefi-cd.bin", "LICENSE", "3RDPARTY.md"] {
        copy(&p.limine.join(f), &stage.join("boot/limine").join(f))?;
    }
    for f in ["BOOTX64.EFI", "BOOTIA32.EFI"] {
        copy(&p.limine.join(f), &stage.join("EFI/BOOT").join(f))?;
    }
    if let Some(d) = out.parent() {
        mkdirs(d)?;
    }
    let _ = std::fs::remove_file(out);
    run(Command::new("xorriso")
        .args(["-as", "mkisofs", "-R", "-r", "-J"])
        .args(["-b", "boot/limine/limine-bios-cd.bin", "-no-emul-boot", "-boot-load-size", "4", "-boot-info-table"])
        .args(["-hfsplus", "-apm-block-size", "2048"])
        .args(["--efi-boot", "boot/limine/limine-uefi-cd.bin", "-efi-boot-part", "--efi-boot-image"])
        .arg("--protective-msdos-label")
        .arg(&stage)
        .arg("-o")
        .arg(out))?;
    run(Command::new(p.limine.join("limine")).arg("bios-install").arg(out))?;
    Ok(())
}

/// Size of a storage fixture disk, and of its one FAT32 partition.
pub const FIXTURE_MIB: u64 = 64;
const FIXTURE_PART_MIB: u64 = 40;

/// A test disk for the storage drivers (Phase 4b): GPT (written by our `gpt`
/// crate, so 4 KiB-sector disks work too) with one partition `VBTEST-<tag>`,
/// FAT32 made by `mkfs.fat`, holding the ramdisk's `/selftest` fixture copied
/// in with mtools. The rest of the disk stays free for raw block tests. The
/// kernel test (`tests/storage.rs`) compares every file with the ramdisk copy.
pub fn storage_fixture(out: &Path, tag: &str, bs: usize) -> R<()> {
    storage_fixture_as(out, tag, bs, false)
}

/// The owner's stick (2026-12-03): `viceboot-mbr.img` written over a larger
/// disk that had a GPT, whose backup table (ESP + a Windows "MYDISK"
/// partition) survives at the disk's end. A sparse copy of `mbr` grown to
/// `mib` MiB, then the backup header and entries of such a GPT at the end.
pub fn stale_gpt_stick(mbr: &Path, out: &Path, mib: u64) -> R<()> {
    let bs = 512usize;
    let blocks = mib * 1024 * 1024 / bs as u64;
    crate::util::copy(mbr, out)?;
    let f = std::fs::OpenOptions::new().write(true).open(out).map_err(|e| format!("{}: {e}", out.display()))?;
    f.set_len(blocks * bs as u64).map_err(|e| e.to_string())?;
    let part = |index: u32, type_guid: gpt::Guid, first_lba: u64, last_lba: u64, name: &str| gpt::Partition {
        index,
        type_guid,
        unique_guid: gpt::Guid([0x40 + index as u8; 16]),
        first_lba,
        last_lba,
        attributes: 0,
        name: name.into(),
    };
    let parts = [part(1, gpt::TYPE_ESP, 2048, 262_143, "VICEBOOT"), part(2, gpt::TYPE_BASIC_DATA, 262_144, blocks - 2048, "MYDISK")];
    use std::io::{Seek, SeekFrom, Write};
    let mut f = f;
    // Only the backup copy (entries + header at the end): the image's own
    // MBR and filesystem stay as written.
    for (lba, bytes) in gpt::build(bs, blocks, gpt::Guid([0xD2; 16]), &parts) {
        if lba >= blocks - 33 {
            f.seek(SeekFrom::Start(lba * bs as u64)).map_err(|e| e.to_string())?;
            f.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The same on an MBR disk (partition type 0x0C). MBR partitions have no
/// names, so the tag goes into the FAT volume label (`VBTEST-<tag>`, at most
/// 11 characters).
pub fn storage_fixture_mbr(out: &Path, tag: &str) -> R<()> {
    storage_fixture_as(out, tag, 512, true)
}

fn storage_fixture_as(out: &Path, tag: &str, bs: usize, mbr: bool) -> R<()> {
    let blocks = FIXTURE_MIB * 1024 * 1024 / bs as u64;
    let first = 1024 * 1024 / bs as u64;
    let count = FIXTURE_PART_MIB * 1024 * 1024 / bs as u64;
    let mut guid = [0x5Au8; 16];
    for (i, b) in tag.bytes().enumerate().take(16) {
        guid[i] = b;
    }
    let part = gpt::Partition {
        index: 1,
        type_guid: gpt::TYPE_BASIC_DATA,
        unique_guid: gpt::Guid(guid),
        first_lba: first,
        last_lba: first + count - 1,
        attributes: 0,
        name: format!("VBTEST-{tag}"),
    };
    let mut disk = vec![0u8; (blocks * bs as u64) as usize];
    if mbr {
        disk[440..444].copy_from_slice(&0x5654_4D42u32.to_le_bytes());
        let e = &mut disk[446..462];
        e[4] = 0x0C;
        e[8..12].copy_from_slice(&(first as u32).to_le_bytes());
        e[12..16].copy_from_slice(&(count as u32).to_le_bytes());
        disk[510] = 0x55;
        disk[511] = 0xAA;
    } else {
        for (lba, bytes) in gpt::build(bs, blocks, gpt::Guid([0xD1; 16]), &[part]) {
            let o = lba as usize * bs;
            disk[o..o + bytes.len()].copy_from_slice(&bytes);
        }
    }
    let label = if mbr { format!("VBTEST-{tag}") } else { "VBTEST".into() };
    if label.len() > 11 {
        return Err(format!("FAT label {label} longer than 11 characters"));
    }
    // The filesystem, made and filled as a file of its own, then put in place.
    mkdirs(&cache())?;
    let vol = cache().join(format!("fixture-{tag}.fat"));
    let _ = std::fs::remove_file(&vol);
    std::fs::write(&vol, vec![0u8; (count * bs as u64) as usize]).map_err(|e| e.to_string())?;
    run(Command::new("mkfs.fat").args(["-F", "32", "-n", &label, "-S", &bs.to_string(), "-s", "1"]).arg(&vol))?;
    let mt = |c: &str| {
        let mut cmd = Command::new(c);
        cmd.env("MTOOLS_SKIP_CHECK", "1");
        cmd
    };
    let mut made = std::collections::BTreeSet::new();
    let src = cache().join(format!("fixture-{tag}.file"));
    for (n, &(name, len)) in testpattern::RAMDISK_FIXTURE.iter().enumerate() {
        let parts: Vec<&str> = name.split('/').collect();
        for k in 1..parts.len() {
            let dir = parts[..k].join("/");
            if made.insert(dir.clone()) {
                run(mt("mmd").arg("-i").arg(&vol).arg(format!("::/{dir}")))?;
            }
        }
        let data: Vec<u8> = (0..len).map(|i| testpattern::ramdisk_fixture_byte(n, i)).collect();
        std::fs::write(&src, data).map_err(|e| e.to_string())?;
        run(mt("mcopy").arg("-i").arg(&vol).arg(&src).arg(format!("::/{name}")))?;
    }
    let fat = std::fs::read(&vol).map_err(|e| e.to_string())?;
    let o = first as usize * bs;
    disk[o..o + fat.len()].copy_from_slice(&fat);
    let _ = std::fs::remove_file(&vol);
    let _ = std::fs::remove_file(&src);
    if let Some(d) = out.parent() {
        mkdirs(d)?;
    }
    std::fs::write(out, disk).map_err(|e| format!("write {}: {e}", out.display()))
}

/// The owner's setup (2026-12-03): a stick written from `viceboot.img`, then a
/// FAT32 partition of their own added with Windows in the free space. `img`
/// (a copy of a boot image) grows by `mib` MiB and gets partition 3 (basic
/// data, FAT32, `label`) holding `files` (path on the volume, contents).
/// Returns the partition's first byte, so the caller can check it stays untouched.
pub fn add_user_partition(img: &Path, mib: u64, label: &str, files: &[(&str, Vec<u8>)]) -> R<u64> {
    let old = std::fs::metadata(img).map_err(|e| e.to_string())?.len();
    let start = old / SECTOR; // the old end is MiB-aligned
    let f = std::fs::OpenOptions::new().write(true).open(img).map_err(|e| format!("open {}: {e}", img.display()))?;
    f.set_len(old + mib * 1024 * 1024).map_err(|e| e.to_string())?;
    drop(f);
    // -e: move the backup GPT to the new end; then the partition up to the end.
    run(Command::new("sgdisk").arg(img).arg("-e"))?;
    run(Command::new("sgdisk").arg(img).arg(format!("-n=3:{start}:0")).arg("-t=3:0700").arg("-c=3:Basic data partition"))?;
    let end = (old + mib * 1024 * 1024) / SECTOR - 34; // last usable sector
    let sectors = end - start + 1;
    fat_volume_into(img, start * SECTOR, sectors, label, files)?;
    Ok(start * SECTOR)
}

/// A disk like a PC's system disk, for "not shown" checks: GPT, one EFI system
/// partition with a FAT32 filesystem labelled `label`.
pub fn esp_disk(out: &Path, mib: u64, label: &str) -> R<()> {
    if let Some(d) = out.parent() {
        mkdirs(d)?;
    }
    let _ = std::fs::remove_file(out);
    let f = std::fs::File::create(out).map_err(|e| format!("create {}: {e}", out.display()))?;
    f.set_len(mib * 1024 * 1024).map_err(|e| e.to_string())?;
    drop(f);
    let last = mib * 1024 * 1024 / SECTOR - 34;
    run(Command::new("sgdisk").arg(out).arg(format!("-n=1:{PART_START}:{last}")).arg("-t=1:ef00").arg("-c=1:EFI system partition"))?;
    fat_volume_into(out, PART_START * SECTOR, last - PART_START + 1, label, &[("EFI/BOOT/BOOTX64.EFI", b"not a real loader".to_vec())])
}

/// mkfs.fat a FAT32 volume of `sectors` 512-byte sectors with `files`, then
/// write it into `disk` at byte `offset`.
fn fat_volume_into(disk: &Path, offset: u64, sectors: u64, label: &str, files: &[(&str, Vec<u8>)]) -> R<()> {
    mkdirs(&cache())?;
    // Unique per call: test cases build their disks at the same time.
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let vol = cache().join(format!("uservol-{label}-{}-{n}.fat", std::process::id()));
    let _ = std::fs::remove_file(&vol);
    std::fs::File::create(&vol).and_then(|f| f.set_len(sectors * SECTOR)).map_err(|e| e.to_string())?;
    run(Command::new("mkfs.fat").args(["-F", "32", "-n", label, "-S", "512", "-s", "1"]).arg(&vol))?;
    let mt = |c: &str| {
        let mut cmd = Command::new(c);
        cmd.env("MTOOLS_SKIP_CHECK", "1");
        cmd
    };
    let src = cache().join(format!("uservol-{label}-{}-{n}.file", std::process::id()));
    let mut made = std::collections::BTreeSet::new();
    for (name, data) in files {
        let parts: Vec<&str> = name.split('/').collect();
        for k in 1..parts.len() {
            let dir = parts[..k].join("/");
            if made.insert(dir.clone()) {
                run(mt("mmd").arg("-i").arg(&vol).arg(format!("::/{dir}")))?;
            }
        }
        std::fs::write(&src, data).map_err(|e| e.to_string())?;
        run(mt("mcopy").arg("-i").arg(&vol).arg(&src).arg(format!("::/{name}")))?;
    }
    let bytes = std::fs::read(&vol).map_err(|e| e.to_string())?;
    use std::io::{Seek, SeekFrom, Write};
    let mut f = std::fs::OpenOptions::new().write(true).open(disk).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(offset)).and_then(|_| f.write_all(&bytes)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&vol);
    let _ = std::fs::remove_file(&src);
    Ok(())
}
