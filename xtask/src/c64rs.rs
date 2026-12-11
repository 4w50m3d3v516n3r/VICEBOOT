//! The `c64-rs` test programs (Step 2, ADR 0036): built for the 6502 with
//! the rust-mos toolchain, each run in our own x64sc on Linux (the binary
//! VICEBOOT runs) with the debug cartridge (exit code) and the userport
//! printer (log file). One case per program: `c64rs-<name>`.
//!
//! Programs whose name ends in `_fail` are positive controls: they must
//! fail in their second test (exit code 2, `FAILED` in the log).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{R, cache, mkdirs, root, run};
use crate::{CaseResult, Results, selected};

/// C64 cycles a test program may run (PAL: ~20 s of C64 time; warp makes
/// that well under a second for most programs).
const LIMIT_CYCLES: &str = "20000000";

fn target_dir() -> PathBuf {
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

pub struct Run {
    /// VICE's exit code (the byte written to `$D7FF`), None if killed.
    pub code: Option<i32>,
    /// The userport printer's output (the harness's log).
    pub log: String,
    /// VICE's own output.
    pub vice: String,
}

/// Runs one `.prg` in x64sc until it writes the debug cartridge or the
/// cycle limit ends it.
pub fn run_prg(prg: &Path, name: &str) -> R<Run> {
    let x64sc = crate::vice::x64sc()?;
    let (sys, home) = crate::vice::stage_linux()?;
    let dir = cache().join("c64rs-runs");
    mkdirs(&dir)?;
    let log = dir.join(format!("{name}.log"));
    let _ = std::fs::remove_file(&log);
    let out = Command::new(&x64sc)
        // Files VICE writes on its own (e.g. a printer's default
        // `print.dump`) land here, not in the repository.
        .current_dir(&dir)
        .env_clear()
        .env("HOME", &home)
        .args(["-default", "-warp", "-debugcart", "-seed", "1", "-sounddev", "dummy", "-limitcycles", LIMIT_CYCLES])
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
    Ok(Run { code: out.status.code(), log: text, vice })
}

/// Judges one program's run.
fn judge(name: &str, r: &Run) -> Result<String, String> {
    let summary = |log: &str| log.lines().filter(|l| l.starts_with("suite ") || l.contains("FAILED") || l.starts_with("  ")).collect::<Vec<_>>().join(" / ");
    if r.vice.contains("cycle limit reached") {
        return Err(format!("timeout: no exit after {LIMIT_CYCLES} cycles; log: {}", summary(&r.log)));
    }
    if name.ends_with("_fail") {
        return match r.code {
            Some(2) if r.log.contains("FAILED") => Ok(format!("failed as it must (exit 2): {}", summary(&r.log))),
            c => Err(format!("positive control: want exit 2 with FAILED in the log, got exit {c:?}; log: {}", summary(&r.log))),
        };
    }
    match r.code {
        Some(0) if r.log.contains("all ") && r.log.contains(" passed") => Ok(r.log.lines().find(|l| l.contains("passed")).unwrap_or("").to_string()),
        Some(0) => Err(format!("exit 0 but no \"passed\" line in the log (log empty?): {:?}", r.log)),
        c => Err(format!("exit {c:?}: {}", summary(&r.log))),
    }
}

/// The `c64rs-*` cases: build once, run each program.
pub fn suite(results: &mut Results) {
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
        let name = format!("c64rs-{n}");
        let r = crate::timing::time(crate::timing::Phase::Host, &name, || run_prg(&prg, &n));
        let (ok, detail) = match r.as_ref().map(|r| judge(&n, r)) {
            Ok(Ok(d)) => (true, d),
            Ok(Err(d)) => (false, d),
            Err(e) => (false, e.clone()),
        };
        let size = std::fs::metadata(&prg).map(|m| m.len()).unwrap_or(0);
        results.push(CaseResult { suite: "c64", name, ok, detail: format!("{detail} ({size} bytes)") });
    }
}
