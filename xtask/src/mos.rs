//! The 6502 toolchain for `c64-rs/` (Step 2, ADR 0036): the prebuilt
//! rust-mos 1.87.0-dev (Rust with the `mos-unknown-none` target) and the
//! llvm-mos SDK (clang, lld, the C64 link script `mos-c64-clang`), installed
//! into `~/.cache/viceboot/mos/`. Nothing system-wide, no rustup link.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use crate::util::{R, cache, mkdirs, run};

/// rust-mos's prebuilt release for Ubuntu 24.04 (2025-03-11). The release
/// publishes no checksums: these are the SHA-256 of the files downloaded
/// on 2026-12-11 (sizes as GitHub lists them).
const RUST_MOS_URL: &str = "https://github.com/mrk-its/rust-mos/releases/download/rust-mos-ubuntu-24.04";
const RUST: (&str, &str) = ("rust-1.87.0-dev-x86_64-unknown-linux-gnu", "72ccb3c85e9fc1d659945458fccdee608202b2181bff5a3748775ae2b6a16d36");
const RUST_SRC: (&str, &str) = ("rust-src-1.87.0-dev", "2133c55179a3124ae0db7eb52338edd6c8b3fd9a1a6647c17bef357d3d59baf6");
/// llvm-mos-sdk v23.4.0 (2026-10-26); SHA-256 as published with the release.
const SDK_URL: &str = "https://github.com/llvm-mos/llvm-mos-sdk/releases/download/v23.4.0/llvm-mos-linux.tar.xz";
const SDK_SHA256: &str = "0b1dbc8a2b15db88a1a400a687ea24cf1a38548c5ba9fdd61a473e4580ba00c1";

pub struct Toolchain {
    /// rust-mos install prefix (`bin/cargo`, `bin/rustc`, `lib/rustlib/src`).
    pub rust: PathBuf,
    /// llvm-mos SDK (`bin/mos-c64-clang`, `bin/ld.lld`, ...).
    pub sdk: PathBuf,
}

impl Toolchain {
    /// `PATH` with the toolchain first.
    pub fn path(&self) -> OsString {
        let mut p = OsString::from(self.rust.join("bin"));
        p.push(":");
        p.push(self.sdk.join("bin"));
        p.push(":");
        p.push(std::env::var_os("PATH").unwrap_or_default());
        p
    }

    /// `cargo` of rust-mos, with an environment free of the outer cargo's
    /// variables (`cargo xtask` runs under rustup's nightly).
    pub fn cargo(&self) -> Command {
        let mut c = Command::new(self.rust.join("bin/cargo"));
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy();
            if (k.starts_with("CARGO") && k != "CARGO_HOME") || k.starts_with("RUSTUP") || k.starts_with("RUST") {
                c.env_remove(k.as_ref());
            }
        }
        c.env("PATH", self.path());
        c
    }
}

/// Downloads (once, checksums checked) and installs the toolchain.
pub fn ensure() -> R<Toolchain> {
    crate::util::require_linux()?;
    let base = cache().join("mos");
    let tc = Toolchain { rust: base.join("rust"), sdk: base.join("llvm-mos") };
    let stamp = base.join(".installed");
    let want = format!("{}\n{}\n{}\n", RUST.1, RUST_SRC.1, SDK_SHA256);
    if std::fs::read_to_string(&stamp).ok().as_deref() == Some(want.as_str()) && tc.rust.join("bin/cargo").exists() && tc.sdk.join("bin/mos-c64-clang").exists() {
        return Ok(tc);
    }
    eprintln!("xtask: installing the 6502 toolchain (rust-mos 1.87.0-dev, llvm-mos-sdk v23.4.0) into {}", base.display());
    let rust = crate::vice::fetch_pinned("mos/dl", &format!("{RUST_MOS_URL}/{}.tar.gz", RUST.0), RUST.1)?;
    let rust_src = crate::vice::fetch_pinned("mos/dl", &format!("{RUST_MOS_URL}/{}.tar.gz", RUST_SRC.0), RUST_SRC.1)?;
    let sdk = crate::vice::fetch_pinned("mos/dl", SDK_URL, SDK_SHA256)?;
    let _ = std::fs::remove_file(&stamp);
    let tmp = base.join("unpack");
    for d in [&tmp, &tc.rust, &tc.sdk] {
        let _ = std::fs::remove_dir_all(d);
    }
    mkdirs(&tmp)?;
    for (archive, dir) in [(&rust, RUST.0), (&rust_src, RUST_SRC.0)] {
        run(Command::new("tar").arg("-xzf").arg(archive).arg("-C").arg(&tmp))?;
        run(Command::new(tmp.join(dir).join("install.sh")).arg(format!("--prefix={}", tc.rust.display())).arg("--disable-ldconfig"))?;
    }
    let _ = std::fs::remove_dir_all(&tmp);
    run(Command::new("tar").arg("-xJf").arg(&sdk).arg("-C").arg(&base))?;
    if !tc.sdk.join("bin/mos-c64-clang").exists() {
        return Err(format!("llvm-mos SDK unpacked without bin/mos-c64-clang in {}", tc.sdk.display()));
    }
    std::fs::write(&stamp, want).map_err(|e| e.to_string())?;
    Ok(tc)
}
