//! `cargo c64 test`: runs a project's test programs on a C64. Each file in `tests/` is a
//! program that ends with a result (the SDK's crate `c64-test`).
//!
//! In VICE on this PC: at full speed, and VICE ends with the result as its exit code. On
//! another machine (`--target`): the C64 is stopped where the program ends.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::debug::screen_rows;
use crate::monitor::Monitor;
use crate::project::Program;
use crate::run::{self, Start, path_for};
use crate::{R, d64, mkdirs, write};

/// Clock cycles of a PAL C64 per second.
const PAL_HZ: u64 = 985_248;
/// Where the test programs end: the number of the failed test is in A, 0 if there is none.
const EXIT: &str = "c64_test::exit";

/// What a test program left behind.
pub struct Outcome {
    /// 0: passed; else the number of the test that failed; 255: none of them, but something
    /// before or after.
    pub code: Option<i32>,
    /// What it wrote with `c64_test::log!`, and the names of its tests.
    pub log: String,
    /// Every write into the SID: register, value.
    pub sid: Vec<(u8, u8)>,
    /// The disks in drive 8 and the following ones, afterwards.
    pub disks: Vec<Vec<u8>>,
}

impl Outcome {
    /// Did it pass? Also checks what the program wanted to have checked here: `Ok` with how
    /// many of those there were.
    pub fn verdict(&self) -> R<(usize, usize)> {
        match self.code {
            Some(0) if self.log.contains(" passed") => Ok((check_sid(&self.log, &self.sid)?, check_files(&self.log, &self.disks)?)),
            Some(0) => Err(format!("the program ended without a result: {:?}", self.log)),
            _ => Err(match self.log.split_once("FAILED\n") {
                Some((_, why)) => why.trim().to_string(),
                None => "the program ended early".into(),
            }),
        }
    }
}

/// The options with which VICE reports to us: the exit code from $D7FF, and every write into
/// the SID, with the log among them.
pub fn reporting(vice: &Path, sid: &Path) -> R<Vec<OsString>> {
    let mut v: Vec<OsString> = ["-warp", "-debugcart", "-seed", "1", "-sounddev", "dump", "-soundarg"].map(Into::into).to_vec();
    v.push(path_for(vice, sid)?);
    Ok(v)
}

/// Runs a test program in VICE on this PC. `disks` go into drives 8 and on (a test program
/// with files has one for each drive from 8 to its last); `seconds` of the C64's time are the
/// limit. `dir`: for the files this leaves.
pub fn run_here(vice: &Path, p: &Program, disks: &[(u8, PathBuf)], seconds: u32, dir: &Path) -> R<Outcome> {
    mkdirs(dir)?;
    let file = |ending: &str| dir.join(format!("{}.{ending}", p.name));
    let (sid, messages) = (file("sid"), file("vice.log"));
    let _ = std::fs::remove_file(&sid);
    let out = std::fs::File::create(&messages).map_err(|e| format!("cannot write {}: {e}", messages.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut c = Command::new(vice);
    // -default: the same C64 for everybody, whatever the settings of this VICE are.
    c.arg("-default").args(reporting(vice, &sid)?).args(["-limitcycles", &(seconds as u64 * PAL_HZ).to_string()]);
    c.args(run::drive_options(vice, disks)?);
    c.args(["-autostartprgmode", "1", "-autostart"]).arg(path_for(vice, &p.prg)?);
    let mut child = c.current_dir(dir).stdin(Stdio::null()).stdout(out).stderr(err).spawn().map_err(|e| format!("cannot start {}: {e}", vice.display()))?;
    // VICE is much faster than a C64, but it may also wait in a window for somebody.
    let until = Instant::now() + Duration::from_secs(60 + seconds as u64);
    let status = loop {
        match child.try_wait().map_err(|e| format!("VICE: {e}"))? {
            Some(s) => break s,
            None if Instant::now() > until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("VICE didn't end. Does it show a message? Its log is in {}", messages.display()));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let text = |p: &PathBuf| std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let (log, writes) = parse_record(&text(&sid));
    if text(&messages).contains("cycle limit reached") {
        return Err(format!("no result after {seconds} seconds of the C64's time{}. Does it wait for something? More time: --seconds {}", after(&log), seconds * 5));
    }
    if log.is_empty() {
        return Err(format!("the program didn't start, or isn't a test program (c64_test::tests!). VICE's messages are in {}", messages.display()));
    }
    // In their drives' places: a drive without a disk stays empty.
    let mut images = Vec::new();
    for (unit, d) in disks {
        let i = (*unit - 8) as usize;
        if images.len() <= i {
            images.resize(i + 1, Vec::new());
        }
        images[i] = std::fs::read(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let disks = images;
    Ok(Outcome { code: status.code(), log, sid: writes, disks })
}

/// The disks for drives 9 to 11.
pub fn others(disks: &[(u8, PathBuf)]) -> Vec<(u8, PathBuf)> {
    disks.iter().filter(|d| d.0 > 8).cloned().collect()
}

/// The test that was running when the log ended.
fn after(log: &str) -> String {
    log.lines().rfind(|l| l.starts_with("test ")).and_then(|l| l.strip_prefix("test ")?.split(' ').next()).map_or(String::new(), |t| format!(", in {t}"))
}

/// Runs a test program on the machine `m` is connected to. `Ok`: all tests passed. Writes into
/// the SID and files on the disk can't be checked from here.
pub fn run_there(m: &mut Monitor, p: &Program, disks: &[(u8, PathBuf)], seconds: u32) -> R<()> {
    let exit = p.names()?.find(EXIT).map(|n| n.addr).map_err(|_| "this isn't a test program: it has no c64_test::tests!".to_string())?;
    let read = |d: &Path| std::fs::read(d).map_err(|e| format!("{}: {e}", d.display()));
    let image = disks.iter().find(|d| d.0 == 8).map(|(_, d)| read(d)).transpose()?;
    let more = others(disks).into_iter().map(|(u, d)| Ok((u, read(&d)?))).collect::<R<Vec<_>>>()?;
    run::start(m, &image.as_deref().map_or(Start::Program(&p.data), Start::Disk), &more, &[exit])?;
    let ended = m.stopped(Duration::from_secs(seconds as u64))?.is_some();
    let code = m.register("A")?;
    let screen = screen_rows(m)?;
    m.clear_stops()?;
    m.resume()?;
    let shown = screen.iter().map(|r| r.trim_end()).filter(|r| !r.is_empty()).map(|r| format!("  {r}\n")).collect::<String>();
    match (ended, code) {
        (true, 0) => Ok(()),
        (true, _) => Err(format!("the C64's screen shows:\n{}", shown.trim_end())),
        (false, _) => Err(format!("no result after {seconds} seconds. The C64's screen shows:\n{shown}More time: --seconds {}", seconds * 5)),
    }
}

/// The log for people: without the lines that are meant for the checks here.
pub fn readable(log: &str) -> String {
    let mut t = String::new();
    let mut rest = log;
    while let Some(i) = rest.find("expect-") {
        let (before, line) = rest.split_at(i);
        // `expect_file` begins a new line for itself.
        t += before.strip_suffix('\n').unwrap_or(before);
        rest = line.split_once('\n').map_or("", |(_, r)| r);
    }
    t += rest;
    t.lines().filter(|l| !l.starts_with("suite ")).map(|l| format!("  {}\n", l.strip_prefix("test ").unwrap_or(l))).collect()
}

/// Where `c64_test::log!` writes: the SID has no register there.
const LOG: u8 = 0x1F;

/// VICE's record of the SID, "<cycles> <register> <value>" per line: the log, and the writes
/// (register, value).
pub fn parse_record(text: &str) -> (String, Vec<(u8, u8)>) {
    let all = text.lines().filter_map(|l| {
        let mut w = l.split_whitespace().skip(1).map(|x| x.parse::<u32>().ok());
        Some(((w.next()?? & 0x1F) as u8, w.next()?? as u8))
    });
    let (log, sid): (Vec<_>, Vec<_>) = all.partition(|(r, _)| *r == LOG);
    (String::from_utf8_lossy(&log.into_iter().map(|(_, v)| v).collect::<Vec<u8>>()).into_owned(), sid)
}

/// Checks the program's `expect-sid:` lines (c64_test::expect_sid_writes):
/// each list of writes must appear in the dump, in order, one right after
/// the other, and after the previous list.
pub fn check_sid(log: &str, sid: &[(u8, u8)]) -> Result<usize, String> {
    let mut from = 0;
    let mut n = 0;
    for line in log.lines() {
        // The first line of a test also holds "test <name> ... ".
        let Some(at) = line.find("expect-sid:") else { continue };
        let rest = &line[at + "expect-sid:".len()..];
        let want: Vec<(u8, u8)> = rest
            .split_whitespace()
            .filter_map(|p| p.split_once('=').and_then(|(r, v)| Some((r.parse().ok()?, v.parse().ok()?))))
            .collect();
        match (from..=sid.len().saturating_sub(want.len())).find(|&i| sid[i..].starts_with(&want)) {
            Some(i) => from = i + want.len(),
            None => {
                let near: Vec<String> = sid[from..].iter().take(12).map(|(r, v)| format!("{r}={v}")).collect();
                return Err(format!("SID writes{rest} not found (next writes in the dump: {})", near.join(" ")));
            }
        }
        n += 1;
    }
    Ok(n)
}

/// Checks the program's `expect-file:` lines (c64_test::expect_file): drive, type byte, name
/// and contents in hexadecimal. The disk image is read here on the PC: nothing the C64
/// believes about its own files counts. `expect-no-file:`: drive and name.
pub fn check_files(log: &str, disks: &[Vec<u8>]) -> Result<usize, String> {
    let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|e| format!("{s}: {e}"))).collect::<Result<Vec<u8>, _>>();
    let mut n = 0;
    for line in log.lines() {
        let (rest, wanted) = match (line.split_once("expect-file: "), line.split_once("expect-no-file: ")) {
            (Some((_, r)), _) => (r, true),
            (_, Some((_, r))) => (r, false),
            _ => continue,
        };
        n += 1;
        let w: Vec<&str> = rest.split_whitespace().collect();
        let (Some(drive), Some(name)) = (w.first().and_then(|d| d.parse::<usize>().ok()), w.get(1)) else { return Err(format!("bad line {line:?}")) };
        let name = hex(name)?;
        let shown = String::from_utf8_lossy(&name).into_owned();
        let img = drive.checked_sub(8).and_then(|i| disks.get(i)).ok_or(format!("no disk for drive {drive}"))?;
        match (d64::read(img, &name), wanted) {
            (None, false) => {}
            (Some(_), false) => return Err(format!("{shown} is on the disk in drive {drive}, and shouldn't be")),
            (None, true) => return Err(format!("{shown} is not on the disk in drive {drive}")),
            (Some((kind, data)), true) => {
                let (want_kind, want) = (hex(w.get(2).unwrap_or(&""))?, hex(w.get(3).unwrap_or(&""))?);
                if want_kind != [kind] {
                    return Err(format!("{shown} has type {kind:02X}, want {want_kind:02X?}"));
                }
                if data != want {
                    let at = data.iter().zip(&want).position(|(a, b)| a != b).unwrap_or(data.len().min(want.len()));
                    return Err(format!("{shown}: {} bytes on the disk, want {}; the first difference at {at}", data.len(), want.len()));
                }
            }
        }
    }
    Ok(n)
}

const FIRST_TEST: &str = r#"// Tests for this program. Start them with: cargo c64 test
#![no_std]
#![no_main]

// This is a small program of its own. Put the functions you want to test into src/lib.rs
// (its first line: #![no_std]) and make them `pub`. Then you can use them here and in
// src/main.rs as CRATE::name_of_the_function().

fn the_c64_can_count() {
    assert_eq!(40 + 2, 42);
}

// Every test has to be in this list.
c64_test::tests!(the_c64_can_count);
"#;

/// Makes `tests/<name>.rs` in the project in `dir`, and the lines for it in `Cargo.toml`.
pub fn new_test(dir: &Path, package: &str, name: &str, sdk: &Path) -> R<PathBuf> {
    if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(format!("\"{name}\" can't be a test's name: use small letters, digits and _, and begin with a letter. For example: rules"));
    }
    let file = dir.join("tests").join(format!("{name}.rs"));
    if file.exists() {
        return Err(format!("{} exists already", file.display()));
    }
    let manifest = dir.join("Cargo.toml");
    let old = std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    write(&manifest, with_test(&old, name, sdk))?;
    mkdirs(&dir.join("tests"))?;
    write(&file, FIRST_TEST.replace("CRATE", &package.replace('-', "_")))?;
    Ok(file)
}

/// `Cargo.toml` with the lines a test needs.
fn with_test(manifest: &str, name: &str, sdk: &Path) -> String {
    let mut t = manifest.trim_end().to_string();
    let needs = |line: &str| line.trim_start().starts_with("c64-test");
    if !t.lines().any(needs) {
        let line = format!("c64-test = {{ path = {:?} }}", crate::new::toml_path(&sdk.join("c64-test")));
        const TABLE: &str = "[dev-dependencies]";
        t = if t.lines().any(|l| l.trim() == TABLE) {
            t.lines().flat_map(|l| if l.trim() == TABLE { vec![l, &line] } else { vec![l] }).collect::<Vec<_>>().join("\n")
        } else {
            format!("{t}\n\n# Only for the tests.\n{TABLE}\n{line}")
        };
    }
    // Without it cargo wants Rust's own test program, which the C64 hasn't.
    format!("{t}\n\n[[test]]\nname = \"{name}\"\nharness = false\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sid_dump_and_expectations() {
        let (log, sid) = parse_record("12 21 5\n3 22 180\n5 31 72\n40 24 15\n7 54293 1\nbad line\n9 31 105\n");
        assert_eq!(log, "Hi");
        // Register numbers are taken modulo $20 (mirrors).
        assert_eq!(sid, vec![(21, 5), (22, 180), (24, 15), (21, 1)]);
        assert_eq!(check_sid("x\nexpect-sid: 21=5 22=180\nexpect-sid: 21=1\n", &sid), Ok(2));
        // Not one right after the other.
        assert!(check_sid("expect-sid: 21=5 24=15\n", &sid).is_err());
        // In order: the second list must come after the first.
        assert!(check_sid("expect-sid: 24=15\nexpect-sid: 22=180\n", &sid).is_err());
        assert_eq!(check_sid("no expectations\n", &sid), Ok(0));
        // After the test name on the same line (the harness logs it so).
        assert_eq!(check_sid("test t ... expect-sid: 22=180 24=15\n", &sid), Ok(1));
        assert!(check_sid("test t ... expect-sid: 22=181\n", &sid).is_err());
        assert!(check_sid("expect-sid: 1=1\n", &[]).is_err());
    }

    #[test]
    fn files_on_the_disk_are_compared() {
        let mut d = d64::Disk::new("d", "01").unwrap();
        d.add("ab", d64::Kind::Prg, &[1, 2, 3]).unwrap();
        let one = d.image().to_vec();
        let disks = [one];
        assert_eq!(check_files("test x ... expect-file: 8 4142 82 010203\nexpect-no-file: 8 4143\n", &disks), Ok(2));
        assert_eq!(check_files("nothing\n", &disks), Ok(0));
        // Another byte, another length, another type, a missing file, one too many, no disk.
        for bad in ["expect-file: 8 4142 82 010204", "expect-file: 8 4142 82 0102", "expect-file: 8 4142 81 010203", "expect-file: 8 4143 82 01", "expect-no-file: 8 4142", "expect-file: 9 4142 82 010203"] {
            assert!(check_files(bad, &disks).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_log_for_people() {
        assert_eq!(readable("suite a: 2 tests\ntest x ... expect-sid: 1=2\nok\ntest y ... \nexpect-file: 8 41 82 00\n\nexpect-no-file: 8 42\nok\nsuite a: all 2 passed\n"), "  x ... ok\n  y ... ok\n");
        assert_eq!(readable("test x ... hello\nok\n"), "  x ... hello\n  ok\n");
    }

    #[test]
    fn verdicts() {
        let o = |code, log: &str| Outcome { code: Some(code), log: log.into(), sid: vec![], disks: vec![] }.verdict();
        assert_eq!(o(0, "suite a: all 2 passed\n"), Ok((0, 0)));
        assert!(o(0, "").unwrap_err().contains("without a result"));
        assert_eq!(o(2, "suite a: 2 tests\ntest x ... ok\ntest y ... FAILED\n  no at tests/a.rs:3\n").unwrap_err(), "no at tests/a.rs:3");
        assert_eq!(o(1, "suite a"), Err("the program ended early".into()));
        assert_eq!(after("suite a: 2 tests\ntest x ... ok\ntest y ... "), ", in y");
        assert_eq!(after("suite a: 2 tests\n"), "");
    }

    #[test]
    fn lines_for_cargo_toml() {
        let sdk = Path::new("/sdk");
        let one = with_test("[package]\n", "rules", sdk);
        assert_eq!(one, "[package]\n\n# Only for the tests.\n[dev-dependencies]\nc64-test = { path = \"/sdk/c64-test\" }\n\n[[test]]\nname = \"rules\"\nharness = false\n");
        // A second one: the dependency is there.
        let two = with_test(&one, "more", sdk);
        assert_eq!(two.matches("c64-test =").count(), 1);
        assert!(two.ends_with("[[test]]\nname = \"more\"\nharness = false\n"));
        // The table is there with something else in it.
        let other = with_test("[dev-dependencies]\nx = \"1\"\n", "rules", sdk);
        assert!(other.starts_with("[dev-dependencies]\nc64-test = { path = \"/sdk/c64-test\" }\nx = \"1\"\n"));
    }
}
