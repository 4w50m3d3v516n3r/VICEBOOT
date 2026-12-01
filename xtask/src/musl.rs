//! musl libc for user programs (Phase 8, ADR 0017), built from the pinned
//! source release with our clang into a sysroot in the cache, and the
//! compiler driver for static user programs against it.
//!
//! The tarball's SHA-256 was taken after verifying its GPG signature (key
//! 8364 8929 0BB6 B70F 99FF DA05 56BC DB59 3020 450F, "musl libc
//! <musl@libc.org>") on 2026-12-01; a mismatch is a hard error.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{R, cache, mkdirs, output, run};

pub const VERSION: &str = "1.2.5";
const SHA256: &str = "a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4";
pub const TARGET: &str = "x86_64-linux-musl";

/// The sysroot (include/, lib/libc.a, lib/crt*.o).
pub fn ensure() -> R<PathBuf> {
    let base = cache().join(format!("musl-{VERSION}"));
    let sysroot = base.join("sysroot");
    let stamp = base.join(".built");
    if stamp.exists() && sysroot.join("lib/libc.a").exists() {
        return Ok(sysroot);
    }
    eprintln!("xtask: building musl {VERSION} (once)");
    let _ = std::fs::remove_dir_all(&base);
    mkdirs(&base)?;
    let tarball = base.join(format!("musl-{VERSION}.tar.gz"));
    run(Command::new("curl").args(["-sSfL", "-o"]).arg(&tarball).arg(format!("https://musl.libc.org/releases/musl-{VERSION}.tar.gz")))?;
    let sum = output(Command::new("sha256sum").arg(&tarball))?;
    let got = sum.split_whitespace().next().unwrap_or("");
    if got != SHA256 {
        return Err(format!("musl tarball SHA-256 mismatch: expected {SHA256}, got {got}. Not using it."));
    }
    run(Command::new("tar").arg("-xzf").arg(&tarball).arg("-C").arg(&base))?;
    let src = base.join(format!("musl-{VERSION}"));
    let jobs = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).to_string();
    run(Command::new("./configure")
        .current_dir(&src)
        .env("CC", format!("clang --target={TARGET}"))
        .env("AR", "llvm-ar")
        .env("RANLIB", "llvm-ranlib")
        .env("CFLAGS", "-O2 -g")
        .arg(format!("--prefix={}", sysroot.display()))
        .arg(format!("--target={TARGET}"))
        .arg("--disable-shared"))?;
    run(Command::new("make").current_dir(&src).arg(format!("-j{jobs}")))?;
    run(Command::new("make").current_dir(&src).arg("install"))?;
    std::fs::write(&stamp, SHA256).map_err(|e| e.to_string())?;
    Ok(sysroot)
}

fn clang_resource_dir() -> R<PathBuf> {
    Ok(PathBuf::from(output(Command::new("clang").arg("-print-resource-dir"))?.trim()))
}

/// Compiles C sources into one static, non-PIE x86-64 Linux executable
/// against musl (crt1/crti + clang's crtbegin/crtend + compiler-rt builtins).
pub fn build_c(sources: &[&Path], out: &Path, extra_cflags: &[&str]) -> R<()> {
    let sysroot = ensure()?;
    let res = clang_resource_dir()?;
    let rt = res.join("lib/linux");
    let lib = sysroot.join("lib");
    if let Some(d) = out.parent() {
        mkdirs(d)?;
    }
    let mut c = Command::new("clang");
    c.arg(format!("--target={TARGET}"))
        .args(["-static", "-fno-pic", "-O2", "-g", "-Wall", "-Werror", "-fuse-ld=lld", "-nostdinc", "-nostdlib"])
        .arg("-isystem")
        .arg(sysroot.join("include"))
        .arg("-isystem")
        .arg(res.join("include"))
        .args(extra_cflags)
        .arg(lib.join("crt1.o"))
        .arg(lib.join("crti.o"))
        .arg(rt.join("clang_rt.crtbegin-x86_64.o"))
        .args(sources)
        .arg(lib.join("libc.a"))
        .arg(rt.join("libclang_rt.builtins-x86_64.a"))
        .arg(rt.join("clang_rt.crtend-x86_64.o"))
        .arg(lib.join("crtn.o"))
        .arg("-o")
        .arg(out);
    run(&mut c)
}
