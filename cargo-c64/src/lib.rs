//! `cargo c64`: make, build and start Commodore 64 programs in Rust.
//!
//! The commands are in [`cli`]; the rest can be used by other tools, as this repository's
//! `xtask` does: [`toolchain`] installs the compiler, [`project`] builds programs,
//! [`report`] shows where they are in memory, [`d64`] makes disks, [`run`]
//! starts programs, [`monitor`] talks to VICE, [`debug`] looks into running programs,
//! [`testing`] runs tests.

use std::path::Path;
use std::process::Command;

pub mod check;
pub mod cli;
pub mod d64;
pub mod debug;
pub mod dis;
pub mod elf;
pub mod monitor;
pub mod names;
pub mod new;
pub mod project;
pub mod report;
pub mod run;
pub mod shrink;
pub mod stack;
pub mod testing;
pub mod toolchain;
pub mod zx0;

/// Errors are sentences for the person at the keyboard: what is wrong, and what to do.
pub type R<T> = Result<T, String>;

pub(crate) fn mkdirs(p: &Path) -> R<()> {
    std::fs::create_dir_all(p).map_err(|e| format!("cannot make the folder {}: {e}", p.display()))
}

pub(crate) fn write(p: &Path, data: impl AsRef<[u8]>) -> R<()> {
    std::fs::write(p, data).map_err(|e| format!("cannot write {}: {e}", p.display()))
}

/// Runs a program and gives what it printed; an error has its messages.
pub(crate) fn output(c: &mut Command) -> R<String> {
    let name = c.get_program().to_string_lossy().into_owned();
    let o = c.output().map_err(|e| format!("cannot start {name}: {e}"))?;
    if !o.status.success() {
        return Err(format!("{name} failed ({}):\n{}{}", o.status, String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

pub(crate) fn run(c: &mut Command) -> R<()> {
    output(c).map(|_| ())
}
