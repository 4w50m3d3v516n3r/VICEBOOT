//! The commands.

use std::path::Path;

use crate::new::TEMPLATES;
use crate::project::{Program, Project, What};
use crate::report::thousands;
use crate::{R, new, toolchain};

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

Begin with:  cargo c64 new my-program
             cd my-program
             cargo c64 build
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
        "help" | "--help" | "-h" => {
            print!("{}", help());
            Ok(())
        }
        _ => Err(format!("there is no command \"{command}\". There are: new, build, help")),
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
    println!("Made the folder {name}. Your program is in {name}/src/main.rs\n\nNow:  cd {name}\n      cargo c64 build");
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
    fn mistakes_have_an_answer() {
        assert!(main(&args("bild")).unwrap_err().contains("no command \"bild\""));
        assert!(main(&args("new")).unwrap_err().contains("needs a name"));
        assert!(main(&args("new a b")).unwrap_err().contains("doesn't know \"b\""));
        assert!(help().contains("game     catch the apples"));
    }
}
