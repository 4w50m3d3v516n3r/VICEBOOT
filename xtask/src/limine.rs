//! Pinned Limine binary release (ADR 0001).
//!
//! Downloaded once into the cache and checked against a pinned SHA-256. The
//! hash was taken after verifying the release's GPG signature (key
//! 05D29860D0A0668AAEFB9D691F3C021BECA23821, Mintsuki) on 2026-11-30, see
//! docs/resources.md. A hash mismatch is a hard error.

use std::path::PathBuf;
use std::process::Command;

use crate::util::{R, cache, mkdirs, output, run};

pub const VERSION: &str = "12.11.3";
const SHA256: &str = "db529e27919dfac716e59992fedc7930271debc86eb584461ebea59c6ad07b7b";

/// Returns the directory that holds BOOTX64.EFI, limine-bios.sys, ... and the built `limine` tool.
pub fn ensure() -> R<PathBuf> {
    let base = cache().join(format!("limine-{VERSION}"));
    let dir = base.join("limine-binary");
    let stamp = base.join(".verified");
    if stamp.exists() && dir.join("limine").exists() {
        return Ok(dir);
    }
    eprintln!("xtask: fetching Limine {VERSION} binaries");
    let _ = std::fs::remove_dir_all(&base);
    mkdirs(&base)?;
    let tarball = base.join("limine-binary.tar.xz");
    let url = format!("https://github.com/Limine-Bootloader/Limine/releases/download/v{VERSION}/limine-binary.tar.xz");
    run(Command::new("curl").args(["-sSfL", "-o"]).arg(&tarball).arg(&url))?;

    let sum = output(Command::new("sha256sum").arg(&tarball))?;
    let got = sum.split_whitespace().next().unwrap_or("");
    if got != SHA256 {
        return Err(format!("Limine tarball SHA-256 mismatch: expected {SHA256}, got {got}. Not using it."));
    }
    run(Command::new("tar").arg("-xJf").arg(&tarball).arg("-C").arg(&base))?;
    // Host tool `limine` (bios-install), built from the bundled limine.c.
    run(Command::new("make").arg("-C").arg(&dir))?;
    if !dir.join("limine").exists() {
        return Err(format!("building the limine host tool in {} produced no binary", dir.display()));
    }
    std::fs::write(&stamp, SHA256).map_err(|e| e.to_string())?;
    Ok(dir)
}
