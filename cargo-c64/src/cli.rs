//! The commands.

use std::path::Path;
use std::time::Duration;

use crate::monitor::Monitor;
use crate::new::TEMPLATES;
use crate::project::{Program, Project, What};
use crate::report::thousands;
use crate::run::Start;
use crate::{R, new, run, toolchain};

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
      --d64                        also a disk with it: target/c64/<name>.d64
      --example <name>             an example of the package instead of its program
      -p <package>                 which package, if there are several

  cargo c64 run                    compile it and start it in VICE on this PC
      --target <address>           start it on a VICEBOOT machine: its IP address or name
      --d64, --prg                 start the disk, or only the program. Without it: the disk,
                                   if Cargo.toml has files for it
      --example, -p                as with build

Begin with:  cargo c64 new my-program
             cd my-program
             cargo c64 run
"
}

/// What the command line of `build` says.
#[derive(Debug, Default, PartialEq)]
pub struct BuildArgs {
    pub d64: bool,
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

/// What the command line of `run` says.
#[derive(Debug, Default, PartialEq)]
pub struct RunArgs {
    pub build: BuildArgs,
    /// The program without a disk, even if there are files for one.
    pub prg: bool,
    /// Another machine; None: VICE on this PC.
    pub target: Option<String>,
}

fn run_args(args: &[String]) -> R<RunArgs> {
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
    r.build = build_args(&others).map_err(|e| e.replace("cargo c64 build doesn't", "cargo c64 run doesn't"))?;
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
        "run" => cmd_run(&run_args(rest)?),
        "help" | "--help" | "-h" => {
            print!("{}", help());
            Ok(())
        }
        _ => Err(format!("there is no command \"{command}\". There are: new, build, run, help")),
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

fn cmd_build(b: &BuildArgs) -> R<()> {
    let tc = toolchain::ensure()?;
    let here = std::env::current_dir().map_err(|e| format!("the current folder: {e}"))?;
    let project = Project::open(&tc, &here, b.package.as_deref())?;
    for p in project.build(&tc, &b.what)? {
        show(&project, &p, b.d64)?;
    }
    Ok(())
}

fn cmd_run(r: &RunArgs) -> R<()> {
    let tc = toolchain::ensure()?;
    let here = std::env::current_dir().map_err(|e| format!("the current folder: {e}"))?;
    let project = Project::open(&tc, &here, r.build.package.as_deref())?;
    let programs = project.build(&tc, &r.build.what)?;
    let [p] = &programs[..] else {
        return Err(format!("{} has several programs; only packages with one can be started", project.name));
    };
    if let Some(problem) = p.report.problem() {
        println!("\n{}", p.report.text(&p.name.replace('-', "_")));
        return Err(problem);
    }
    let disk = if r.build.d64 || (!r.prg && !project.files.is_empty()) { Some(project.disk(p)?.0) } else { None };
    let file = disk.as_ref().unwrap_or(&p.prg);
    let slow = if disk.is_some() { ". It comes from the disk, which takes a while" } else { "" };
    match &r.target {
        None => {
            let vice = run::find_vice()?;
            run::start_here(&vice, file, &project.out().join("vice.log"))?;
            println!("{} runs in VICE{slow}", p.name);
        }
        Some(t) => {
            let mut m = Monitor::connect(t, Duration::from_secs(10))?;
            match &disk {
                None => run::start(&mut m, &Start::Program(&p.data))?,
                Some(d) => run::start(&mut m, &Start::Disk(&std::fs::read(d).map_err(|e| format!("{}: {e}", d.display()))?))?,
            }
            println!("{} runs on {t}{slow}", p.name);
        }
    }
    Ok(())
}

/// The report, and the disk if wanted.
fn show(project: &Project, p: &Program, d64: bool) -> R<()> {
    println!("\n{}: {} bytes\n\nMemory:", p.name, thousands(p.data.len() as u32));
    println!("{}", p.report.text(&p.name.replace('-', "_")));
    if let Some(problem) = p.report.problem() {
        return Err(problem);
    }
    println!("Program: {}", p.prg.display());
    if d64 {
        let (path, free) = project.disk(p)?;
        println!("Disk:    {} ({free} of {} blocks free)", path.display(), crate::d64::BLOCKS);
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
        assert_eq!(b, BuildArgs { d64: true, what: What::Example("hello".into()), package: Some("c64".into()) });
        assert_eq!(build_args(&args("--example=hello")).unwrap().what, What::Example("hello".into()));
        assert!(build_args(&args("--example")).unwrap_err().contains("--example needs something"));
        assert!(build_args(&args("--example --d64")).unwrap_err().contains("--example needs something"));
        assert!(build_args(&args("--disk")).unwrap_err().contains("doesn't know \"--disk\""));
    }

    #[test]
    fn run_options() {
        assert_eq!(run_args(&[]).unwrap(), RunArgs::default());
        let r = run_args(&args("--target 10.0.0.7 --d64 -p x")).unwrap();
        assert_eq!((r.target.as_deref(), r.build.d64, r.build.package.as_deref(), r.prg), (Some("10.0.0.7"), true, Some("x"), false));
        assert_eq!(run_args(&args("--local")).unwrap(), RunArgs::default());
        assert!(run_args(&args("--prg")).unwrap().prg);
        assert!(run_args(&args("--target")).unwrap_err().contains("--target needs something"));
        assert!(run_args(&args("--local --target a")).unwrap_err().contains("choose one"));
        assert!(run_args(&args("--prg --d64")).unwrap_err().contains("choose one"));
        assert!(run_args(&args("--fast")).unwrap_err().contains("cargo c64 run doesn't know \"--fast\""));
    }

    #[test]
    fn mistakes_have_an_answer() {
        assert!(main(&args("bild")).unwrap_err().contains("no command \"bild\""));
        assert!(main(&args("new")).unwrap_err().contains("needs a name"));
        assert!(main(&args("new a b")).unwrap_err().contains("doesn't know \"b\""));
        assert!(help().contains("game     catch the apples"));
    }
}
