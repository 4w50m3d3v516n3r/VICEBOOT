//! The `c64-rs` test programs (Step 2, ADR 0036): built for the 6502 with
//! the rust-mos toolchain, each run in our own x64sc on Linux (the binary
//! VICEBOOT runs) with the debug cartridge (exit code) and the userport
//! printer (log file). One case per program: `c64rs-<name>`.
//!
//! Programs whose name ends in `_fail` are positive controls: they must
//! fail in their second test (exit code 2, `FAILED` in the log). Those
//! ending in `_sidfail` must pass on the C64 but fail the SID write check.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{R, cache, mkdirs, root, run};
use crate::{CaseResult, Results, selected};

/// C64 cycles a test program may run (PAL: ~20 s of C64 time; warp makes
/// that well under a second for most programs).
const LIMIT_CYCLES: &str = "20000000";

pub fn target_dir() -> PathBuf {
    cache().join("c64rs-target")
}

/// The test programs: `c64-rs/tests/src/bin/<name>.rs`.
pub fn programs() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root().join("c64-rs/tests/src/bin"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".rs")).map(String::from))
        .collect();
    v.sort();
    v
}

/// Builds every test program; returns the `.prg` of each.
pub fn build() -> R<Vec<(String, PathBuf)>> {
    let tc = crate::mos::ensure()?;
    run(tc.cargo().current_dir(root().join("c64-rs")).env("CARGO_TARGET_DIR", target_dir()).args(["build", "--release", "-p", "c64-tests", "--bins"]))?;
    let dir = target_dir().join("mos-unknown-none/release");
    Ok(programs().into_iter().map(|n| (n.clone(), dir.join(&n))).collect())
}

/// The machines a program runs on: case name suffix and x64sc options. PAL;
/// the stable raster tests also on the two NTSC VICs (65 and 64 cycles per
/// line).
fn machines(program: &str) -> &'static [(&'static str, &'static [&'static str])] {
    if program.starts_with("irq_stable") {
        &[("", &[]), ("-ntsc", &["-ntsc"]), ("-ntscold", &["-ntscold"])]
    } else {
        &[("", &[])]
    }
}

pub struct Run {
    /// VICE's exit code (the byte written to `$D7FF`), None if killed.
    pub code: Option<i32>,
    /// The userport printer's output (the harness's log).
    pub log: String,
    /// VICE's own output.
    pub vice: String,
    /// Every SID register write (`-sounddev dump`): (register, value).
    pub sid: Vec<(u8, u8)>,
}

/// Runs one `.prg` in x64sc until it writes the debug cartridge or the
/// cycle limit ends it.
/// `video`: more x64sc options, e.g. `-ntsc`.
pub fn run_prg(prg: &Path, name: &str, video: &[&str]) -> R<Run> {
    let x64sc = crate::vice::x64sc()?;
    let (sys, home) = crate::vice::stage_linux()?;
    let dir = cache().join("c64rs-runs");
    mkdirs(&dir)?;
    let log = dir.join(format!("{name}.log"));
    let sid = dir.join(format!("{name}.sid"));
    let _ = std::fs::remove_file(&log);
    let _ = std::fs::remove_file(&sid);
    let out = Command::new(&x64sc)
        // Files VICE writes on its own (e.g. a printer's default
        // `print.dump`) land here, not in the repository.
        .current_dir(&dir)
        .env_clear()
        .env("HOME", &home)
        .args(["-default", "-warp", "-debugcart", "-seed", "1", "-limitcycles", LIMIT_CYCLES])
        .args(video)
        // Sound emulated (OSC3/ENV3 work), every SID write recorded:
        // "<cycles since the last write> <register> <value>" per line.
        .args(["-sounddev", "dump", "-soundarg"])
        .arg(&sid)
        // The userport printer, raw bytes into a file: the test log. The
        // device last: selecting it opens the output at once, with the
        // settings given so far (before them, no file is ever written).
        .args(["-pruserdrv", "raw", "-pruseroutput", "text", "-prusertxtdev", "0", "-prtxtdev1"])
        .arg(&log)
        .args(["-userportdevice", "1"])
        .arg("-directory")
        .arg(&sys)
        .args(["-autostartprgmode", "1", "-autostart"])
        .arg(prg)
        .output()
        .map_err(|e| format!("run {}: {e}", x64sc.display()))?;
    let vice = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let text = std::fs::read(&log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    std::fs::write(dir.join(format!("{name}.vice.log")), &vice).map_err(|e| e.to_string())?;
    let sid = parse_sid_dump(&std::fs::read_to_string(&sid).unwrap_or_default());
    Ok(Run { code: out.status.code(), log: text, vice, sid })
}

/// VICE's SID dump: "<cycles> <register> <value>" per line.
pub fn parse_sid_dump(text: &str) -> Vec<(u8, u8)> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace().skip(1).map(|x| x.parse::<u32>().ok());
            Some(((w.next()?? & 0x1F) as u8, w.next()?? as u8))
        })
        .collect()
}

/// Checks the program's `expect-sid:` lines (c64_test::expect_sid_writes):
/// each list of writes must appear in the dump, in order, one right after
/// the other, and after the previous list.
fn check_sid(log: &str, sid: &[(u8, u8)]) -> Result<usize, String> {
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

/// Judges one program's run.
fn judge(name: &str, r: &Run) -> Result<String, String> {
    let summary = |log: &str| log.lines().filter(|l| l.starts_with("suite ") || l.contains("FAILED") || l.starts_with("  ")).collect::<Vec<_>>().join(" / ");
    if r.vice.contains("cycle limit reached") {
        return Err(format!("timeout: no exit after {LIMIT_CYCLES} cycles; log: {}", summary(&r.log)));
    }
    if name.ends_with("_sidfail") {
        return match (r.code, check_sid(&r.log, &r.sid)) {
            (Some(0), Err(e)) => Ok(format!("SID check failed as it must: {e}")),
            (c, k) => Err(format!("positive control: want exit 0 and a failing SID check, got exit {c:?}, check {k:?}")),
        };
    }
    if name.ends_with("_fail") {
        return match r.code {
            Some(2) if r.log.contains("FAILED") => Ok(format!("failed as it must (exit 2): {}", summary(&r.log))),
            c => Err(format!("positive control: want exit 2 with FAILED in the log, got exit {c:?}; log: {}", summary(&r.log))),
        };
    }
    match r.code {
        Some(0) if r.log.contains("all ") && r.log.contains(" passed") => {
            let passed = r.log.lines().find(|l| l.contains("passed")).unwrap_or("").to_string();
            match check_sid(&r.log, &r.sid)? {
                0 => Ok(passed),
                n => Ok(format!("{passed}; {n} SID write checks ok")),
            }
        }
        Some(0) => Err(format!("exit 0 but no \"passed\" line in the log (log empty?): {:?}", r.log)),
        c => Err(format!("exit {c:?}: {}", summary(&r.log))),
    }
}

/// The public functions and registers in one source file: `pub fn`
/// (also `const`/`unsafe`) and `pub const NAME: <register type>`.
fn api_items(src: &str) -> Vec<(usize, String)> {
    const REGISTER_TYPES: [&str; 6] = ["RW<", "RO<", "WO<", "RWArray<", "WOArray<", "Cia"];
    let ident = |s: &str| s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>();
    let mut v = Vec::new();
    let mut hidden = false;
    for (i, line) in src.lines().enumerate() {
        let t = line.trim_start();
        let Some(mut rest) = t.strip_prefix("pub ") else {
            // An attribute counts for the next item, over other attributes and comments.
            hidden = t.starts_with("#[doc(hidden)]") || (hidden && (t.starts_with("#[") || t.starts_with("//")));
            continue;
        };
        if std::mem::take(&mut hidden) {
            continue;
        }
        for q in ["const ", "unsafe "] {
            rest = rest.strip_prefix(q).unwrap_or(rest);
        }
        rest = rest.strip_prefix("unsafe ").unwrap_or(rest);
        if let Some(f) = rest.strip_prefix("fn ") {
            v.push((i + 1, ident(f)));
        } else if line.trim_start().starts_with("pub const ") {
            if let Some((name, ty)) = rest.split_once(':') {
                if REGISTER_TYPES.iter().any(|t| ty.trim_start().starts_with(t)) {
                    v.push((i + 1, ident(name.trim())));
                }
            }
        }
    }
    v
}

/// SPEC §6: every public function has a test in VICE. Checks that each
/// function and register of the SDK crates (`c64-rs/*/src`, without the
/// harness `c64-test` and the programs in `tests`) is named in a test
/// program; `#[doc(hidden)]` ones aren't public for users. Naming is not testing, but a name that appears nowhere surely
/// isn't tested.
fn api_tested() -> Result<String, String> {
    let rs = root().join("c64-rs");
    let mut words = std::collections::HashSet::new();
    for e in std::fs::read_dir(rs.join("tests/src/bin")).map_err(|e| e.to_string())?.flatten() {
        let text = std::fs::read_to_string(e.path()).map_err(|e| e.to_string())?;
        words.extend(text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).map(String::from));
    }
    let mut files = Vec::new();
    for c in std::fs::read_dir(&rs).map_err(|e| e.to_string())?.flatten() {
        let name = c.file_name().to_string_lossy().into_owned();
        if c.path().join("Cargo.toml").exists() && name != "c64-test" && name != "tests" {
            let mut stack = vec![c.path().join("src")];
            while let Some(d) = stack.pop() {
                for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let p = f.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.extension().is_some_and(|x| x == "rs") {
                        files.push(p);
                    }
                }
            }
        }
    }
    files.sort();
    let (mut total, mut missing) = (0, Vec::new());
    for f in &files {
        let text = std::fs::read_to_string(f).map_err(|e| e.to_string())?;
        for (line, name) in api_items(&text) {
            total += 1;
            if !words.contains(&name) {
                missing.push(format!("{}:{line} {name}", f.strip_prefix(&rs).unwrap_or(f).display()));
            }
        }
    }
    if missing.is_empty() {
        Ok(format!("all {total} public functions and registers of {} files appear in tests/src/bin", files.len()))
    } else {
        Err(format!("{} of {total} not in any test program: {}", missing.len(), missing.join(", ")))
    }
}

/// The `c64rs-*` cases: build once, run each program.
pub fn suite(results: &mut Results) {
    if selected("c64rs-api-tested") {
        let (ok, detail) = match api_tested() {
            Ok(d) => (true, d),
            Err(d) => (false, d),
        };
        results.push(CaseResult { suite: "c64", name: "c64rs-api-tested".into(), ok, detail });
    }
    let names: Vec<String> = programs().into_iter().filter(|n| selected(&format!("c64rs-{n}"))).collect();
    if names.is_empty() {
        return;
    }
    let built = crate::timing::time(crate::timing::Phase::Host, "c64rs-build", build);
    let built = match built {
        Ok(b) => b,
        Err(e) => {
            for n in names {
                results.push(CaseResult { suite: "c64", name: format!("c64rs-{n}"), ok: false, detail: format!("build failed: {e}") });
            }
            return;
        }
    };
    for (n, prg) in built.into_iter().filter(|(n, _)| names.contains(n)) {
        for (suffix, video) in machines(&n) {
            let run = format!("{n}{suffix}");
            let name = format!("c64rs-{run}");
            let r = crate::timing::time(crate::timing::Phase::Host, &name, || run_prg(&prg, &run, video));
            let (ok, detail) = match r.as_ref().map(|r| judge(&n, r)) {
                Ok(Ok(d)) => (true, d),
                Ok(Err(d)) => (false, d),
                Err(e) => (false, e.clone()),
            };
            let size = std::fs::metadata(&prg).map(|m| m.len()).unwrap_or(0);
            results.push(CaseResult { suite: "c64", name, ok, detail: format!("{detail} ({size} bytes)") });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sid_dump_and_expectations() {
        let sid = parse_sid_dump("12 21 5\n3 22 180\n40 24 15\n7 54293 1\nbad line\n");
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
    fn api_items_finds_functions_and_registers() {
        let src = "/// pub fn in_a_doc()\npub fn a(x: u8) {}\n    pub const fn b<T>() {}\npub unsafe fn c() {}\npub const unsafe fn d() {}\n\
                   pub const E: RW<u8> = x;\npub const F: RWArray<u8, S> = x;\npub const G: u16 = 1;\npub const H: Cia = x;\n\
                   fn private() {}\npub(crate) fn inner() {}\npub struct S;\n\
                   #[doc(hidden)]\n#[inline]\npub fn internal() {}\n";
        let names: Vec<String> = api_items(src).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names, ["a", "b", "c", "d", "E", "F", "H"]);
    }
}
