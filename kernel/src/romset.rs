//! The Commodore ROMs from the stick (ADR 0035). VICEBOOT's images carry no
//! ROMs: the user copies the `C64` and `DRIVES` folders of VICE for Windows
//! (or loose ROM files) into the folder `roms` on the stick. Before VICE
//! starts, every file there that `romset::classify` recognises is copied into
//! `/romset/C64` or `/romset/DRIVES` (RAM), where VICE finds it as a second
//! system directory (`-directory /vice:/romset`).
//!
//! Files with the name of a VICE ROM but other content are not used and are
//! reported (wrong revision or damaged copy).

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::fs::{self, Kind as FileKind};
use crate::kprintln;
use ::romset::{Dir, Kind};

/// Where VICE's second system directory lives (RAM).
pub const DIR: &str = "/romset";
/// The folder on the stick's boot partition.
pub fn source() -> String {
    format!("{}/roms", fs::BOOT_VOLUME)
}
/// Folders below `roms` are searched this deep (`roms\GTK3VICE-3.10-win64\C64`).
const MAX_DEPTH: usize = 3;
/// Files looked at, at most (a whole VICE folder has a few hundred).
const MAX_FILES: usize = 2000;
/// Bytes copied, at most (all of VICE's ROMs: about 400 KiB).
const MAX_BYTES: usize = 4 << 20;

#[derive(Default, Clone, Debug)]
pub struct Report {
    /// The stick's `roms` folder exists.
    pub folder: bool,
    /// Recognised VICE ROMs (VICE's names), and other ROM files used as is.
    pub known: Vec<&'static str>,
    pub other: Vec<String>,
    /// Files with a VICE ROM's name but other content: (path, VICE name).
    pub damaged: Vec<(String, &'static str)>,
    /// The ROMs x64sc needs that are in neither system directory.
    pub missing: Vec<&'static str>,
}

static REPORT: spin::Once<Report> = spin::Once::new();

/// `load` has run (the stick's `roms` folder was searched).
pub fn searched() -> bool {
    REPORT.is_completed()
}

pub fn report() -> Report {
    REPORT.get().cloned().unwrap_or_default()
}

/// Files below `path`, with the name of the folder each is in (`""` for
/// `roms` itself, `romset::classify`'s rule).
fn walk(path: &str, depth: usize, found: &mut Vec<(String, String)>) {
    let Ok(mut entries) = fs::read_dir(path) else { return };
    let folder = if depth == 0 { "" } else { path.rsplit('/').next().unwrap_or("") };
    // Files first, then the folders C64 and DRIVES, then the rest (a whole
    // VICE folder has many files in `bin`, `lib`, `share`: MAX_FILES must
    // not run out before C64).
    entries.sort_by_key(|e| match e.kind {
        FileKind::Dir if e.name.eq_ignore_ascii_case("C64") || e.name.eq_ignore_ascii_case("DRIVES") => 1,
        FileKind::Dir => 2,
        _ => 0,
    });
    for e in entries {
        if found.len() >= MAX_FILES {
            return;
        }
        let p = format!("{path}/{}", e.name);
        match e.kind {
            FileKind::Dir if depth < MAX_DEPTH => walk(&p, depth + 1, found),
            FileKind::File if (e.size as usize) <= ::romset::MAX_SIZE => found.push((p, folder.into())),
            _ => {}
        }
    }
}

fn have(name: &str) -> bool {
    ["/vice/C64", "/romset/C64"].iter().any(|d| fs::metadata(&format!("{d}/{name}")).is_ok())
}

/// Copies the ROMs from the stick into `/romset` (once; later calls return the
/// first report). Never fails: what is missing is in the report.
pub fn load() -> Report {
    REPORT
        .call_once(|| {
            let mut r = Report::default();
            let mem = Arc::new(fs::memfs::MemFs::new(MAX_BYTES + (64 << 10)));
            if fs::mount(DIR, mem).is_err() {
                kprintln!("roms: cannot mount {DIR}");
            }
            for d in [Dir::C64, Dir::Drives] {
                let _ = fs::create_dir(&format!("{DIR}/{}", d.name()));
            }
            let src = source();
            r.folder = fs::metadata(&src).is_ok_and(|m| m.kind == FileKind::Dir);
            let mut files = Vec::new();
            if r.folder {
                walk(&src, 0, &mut files);
            }
            let mut bytes = 0usize;
            for (path, folder) in &files {
                let name = path.rsplit('/').next().unwrap_or("");
                let Ok(data) = fs::read(path) else {
                    kprintln!("roms: cannot read {path}");
                    continue;
                };
                let (dir, target) = match ::romset::classify(name, folder, &data) {
                    Kind::Known(rom) => {
                        if r.known.contains(&rom.name) {
                            continue; // the same ROM twice (two VICE folders)
                        }
                        r.known.push(rom.name);
                        (rom.dir, String::from(rom.name))
                    }
                    Kind::Other(dir) => {
                        r.other.push(name.into());
                        (dir, String::from(name))
                    }
                    Kind::Damaged(rom) => {
                        kprintln!("roms: {path}: not the original {} (wrong revision or damaged copy): not used", rom.name);
                        r.damaged.push((path.clone(), rom.name));
                        continue;
                    }
                    Kind::Ignored => continue,
                };
                if bytes + data.len() > MAX_BYTES {
                    kprintln!("roms: more than {} KiB of ROMs; {path} and the rest not used", MAX_BYTES >> 10);
                    break;
                }
                bytes += data.len();
                let to = format!("{DIR}/{}/{target}", dir.name());
                if let Err(e) = fs::write_atomic(&to, &data) {
                    kprintln!("roms: cannot copy {path} to {to}: {e:?}");
                }
            }
            r.missing = ::romset::REQUIRED.iter().copied().filter(|n| !have(n)).collect();
            r.known.sort_unstable();
            kprintln!(
                "roms: {} {}: {} VICE ROMs recognised, {} other ROM files, {} damaged; missing for x64sc: {}",
                src,
                if r.folder { "searched" } else { "not found" },
                r.known.len(),
                r.other.len(),
                r.damaged.len(),
                if r.missing.is_empty() { String::from("none") } else { r.missing.join(" ") }
            );
            if !r.known.is_empty() {
                kprintln!("roms: recognised: {}", r.known.join(" "));
            }
            if !r.other.is_empty() {
                kprintln!("roms: used as they are: {}", r.other.join(" "));
            }
            if ["/vice/DRIVES", "/romset/DRIVES"].iter().all(|d| fs::metadata(&format!("{d}/{}", ::romset::DRIVE_DEFAULT)).is_err()) {
                kprintln!("roms: no 1541 ROM ({}): VICE's disk drive emulation needs it", ::romset::DRIVE_DEFAULT);
            }
            r
        })
        .clone()
}

/// The screen text when x64sc can't start for want of ROMs (English, then German).
pub fn missing_text(r: &Report) -> String {
    let mut s = String::new();
    if !r.damaged.is_empty() {
        s += "These files are not the original ROMs (wrong revision or damaged):\n";
        for (p, n) in &r.damaged {
            // As Windows shows it: roms\C64\kernal-901227-03.bin
            s += &format!("  {} (should be {n})\n", p.trim_start_matches(fs::BOOT_VOLUME).trim_start_matches('/').replace('/', "\\"));
        }
        s += "\n";
    }
    s += &format!("Missing: {}\n\n", r.missing.join(", "));
    s += "VICEBOOT does not include the Commodore ROMs. To add them:\n\
          1. Download VICE for Windows (GTK3VICE-3.10-win64.zip) from\n   vice-emu.sourceforge.io and unpack it on your PC.\n\
          2. Copy its folders C64 and DRIVES into the folder roms\n   on this USB stick (roms\\C64 and roms\\DRIVES).\n\
          3. Start the PC from the stick again.\n\n";
    s += "VICEBOOT enthält die Commodore-ROMs nicht. So fügen Sie sie hinzu:\n\
          1. VICE für Windows (GTK3VICE-3.10-win64.zip) von\n   vice-emu.sourceforge.io laden und auf dem PC entpacken.\n\
          2. Dessen Ordner C64 und DRIVES in den Ordner roms auf\n   diesem USB-Stick kopieren (roms\\C64 und roms\\DRIVES).\n\
          3. Den PC erneut vom Stick starten.\n\n";
    s += "Details: README.txt on the stick.\nEinzelheiten: LIESMICH.txt auf dem Stick.";
    s
}
