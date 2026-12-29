//! `cargo xtask release <version>` (ADR 0035): the images for a GitHub
//! release. They carry **no Commodore ROMs**: the user copies them from VICE
//! for Windows into the folder `roms` on the stick (README.md), and the
//! kernel loads them from there (`kernel/src/romset.rs`).
//!
//! `out/release/<version>/`:
//! - `viceboot-<version>.zip`: `viceboot-<version>.img` (MBR: Windows shows
//!   the stick's files) and the read-me files;
//! - `viceboot-<version>-debug.zip`: the same with the kernel log on screen;
//! - `c64-sdk-<version>-linux-setup`, `c64-sdk-<version>-windows-setup.exe`: the SDK and its installer (ADR 0078,
//!   `sdkrelease.rs`);
//! - `SHA256SUMS`.
//!
//! The stick's partition gets `README.txt`, `LIESMICH.txt`, `LICENSE.txt`,
//! `THIRD-PARTY-NOTICES.txt`, `VERSION.txt` and an empty `roms` folder with
//! a short note. Every image is searched for pieces of every ROM before it
//! is packed; one hit stops the release.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{R, cache, mkdirs, out, root};

pub struct ReleaseImages {
    pub img: PathBuf,
    pub debug: PathBuf,
}

const ROMS_NOTE: &str = "\
Put the Commodore ROMs here (English)
=====================================

VICEBOOT does not include the Commodore ROMs. Copy the folders C64 and
DRIVES from VICE for Windows into this folder, so that you have
roms\\C64\\kernal-901227-03.bin and so on:

1. Download GTK3VICE-3.10-win64.zip from https://vice-emu.sourceforge.io
   (Download, Windows) and unpack it.
2. Open the unpacked folder GTK3VICE-3.10-win64. Copy its folders C64 and
   DRIVES into this folder (roms).
3. Eject the stick safely and boot the PC from it.

Details: README.txt in the stick's top folder.


Hier die Commodore-ROMs ablegen (Deutsch)
=========================================

VICEBOOT enthält die Commodore-ROMs nicht. Kopieren Sie die Ordner C64 und
DRIVES aus VICE für Windows in diesen Ordner, sodass es
roms\\C64\\kernal-901227-03.bin usw. gibt:

1. GTK3VICE-3.10-win64.zip von https://vice-emu.sourceforge.io
   (Download, Windows) herunterladen und entpacken.
2. Den entpackten Ordner GTK3VICE-3.10-win64 öffnen. Dessen Ordner C64 und
   DRIVES in diesen Ordner (roms) kopieren.
3. Den Stick sicher auswerfen und den PC davon starten.

Einzelheiten: LIESMICH.txt im obersten Ordner des Sticks.
";

/// Text files for Windows: CRLF line ends (Notepad shows LF too, older
/// editors don't).
fn crlf(s: &str) -> Vec<u8> {
    s.replace("\r\n", "\n").replace('\n', "\r\n").into_bytes()
}

fn read_text(p: &Path) -> R<String> {
    std::fs::read_to_string(p).map_err(|e| format!("read {}: {e}", p.display()))
}

/// The licence texts of everything inside the image, in one file.
pub fn third_party_notices() -> R<String> {
    let c = cache();
    let mut parts: Vec<(String, PathBuf)> = vec![
        ("VICE 3.10 (x64sc, its data files): GPL-2.0-or-later".into(), root().join("vice/COPYING")),
        (format!("Limine {} (boot loader): BSD-2-Clause", crate::limine::VERSION), c.join(format!("limine-{}/limine-binary/LICENSE", crate::limine::VERSION))),
        (format!("Limine {}: notices of the code it includes", crate::limine::VERSION), c.join(format!("limine-{}/limine-binary/3RDPARTY.md", crate::limine::VERSION))),
        ("musl 1.2.5 (C library): MIT".into(), c.join("musl-1.2.5/musl-1.2.5/COPYRIGHT")),
        ("LLVM 18.1.3 libc++: Apache-2.0 WITH LLVM-exception".into(), c.join("libcxx-18.1.3/llvm-project-18.1.3.src/libcxx/LICENSE.TXT")),
        ("LLVM 18.1.3 libc++abi: Apache-2.0 WITH LLVM-exception".into(), c.join("libcxx-18.1.3/llvm-project-18.1.3.src/libcxxabi/LICENSE.TXT")),
        ("LLVM 18.1.3 libunwind: Apache-2.0 WITH LLVM-exception".into(), c.join("libcxx-18.1.3/llvm-project-18.1.3.src/libunwind/LICENSE.TXT")),
        ("zlib 1.3.1: zlib".into(), c.join("zlib-1.3.1/zlib-1.3.1/LICENSE")),
        ("curl 8.23.0 (libcurl, WiC64): curl".into(), c.join("curl-8.23.0/curl-8.23.0/COPYING")),
        ("Mbed TLS 3.6.8 (WiC64 HTTPS): Apache-2.0 OR GPL-2.0-or-later, used under GPL-2.0-or-later".into(), c.join("mbedtls-3.6.8/mbedtls-3.6.8/LICENSE")),
        ("smoltcp 0.14.0 (TCP/IP, vendored): 0BSD".into(), root().join("kernel/vendor/smoltcp-0.14.0/LICENSE-0BSD.txt")),
        ("OpenCBM's programs for the 1541 (s2.a65, turboread1541.a65; sent to a real drive to read its blocks): BSD-3-Clause".into(), root().join("shared/iecbridge/drivecode/LICENSE")),
    ];
    // The kernel's other Rust crates, with the licence file each ships.
    for (name, version, license, dir) in rust_crates(&root().join("kernel"), &["--target", "x86_64-unknown-none"])? {
        if name == "smoltcp" {
            continue;
        }
        let file = ["LICENSE-MIT", "LICENSE-MIT.txt", "LICENCE-MIT", "LICENSE-0BSD.txt", "LICENSE.md", "LICENSE", "LICENSE.txt", "LICENCE", "COPYING"]
            .iter()
            .map(|f| dir.join(f))
            .find(|p| p.is_file())
            .ok_or_else(|| format!("crate {name} {version}: no licence file in {}", dir.display()))?;
        parts.push((format!("Rust crate {name} {version}: {license}"), file));
    }
    let mut s = String::from(
        "VICEBOOT third-party notices\n============================\n\n\
         VICEBOOT is licensed under the GNU General Public License, version 2 or later\n\
         (LICENSE.txt). Its source code, including the VICE sources and the patches\n\
         applied to them, is in the VICEBOOT repository at the release's tag.\n\n\
         The image contains the following third-party software. Each licence text\n\
         follows. The Commodore ROMs are NOT part of VICEBOOT (README.txt).\n\n",
    );
    for (title, _) in &parts {
        s += &format!("- {title}\n");
    }
    for (title, file) in &parts {
        s += &format!("\n\n{}\n{}\n\n{}", title, "=".repeat(title.len()), read_text(file)?);
    }
    Ok(s)
}

/// (name, version, licence, source dir) of every crate from crates.io linked into what `cargo tree` shows in `dir`
/// with `args`: the kernel, cargo-c64 (ADR 0078).
pub fn rust_crates(dir: &Path, args: &[&str]) -> R<Vec<(String, String, String, PathBuf)>> {
    let o = Command::new("cargo")
        .current_dir(dir)
        .args(["tree", "-e", "normal", "--prefix", "none", "--format", "{p}|{l}"])
        .args(args)
        .output()
        .map_err(|e| format!("cargo tree: {e}"))?;
    if !o.status.success() {
        return Err(format!("cargo tree: {}", String::from_utf8_lossy(&o.stderr)));
    }
    let registry = std::env::var("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cargo")).join("registry/src");
    let regs: Vec<PathBuf> = std::fs::read_dir(&registry).map_err(|e| format!("{}: {e}", registry.display()))?.flatten().map(|e| e.path()).collect();
    let mut v = Vec::new();
    for line in String::from_utf8_lossy(&o.stdout).lines() {
        let (p, license) = line.split_once('|').unwrap_or((line, ""));
        let p = p.trim_end_matches(" (*)");
        let mut w = p.split_whitespace();
        let (Some(name), Some(version)) = (w.next(), w.next()) else { continue };
        let version = version.trim_start_matches('v');
        // Our own crates (path dependencies) are part of VICEBOOT;
        // proc-macros run only while building.
        if p.contains("(/") || p.contains("(proc-macro)") {
            continue;
        }
        if v.iter().any(|(n, ver, _, _): &(String, String, String, PathBuf)| n == name && ver == version) {
            continue;
        }
        let dir = regs.iter().map(|r| r.join(format!("{name}-{version}"))).find(|d| d.is_dir()).ok_or_else(|| format!("crate {name} {version}: source not in {}", registry.display()))?;
        v.push((name.to_string(), version.to_string(), license.to_string(), dir));
    }
    Ok(v)
}

/// Fails if `data` contains a piece of any ROM in `vice/data` or `roms/`
/// (three 32-byte pieces of each, from inside the file, where ROMs have no
/// long runs of one byte).
pub fn assert_no_roms(what: &str, data: &[u8]) -> R<()> {
    use std::collections::HashMap;
    let mut pieces: HashMap<u64, Vec<(String, Vec<u8>)>> = HashMap::new();
    let mut files = Vec::new();
    for d in [root().join("vice/data/C64"), root().join("vice/data/DRIVES"), root().join("roms")] {
        if let Ok(rd) = std::fs::read_dir(&d) {
            files.extend(rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bin")));
        }
    }
    if files.len() < 3 {
        return Err("no ROM files in vice/data or roms/ to check the image against".into());
    }
    for f in &files {
        let rom = std::fs::read(f).map_err(|e| e.to_string())?;
        for k in 1..=3 {
            // A piece of real code: at least 16 different byte values (ROMs
            // have runs of $00/$FF and tables any binary may contain too).
            let varied = |p: &[u8]| {
                let mut seen = [false; 256];
                p.iter().for_each(|&b| seen[b as usize] = true);
                seen.iter().filter(|&&x| x).count() >= 16 && p[..8].iter().any(|&b| b != 0)
            };
            let mut at = rom.len() * k / 4;
            while at + 40 < rom.len() && !varied(&rom[at..at + 32]) {
                at += 1;
            }
            if !varied(&rom[at..at + 32]) {
                return Err(format!("{}: no varied 32-byte piece after byte {}", f.display(), rom.len() * k / 4));
            }
            let piece = rom[at..at + 32].to_vec();
            let key = u64::from_le_bytes(piece[..8].try_into().unwrap());
            pieces.entry(key).or_default().push((f.file_name().unwrap().to_string_lossy().into_owned(), piece));
        }
    }
    let mut i = 0;
    while i + 32 <= data.len() {
        // Most of an image is empty: skip zero blocks whole (the pieces were
        // taken from inside the ROMs and aren't all zero).
        if i % 4096 == 0 && i + 4096 <= data.len() && data[i..i + 4096].iter().all(|&b| b == 0) {
            i += 4096;
            continue;
        }
        let key = u64::from_le_bytes(data[i..i + 8].try_into().unwrap());
        if key != 0 {
            if let Some((name, _)) = pieces.get(&key).and_then(|c| c.iter().find(|(_, p)| data[i..i + 32] == p[..])) {
                return Err(format!("{what} contains part of the ROM {name} at byte {i}: not publishable"));
            }
        }
        i += 1;
    }
    Ok(())
}

/// Builds the release images (no ROMs) into `dir` as `<stem>.img` and
/// `<stem>-debug.img`, with the stick's files on their partition.
pub fn build_images(kernel: &Path, dir: &Path, stem: &str, version: &str) -> R<ReleaseImages> {
    mkdirs(dir)?;
    let limine = crate::limine::ensure()?;
    let selftest = cache().join("selftest.bin");
    crate::image::write_selftest_module(&selftest)?;
    let ramdisk = cache().join("ramdisk-release.tar");
    crate::image::write_ramdisk_release(&ramdisk)?;
    assert_no_roms("the release ramdisk", &std::fs::read(&ramdisk).map_err(|e| e.to_string())?)?;
    let notices = third_party_notices()?;
    let readme = read_text(&root().join("README.md"))?;
    let liesmich = read_text(&root().join("README.de.md"))?;
    let license = read_text(&root().join("LICENSE"))?;
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("README.txt", crlf(&readme)),
        ("LIESMICH.txt", crlf(&liesmich)),
        ("LICENSE.txt", crlf(&license)),
        ("THIRD-PARTY-NOTICES.txt", crlf(&notices)),
        ("VERSION.txt", crlf(&format!("VICEBOOT {version}\n"))),
        ("roms/LIES-MICH_READ-ME.txt", crlf(ROMS_NOTE)),
    ];
    let mut made = Vec::new();
    for (suffix, cmdline) in [("", None), ("-debug", Some("debug"))] {
        let conf = crate::image::limine_conf(cmdline)?;
        let p = crate::image::Payload { kernel, limine: &limine, selftest: &selftest, ramdisk: &ramdisk, conf: &conf };
        let img = dir.join(format!("{stem}{suffix}.img"));
        crate::image::build_img_mbr(&p, &img)?;
        for (name, data) in &files {
            crate::seed_boot_file(&img, name, data)?;
        }
        made.push(img);
    }
    let debug = made.pop().unwrap();
    let img = made.pop().unwrap();
    Ok(ReleaseImages { img, debug })
}

pub fn cmd_release(version: &str) -> R<()> {
    crate::util::require_linux()?;
    if !version.starts_with('v') || version.len() < 2 || !version[1..].chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err(format!("version `{version}`: use the tag's form, e.g. v0.1.0"));
    }
    // The SDK from what is committed, as the tag will show it (ADR 0078).
    let changed = crate::util::output(Command::new("git").current_dir(root()).args(["status", "--porcelain", "--untracked-files=no", "--", "c64-rs", "cargo-c64", "c64-sdk-setup", "docs/sdk", "acceptance"]))?;
    if !changed.trim().is_empty() {
        return Err(format!("the SDK has changes that aren't committed; commit them first:\n{changed}"));
    }
    let k = crate::kernel::build(false, &[])?;
    let dir = out().join("release").join(version);
    let _ = std::fs::remove_dir_all(&dir);
    let stem = format!("viceboot-{version}");
    let imgs = build_images(&k, &dir, &stem, version)?;
    let mut sums = Vec::new();
    for img in [&imgs.img, &imgs.debug] {
        let data = std::fs::read(img).map_err(|e| e.to_string())?;
        assert_no_roms(&img.display().to_string(), &data)?;
        eprintln!("xtask: {}: no ROM inside", img.display());
        let zip = img.with_extension("zip");
        // Python's zipfile: WSL's Ubuntu has no `zip`.
        let st = Command::new("python3")
            .args(["-c", "import sys, zipfile\nwith zipfile.ZipFile(sys.argv[1], 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:\n    for p in sys.argv[2:]:\n        z.write(p, p.rsplit('/', 1)[-1])"])
            .arg(&zip)
            .arg(img)
            .arg(root().join("README.md"))
            .arg(root().join("README.de.md"))
            .status()
            .map_err(|e| format!("python3: {e}"))?;
        if !st.success() {
            return Err(format!("packing {} failed", zip.display()));
        }
        sums.push(zip);
        sums.push(img.clone());
    }
    // ADR 0078: the SDK with its installer, for Linux and Windows.
    let common = crate::sdkrelease::common_files(version)?;
    for os in [crate::sdkrelease::Os::Linux, crate::sdkrelease::Os::Windows] {
        let setup = crate::sdkrelease::build_installer(os, &dir, version, &common)?;
        eprintln!("xtask: {}: no ROM inside", setup.display());
        sums.push(setup);
    }
    let o = Command::new("sha256sum").current_dir(&dir).args(sums.iter().map(|p| p.file_name().unwrap())).output().map_err(|e| e.to_string())?;
    std::fs::write(dir.join("SHA256SUMS"), &o.stdout).map_err(|e| e.to_string())?;
    for z in sums.iter().filter(|p| !p.extension().is_some_and(|x| x == "img")) {
        let len = std::fs::metadata(z).map(|m| m.len()).unwrap_or(0);
        eprintln!("xtask: release file {} ({:.1} MiB)", z.display(), len as f64 / 1048576.0);
    }
    eprintln!("xtask: {}", dir.join("SHA256SUMS").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom(name: &str) -> Vec<u8> {
        std::fs::read(root().join("vice/data").join(name)).unwrap()
    }

    #[test]
    fn the_rom_guard_finds_a_rom_anywhere() {
        // Positive control: a ROM (or a part of one) at an odd offset in a
        // large image, after zero blocks and $FF runs.
        for (name, at) in [("C64/kernal-901227-03.bin", 0), ("C64/chargen-901225-01.bin", 12345), ("DRIVES/dos1541-325302-01+901229-05.bin", 70001)] {
            let r = rom(name);
            let mut img = vec![0u8; 1 << 20];
            img[8192..20000].fill(0xFF);
            img[300_000 + at..300_000 + at + r.len()].copy_from_slice(&r);
            let e = assert_no_roms("test image", &img).unwrap_err();
            assert!(e.contains(".bin"), "{e}");
            // A third of the ROM is enough.
            let mut part = vec![0u8; 1 << 20];
            part[500_001..500_001 + r.len() / 3 + 64].copy_from_slice(&r[r.len() / 4 - 32..r.len() / 4 + r.len() / 3 + 32]);
            assert!(assert_no_roms("part", &part).is_err(), "{name}: a third not found");
        }
    }

    #[test]
    fn the_rom_guard_passes_runs_and_unrelated_bytes() {
        let mut img = vec![0u8; 1 << 20];
        img[4096..200_000].fill(0xFF);
        img[300_000..300_256].copy_from_slice(&(0..=255u8).collect::<Vec<_>>());
        for (i, b) in img[400_000..600_000].iter_mut().enumerate() {
            *b = (i as u32).wrapping_mul(2654435761).rotate_left(7) as u8;
        }
        assert_no_roms("test image", &img).unwrap();
    }
}
