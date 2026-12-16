//! The commands.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::monitor::Monitor;
use crate::names::Names;
use crate::new::TEMPLATES;
use crate::project::{Program, Project, What};
use crate::report::thousands;
use crate::run::Start;
use crate::{R, debug, new, run, testing, toolchain};

fn help() -> String {
    let mut t = String::from(
        "cargo c64: programs for the Commodore 64 in Rust

  cargo c64 new <name>             make a new program, in a folder with that name
      --template <which>           what it begins with:
",
    );
    for x in &TEMPLATES {
        t += &format!("          {:<8} {}{}\n", x.name, x.about, if x.name == "hello" { " (without --template)" } else { "" });
    }
    t + "
  cargo c64 build                  compile it: target/c64/<name>.prg, and show its memory
      --d64                        also a disk with it: target/c64/<name>.d64, and those
                                   for more drives (<name>-9.d64), if Cargo.toml has them
      --small                      as small as possible: without the texts of error messages,
                                   and repeated code only once, which is a little slower.
                                   If it stops, it only says at which address
      --example <name>             an example of the package instead of its program
      -p <package>                 which package, if there are several

  cargo c64 run                    compile it and start it in VICE on this PC
      --target <address>           start it on a VICEBOOT machine: its IP address or name
      --d64, --prg                 start the disk, or only the program. Without it: the disk,
                                   if Cargo.toml has files or more drives for it
      --small, --example, -p       as with build

  cargo c64 debug                  start it, and stop where it calls c64::breakpoint(), or at
                                   its beginning: in VICE's monitor window, or with --target
                                   here in the terminal. Options as with run

  cargo c64 pack <file>            pack a file of data for c64::crunch: <file>.packed,
                                   for include_bytes! and crunch::unpack
      --quick                      much faster, a little bigger (copies reach 2,176 bytes back
                                   instead of 32,640)
      -o <file>                    another name for what it writes

  cargo c64 test [<name>]          run the tests in tests/, all or one, in VICE on this PC
      --new <name>                 make a first one: tests/<name>.rs
      --target <address>           run them on a VICEBOOT machine
      --seconds <n>                the most a test program may take of the C64's time;
                                   without it 60
      -p                           as with build

Begin with:  cargo c64 new my-program
             cd my-program
             cargo c64 run
"
}

/// What the command line of `build` says.
#[derive(Debug, Default, PartialEq)]
pub struct BuildArgs {
    pub d64: bool,
    pub small: bool,
    pub what: What,
    pub package: Option<String>,
}

/// An option's value: `--example hello` or `--example=hello`.
fn value<'a>(arg: &'a str, rest: &mut std::slice::Iter<'a, String>) -> R<&'a str> {
    match arg.split_once('=') {
        Some((_, v)) if !v.is_empty() => Ok(v),
        Some((o, _)) => Err(format!("{o} needs something behind the =")),
        None => rest.next().map(String::as_str).filter(|v| !v.starts_with('-')).ok_or_else(|| format!("{arg} needs something behind it. See: cargo c64 help")),
    }
}

fn option(arg: &str) -> &str {
    arg.split('=').next().unwrap_or(arg)
}

fn unknown(command: &str, arg: &str) -> String {
    format!("cargo c64 {command} doesn't know \"{arg}\". See: cargo c64 help")
}

const VICE_MONITOR: &str = "\
Some of its commands:  x  go on          z  one instruction      n  the same, calls count as one
                       ret  to the end of this function          r  registers
                       break .play       stop at the function play
                       m .score          the memory of score     shl  all names
The whole list is in VICE's manual: https://vice-emu.sourceforge.io/vice_12.html";

/// What the command line of `run` and `debug` says.
#[derive(Debug, Default, PartialEq)]
pub struct RunArgs {
    pub build: BuildArgs,
    /// The program without a disk, even if there are files for one.
    pub prg: bool,
    /// Another machine; None: VICE on this PC.
    pub target: Option<String>,
}

/// What the command line of `test` says.
#[derive(Debug, PartialEq)]
pub struct TestArgs {
    pub name: Option<String>,
    pub new: Option<String>,
    pub target: Option<String>,
    pub seconds: u32,
    pub package: Option<String>,
}

fn test_args(args: &[String]) -> R<TestArgs> {
    let mut t = TestArgs { name: None, new: None, target: None, seconds: 60, package: None };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match option(a) {
            "--new" => t.new = Some(value(a, &mut it)?.into()),
            "--target" => t.target = Some(value(a, &mut it)?.into()),
            "--seconds" => {
                // VICE counts the cycles of at most an hour.
                let v = value(a, &mut it)?;
                t.seconds = v.parse().ok().filter(|n| (1..=3600).contains(n)).ok_or_else(|| format!("--seconds needs a number from 1 to 3600, not \"{v}\""))?;
            }
            "-p" | "--package" => t.package = Some(value(a, &mut it)?.into()),
            o if o.starts_with('-') || t.name.is_some() => return Err(unknown("test", a)),
            _ => t.name = Some(a.clone()),
        }
    }
    Ok(t)
}

/// `command`: run or debug.
fn run_args(command: &str, args: &[String]) -> R<RunArgs> {
    let mut r = RunArgs::default();
    let (mut others, mut local) = (Vec::new(), false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match option(a) {
            "--target" => r.target = Some(value(a, &mut it)?.into()),
            "--local" => local = true,
            "--prg" => r.prg = true,
            _ => others.push(a.clone()),
        }
    }
    if local && r.target.is_some() {
        return Err("--local is this PC and --target another machine: choose one".into());
    }
    r.build = build_args(&others).map_err(|e| e.replace("cargo c64 build doesn't", &format!("cargo c64 {command} doesn't")))?;
    if r.prg && r.build.d64 {
        return Err("--prg starts the program without a disk and --d64 with one: choose one".into());
    }
    Ok(r)
}

fn build_args(args: &[String]) -> R<BuildArgs> {
    let mut b = BuildArgs::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match option(a) {
            "--d64" => b.d64 = true,
            "--small" => b.small = true,
            // Programs are always built like this: without it they would be several times
            // larger, and rust-mos can't compile some parts.
            "--release" => {}
            "--example" => b.what = What::Example(value(a, &mut it)?.into()),
            "-p" | "--package" => b.package = Some(value(a, &mut it)?.into()),
            _ => return Err(unknown("build", a)),
        }
    }
    Ok(b)
}

pub fn main(args: &[String]) -> R<()> {
    let (command, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => ("help", args),
    };
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", help());
        return Ok(());
    }
    match command {
        "new" => cmd_new(rest),
        "build" => cmd_build(&build_args(rest)?),
        "run" | "debug" => cmd_run(&run_args(command, rest)?, command == "debug"),
        "test" => cmd_test(&test_args(rest)?),
        "pack" => cmd_pack(rest),
        "help" | "--help" | "-h" => {
            print!("{}", help());
            Ok(())
        }
        _ => Err(format!("there is no command \"{command}\". There are: new, build, run, debug, test, pack, help")),
    }
}

fn cmd_new(args: &[String]) -> R<()> {
    let (mut name, mut template) = (None, "hello");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match option(a) {
            "--template" => template = value(a, &mut it)?,
            o if o.starts_with('-') || name.is_some() => return Err(unknown("new", a)),
            _ => name = Some(a.as_str()),
        }
    }
    let name = name.unwrap_or("");
    new::create(Path::new("."), name, template, &new::sdk())?;
    println!("Made the folder {name}. Your program is in {name}/src/main.rs\n\nNow:  cd {name}\n      cargo c64 run        (or only: cargo c64 build)");
    Ok(())
}

/// `cargo c64 pack`: the unpacked length (2 bytes, low byte first), then the data in the ZX0 format (`zx0.rs`).
fn cmd_pack(args: &[String]) -> R<()> {
    let (mut file, mut out, mut quick) = (None, None, false);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match option(a) {
            "--quick" => quick = true,
            "-o" => out = Some(value(a, &mut rest)?.to_string()),
            o if o.starts_with('-') || file.is_some() => return Err(unknown("pack", a)),
            _ => file = Some(a.clone()),
        }
    }
    let file = file.ok_or("cargo c64 pack needs the name of a file: cargo c64 pack picture.kla")?;
    let data = std::fs::read(&file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let out = out.unwrap_or_else(|| format!("{file}.packed"));
    let packed = packed_file(&data, quick)?;
    crate::write(Path::new(&out), &packed)?;
    println!("{out}: {} instead of {} bytes ({}%)", thousands(packed.len() as u32), thousands(data.len() as u32), packed.len() * 100 / data.len());
    Ok(())
}

/// What `cargo c64 pack` writes for `data`.
pub fn packed_file(data: &[u8], quick: bool) -> R<Vec<u8>> {
    if data.len() > 0xFFFF {
        return Err(format!("{} bytes are too many: the C64 can unpack up to 65,535", thousands(data.len() as u32)));
    }
    let p = crate::zx0::pack(data, if quick { crate::zx0::QUICK_DISTANCE } else { crate::zx0::MAX_DISTANCE })?;
    let mut out = (data.len() as u16).to_le_bytes().to_vec();
    out.extend(p.data);
    Ok(out)
}

fn cmd_build(b: &BuildArgs) -> R<()> {
    let tc = toolchain::ensure()?;
    let here = std::env::current_dir().map_err(|e| format!("the current folder: {e}"))?;
    let project = Project::open(&tc, &here, b.package.as_deref())?;
    for p in project.build(&tc, &b.what, b.small)? {
        show(&project, &p, b.d64)?;
    }
    Ok(())
}

/// Where `debug` stops first: at every `breakpoint()`, or else at the beginning.
fn first_stop(p: &Program) -> R<(Names, (String, u16))> {
    let names = p.names()?;
    let stop = names.find(debug::BREAKPOINT).or_else(|_| names.find("main")).map(|n| (n.text.clone(), n.addr))?;
    Ok((names, stop))
}

/// `debug`: with stops.
fn cmd_run(r: &RunArgs, debug: bool) -> R<()> {
    let tc = toolchain::ensure()?;
    let here = std::env::current_dir().map_err(|e| format!("the current folder: {e}"))?;
    let project = Project::open(&tc, &here, r.build.package.as_deref())?;
    let programs = project.build(&tc, &r.build.what, r.build.small)?;
    let [p] = &programs[..] else {
        return Err(format!("{} has several programs; only packages with one can be started", project.name));
    };
    if let Some(problem) = p.report.problem() {
        println!("\n{}", p.report.text(&p.name.replace('-', "_")));
        return Err(problem);
    }
    warn(p);
    let disks: Vec<(u8, PathBuf)> = if r.build.d64 || (!r.prg && project.needs_disks()) { project.disks(p)?.into_iter().map(|(u, d, _)| (u, d)).collect() } else { vec![] };
    // --d64: loaded from the disk in drive 8, as on a C64. Otherwise the program goes straight into
    // the memory, and the disks into their drives: a C64 loads 40 KB in a minute and a half.
    let disk = disks.iter().find(|d| d.0 == 8 && r.build.d64).map(|d| &d.1);
    let drives = if disk.is_some() { testing::others(&disks) } else { disks.clone() };
    let file = disk.unwrap_or(&p.prg);
    let slow = if disk.is_some() { ". It comes from the disk, which takes a while" } else { "" };
    match &r.target {
        None => {
            let vice = run::find_vice()?;
            let log = project.out().join("vice.log");
            if debug {
                let (names, stop) = first_stop(p)?;
                let commands = project.out().join(format!("{}.labels", p.name));
                crate::write(&commands, format!("{}break exec {:04x}\n", names.labels(), stop.1))?;
                run::start_here(&vice, file, &drives, &log, Some(&commands))?;
                println!("{} starts in VICE{slow}. It stops at {}, and VICE's monitor opens.\n{}", p.name, stop.0, VICE_MONITOR);
            } else {
                run::start_here(&vice, file, &drives, &log, None)?;
                println!("{} runs in VICE{slow}", p.name);
            }
        }
        Some(t) => {
            let mut m = Monitor::connect(t, Duration::from_secs(10))?;
            let read = |d: &Path| std::fs::read(d).map_err(|e| format!("{}: {e}", d.display()));
            let image = disk.map(|d| read(d)).transpose()?;
            let drives = drives.iter().map(|(u, d)| Ok((*u, read(d)?))).collect::<R<Vec<_>>>()?;
            let what = image.as_deref().map_or(Start::Program(&p.data), Start::Disk);
            if debug {
                let (names, stop) = first_stop(p)?;
                let numbers = run::start(&mut m, &what, &drives, &[stop.1])?;
                println!("{} starts on {t}{slow}", p.name);
                let stops = numbers.into_iter().map(|n| (n, format!("{} (${:04X})", stop.0, stop.1))).collect();
                debug::session(&mut m, &names, stops)?;
            } else {
                run::start(&mut m, &what, &drives, &[])?;
                println!("{} runs on {t}{slow}", p.name);
            }
        }
    }
    Ok(())
}

fn cmd_test(t: &TestArgs) -> R<()> {
    let tc = toolchain::ensure()?;
    let here = std::env::current_dir().map_err(|e| format!("the current folder: {e}"))?;
    let project = Project::open(&tc, &here, t.package.as_deref())?;
    if let Some(name) = &t.new {
        let file = testing::new_test(&project.dir, &project.name, name, &new::sdk())?;
        println!("Made {}. Now: cargo c64 test", file.display());
        return Ok(());
    }
    if project.tests.is_empty() {
        return Err("there are no tests yet. Make the first one with: cargo c64 test --new rules".into());
    }
    if let Some(n) = t.name.as_ref().filter(|n| !project.tests.contains(n)) {
        return Err(format!("there is no test program \"{n}\"; there are {}", project.tests.join(", ")));
    }
    let mut programs = project.build(&tc, &What::Tests(t.name.clone()), false)?;
    programs.sort_by(|a, b| a.name.cmp(&b.name));
    // Before the first test, so that a mistake here is seen at once.
    let mut machine = t.target.as_ref().map(|t| Monitor::connect(t, Duration::from_secs(10))).transpose()?;
    let vice = if machine.is_none() { run::find_vice()? } else { Default::default() };
    let mut failed = Vec::new();
    for p in &programs {
        println!("\n{} ({} bytes)", p.name, thousands(p.data.len() as u32));
        warn(p);
        let r = match p.report.problem() {
            Some(e) => Err(e),
            None => {
                // New for every program: a test may write on it.
                let disks: Vec<(u8, PathBuf)> = if project.needs_disks() { project.disks(p)?.into_iter().map(|(u, d, _)| (u, d)).collect() } else { vec![] };
                match &mut machine {
                    Some(m) => testing::run_there(m, p, &disks, t.seconds),
                    None => testing::run_here(&vice, p, &disks, t.seconds, &project.out().join("tests")).and_then(|o| {
                        print!("{}", testing::readable(&o.log));
                        // The log has shown the message already.
                        o.verdict().map(|_| ()).map_err(|e| if o.log.contains("FAILED\n") { String::new() } else { e })
                    }),
                }
            }
        };
        match r {
            Ok(()) => println!("{}: passed", p.name),
            Err(e) => {
                println!("{}: FAILED{}{e}", p.name, if e.is_empty() { "" } else { ": " });
                failed.push(p.name.as_str());
            }
        }
    }
    println!();
    if failed.is_empty() {
        println!("Passed: {0} of {0} test programs.", programs.len());
        Ok(())
    } else {
        Err(format!("{} of {} test programs failed: {}", failed.len(), programs.len(), failed.join(", ")))
    }
}

/// What the report warns about (the stack), on the screen; the program is built and starts all the same.
fn warn(p: &Program) {
    if let Some(w) = p.report.warning() {
        eprintln!("\nwarning: {w}\n");
    }
}

/// The report, and the disk if wanted.
fn show(project: &Project, p: &Program, d64: bool) -> R<()> {
    println!("\n{}: {} bytes\n\nMemory:", p.name, thousands(p.data.len() as u32));
    println!("{}", p.report.text(&p.name.replace('-', "_")));
    if let Some(problem) = p.report.problem() {
        return Err(problem);
    }
    warn(p);
    println!("Program: {}", p.prg.display());
    if d64 {
        for (drive, path, free) in project.disks(p)? {
            let what = if drive == 8 { "Disk:   ".to_string() } else { format!("Drive {drive}:") };
            println!("{what} {} ({free} of {} blocks free)", path.display(), crate::d64::BLOCKS);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn build_options() {
        assert_eq!(build_args(&[]).unwrap(), BuildArgs::default());
        let b = build_args(&args("--release --d64 --example hello -p c64")).unwrap();
        assert!(!b.small && build_args(&args("--small")).unwrap().small);
        assert_eq!(b, BuildArgs { d64: true, small: false, what: What::Example("hello".into()), package: Some("c64".into()) });
        assert_eq!(build_args(&args("--example=hello")).unwrap().what, What::Example("hello".into()));
        assert!(build_args(&args("--example")).unwrap_err().contains("--example needs something"));
        assert!(build_args(&args("--example --d64")).unwrap_err().contains("--example needs something"));
        assert!(build_args(&args("--disk")).unwrap_err().contains("doesn't know \"--disk\""));
    }

    #[test]
    fn run_options() {
        assert_eq!(run_args("run", &[]).unwrap(), RunArgs::default());
        let r = run_args("run", &args("--target 10.0.0.7 --d64 -p x")).unwrap();
        assert_eq!((r.target.as_deref(), r.build.d64, r.build.package.as_deref(), r.prg), (Some("10.0.0.7"), true, Some("x"), false));
        assert_eq!(run_args("run", &args("--local")).unwrap(), RunArgs::default());
        assert!(run_args("run", &args("--prg")).unwrap().prg);
        assert!(run_args("run", &args("--target")).unwrap_err().contains("--target needs something"));
        assert!(run_args("run", &args("--local --target a")).unwrap_err().contains("choose one"));
        assert!(run_args("run", &args("--prg --d64")).unwrap_err().contains("choose one"));
        assert!(run_args("debug", &args("--fast")).unwrap_err().contains("cargo c64 debug doesn't know"));
        assert!(run_args("run", &args("--fast")).unwrap_err().contains("cargo c64 run doesn't know \"--fast\""));
    }

    #[test]
    fn test_options() {
        let d = test_args(&[]).unwrap();
        assert_eq!(d, TestArgs { name: None, new: None, target: None, seconds: 60, package: None });
        let t = test_args(&args("rules --target c64 --seconds 300 -p x")).unwrap();
        assert_eq!((t.name.as_deref(), t.target.as_deref(), t.seconds, t.package.as_deref()), (Some("rules"), Some("c64"), 300, Some("x")));
        assert_eq!(test_args(&args("--new rules")).unwrap().new.as_deref(), Some("rules"));
        assert!(test_args(&args("--seconds 0")).unwrap_err().contains("1 to 3600"));
        assert!(test_args(&args("a b")).unwrap_err().contains("doesn't know \"b\""));
    }

    #[test]
    fn mistakes_have_an_answer() {
        assert!(main(&args("bild")).unwrap_err().contains("no command \"bild\""));
        assert!(main(&args("new")).unwrap_err().contains("needs a name"));
        assert!(main(&args("new a b")).unwrap_err().contains("doesn't know \"b\""));
        assert!(main(&args("pack")).unwrap_err().contains("needs the name of a file"));
        assert!(main(&args("pack a --fast")).unwrap_err().contains("doesn't know \"--fast\""));
        assert!(main(&args("pack /nowhere/x")).unwrap_err().contains("cannot read /nowhere/x"));
        assert!(help().contains("game     catch the apples"));
    }
}
