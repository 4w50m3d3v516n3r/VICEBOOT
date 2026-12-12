//! The compiler for the C64's processor: the prebuilt rust-mos 1.87.0-dev (Rust with the
//! target `mos-unknown-none`) and the llvm-mos SDK (clang, lld, the C64 link script).
//! Both go into one folder and change nothing else on the PC (no rustup link).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{R, mkdirs, output, run};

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
    /// variables (`cargo c64` and `cargo xtask` run under the PC's own cargo).
    pub fn cargo(&self) -> Command {
        let mut c = Command::new(self.rust.join("bin/cargo"));
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy();
            if (k.starts_with("CARGO") && k != "CARGO_HOME" && k != "CARGO_TARGET_DIR") || k.starts_with("RUSTUP") || k.starts_with("RUST") {
                c.env_remove(k.as_ref());
            }
        }
        c.env("PATH", self.path());
        c
    }
}

/// Where everything this tool downloads goes: `$VICEBOOT_CACHE`, or `~/.cache/viceboot`
/// (shared with the rest of the repository).
pub fn cache() -> R<PathBuf> {
    if let Some(p) = std::env::var_os("VICEBOOT_CACHE") {
        return Ok(p.into());
    }
    let home = std::env::var_os("HOME").ok_or("the environment variable HOME isn't set")?;
    Ok(Path::new(&home).join(".cache/viceboot"))
}

/// Downloads a file once and checks its SHA-256.
fn fetch(dir: &Path, url: &str, sha256: &str) -> R<PathBuf> {
    mkdirs(dir)?;
    let name = url.rsplit('/').next().ok_or("bad url")?;
    let file = dir.join(name);
    if !file.exists() {
        eprintln!("  downloading {name}");
        // Under another name first: an interrupted download must not look complete.
        let part = dir.join(format!("{name}.part"));
        let st = Command::new("curl").args(["-fL", "--progress-bar", "-o"]).arg(&part).arg(url).status().map_err(|e| format!("cannot start curl: {e}. Install it: sudo apt install curl"))?;
        if !st.success() {
            return Err(format!("cannot download {url}. Is the PC connected to the internet? Run the command again to go on"));
        }
        std::fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let sum = output(Command::new("sha256sum").arg(&file))?;
    let got = sum.split_whitespace().next().unwrap_or("");
    if got != sha256 {
        let _ = std::fs::remove_file(&file);
        return Err(format!("{name}: SHA-256 mismatch: expected {sha256}, got {got}. The file was deleted and not used. Run the command again"));
    }
    Ok(file)
}

/// Downloads (once, checksums checked) and installs the toolchain.
pub fn ensure() -> R<Toolchain> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("the compiler for the C64 exists for Linux on 64-bit PCs only. On Windows, run this inside WSL2 \
                    (in PowerShell: wsl --install), where Linux programs run beside Windows"
            .into());
    }
    let base = cache()?.join("mos");
    let tc = Toolchain { rust: base.join("rust"), sdk: base.join("llvm-mos") };
    let stamp = base.join(".installed");
    let want = format!("{}\n{}\n{}\n", RUST.1, RUST_SRC.1, SDK_SHA256);
    if std::fs::read_to_string(&stamp).ok().as_deref() == Some(want.as_str()) && tc.rust.join("bin/cargo").exists() && tc.sdk.join("bin/mos-c64-clang").exists() {
        return Ok(tc);
    }
    eprintln!("Installing the compiler for the C64 into {} (once, about 300 MB to download)", base.display());
    let dl = base.join("dl");
    let rust = fetch(&dl, &format!("{RUST_MOS_URL}/{}.tar.gz", RUST.0), RUST.1)?;
    let rust_src = fetch(&dl, &format!("{RUST_MOS_URL}/{}.tar.gz", RUST_SRC.0), RUST_SRC.1)?;
    let sdk = fetch(&dl, SDK_URL, SDK_SHA256)?;
    eprintln!("  unpacking");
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
