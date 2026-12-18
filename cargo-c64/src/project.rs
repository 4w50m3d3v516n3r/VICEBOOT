//! Builds a Rust project into C64 programs and disks.
//!
//! What a project can say in its `Cargo.toml` (everything has a default):
//!
//! ```toml
//! [package.metadata.c64]
//! disk-name = "my game"    # up to 16 characters; default: the package's name
//! disk-id = "26"           # two characters behind the name; default "01"
//! small = true             # always built as with --small; default false
//!
//! [[package.metadata.c64.files]]   # more files for the disk, as many as you like
//! path = "data/level1.bin"         # on the PC, seen from Cargo.toml
//! name = "level1"                  # on the disk; default: the path's file name
//! type = "data"                    # what it is for, see `Content`; default "data"
//! part = [0x2502, 0x4442]          # only these bytes of the file: from, up to (without); default all
//! drive = 9                        # on the disk for this drive (8 to 11); default 8
//!
//! [[package.metadata.c64.disks]]   # a disk for another drive, also an empty one
//! drive = 9                        # 9 to 11
//! disk-name = "my game data"       # default: the disk-name above
//! disk-id = "27"                   # default: the disk-id above
//! ```
//!
//! A disk for drive 9 is also made when only a file says `drive = 9`. Each disk goes into a 1541:
//! `target/c64/<name>.d64` into drive 8, `<name>-9.d64` into drive 9, and so on.

use std::io::{BufRead, BufReader, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::Value;

use crate::d64::{self, Disk, Kind};
use crate::elf::Elf;
use crate::names::Names;
use crate::report::{Report, thousands};
use crate::toolchain::Toolchain;
use crate::{R, mkdirs, write};

/// The settings every C64 program needs (linker, its options, `core`): the same file that
/// the SDK itself is built with.
const CONFIG: &str = include_str!("../../c64-rs/.cargo/config.toml");

/// What a file is for: how it has to be on the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// `data`: for `file::load`. As `file::save` writes it: a PRG file that begins with two
    /// bytes for an address, which `file::load` leaves out again.
    Data,
    /// `text`: for `File::open` and `read_line`. SEQ, in the C64's own character codes.
    Text,
    /// `prg`, `seq`, `usr`: byte for byte. A `.prg` file has its address already.
    Raw(Kind),
}

impl Content {
    fn parse(s: &str) -> R<Content> {
        match s {
            "data" => Ok(Content::Data),
            "text" => Ok(Content::Text),
            _ => Kind::parse(s).map(Content::Raw).map_err(|_| format!("\"{s}\" is no type for a file on the disk; there are data (for file::load), text (for read_line), prg, seq and usr")),
        }
    }

    /// The file as it goes on the disk.
    fn store(self, data: Vec<u8>) -> R<(Kind, Vec<u8>)> {
        match self {
            Content::Raw(k) => Ok((k, data)),
            // $C000: free memory on most C64s, if somebody loads it by hand.
            Content::Data => Ok((Kind::Prg, [&[0x00, 0xC0], &data[..]].concat())),
            Content::Text => {
                let text = String::from_utf8(data).map_err(|_| "it isn't a text (UTF-8). For bytes, leave the type out")?;
                let mut out = Vec::new();
                for (n, line) in text.lines().enumerate() {
                    // As c64_kernal::petscii::from_ascii.
                    out.extend(d64::petscii(line).map_err(|_| format!("line {} has a character the C64 doesn't know; there are letters without accents, digits and most signs", n + 1))?);
                    out.push(0x0D);
                }
                Ok((Kind::Seq, out))
            }
        }
    }
}

/// A file for the disk.
#[derive(Debug, PartialEq)]
pub struct DiskFile {
    pub path: PathBuf,
    pub name: String,
    pub content: Content,
    /// Only the bytes from .0 up to .1 (without).
    pub part: Option<(usize, usize)>,
    /// On the disk for this drive.
    pub drive: u8,
}

/// A disk and its drive.
#[derive(Debug, PartialEq)]
pub struct DiskSpec {
    pub drive: u8,
    pub name: String,
    pub id: String,
}

impl DiskFile {
    /// The bytes that go on the disk, before `Content::store`.
    fn bytes(&self) -> R<Vec<u8>> {
        let mut data = std::fs::read(&self.path).map_err(|e| format!("a file for the disk, {}: {e}", self.path.display()))?;
        if let Some((from, to)) = self.part {
            if to > data.len() {
                return Err(format!("a file for the disk, {}: part = [{from}, {to}], but the file has only {} bytes", self.path.display(), data.len()));
            }
            data = data[from..to].to_vec();
        }
        Ok(data)
    }
}

#[derive(Debug)]
pub struct Project {
    /// The package's name.
    pub name: String,
    /// Where its `Cargo.toml` is.
    pub dir: PathBuf,
    pub target: PathBuf,
    /// The disks, the one for drive 8 first, then by their drives.
    pub disks: Vec<DiskSpec>,
    pub files: Vec<DiskFile>,
    /// `small = true`: always without the texts of error messages (`--small`).
    pub small: bool,
    /// The names of the programs in `tests/`.
    pub tests: Vec<String>,
    /// All crates that can be in the program, as Rust writes them.
    crates: Vec<String>,
}

/// Which programs to build.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum What {
    /// The package's program(s).
    #[default]
    Programs,
    Example(String),
    /// The programs in `tests/`: all, or one.
    Tests(Option<String>),
}

pub struct Program {
    pub name: String,
    pub prg: PathBuf,
    pub elf: PathBuf,
    pub report: Report,
    /// The bytes of `prg`.
    pub data: Vec<u8>,
}

impl Program {
    /// Its functions and variables.
    pub fn names(&self) -> R<Names> {
        let elf = std::fs::read(&self.elf).map_err(|e| format!("cannot read {}: {e}", self.elf.display()))?;
        Ok(Names::new(&Elf::parse(&elf)?, &self.name.replace('-', "_")))
    }
}

impl Project {
    /// The project in `dir` or above it. `package`: which one, in a workspace with several.
    pub fn open(tc: &Toolchain, dir: &Path, package: Option<&str>) -> R<Project> {
        let out = tc.cargo().current_dir(dir).args(["metadata", "--format-version", "1"]).output().map_err(|e| format!("cannot start the C64's cargo: {e}"))?;
        if !out.status.success() {
            let text = String::from_utf8_lossy(&out.stderr);
            if text.contains("could not find `Cargo.toml`") {
                return Err(format!("there is no project in {}. Make one with: cargo c64 new my-program", dir.display()));
            }
            return Err(text.trim().trim_start_matches("error: ").to_string());
        }
        let meta: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
        Project::from_metadata(&meta, dir, package)
    }

    fn from_metadata(meta: &Value, dir: &Path, package: Option<&str>) -> R<Project> {
        let packages = meta["packages"].as_array().ok_or("cargo metadata: no packages")?;
        let members: Vec<&Value> = packages.iter().filter(|p| meta["workspace_members"].as_array().is_some_and(|m| m.contains(&p["id"]))).collect();
        let manifest_dir = |p: &Value| Path::new(p["manifest_path"].as_str().unwrap_or("")).parent().map(Path::to_path_buf).unwrap_or_default();
        let here = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        let found = match package {
            Some(n) => members.iter().find(|p| p["name"] == n),
            // The package whose folder we are in; the innermost, if one is in another.
            None => members.iter().filter(|p| here.starts_with(manifest_dir(p))).max_by_key(|p| manifest_dir(p).components().count()).or(if let [one] = &members[..] { Some(one) } else { None }),
        };
        let names = || members.iter().filter_map(|p| p["name"].as_str()).collect::<Vec<_>>().join(", ");
        let p = found.ok_or_else(|| match package {
            Some(n) => format!("there is no package \"{n}\" here; there are: {}", names()),
            None => format!("there are several packages here. Say which one with -p: {}", names()),
        })?;
        let name = p["name"].as_str().unwrap_or("program").to_string();
        let dir = manifest_dir(p);
        let c64 = &p["metadata"]["c64"];
        if let Some(bad) = c64.as_object().and_then(|o| o.keys().find(|k| !["disk-name", "disk-id", "files", "disks", "small"].contains(&k.as_str()))) {
            return Err(format!("Cargo.toml: [package.metadata.c64] has an unknown setting \"{bad}\"; there are disk-name, disk-id, small, files and disks"));
        }
        let text = |v: &Value, what: &str| -> R<Option<String>> {
            match v {
                Value::Null => Ok(None),
                Value::String(s) => Ok(Some(s.clone())),
                _ => Err(format!("Cargo.toml: {what} must be a text in quotation marks")),
            }
        };
        let drive = |v: &Value, first: u8| -> R<Option<u8>> {
            match v {
                Value::Null => Ok(None),
                v => v.as_u64().filter(|d| (first as u64..=11).contains(d)).map(|d| Some(d as u8)).ok_or_else(|| format!("Cargo.toml: a drive is a number from {first} to 11, without quotation marks")),
            }
        };
        let mut files = Vec::new();
        let list = match &c64["files"] {
            Value::Null => &[][..],
            Value::Array(a) => &a[..],
            _ => return Err("Cargo.toml: write each file for the disk as [[package.metadata.c64.files]], with two brackets".into()),
        };
        for f in list {
            if let Some(bad) = f.as_object().and_then(|o| o.keys().find(|k| !["path", "name", "type", "part", "drive"].contains(&k.as_str()))) {
                return Err(format!("Cargo.toml: a file for the disk has an unknown setting \"{bad}\"; there are path, name, type, part and drive"));
            }
            let part = match &f["part"] {
                Value::Null => None,
                Value::Array(a) => match (a.first().and_then(Value::as_u64), a.get(1).and_then(Value::as_u64), a.len()) {
                    (Some(from), Some(to), 2) if from < to => Some((from as usize, to as usize)),
                    _ => return Err("Cargo.toml: a file's part is [from, to]: two numbers, the first smaller, like part = [0x2502, 0x4442]".into()),
                },
                _ => return Err("Cargo.toml: a file's part is [from, to]: two numbers in brackets, like part = [0x2502, 0x4442]".into()),
            };
            let path = text(&f["path"], "a file's path")?.ok_or("Cargo.toml: a file for the disk needs a path = \"...\"")?;
            let default = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            files.push(DiskFile {
                name: text(&f["name"], "a file's name")?.unwrap_or(default),
                content: text(&f["type"], "a file's type")?.map_or(Ok(Content::Data), |t| Content::parse(&t)).map_err(|e| format!("Cargo.toml: {e}"))?,
                path: dir.join(path),
                part,
                drive: drive(&f["drive"], 8)?.unwrap_or(8),
            });
        }
        let first = DiskSpec {
            drive: 8,
            name: text(&c64["disk-name"], "disk-name")?.unwrap_or_else(|| cut(&name)),
            id: text(&c64["disk-id"], "disk-id")?.unwrap_or_else(|| "01".into()),
        };
        let mut disks = Vec::new();
        let list = match &c64["disks"] {
            Value::Null => &[][..],
            Value::Array(a) => &a[..],
            _ => return Err("Cargo.toml: write each disk for another drive as [[package.metadata.c64.disks]], with two brackets".into()),
        };
        for d in list {
            if let Some(bad) = d.as_object().and_then(|o| o.keys().find(|k| !["drive", "disk-name", "disk-id"].contains(&k.as_str()))) {
                return Err(format!("Cargo.toml: a disk has an unknown setting \"{bad}\"; there are drive, disk-name and disk-id"));
            }
            let n = drive(&d["drive"], 9)?.ok_or("Cargo.toml: a disk needs a drive = 9, 10 or 11 (the program's disk is in drive 8)")?;
            if disks.iter().any(|d: &DiskSpec| d.drive == n) {
                return Err(format!("Cargo.toml: two disks for drive {n}"));
            }
            disks.push(DiskSpec {
                drive: n,
                name: text(&d["disk-name"], "a disk's disk-name")?.unwrap_or_else(|| first.name.clone()),
                id: text(&d["disk-id"], "a disk's disk-id")?.unwrap_or_else(|| first.id.clone()),
            });
        }
        for f in files.iter().filter(|f| f.drive > 8) {
            if !disks.iter().any(|d| d.drive == f.drive) {
                disks.push(DiskSpec { drive: f.drive, name: first.name.clone(), id: first.id.clone() });
            }
        }
        disks.push(first);
        disks.sort_by_key(|d| d.drive);
        Ok(Project {
            disks,
            files,
            small: match &c64["small"] {
                Value::Null => false,
                Value::Bool(b) => *b,
                _ => return Err("Cargo.toml: small is true or false, without quotation marks".into()),
            },
            target: PathBuf::from(meta["target_directory"].as_str().ok_or("cargo metadata: no target directory")?),
            crates: packages.iter().filter_map(|p| p["name"].as_str()).map(|n| n.replace('-', "_")).collect(),
            tests: p["targets"].as_array().into_iter().flatten().filter(|t| t["kind"][0] == "test").filter_map(|t| t["name"].as_str()).map(String::from).collect(),
            name,
            dir,
        })
    }

    /// Where the finished programs and disks go.
    pub fn out(&self) -> PathBuf {
        self.target.join("c64")
    }

    /// Compiles, and copies each program to `target/c64/<name>.prg`. Errors and warnings of
    /// the compiler go to the screen. `small`: without the texts of error messages.
    pub fn build(&self, tc: &Toolchain, what: &What, small: bool) -> R<Vec<Program>> {
        let small = small || self.small;
        mkdirs(&self.out())?;
        let mut c = tc.cargo();
        c.current_dir(&self.dir).args(["build", "--release", "-p", &self.name]);
        c.args(["--message-format", if std::io::stderr().is_terminal() { "json-diagnostic-rendered-ansi" } else { "json" }]);
        match what {
            What::Programs => c.arg("--bins"),
            What::Example(n) => c.args(["--example", n]),
            What::Tests(n) => c.args(["--test", n.as_deref().unwrap_or("*")]),
        };
        // Cargo finds the file by itself in c64-rs; twice would link two things twice.
        if !self.dir.ancestors().any(|d| std::fs::read_to_string(d.join(".cargo/config.toml")).is_ok_and(|t| t == CONFIG)) {
            let file = self.out().join("cargo-config.toml");
            if std::fs::read_to_string(&file).ok().as_deref() != Some(CONFIG) {
                write(&file, CONFIG)?;
            }
            c.arg("--config").arg(&file);
            // After the file, so that it wins: the variable that `tc.cargo()` sets doesn't win against a file given here.
            c.arg("--config").arg(format!("target.mos-unknown-none.linker={:?}", tc.linker().display().to_string()));
        }
        if small {
            crate::shrink::smallest(&mut c);
            // This program stands before the compiler, and before the linker.
            let me = std::env::current_exe().map_err(|e| format!("where is cargo-c64? {e}"))?;
            crate::shrink::use_for(&mut c, &me);
        }
        let mut child = c.stdout(Stdio::piped()).spawn().map_err(|e| format!("cannot start the C64's cargo: {e}"))?;
        let mut built = Vec::new();
        let mut no_harness = false;
        let mut too_much = None;
        for line in BufReader::new(child.stdout.take().expect("piped")).lines() {
            let line = line.map_err(|e| format!("cargo: {e}"))?;
            // A build script can print other things.
            let Ok(m) = serde_json::from_str::<Value>(&line) else { continue };
            if m["reason"] == "compiler-message" && !is_noise(&m["message"]) {
                let text = m["message"]["rendered"].as_str().unwrap_or("");
                // Rust shows the linker's whole command line with it.
                too_much = too_much.or_else(|| does_not_fit(text, small));
                if too_much.is_none() {
                    eprint!("{text}");
                }
                no_harness |= m["message"]["message"].as_str().is_some_and(|t| t.contains("can't find crate for `test`"));
            } else if let (Some(name), Some(file)) = (m["target"]["name"].as_str(), m["executable"].as_str()) {
                // Cargo builds the program along with its tests.
                if matches!(what, What::Tests(_)) && !m["target"]["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "test")) {
                    continue;
                }
                built.push((name.to_string(), PathBuf::from(file)));
            }
        }
        if !child.wait().map_err(|e| format!("cargo: {e}"))?.success() {
            if let Some(t) = too_much {
                return Err(t);
            }
            if no_harness {
                return Err("a test in tests/ has no entry in Cargo.toml. It needs these lines, with its name:\n\n[[test]]\nname = \"rules\"\nharness = false".into());
            }
            return Err("the program wasn't built; the messages above say why".into());
        }
        if built.is_empty() {
            return Err(format!("{} has no program: it needs a src/main.rs", self.name));
        }
        built.into_iter().map(|(name, file)| self.finish(name, &file, matches!(what, What::Tests(_)))).collect()
    }

    fn finish(&self, name: String, file: &Path, test: bool) -> R<Program> {
        let data = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        // Tests lie beside their .elf file.
        let beside = PathBuf::from(format!("{}.elf", file.display()));
        let elf = Some(beside).filter(|p| p.is_file()).or_else(|| find_elf(file, &data)).ok_or_else(|| format!("the linker left no .elf file for {}", file.display()))?;
        let bytes = std::fs::read(&elf).map_err(|e| format!("cannot read {}: {e}", elf.display()))?;
        let parsed = Elf::parse(&bytes)?;
        if let Some(problem) = crate::check::problem(&crate::check::stack_pointer(&parsed, &bytes)) {
            return Err(problem);
        }
        let mut report = Report::new(&parsed, &name.replace('-', "_"), &self.crates)?;
        report.stack = crate::stack::deepest(&parsed, &bytes);
        report.top = crate::stack::top(&parsed, &bytes);
        report.reserve = crate::stack::reserve(&parsed, &bytes);
        let dir = if test { self.out().join("tests") } else { self.out() };
        mkdirs(&dir)?;
        let prg = dir.join(format!("{name}.prg"));
        write(&prg, &data)?;
        Ok(Program { name, prg, elf, report, data })
    }

    /// Does the program need more than itself: files, or more than one drive?
    pub fn needs_disks(&self) -> bool {
        !self.files.is_empty() || self.disks.len() > 1
    }

    /// The disks: drive 8's with the program first (so that `LOAD"*",8,1` finds it) and then
    /// its files from `Cargo.toml`, then those of the other drives. Gives their drives, paths and
    /// free blocks.
    pub fn disks(&self, p: &Program) -> R<Vec<(u8, PathBuf, usize)>> {
        let mut out = Vec::new();
        for spec in &self.disks {
            let mut d = Disk::new(&spec.name, &spec.id).map_err(|e| format!("Cargo.toml: {e}"))?;
            if spec.drive == 8 {
                d.add(&cut(&p.name), Kind::Prg, &p.data)?;
            }
            for f in self.files.iter().filter(|f| f.drive == spec.drive) {
                let data = f.bytes()?;
                let (kind, data) = f.content.store(data).map_err(|e| format!("a file for the disk, {}: {e}", f.path.display()))?;
                d.add(&f.name, kind, &data).map_err(|e| format!("the disk for drive {}: {e}", spec.drive))?;
            }
            let path = if spec.drive == 8 { p.prg.with_extension("d64") } else { p.prg.with_file_name(format!("{}-{}.d64", p.name, spec.drive)) };
            let free = d.free();
            write(&path, d.image())?;
            out.push((spec.drive, path, free));
        }
        Ok(out)
    }
}

/// Names on a disk have up to 16 characters.
fn cut(name: &str) -> String {
    name.chars().take(16).collect()
}

/// The linker's error about a program that is too big, in plain words.
fn does_not_fit(error: &str, small: bool) -> Option<String> {
    let of = |region: &str| {
        let (_, rest) = error.split_once(&format!("will not fit in region '{region}': overflowed by "))?;
        rest.split(' ').next()?.parse::<u32>().ok()
    };
    if let Some(n) = of("c64_high") {
        return Some(format!("what is in mem::under_kernal! is {} bytes too big: there is room for 8,186 bytes. Take something out of it", thousands(n)));
    }
    if let Some(n) = of("ram") {
        return Some(format!(
            "the program is too big: {} bytes more than fit into the C64's memory. Large static arrays are a good place to begin. \
             Pictures and levels can be loaded from the disk into memory the program gets with mem::claim(), \
             and what is in mem::under_kernal! counts as well while the program is loaded{}",
            thousands(n),
            if small { "" } else { ".\nWith --small it is built without the texts of error messages, and with repeated code only once. That makes big programs a third smaller" }
        ));
    }
    of("zp").map(|n| format!("the variables in zero_page! are {n} bytes too big. Make the less important ones ordinary: mem::ZeroPage::new(...)"))
}

/// The compiler's warning about an option it knows but doesn't list. It comes for every
/// crate and helps nobody.
fn is_noise(message: &Value) -> bool {
    message["level"] == "warning" && message["message"].as_str().is_some_and(|t| t.contains("unstable feature specified for `-Ctarget-feature`: `static-stack`"))
}

/// The linker writes `<name>.elf` beside the program it links, of which cargo's result is a
/// copy: up to cargo 1.9x `deps/<name>-<hash>`, from cargo 1.100 on `build/<package>/<hash>/out/<name>`
/// (without a hash). Old ones stay there, so compare.
pub fn find_elf(file: &Path, data: &[u8]) -> Option<PathBuf> {
    let crate_name = file.file_name()?.to_str()?.replace('-', "_");
    let dir = file.parent()?;
    // build/<package>/<hash>/out, of every package: what lies there is looked at by name only. Beside `release/examples/`
    // it is `release/build/`.
    let builds = [Some(dir.join("build")), dir.parent().filter(|_| dir.ends_with("examples")).map(|p| p.join("build"))];
    let outs = builds.into_iter().flatten().filter_map(|b| std::fs::read_dir(b).ok()).flatten().flatten().filter_map(|p| std::fs::read_dir(p.path()).ok()).flatten().flatten().map(|h| h.path().join("out"));
    let dirs: Vec<PathBuf> = [dir.join("deps"), dir.to_path_buf()].into_iter().chain(outs).collect();
    let named = |stem: &str| stem.replace('-', "_") == crate_name || stem.rsplit_once('-').is_some_and(|(n, _)| n.replace('-', "_") == crate_name);
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "elf"))
        .filter(|p| p.file_stem().and_then(|s| s.to_str()).is_some_and(named))
        .filter(|p| std::fs::read(p.with_extension("")).is_ok_and(|d| d == data))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    found.sort();
    found.pop().map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Both places where cargo leaves what the linker wrote; an older link of the same name with other
    /// bytes is left alone.
    #[test]
    fn elf_files() {
        let base = std::env::temp_dir().join(format!("cargo-c64-elf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let put = |p: &Path, data: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        };
        // cargo up to 1.9x
        let old = base.join("old/release");
        put(&old.join("my-game"), b"new");
        put(&old.join("deps/my_game-1111"), b"old");
        put(&old.join("deps/my_game-1111.elf"), b"elf of old");
        put(&old.join("deps/my_game-2222"), b"new");
        put(&old.join("deps/my_game-2222.elf"), b"elf of new");
        assert_eq!(find_elf(&old.join("my-game"), b"new"), Some(old.join("deps/my_game-2222.elf")));
        // cargo 1.100: build/<package>/<hash>/out
        let new = base.join("new/release");
        put(&new.join("my-game"), b"new");
        put(&new.join("build/my-game/aaaa/out/my_game"), b"old");
        put(&new.join("build/my-game/aaaa/out/my_game.elf"), b"elf of old");
        put(&new.join("build/my-game/bbbb/out/my_game"), b"new");
        put(&new.join("build/my-game/bbbb/out/my_game.elf"), b"elf of new");
        put(&new.join("build/c64-sys/cccc/out/libc64sys.a"), b"");
        assert_eq!(find_elf(&new.join("my-game"), b"new"), Some(new.join("build/my-game/bbbb/out/my_game.elf")));
        assert_eq!(find_elf(&new.join("my-game"), b"other"), None);
        // An example: release/examples/<name>, its .elf in release/build/<package>/<hash>/out.
        put(&new.join("examples/hello"), b"hi");
        put(&new.join("build/c64/dddd/out/hello"), b"hi");
        put(&new.join("build/c64/dddd/out/hello.elf"), b"elf of hello");
        assert_eq!(find_elf(&new.join("examples/hello"), b"hi"), Some(new.join("build/c64/dddd/out/hello.elf")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn linker_errors() {
        let e = |s: &str, r: &str| does_not_fit(&format!("error: linking failed\n ld.lld: error: section '{s}' will not fit in region '{r}': overflowed by 1234 bytes\n"), false);
        assert!(e(".c64_high", "c64_high").unwrap().starts_with("what is in mem::under_kernal! is 1,234 bytes too big"));
        assert!(e(".c64_high", "ram").unwrap().starts_with("the program is too big: 1,234 bytes"));
        assert!(e(".rodata", "ram").unwrap().contains("--small"));
        assert!(!does_not_fit("will not fit in region 'ram': overflowed by 9 bytes", true).unwrap().contains("--small"));
        assert!(e(".zp.data", "zp").unwrap().contains("1234 bytes too big"));
        assert_eq!(does_not_fit("error: undefined symbol: x", false), None);
    }

    fn meta(c64: Value) -> Value {
        json!({
            "packages": [
                {"id": "a", "name": "my-game", "manifest_path": "/w/game/Cargo.toml", "metadata": {"c64": c64}},
                {"id": "b", "name": "tool", "manifest_path": "/w/tool/Cargo.toml", "metadata": null},
                {"id": "c", "name": "c64-sys", "manifest_path": "/sdk/c64-sys/Cargo.toml", "metadata": null},
            ],
            "workspace_members": ["a", "b"],
            "target_directory": "/w/target",
        })
    }

    fn open(c64: Value) -> R<Project> {
        Project::from_metadata(&meta(c64), Path::new("/w/game/src"), None)
    }

    #[test]
    fn defaults() {
        let p = open(Value::Null).unwrap();
        assert_eq!(p.name, "my-game");
        assert_eq!(p.disks, [DiskSpec { drive: 8, name: "my-game".into(), id: "01".into() }]);
        assert_eq!((p.dir, p.files), (PathBuf::from("/w/game"), vec![]));
        assert_eq!(p.crates, ["my_game", "tool", "c64_sys"]);
        assert_eq!(p.target, Path::new("/w/target"));
    }

    #[test]
    fn which_package() {
        let m = meta(Value::Null);
        assert_eq!(Project::from_metadata(&m, Path::new("/w"), Some("tool")).unwrap().name, "tool");
        assert_eq!(Project::from_metadata(&m, Path::new("/w"), None).unwrap_err(), "there are several packages here. Say which one with -p: my-game, tool");
        assert!(Project::from_metadata(&m, Path::new("/w"), Some("c64-sys")).unwrap_err().contains("no package \"c64-sys\""));
    }

    #[test]
    fn disk_settings() {
        let p = open(json!({"disk-name": "fun", "disk-id": "xy", "files": [{"path": "data/l1.bin"}, {"path": "t", "name": "tune", "type": "prg", "part": [2, 5]}]})).unwrap();
        assert_eq!(p.disks, [DiskSpec { drive: 8, name: "fun".into(), id: "xy".into() }]);
        assert!(!p.small);
        assert!(open(json!({"small": true})).unwrap().small);
        assert_eq!(
            p.files,
            [
                DiskFile { path: "/w/game/data/l1.bin".into(), name: "l1.bin".into(), content: Content::Data, part: None, drive: 8 },
                DiskFile { path: "/w/game/t".into(), name: "tune".into(), content: Content::Raw(Kind::Prg), part: Some((2, 5)), drive: 8 },
            ]
        );
    }

    #[test]
    fn more_drives() {
        // A disk of its own; one that a file asks for; drive 8's stays first.
        let p = open(json!({"disk-name": "shop", "disks": [{"drive": 10, "disk-id": "ix"}], "files": [{"path": "a", "drive": 9}]})).unwrap();
        let d = |drive, name: &str, id: &str| DiskSpec { drive, name: name.into(), id: id.into() };
        assert_eq!(p.disks, [d(8, "shop", "01"), d(9, "shop", "01"), d(10, "shop", "ix")]);
        assert_eq!(p.files[0].drive, 9);
        assert!(p.needs_disks());
        assert!(!open(Value::Null).unwrap().needs_disks());
    }

    /// Mistakes are named, not ignored.
    #[test]
    fn wrong_settings() {
        for (c64, want) in [
            (json!({"diskname": "x"}), "unknown setting \"diskname\""),
            (json!({"disk-id": 26}), "disk-id must be a text"),
            (json!({"files": {"path": "x"}}), "with two brackets"),
            (json!({"files": [{"name": "x"}]}), "needs a path"),
            (json!({"files": [{"path": "x", "kind": "seq"}]}), "unknown setting \"kind\""),
            (json!({"files": [{"path": "x", "type": "rel"}]}), "no type for a file on the disk"),
            (json!({"files": [{"path": "x", "part": [5, 2]}]}), "the first smaller"),
            (json!({"files": [{"path": "x", "part": [5]}]}), "two numbers"),
            (json!({"files": [{"path": "x", "part": "5..7"}]}), "in brackets"),
            (json!({"small": "yes"}), "true or false"),
            (json!({"files": [{"path": "x", "drive": 12}]}), "from 8 to 11"),
            (json!({"files": [{"path": "x", "drive": "9"}]}), "from 8 to 11"),
            (json!({"disks": [{"drive": 8}]}), "from 9 to 11"),
            (json!({"disks": [{"disk-name": "x"}]}), "needs a drive"),
            (json!({"disks": [{"drive": 9}, {"drive": 9}]}), "two disks for drive 9"),
            (json!({"disks": [{"drive": 9, "name": "x"}]}), "unknown setting \"name\""),
            (json!({"disks": {"drive": 9}}), "with two brackets"),
        ] {
            let e = open(c64).unwrap_err();
            assert!(e.contains(want), "{e}");
        }
    }

    #[test]
    fn files_fit_the_functions_that_read_them() {
        let store = |t: &str, d: &[u8]| Content::parse(t).unwrap().store(d.to_vec());
        assert_eq!(store("data", &[1, 2]).unwrap(), (Kind::Prg, vec![0, 0xC0, 1, 2]));
        assert_eq!(store("prg", &[1, 8, 7]).unwrap(), (Kind::Prg, vec![1, 8, 7]));
        assert_eq!(store("seq", b"aB").unwrap(), (Kind::Seq, b"aB".to_vec()));
        // Both kinds of line ends, and a last line without one.
        assert_eq!(store("text", b"aB 1\r\n\n!").unwrap(), (Kind::Seq, vec![0x41, 0xC2, b' ', b'1', 13, 13, b'!', 13]));
        assert!(store("text", "ok\nMüsli".as_bytes()).unwrap_err().contains("line 2"));
        assert!(store("text", &[0xFF]).unwrap_err().contains("isn't a text"));
    }

    #[test]
    fn only_the_one_warning_is_noise() {
        assert!(is_noise(&json!({"level": "warning", "message": "unknown and unstable feature specified for `-Ctarget-feature`: `static-stack`"})));
        assert!(!is_noise(&json!({"level": "warning", "message": "unused variable: `x`"})));
        assert!(!is_noise(&json!({"level": "error", "message": "static-stack"})));
    }
}
