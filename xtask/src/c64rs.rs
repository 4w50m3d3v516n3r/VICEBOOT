//! The `c64-rs` test programs (Step 2, ADR 0036): built for the 6502 with
//! the rust-mos toolchain, each run in our own x64sc on Linux (the binary
//! VICEBOOT runs) with the debug cartridge (exit code) and its record of
//! the SID (the log, and what the SID got: `cargo_c64::testing`). One case per program: `c64rs-<name>`.
//!
//! Programs whose name ends in `_fail` are positive controls: they must
//! fail in their second test (exit code 2, `FAILED` in the log; each
//! `//! Message: <text>` line of their source must be in the log too). Those
//! ending in `_sidfail` must pass on the C64 but fail the SID write check.

use cargo_c64::testing::{check_files, check_sid, parse_record, reporting};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{R, cache, mkdirs, root, run};
use crate::{CaseResult, Results, selected};

/// C64 cycles a test program may run (PAL: ~20 s of C64 time; warp makes
/// that well under a second for most programs).
const LIMIT_CYCLES: &str = "20000000";
/// With `--small` programs are a little slower.
const LIMIT_CYCLES_SMALL: &str = "60000000";
/// For the programs that use the disk drive, those that check pictures dot by dot, and the effects (`fx_`), which
/// run through many pictures: about 5 minutes.
const LIMIT_CYCLES_LONG: &str = "300000000";
/// For databases: about 15 minutes.
const LIMIT_CYCLES_DATA: &str = "900000000";
/// `sys_mem` goes through all of the memory several times: 18.2 million cycles with rust-mos 1.87, 21.7 million with
/// rust-mos-sync 1.100 (whose code keeps loop variables that an `assert!` message borrows on the stack).
const LIMIT_CYCLES_SYS_MEM: &str = "40000000";

fn limit_cycles(program: &str) -> &'static str {
    if program.starts_with("data_") || program.starts_with("iec_records_") {
        return LIMIT_CYCLES_DATA;
    }
    // About 2,000 keys at one a picture (`c64_read_line_long`): 40 seconds of C64 time.
    if program == "c64_read_line_long" {
        return LIMIT_CYCLES_LONG;
    }
    if program == "sys_mem" && !SMALL.load(Relaxed) {
        return LIMIT_CYCLES_SYS_MEM;
    }
    if has_disks(program) || ["gfx_", "sound_", "ui_", "crunch_", "fx_", "expansion_", "ramdisk_", "ramdrive_"].iter().any(|p| program.starts_with(p)) { LIMIT_CYCLES_LONG } else if SMALL.load(Relaxed) { LIMIT_CYCLES_SMALL } else { LIMIT_CYCLES }
}

/// The expansion a program gets in x64sc, by its name (ADR 0081): a part `reu` or `georam`, with the size in KB
/// after it (`reu128`, `reu256`, `reu16m` for 16 MB, `georam4m`), 512 KB without one. Other programs get none.
pub fn expansion_args(name: &str) -> Vec<String> {
    for part in name.split('_') {
        for (kind, flag, size_flag) in [("georam", "-georam", "-georamsize"), ("reu", "-reu", "-reusize")] {
            if let Some(size) = part.strip_prefix(kind) {
                let kb = match size {
                    "" => 512,
                    s => s.strip_suffix('m').and_then(|m| m.parse::<u32>().ok()).map(|m| m * 1024).or_else(|| s.parse().ok()).unwrap_or(512),
                };
                return vec![flag.into(), size_flag.into(), kb.to_string()];
            }
        }
    }
    Vec::new()
}

/// Programs with disk drives.
fn has_disks(program: &str) -> bool {
    ["kernal_disk", "iec_", "data_", "loader_"].iter().any(|p| program.starts_with(p))
}

/// The data of a file on the disk of the `loader_*` programs, without its address: `len` bytes that depend on their
/// place and on the length (c64-rs/tests/src/bin/loader_load.rs computes the same).
pub fn loader_data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i.wrapping_mul(31).wrapping_add(len.wrapping_mul(7)).wrapping_add(i >> 8)) as u8).collect()
}

/// The disk of the `loader_*` programs in drive 8: 20 small files first (so that the others are in the second and
/// third block of the directory), files at the edges of blocks, one of 40 blocks, and a SEQ file that the loader doesn't
/// load. Every file has the address $1234.
fn loader_disk() -> R<Vec<u8>> {
    use crate::c64media::d64::{Disk, Kind};
    let mut d = Disk::new("loader", "ld")?;
    let prg = |len: usize| [0x34, 0x12].into_iter().chain(loader_data(len)).collect::<Vec<u8>>();
    for i in 0..20 {
        d.add(&format!("f{i:02}"), Kind::Prg, &prg(10 + i * 13))?;
    }
    for (name, len) in [("e0", 0), ("e1", 1), ("b252", 252), ("b253", 253), ("b506", 506), ("b507", 507), ("pic", 10003)] {
        d.add(name, Kind::Prg, &prg(len))?;
    }
    d.add("seq", Kind::Seq, &loader_data(100))?;
    Ok(d.image())
}

/// For `data_import`: a file as a spreadsheet writes it, and one whose second line isn't complete.
const IN: &str = "number,name,born,lent\n1,Ada,1815-12-10,0.00\n2,\"Babbage, Charles\",1791-12-26,-12.50\n3,Grace,,100.00\n";
const BAD: &str = "4,Alan,1912-06-23,1.00\n5,Nobody,1900-01-01\n";

/// A text as the C64 stores it.
fn petscii_text(t: &str) -> Vec<u8> {
    t.bytes()
        .map(|c| match c {
            b'\n' => 13,
            b'a'..=b'z' => c - 32,
            b'A'..=b'Z' => c + 128,
            _ => c,
        })
        .collect()
}

/// The disks for programs named `kernal_disk*` and `iec_*`, made new for every run: drive 8 with one
/// file, `TEST`; drive 9 with only 5 free blocks, or no disk for `kernal_disk_ram`; drive 10
/// write-protected (VICE: an image that can't be written). There is no drive 11. `iec_kind` and `iec_kind_old` have
/// drives of other kinds. Programs named `loader_*` have `loader_disk` in drives 8 and 10 (`loader_kind`: a 1571, a 1581
/// and a 1570). Programs named `data_*` have three empty disks in drives 8 to 10;
/// for `data_import`, with two text files. Gives the paths and x64sc's options.
fn disks(run: &str, dir: &Path) -> R<(Vec<PathBuf>, Vec<String>)> {
    // `run` may end with the machine (`loader_kind-ntsc`): the files are named after it, as the machines run side by
    // side; what is on them, and the kinds of drive, depend on the program alone.
    let program = run.split('-').next().unwrap_or(run);
    if !has_disks(program) {
        return Ok((Vec::new(), Vec::new()));
    }
    // The file: load address $1234, then 300 bytes.
    let file: Vec<u8> = [0x34, 0x12].into_iter().chain((0..300u16).map(|i| (i * 7) as u8)).collect();
    let (mut paths, mut args) = (Vec::new(), Vec::new());
    // x64sc's numbers; 1542 is the 1541-II.
    let kinds: &[&str] = match program {
        "iec_kind" => &["1541", "1571", "1581", "1570"],
        "iec_kind_old" => &["1542", "1540"],
        "loader_kind" => &["1571", "1581", "1570"],
        _ => &["1541"; 3],
    };
    for (n, kind) in (8..).zip(kinds) {
        let empty = program.starts_with("data_");
        let mut img = if empty {
            let mut d = crate::c64media::d64::Disk::new("empty", "01")?;
            if program == "data_import" {
                d.add("in", crate::c64media::d64::Kind::Seq, &petscii_text(IN))?;
                d.add("bad", crate::c64media::d64::Kind::Seq, &petscii_text(BAD))?;
            }
            d.image()
        } else if n != 9 && program.starts_with("loader_") {
            loader_disk()?
        } else {
            crate::c64media::d64("TESTS", "TEST", &file)
        };
        if n == 9 && !empty {
            crate::c64media::d64::fill(&mut img, 5);
        }
        let p = dir.join(format!("{run}-{n}.d64"));
        let _ = std::fs::remove_file(&p);
        std::fs::write(&p, &img).map_err(|e| format!("{}: {e}", p.display()))?;
        if n == 10 && !empty {
            let mut perm = std::fs::metadata(&p).map_err(|e| e.to_string())?.permissions();
            perm.set_readonly(true);
            std::fs::set_permissions(&p, perm).map_err(|e| e.to_string())?;
        }
        args.extend([format!("-drive{n}type"), (*kind).into(), format!("-drive{n}truedrive")]);
        if !(n == 9 && program == "kernal_disk_ram" || *kind == "1581") {
            args.extend([format!("-{n}"), p.display().to_string()]);
        }
        paths.push(p);
    }
    Ok((paths, args))
}

pub fn target_dir() -> PathBuf {
    cache().join(if SMALL.load(Relaxed) { "c64rs-target-small" } else { "c64rs-target" })
}

/// `--small`: repeated code of the programs becomes subroutines, as `cargo c64 build --small` does it
/// (cargo-c64/src/shrink.rs). The texts of errors stay, because the tests need them.
pub static SMALL: AtomicBool = AtomicBool::new(false);

/// Builds programs of `c64-rs`.
pub fn cargo_build(what: &[&str]) -> R<()> {
    let mut c = crate::mos::ensure()?.cargo();
    c.current_dir(root().join("c64-rs")).env("CARGO_TARGET_DIR", target_dir()).args(["build", "--release"]).args(what);
    if SMALL.load(Relaxed) {
        cargo_c64::shrink::use_for(&mut c, &crate::c64examples::tool()?);
        // `c64_test::SMALL`: the test programs keep their promises of speed for normal builds (ADR 0057, addendum 1).
        // Added to the list in c64-rs/.cargo/config.toml, not instead of it.
        c.args(["--config", r#"target.mos-unknown-none.rustflags=["--cfg", "c64_small"]"#]);
    }
    run(&mut c)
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
    cargo_build(&["-p", "c64-tests", "--bins"])?;
    let dir = target_dir().join("mos-unknown-none/release");
    Ok(programs().into_iter().map(|n| (n.clone(), dir.join(&n))).collect())
}

/// The machines a program runs on: case name suffix and x64sc options. PAL;
/// the stable raster tests, the one that asks for the machine and the loader's (whose times depend on the speed of
/// the C64) also on the two NTSC VICs (65 and 64 cycles per line).
fn machines(program: &str) -> &'static [(&'static str, &'static [&'static str])] {
    if program == "machine_copper" && SMALL.load(Relaxed) {
        // It changes the list between two pictures, and has to be fast enough for that. On NTSC it isn't, with `--small`.
        return &[("", &[])];
    }
    if ["irq_stable", "machine_", "loader_", "fx_"].iter().any(|p| program.starts_with(p)) {
        &[("", &[]), ("-ntsc", &["-ntsc"]), ("-ntscold", &["-ntscold"])]
    } else {
        &[("", &[])]
    }
}

pub struct Run {
    /// VICE's exit code (the byte written to `$D7FF`), None if killed.
    pub code: Option<i32>,
    /// What the program wrote with `c64_test::log!`.
    pub log: String,
    /// VICE's own output.
    pub vice: String,
    /// Every SID register write (`-sounddev dump`): (register, value).
    pub sid: Vec<(u8, u8)>,
    /// The disks of drives 8, 9 and 10 after the run.
    pub disks: Vec<Vec<u8>>,
}

/// A copy of the 1541's ROM with its mistake 100 times as often (docs/c64-notes.md, "decimal mode"), for the programs named `iec_records_decimal*`:
/// when it makes a message, it stays in decimal mode for 1,300 cycles more. All else is the same. The copy is only for this PC.
fn often_decimal(rom: &[u8]) -> R<Vec<u8>> {
    const BASE: usize = 0xC000;
    // HEXDEC: TAX, LDA #0, SED. And a place that nothing uses.
    let (hexdec, free) = (0xE69B - BASE, 0xFF30 - BASE);
    let mut r = rom.to_vec();
    if r.len() != 0x4000 || r[hexdec..hexdec + 4] != [0xAA, 0xA9, 0, 0xF8] || r[free..free + 0x70].iter().any(|b| *b != 0xAA) || rom_sum(&r) != 0xE0 {
        return Err("this isn't the ROM of a 1541 that I know (901229-05)".into());
    }
    // TAX, TYA, PHA, LDY #0, SED, DEY, BNE -3, PLA, TAY, LDA #0, JMP $E69F (behind SED)
    let code = [0xAA, 0x98, 0x48, 0xA0, 0, 0xF8, 0x88, 0xD0, 0xFD, 0x68, 0xA8, 0xA9, 0, 0x4C, 0x9F, 0xE6];
    r[free..free + code.len()].copy_from_slice(&code);
    r[hexdec..hexdec + 3].copy_from_slice(&[0x4C, 0x30, 0xFF]);
    // The drive tests its ROM when it starts.
    for v in 0..=255 {
        r[free + 0x60] = v;
        if rom_sum(&r) == 0xE0 {
            return Ok(r);
        }
    }
    Err("no checksum fits".into())
}

/// The drive's own sum of its upper 8 KB: the pages from $FF down, and each carry is added again.
fn rom_sum(rom: &[u8]) -> u8 {
    let (mut sum, mut carry) = (0u16, 0u16);
    for page in rom[0x2000..].chunks(256).rev() {
        for b in page {
            sum += *b as u16 + carry;
            (carry, sum) = (sum >> 8, sum & 0xFF);
        }
    }
    (sum + carry) as u8
}

/// x64sc, built if necessary, and its system files: once for all runs, before some run at the same time.
pub struct Vice {
    pub x64sc: PathBuf,
    pub sys: PathBuf,
}

pub fn vice() -> R<&'static Vice> {
    static VICE: std::sync::OnceLock<Result<Vice, String>> = std::sync::OnceLock::new();
    VICE.get_or_init(|| Ok(Vice { x64sc: crate::vice::x64sc()?, sys: crate::vice::stage_linux()?.0 })).as_ref().map_err(Clone::clone)
}

/// A home of its own for a run of x64sc: so several can run at the same time.
pub fn home(id: &str) -> R<PathBuf> {
    let home = cache().join("c64rs-runs").join("homes").join(id);
    for d in [".cache/vice", ".config/vice", ".local/state/vice", ".local/share/vice"] {
        mkdirs(&home.join(d))?;
    }
    Ok(home)
}

/// `f` for each item, as many at a time as there are processors; those with the greatest `cost` first, so that the slowest
/// don't come at the end. Gives the results in the order of the items, each with its time.
///
/// Only for runs of VICE that don't depend on the PC's speed: VICE counts the C64's cycles, so a busy PC makes them slower, but
/// doesn't change what the programs see. (Warp mode leaves out pictures by the PC's clock: not for pictures.)
pub fn side_by_side<T: Sync, X: Send>(items: &[T], cost: impl Fn(&T) -> f64, f: impl Fn(&T) -> X + Sync) -> Vec<(X, std::time::Duration)> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|a, b| cost(&items[*b]).total_cmp(&cost(&items[*a])));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = AtomicUsize::new(0);
    let done: Vec<std::sync::Mutex<Option<(X, std::time::Duration)>>> = items.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..threads.min(items.len()) {
            scope.spawn(|| {
                while let Some(&i) = order.get(next.fetch_add(1, Relaxed)) {
                    let start = std::time::Instant::now();
                    let x = f(&items[i]);
                    *done[i].lock().unwrap() = Some((x, start.elapsed()));
                }
            });
        }
    });
    done.into_iter().filter_map(|d| d.into_inner().unwrap()).collect()
}

/// Times of the last run, to begin with the slowest. A case that is new comes first.
pub fn last_time(case: &str) -> f64 {
    static BEFORE: std::sync::OnceLock<std::collections::HashMap<String, f64>> = std::sync::OnceLock::new();
    BEFORE.get_or_init(crate::timing::durations).get(case).copied().unwrap_or(1000.0)
}

/// Stops a program in which the compiler made a known mistake (cargo-c64/src/check.rs): it would go wrong somewhere else,
/// later. Programs without an `.elf` file beside them were built by `cargo c64`, which looks itself.
pub fn compiler_check(prg: &Path) -> R<()> {
    let data = std::fs::read(prg).map_err(|e| format!("{}: {e}", prg.display()))?;
    let Some(elf) = cargo_c64::project::find_elf(prg, &data) else { return Ok(()) };
    let bytes = std::fs::read(&elf).map_err(|e| format!("{}: {e}", elf.display()))?;
    let parsed = cargo_c64::elf::Elf::parse(&bytes)?;
    cargo_c64::check::problem(&cargo_c64::check::stack_pointer(&parsed, &bytes)).map_or(Ok(()), Err)
}

/// `C64RS_SEED=<n>`: VICE's `-seed` for the test programs instead of 1. It changes VICE's delay before a program
/// starts, and with it every timing between the C64 and its drives: a sweep over seeds finds what depends on it
/// (docs/c64-notes.md, "A test with a drive or another chip always sees the same timing").
fn with_seed(mut args: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    if let (Ok(seed), Some(i)) = (std::env::var("C64RS_SEED"), args.iter().position(|a| a == "-seed")) {
        args[i + 1] = seed.into();
    }
    args
}

pub fn run_with(vice: &Vice, prg: &Path, name: &str, video: &[&str]) -> R<Run> {
    compiler_check(prg)?;
    let (x64sc, sys) = (&vice.x64sc, &vice.sys);
    let dir = cache().join("c64rs-runs");
    let home = home(name)?;
    mkdirs(&dir)?;
    let sid = dir.join(format!("{name}.sid"));
    let _ = std::fs::remove_file(&sid);
    let (disks, mut disk_args) = disks(name, &dir)?;
    if name.starts_with("iec_records_decimal") {
        let (from, to) = (sys.join("DRIVES/dos1541-325302-01+901229-05.bin"), dir.join(format!("{name}-often-decimal.bin")));
        let rom = std::fs::read(&from).map_err(|e| format!("{}: {e}", from.display()))?;
        std::fs::write(&to, often_decimal(&rom)?).map_err(|e| format!("{}: {e}", to.display()))?;
        disk_args.extend(["-dos1541".into(), to.display().to_string()]);
    }
    let out = Command::new(x64sc)
        // Files VICE writes on its own (e.g. a printer's default
        // `print.dump`) land here, not in the repository.
        .current_dir(&dir)
        .env_clear()
        .env("HOME", &home)
        .arg("-default")
        .args(with_seed(reporting(x64sc, &sid)?))
        .args(["-limitcycles", limit_cycles(name)])
        .args(video)
        .args(&disk_args)
        .args(expansion_args(name))
        // `C64RS_VICE=<options>`: more for x64sc, such as `-moncommands <file>` with `trace exec 8:<address>`: watching
        // without stopping keeps every timing.
        .args(std::env::var("C64RS_VICE").unwrap_or_default().split_whitespace())
        .arg("-directory")
        .arg(sys)
        .args(["-autostartprgmode", "1", "-autostart"])
        .arg(prg)
        .output()
        .map_err(|e| format!("run {}: {e}", x64sc.display()))?;
    let vice = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    std::fs::write(dir.join(format!("{name}.vice.log")), &vice).map_err(|e| e.to_string())?;
    let (log, sid) = parse_record(&std::fs::read_to_string(&sid).unwrap_or_default());
    std::fs::write(dir.join(format!("{name}.log")), &log).map_err(|e| e.to_string())?;
    let disks = disks.iter().map(|p| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))).collect::<R<_>>()?;
    Ok(Run { code: out.status.code(), log, vice, sid, disks })
}

/// Judges one program's run.
fn judge(name: &str, r: &Run) -> Result<String, String> {
    let summary = |log: &str| log.lines().filter(|l| l.starts_with("suite ") || l.contains("FAILED") || l.starts_with("  ")).collect::<Vec<_>>().join(" / ");
    if r.vice.contains("cycle limit reached") {
        return Err(format!("timeout: no exit after {} cycles; log: {}", limit_cycles(name), summary(&r.log)));
    }
    if name.ends_with("_sidfail") {
        return match (r.code, check_sid(&r.log, &r.sid)) {
            (Some(0), Err(e)) => Ok(format!("SID check failed as it must: {e}")),
            (c, k) => Err(format!("positive control: want exit 0 and a failing SID check, got exit {c:?}, check {k:?}")),
        };
    }
    if name.ends_with("_fail") {
        // `//! Message: <text>` lines in the program's source: its panic must say each of them.
        let source = std::fs::read_to_string(root().join("c64-rs/tests/src/bin").join(format!("{name}.rs"))).unwrap_or_default();
        let wanted: Vec<&str> = source.lines().filter_map(|l| l.strip_prefix("//! Message: ")).collect();
        if let Some(w) = wanted.iter().find(|w| !r.log.contains(*w)) {
            return Err(format!("positive control: the log doesn't say \"{w}\"; log: {}", summary(&r.log)));
        }
        return match r.code {
            Some(2) if r.log.contains("FAILED") => Ok(format!("failed as it must (exit 2): {}", summary(&r.log))),
            c => Err(format!("positive control: want exit 2 with FAILED in the log, got exit {c:?}; log: {}", summary(&r.log))),
        };
    }
    match r.code {
        Some(0) if r.log.contains("all ") && r.log.contains(" passed") => {
            let passed = r.log.lines().find(|l| l.contains("passed")).unwrap_or("").to_string();
            let mut d = passed;
            let n = check_sid(&r.log, &r.sid)?;
            if n > 0 {
                d += &format!("; {n} SID write checks ok");
            }
            let n = check_files(&r.log, &r.disks)?;
            if n > 0 {
                d += &format!("; {n} files on the disks checked");
            }
            Ok(d)
        }
        Some(0) => Err(format!("exit 0 but no \"passed\" line in the log (log empty?): {:?}", r.log)),
        c => Err(format!("exit {c:?}: {}", summary(&r.log))),
    }
}

/// The program's `.elf`, read, with what cargo-c64/src/stack.rs finds in it: the stack, its top and the room the
/// program keeps for it (`c64::main!`'s `stack_top` and `stack_reserve`).
fn analysed(prg: &Path) -> R<(cargo_c64::elf::Elf, cargo_c64::stack::Stack, u32, Option<u32>)> {
    let data = std::fs::read(prg).map_err(|e| format!("{}: {e}", prg.display()))?;
    let elf = cargo_c64::project::find_elf(prg, &data).ok_or_else(|| format!("no .elf file beside {}", prg.display()))?;
    let bytes = std::fs::read(&elf).map_err(|e| format!("{}: {e}", elf.display()))?;
    let parsed = cargo_c64::elf::Elf::parse(&bytes)?;
    let stack = cargo_c64::stack::deepest(&parsed, &bytes).ok_or("the program has no frame sizes (-Z emit-stack-sizes)")?;
    let (top, reserve) = (cargo_c64::stack::top(&parsed, &bytes), cargo_c64::stack::reserve(&parsed, &bytes));
    Ok((parsed, stack, top, reserve))
}

/// What `cargo c64 build` would refuse (too big for the room of its stack, cargo-c64/src/report.rs) or warn about (its
/// stack, cargo-c64/src/stack.rs) in a program built by xtask, as an error. A program that is too big would only stop
/// at its start (`c64::run`'s check), and a picture test would see its error screen.
pub fn stack_warning(prg: &Path) -> R<()> {
    let (elf, stack, top, reserve) = analysed(prg)?;
    let mut report = cargo_c64::report::Report::new(&elf, "program", &[])?;
    (report.stack, report.top, report.reserve) = (Some(stack), top, reserve);
    if let Some(p) = report.problem() {
        return Err(format!("cargo c64 build would refuse it: {p}"));
    }
    report.warning().map_or(Ok(()), |w| Err(format!("cargo c64 build would warn: {w}")))
}

/// A program that measured its stack (`tests_small!(stack = ..)` logs "stack used: N bytes") against what `cargo c64
/// build` finds before it runs (cargo-c64/src/stack.rs): the measurement may never be more. It can be up to 32 bytes too
/// high (c64_test leaves them unpainted below its own frame). `stack_measured`, built for it, must come close, too: the
/// analysis may add only what the program could, but didn't, call (a panic's message from the deepest place).
fn stack_against_analysis(name: &str, prg: &Path, log: &str) -> Result<String, String> {
    let Some(used) = log.lines().find_map(|l| l.strip_prefix("stack used: ")?.split(' ').next()?.parse::<u32>().ok()) else {
        return Ok(String::new());
    };
    let (_, s, ..) = analysed(prg)?;
    let way = || s.path.iter().map(|p| format!("{} {}", p.0, p.1)).collect::<Vec<_>>().join(" > ");
    if used > s.deepest + 32 {
        return Err(format!("the stack measured {used} bytes, the analysis says at most {}: {}", s.deepest, way()));
    }
    if name == "stack_measured" && s.deepest > used + 64 {
        return Err(format!("the analysis says {} bytes, {} more than measured ({used}): {}", s.deepest, s.deepest - used, way()));
    }
    Ok(format!("; stack {used} bytes measured, at most {} by the analysis", s.deepest))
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
    // The programs, and the files they share (`tests/src/*.rs`).
    let files_of = |d: &str| std::fs::read_dir(rs.join(d)).map_err(|e| e.to_string());
    for e in files_of("tests/src/bin")?.chain(files_of("tests/src")?).flatten().filter(|e| e.path().is_file()) {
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
        Ok(format!("all {total} public functions and registers of {} files appear in tests/src", files.len()))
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
    let mut jobs: Vec<(String, String, PathBuf, &[&str])> = Vec::new();
    for (n, prg) in built.into_iter().filter(|(n, _)| names.contains(n)) {
        // `C64RS_PRG=<file>`: a build from elsewhere, with its `.elf` beside it, runs instead of ours when its name is
        // the program's, on the same disks and machines (someone else's failing build, reproduced).
        let prg = match std::env::var_os("C64RS_PRG").map(PathBuf::from) {
            Some(p) if p.file_stem().is_some_and(|s| s == n.as_str()) => p,
            _ => prg,
        };
        for (suffix, video) in machines(&n) {
            jobs.push((format!("{n}{suffix}"), n.clone(), prg.clone(), video));
        }
    }
    let done = side_by_side(&jobs, |j| last_time(&format!("c64rs-{}", j.0)), |(run, n, prg, video)| {
        let name = format!("c64rs-{run}");
        let r = crate::timing::time(crate::timing::Phase::Host, &name, || run_with(vice()?, prg, run, video));
        let (ok, detail) = match r.as_ref().map(|r| judge(n, r).and_then(|d| Ok(d + &stack_against_analysis(n, prg, &r.log)?))) {
            Ok(Ok(d)) => (true, d),
            Ok(Err(d)) => (false, d),
            Err(e) => (false, e.clone()),
        };
        let size = std::fs::metadata(prg).map(|m| m.len()).unwrap_or(0);
        CaseResult { suite: "c64", name, ok, detail: format!("{detail} ({size} bytes)") }
    });
    for (result, wall) in done {
        results.push_timed(result, wall);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// c64_kernal::raw against the KERNAL's source: the function at $FF81 + 3 * n is the
    /// n-th JMP of the table.
    #[test]
    fn kernal_functions_have_the_addresses_of_the_source() {
        // Labels in the source that differ from Commodore's published names.
        const NAMES: [(&str, &str); 15] = [
            ("pcint", "cint"), ("secnd", "second"), ("listn", "listen"), ("readss", "readst"), ("iopen", "open"),
            ("iclose", "close"), ("ichkin", "chkin"), ("ickout", "chkout"), ("iclrch", "clrchn"), ("ibasin", "chrin"),
            ("ibsout", "chrout"), ("loadsp", "load"), ("savesp", "save"), ("scrorg", "screen"), ("istop", "stop"),
        ];
        let src = std::fs::read_to_string(root().join("c64-rom-src/kernal/vectors.s")).unwrap();
        let table: Vec<String> = src
            .lines()
            .filter_map(|l| l.split(';').next().unwrap().split_once("jmp "))
            .map(|(_, t)| {
                let t = t.trim().trim_matches(|c| c == '(' || c == ')');
                let name = NAMES.iter().find(|(a, _)| *a == t).map_or(t, |(_, b)| b);
                name.strip_prefix("i").filter(|_| ["igetin", "iclall"].contains(&name)).unwrap_or(name).to_string()
            })
            .collect();
        assert_eq!(table.len(), 39);
        let raw = std::fs::read_to_string(root().join("c64-rs/c64-kernal/src/raw.rs")).unwrap();
        let asm = std::fs::read_to_string(root().join("c64-rs/c64-kernal/asm/call.s")).unwrap();
        assert!(asm.contains("jsr     $ff87"), "ramtas");
        let mut found = std::collections::BTreeMap::new();
        for f in raw.split("\npub ").skip(1) {
            let Some((_, f)) = f.split_once("fn ") else { continue };
            let name: String = f.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            // The body, without the doc comment of the next function.
            let body: String = f.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
            let at = if name == "ramtas" {
                0xFF87
            } else if name == "ioinit" {
                assert!(body.contains("0x20, 0x84, 0xFF"));
                0xFF84
            } else {
                let Some(i) = body.find("jump(0x") else { continue };
                u16::from_str_radix(&body[i + 7..i + 11], 16).unwrap()
            };
            found.entry(at).or_insert_with(Vec::new).push(name.strip_prefix("set_").unwrap_or(&name).to_string());
        }
        for (i, want) in table.iter().enumerate() {
            let at = 0xFF81 + 3 * i as u16;
            let got = found.remove(&at).unwrap_or_default();
            assert!(!got.is_empty() && got.iter().all(|g| g == want), "${at:04X}: the source says {want}, raw.rs has {got:?}");
        }
        assert!(found.is_empty(), "{found:X?}");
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

    /// Functions that use `with_kernal_here` without `#[inline(never)]`.
    fn unsafe_switches(src: &str) -> (usize, Vec<String>) {
        let lines: Vec<&str> = src.lines().map(str::trim).collect();
        let uses: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].contains("with_kernal_here(")).collect();
        let is_fn = |l: &str| ["fn ", "pub fn ", "pub(crate) fn "].iter().any(|p| l.starts_with(p));
        let bad = uses.iter().filter_map(|u| {
            let f = (0..*u).rev().find(|i| is_fn(lines[*i]))?;
            let never = lines[..f].iter().rev().take_while(|l| l.starts_with("#[") || l.starts_with("//")).any(|l| *l == "#[inline(never)]");
            (!never).then(|| lines[f].to_string())
        });
        (uses.len(), bad.collect())
    }

    /// Inlined into a function under the KERNAL (`mem::under_kernal!`), these would hide the
    /// memory they run in. Whether that happens is the compiler's choice, so a program on the
    /// C64 can't show it for all of them.
    #[test]
    fn kernal_switches_stay_in_low_memory() {
        let (mut uses, mut bad) = (0, Vec::new());
        for dir in ["c64-rs/c64-kernal/src", "c64-rs/c64-iec/src"] {
            for e in std::fs::read_dir(root().join(dir)).unwrap().flatten() {
                let (n, b) = unsafe_switches(&std::fs::read_to_string(e.path()).unwrap());
                uses += n;
                bad.extend(b);
            }
        }
        assert_eq!((uses, bad), (10, Vec::new()));
        // Control.
        let (good, missing) = ("#[inline(never)]\nfn a() {\nwith_kernal_here(|| 1)\n}\n", "/// Text.\npub fn b() {\nwith_kernal_here(|| 1)\n}\n");
        assert_eq!(unsafe_switches(&format!("{good}{missing}")), (2, vec!["pub fn b() {".to_string()]));
    }

    /// docs/c64lib-coverage.md: nothing has fallen out of the list, and what is done has a test.
    #[test]
    fn c64lib_coverage_is_honest() {
        let text = std::fs::read_to_string(root().join("docs/c64lib-coverage.md")).unwrap();
        let said: usize = text.lines().find_map(|l| l.strip_prefix("Entries: ")).unwrap().parse().unwrap();
        let mut entries = 0;
        for l in text.lines().filter(|l| l.starts_with("| `")) {
            let c: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
            let &[_, _, rust, test, status] = &c[..] else { panic!("five columns: {l}") };
            entries += 1;
            match status {
                "open" => {}
                "done" => {
                    assert!(!rust.is_empty() && !test.is_empty(), "done, but with what, and tested where? {l}");
                    for t in test.split(", ") {
                        assert!(root().join(format!("c64-rs/tests/src/bin/{}.rs", t.trim_matches('`'))).exists(), "no such test program: {l}");
                    }
                }
                _ => panic!("status is open or done: {l}"),
            }
        }
        assert_eq!(entries, said);
    }
}
