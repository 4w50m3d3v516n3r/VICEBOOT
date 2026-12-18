//! The compiler for the C64's processor: the prebuilt rust-mos-sync (Rust 1.100 with the
//! target `mos-unknown-none`, ADR 0076) and the llvm-mos SDK (clang, lld, the C64 link script),
//! for Linux and for Windows. Both go into one folder and change nothing else on the PC
//! (no rustup link, no `PATH`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{R, mkdirs, run};

/// rust-mos-sync's release: Rust, cargo and the sources of `core` and `alloc` in one archive.
/// SHA-256 as published with the release (and checked against the downloaded files).
const RELEASE: &str = "v1.100.1-mos.4";
const RUST_URL: &str = "https://github.com/4w50m3d3v516n3r/rust-mos-sync/releases/download";
#[cfg(not(windows))]
const RUST: (&str, &str) = ("rust-mos-stable-x86_64-unknown-linux-gnu.tar.xz", "cc7f4189ae3bc31bb057fc32c1349a30756710b3655cb4affa52ad2e1a7d0d8b");
#[cfg(windows)]
const RUST: (&str, &str) = ("rust-mos-stable-x86_64-pc-windows-msvc.tar.xz", "341b1544b09b284a066f40ac0bc5b4064cef6394253830ec9690933873c97969");
/// llvm-mos-sdk v23.2.0 (2026-09-06), the one rust-mos-sync's release was tested with; SHA-256 as
/// published with the release.
const SDK_URL: &str = "https://github.com/llvm-mos/llvm-mos-sdk/releases/download/v23.2.0";
#[cfg(not(windows))]
const SDK: (&str, &str) = ("llvm-mos-linux.tar.xz", "4d6c9f1833666261a3178906cef11d9544b0f3a8c238f9c288073a8055ae9e61");
#[cfg(windows)]
const SDK: (&str, &str) = ("llvm-mos-windows.7z", "95d12222a8c6922ff5a61b594db1541ddae3ac964bc76ac040702ecd05024355");

/// The SDK's C64 driver: link script, BASIC SYS header, crt0, libc. On Windows a `.bat` file, which
/// `Command` doesn't find without its extension.
pub const LINKER: &str = if cfg!(windows) { "mos-c64-clang.bat" } else { "mos-c64-clang" };

pub struct Toolchain {
    /// rust-mos-sync (`bin/cargo`, `bin/rustc`, `lib/rustlib/src`).
    pub rust: PathBuf,
    /// llvm-mos SDK (`bin/mos-c64-clang`, `bin/ld.lld`, ...).
    pub sdk: PathBuf,
}

impl Toolchain {
    /// `PATH` with the toolchain first.
    pub fn path(&self) -> OsString {
        let outer = std::env::var_os("PATH").unwrap_or_default();
        let dirs = [self.rust.join("bin"), self.sdk.join("bin")].into_iter().chain(std::env::split_paths(&outer));
        std::env::join_paths(dirs).unwrap_or(outer)
    }

    /// The SDK's C64 driver, with its full path.
    pub fn linker(&self) -> PathBuf {
        self.sdk.join("bin").join(LINKER)
    }

    /// `cargo` of rust-mos-sync, with an environment free of the outer cargo's
    /// variables (`cargo c64` and `cargo xtask` run under the PC's own cargo).
    pub fn cargo(&self) -> Command {
        let mut c = Command::new(self.rust.join("bin").join(exe("cargo")));
        for (k, _) in std::env::vars_os() {
            let k = k.to_string_lossy();
            if (k.starts_with("CARGO") && k != "CARGO_HOME" && k != "CARGO_TARGET_DIR") || k.starts_with("RUSTUP") || k.starts_with("RUST") {
                c.env_remove(k.as_ref());
            }
        }
        c.env("PATH", self.path());
        // This rustc and no other, also when rustup is installed.
        c.env("RUSTC", self.rust.join("bin").join(exe("rustc")));
        // The full path: on Windows cargo, like `Command`, finds only `.exe` files.
        c.env("CARGO_TARGET_MOS_UNKNOWN_NONE_LINKER", self.linker());
        // A stable compiler: `-Z` and `build-std` (c64-rs/.cargo/config.toml) need this.
        c.env("RUSTC_BOOTSTRAP", "1");
        c
    }
}

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Where everything this tool downloads goes: `$VICEBOOT_CACHE`, or `~/.cache/viceboot`
/// (shared with the rest of the repository), on Windows `%LOCALAPPDATA%\viceboot`.
pub fn cache() -> R<PathBuf> {
    if let Some(p) = std::env::var_os("VICEBOOT_CACHE") {
        return Ok(p.into());
    }
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").ok_or("the environment variable LOCALAPPDATA isn't set")?;
        return Ok(Path::new(&local).join("viceboot"));
    }
    let home = std::env::var_os("HOME").ok_or("the environment variable HOME isn't set")?;
    Ok(Path::new(&home).join(".cache/viceboot"))
}

/// A program of Windows itself (curl and tar are part of it since Windows 10, 2018): Git's `tar`,
/// if it comes first in `PATH`, reads `C:\...` as a computer `C` and can't unpack `.7z`.
fn system(name: &str) -> Command {
    match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => Command::new(Path::new(&root).join("System32").join(exe(name))),
        _ => Command::new(name),
    }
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
        let st = system("curl").args(["-fL", "--retry", "3", "--progress-bar", "-o"]).arg(&part).arg(url).status().map_err(|e| format!("cannot start curl: {e}. Install it: sudo apt install curl"))?;
        if !st.success() {
            return Err(format!("cannot download {url}. Is the PC connected to the internet? Run the command again to go on"));
        }
        std::fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let got = sha256_file(&file)?;
    if got != sha256 {
        let _ = std::fs::remove_file(&file);
        return Err(format!("{name}: SHA-256 mismatch: expected {sha256}, got {got}. The file was deleted and not used. Run the command again"));
    }
    Ok(file)
}

/// Downloads (once, checksums checked) and installs the toolchain.
pub fn ensure() -> R<Toolchain> {
    if !cfg!(all(any(target_os = "linux", windows), target_arch = "x86_64")) {
        return Err("the compiler for the C64 exists for Linux and Windows on 64-bit PCs only".into());
    }
    // A folder for each release: another one, older or newer, stays as it is.
    let base = cache()?.join("mos").join(RELEASE);
    let tc = Toolchain { rust: base.join("rust"), sdk: base.join("llvm-mos") };
    let stamp = base.join(".installed");
    let want = format!("{}\n{}\n", RUST.1, SDK.1);
    let complete = || tc.rust.join("bin").join(exe("cargo")).exists() && tc.rust.join("lib/rustlib/src/rust/library/core").is_dir() && tc.sdk.join("bin").join(LINKER).exists();
    if std::fs::read_to_string(&stamp).ok().as_deref() == Some(want.as_str()) && complete() {
        return Ok(tc);
    }
    eprintln!("Installing the compiler for the C64 into {} (once, about 700 MB to download)", base.display());
    let dl = base.join("dl");
    let rust = fetch(&dl, &format!("{RUST_URL}/{RELEASE}/{}", RUST.0), RUST.1)?;
    let sdk = fetch(&dl, &format!("{SDK_URL}/{}", SDK.0), SDK.1)?;
    eprintln!("  unpacking");
    let _ = std::fs::remove_file(&stamp);
    for d in [&tc.rust, &tc.sdk] {
        let _ = std::fs::remove_dir_all(d);
    }
    // The toolchain's archive holds `bin` and `lib`; the SDK's holds the folder `llvm-mos`.
    mkdirs(&tc.rust)?;
    run(system("tar").arg("-xf").arg(&rust).arg("-C").arg(&tc.rust))?;
    run(system("tar").arg("-xf").arg(&sdk).arg("-C").arg(&base))?;
    if !complete() {
        return Err(format!("the compiler for the C64 is incomplete after unpacking into {}", base.display()));
    }
    // Only what was downloaded can be unpacked again: 700 MB that aren't needed any more.
    let _ = std::fs::remove_dir_all(&dl);
    std::fs::write(&stamp, want).map_err(|e| e.to_string())?;
    Ok(tc)
}

/// SHA-256 (FIPS 180-4) of a file, without another crate or program (Windows has no `sha256sum`).
fn sha256_file(file: &Path) -> R<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", file.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finish())
}

struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    used: usize,
    len: u64,
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
    0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
    0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
    0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
    0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
    0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn new() -> Sha256 {
        Sha256 {
            state: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            block: [0; 64],
            used: 0,
            len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        while !data.is_empty() {
            let n = (64 - self.used).min(data.len());
            self.block[self.used..self.used + n].copy_from_slice(&data[..n]);
            self.used += n;
            data = &data[n..];
            if self.used == 64 {
                self.compress();
                self.used = 0;
            }
        }
    }

    fn compress(&mut self) {
        let mut w = [0u32; 64];
        for (i, c) in self.block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let t1 = h.wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }

    fn finish(mut self) -> String {
        let bits = self.len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.used != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        self.state.iter().map(|s| format!("{s:08x}")).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Sha256;

    fn sha(data: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(data);
        h.finish()
    }

    /// FIPS 180-4's examples, and lengths around the 56 bytes where the length no longer fits into the block.
    #[test]
    fn sha256() {
        assert_eq!(sha(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        let mut h = Sha256::new();
        for _ in 0..10_000 {
            h.update(&[b'a'; 100]);
        }
        assert_eq!(h.finish(), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }
}
