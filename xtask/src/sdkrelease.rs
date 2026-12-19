//! The SDK in a release (ADR 0078): `c64-sdk-<version>-linux-setup` and `c64-sdk-<version>-windows-setup.exe`, the
//! installer `c64-sdk-setup` with the SDK appended. Cases:
//!
//! - `release-sdk-linux`: the Linux installer into an empty home folder, a new game and the acceptance game built
//!   with the installed SDK, `uninstall` leaves nothing.
//! - `release-sdk-windows`: the Windows installer on this PC (through WSL), with other names for `PATH` and the entry
//!   of installed apps (`--test-names`), so that nothing of the user's changes; the same checks.
//!
//! The folder keeps the repository's names (`c64-rs`, `cargo-c64`, `docs/sdk`, `acceptance`), so the README's
//! links work and the acceptance projects build as they are. `doc` has the HTML documentation.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{R, mkdirs, output, root, run};
use crate::{CaseResult, Results, selected};

/// The last 8 bytes of an installer with an SDK (`c64-sdk-setup/src/main.rs`).
const MARK: &[u8; 8] = b"C64SDK\x00\x01";

#[derive(Clone, Copy, PartialEq)]
pub enum Os {
    Linux,
    Windows,
}

impl Os {
    fn exe(self) -> &'static str {
        if self == Os::Windows { ".exe" } else { "" }
    }
    fn name(self) -> &'static str {
        if self == Os::Windows { "windows" } else { "linux" }
    }
}

/// Builds the installer for `os` into `dir` and returns its path.
pub fn build_installer(os: Os, dir: &Path, version: &str, common: &[(String, Vec<u8>)]) -> R<PathBuf> {
    let bin = match os {
        Os::Linux => build_linux()?,
        Os::Windows => build_windows()?,
    };
    let tool = std::fs::read(bin.join(format!("cargo-c64{}", os.exe()))).map_err(|e| format!("cargo-c64: {e}"))?;
    let setup = std::fs::read(bin.join(format!("c64-sdk-setup{}", os.exe()))).map_err(|e| format!("c64-sdk-setup: {e}"))?;
    let mut w = ustar::Writer::new();
    let tool_name = format!("bin/cargo-c64{}", os.exe());
    for (path, data) in common.iter().map(|(p, d)| (p.as_str(), d.as_slice())).chain([(tool_name.as_str(), tool.as_slice())]) {
        crate::release::assert_no_roms(path, data)?;
        w.file(path, data).map_err(|e| format!("SDK archive, {path}: {e:?}"))?;
    }
    let archive = w.finish();
    let mut v = setup;
    v.extend_from_slice(&archive);
    v.extend_from_slice(&fnv(&archive).to_le_bytes());
    v.extend_from_slice(&(archive.len() as u64).to_le_bytes());
    v.extend_from_slice(MARK);
    mkdirs(dir)?;
    let out = dir.join(format!("c64-sdk-{version}-{}-setup{}", os.name(), os.exe()));
    std::fs::write(&out, &v).map_err(|e| format!("{}: {e}", out.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// FNV-1a, 64 bits, as the installer checks it.
fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// What both installers carry besides `bin/cargo-c64`: the files git knows (no build output, nothing left lying
/// around), the HTML documentation, licences.
pub fn common_files(version: &str) -> R<Vec<(String, Vec<u8>)>> {
    let listed = output(Command::new("git").current_dir(root()).args(["ls-files", "-z", "--", "c64-rs", "cargo-c64", "docs/sdk", "acceptance"]))?;
    let mut files = Vec::new();
    for path in listed.split('\0').filter(|p| !p.is_empty()) {
        let take = match path.split('/').collect::<Vec<_>>().as_slice() {
            ["c64-rs", "tests", ..] => false,
            ["cargo-c64", rest @ ..] => matches!(rest.first(), Some(&"Cargo.toml" | &"src" | &"templates")) || rest[0].starts_with("LICENSE"),
            ["acceptance", _, rest @ ..] => matches!(rest.first(), Some(&"Cargo.toml" | &"Cargo.lock" | &"src" | &"articles.png")),
            _ => true,
        };
        // A file git knows but that was deleted and not yet committed.
        let Ok(mut data) = std::fs::read(root().join(path)) else { continue };
        if !take {
            continue;
        }
        if path == "c64-rs/Cargo.toml" {
            // Without the test programs, which stay in the repository.
            let text = String::from_utf8(data).map_err(|e| e.to_string())?;
            let without = text.replace(", \"tests\"]", "]");
            if without == text {
                return Err("c64-rs/Cargo.toml: the member \"tests\" isn't where it was; adapt sdkrelease.rs".into());
            }
            data = without.into_bytes();
        }
        files.push((path.to_string(), data));
    }
    // The documentation site (ADR 0080): English and German, the guide, the API, the effects, the pages to try
    // things out. A site with a problem (a link that leads nowhere, a missing picture) isn't shipped.
    let doc = crate::util::cache().join("c64rs-site-release");
    let _ = std::fs::remove_dir_all(&doc);
    let site = crate::c64examples::build_site(&doc)?;
    if !site.problems.is_empty() {
        return Err(format!("the documentation site has {} problems, the first: {}", site.problems.len(), site.problems[0]));
    }
    for entry in walk(&doc)? {
        let rel = entry.strip_prefix(&doc).unwrap().to_string_lossy().replace('\\', "/");
        files.push((format!("doc/{rel}"), std::fs::read(&entry).map_err(|e| format!("{}: {e}", entry.display()))?));
    }
    files.push(("VERSION.txt".into(), format!("{version}\n").into_bytes()));
    files.push(("README.txt".into(), readme(version).into_bytes()));
    files.push(("THIRD-PARTY-NOTICES.txt".into(), notices()?.into_bytes()));
    Ok(files)
}

fn walk(dir: &Path) -> R<Vec<PathBuf>> {
    let mut v = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.is_dir() { todo.push(p) } else { v.push(p) }
        }
    }
    v.sort();
    Ok(v)
}

fn readme(version: &str) -> String {
    format!(
        "The C64 SDK for Rust {version}
================================

Programs for the Commodore 64, written in Rust: `cargo c64 new my-game --template game`, then
`cargo c64 run` in its folder.

- c64-rs/README.md: the introduction, your first program in five minutes.
- doc/index.html: the documentation, in English and German: a guide from the first program on,
  every function and constant with a sample, how the demo effects work, the examples moving,
  and pages to try things out (sprite editor, raster time, the SID's envelope ...).
- cargo-c64/templates: the four programs `cargo c64 new` starts from.
- acceptance: a demo, a game and a shop with two drives, each built with one `cargo c64 build`.

`cargo c64` needs Rust (https://rustup.rs). The compiler for the C64 (about 700 MB) comes with the
first `cargo c64 build`, or was fetched by the installer.

`uninstall` in this folder takes the SDK away again; your own programs stay where they are.

Licence: MIT OR Apache-2.0 (c64-rs/LICENSE-MIT, c64-rs/LICENSE-APACHE); THIRD-PARTY-NOTICES.txt for
what comes from others.
"
    )
}

/// The licences of what the SDK carries from others: ZX0 in cargo-c64, c64lib's libraries, the crates cargo-c64 is
/// linked with.
fn notices() -> R<String> {
    let r = root();
    let mut parts: Vec<(String, PathBuf)> = vec![
        ("ZX0 (cargo-c64's packer, cargo c64 pack): BSD-3-Clause".into(), r.join("cargo-c64/LICENSE-ZX0")),
        ("c64lib common, text, copper64, chipset (c64lib-common, c64lib-text, c64lib-copper64): MIT".into(), r.join("c64-rs/LICENSE-C64LIB")),
    ];
    for (name, version, license, dir) in crate::release::rust_crates(&r, &["-p", "cargo-c64"])? {
        let file = ["LICENSE-MIT", "LICENSE-MIT.txt", "LICENSE.md", "LICENSE", "LICENSE.txt", "COPYING"]
            .iter()
            .map(|f| dir.join(f))
            .find(|p| p.is_file())
            .ok_or_else(|| format!("crate {name} {version}: no licence file in {}", dir.display()))?;
        parts.push((format!("Rust crate {name} {version} (in cargo-c64): {license}"), file));
    }
    let mut s = String::from(
        "C64 SDK for Rust: third-party notices\n=====================================\n\n\
         The SDK (c64-rs, cargo-c64, c64-sdk-setup) is licensed MIT OR Apache-2.0 (c64-rs/LICENSE-MIT,\n\
         c64-rs/LICENSE-APACHE). cargo-c64 is built with Rust's standard library (MIT OR Apache-2.0).\n\
         It contains the following software of others. Each licence text follows.\n\n",
    );
    for (title, _) in &parts {
        s += &format!("- {title}\n");
    }
    for (title, file) in &parts {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        s += &format!("\n\n{}\n{}\n\n{}", title, "=".repeat(title.chars().count()), text);
    }
    Ok(s)
}

/// `cargo-c64` and `c64-sdk-setup` for Linux: the folder they are in.
fn build_linux() -> R<PathBuf> {
    run(Command::new("cargo").current_dir(root()).args(["build", "--release", "-q", "-p", "cargo-c64", "-p", "c64-sdk-setup"]))?;
    Ok(root().join("target/release"))
}

/// The same for Windows, with the Windows Rust of this PC (through WSL), linked statically: the installer must start
/// on a PC without Microsoft's C++ runtime.
fn build_windows() -> R<PathBuf> {
    let target = root().join("target/windows");
    let win = |p: &Path| -> R<String> { Ok(output(Command::new("wslpath").arg("-w").arg(p))?.trim().to_string()) };
    let wslenv = match std::env::var("WSLENV") {
        Ok(v) if !v.is_empty() => format!("{v}:RUSTFLAGS"),
        _ => "RUSTFLAGS".into(),
    };
    run(Command::new("cargo.exe")
        .current_dir(root())
        .env("RUSTFLAGS", "-C target-feature=+crt-static")
        .env("WSLENV", wslenv)
        .args(["build", "--release", "-q", "-p", "cargo-c64", "-p", "c64-sdk-setup", "--manifest-path"])
        .arg(win(&root().join("Cargo.toml"))?)
        .arg("--target-dir")
        .arg(win(&target)?))
    .map_err(|e| format!("the Windows build needs Rust for Windows on this PC (cargo.exe through WSL): {e}"))?;
    Ok(target.join("release"))
}

pub fn suite(results: &mut Results) {
    for (name, os) in [("release-sdk-linux", Os::Linux), ("release-sdk-windows", Os::Windows)] {
        if selected(name) {
            let r = crate::timing::time(crate::timing::Phase::Host, name, || case(os));
            let (ok, detail) = match r {
                Ok(d) => (true, d),
                Err(d) => (false, d),
            };
            results.push(CaseResult { suite: "c64", name: name.into(), ok, detail });
        }
    }
}

/// Installs, makes and builds a game, builds the acceptance game, uninstalls.
fn case(os: Os) -> R<String> {
    // On the Windows drive for Windows: its programs can't start from WSL's own disk.
    let dir = match os {
        Os::Linux => crate::util::cache().join("sdk-release-test"),
        Os::Windows => root().join("target/sdk-release-test"),
    };
    let _ = std::fs::remove_dir_all(&dir);
    mkdirs(&dir)?;
    let common = common_files("test")?;
    let setup = build_installer(os, &dir, "test", &common)?;
    let size = std::fs::metadata(&setup).map(|m| m.len()).unwrap_or(0) as f64 / 1048576.0;
    let r = match os {
        Os::Linux => linux(&dir, &setup),
        Os::Windows => windows(&dir, &setup),
    };
    if r.is_ok() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    Ok(format!("installer {size:.1} MiB, {} files; {}", common.len() + 1, r?))
}

/// Runs `cmd`, which must succeed; its output, both streams.
fn says(cmd: &mut Command) -> R<String> {
    let d = format!("{cmd:?}");
    let o = cmd.output().map_err(|e| format!("{d}: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if o.status.success() { Ok(text) } else { Err(format!("{d} failed ({}):\n{}", o.status, tail(&text))) }
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}

fn linux(dir: &Path, setup: &Path) -> R<String> {
    let real = PathBuf::from(std::env::var("HOME").map_err(|_| "HOME isn't set")?);
    let home = dir.join("home");
    let installed = home.join(".local/share/c64-sdk");
    mkdirs(&home)?;
    // A home of its own; rustup's Rust and the compiler for the C64 from the real one.
    let path = format!("{}:{}", home.join(".local/bin").display(), std::env::var("PATH").unwrap_or_default());
    let env = |c: &mut Command| {
        c.env("HOME", &home)
            .env("CARGO_HOME", std::env::var_os("CARGO_HOME").unwrap_or_else(|| real.join(".cargo").into()))
            .env("RUSTUP_HOME", std::env::var_os("RUSTUP_HOME").unwrap_or_else(|| real.join(".rustup").into()))
            .env("VICEBOOT_CACHE", crate::util::cache())
            .env("PATH", &path)
            .env_remove("C64_SDK");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("CARGO_") && k != "CARGO_HOME" {
                c.env_remove(k);
            }
        }
    };
    let mut c = Command::new(setup);
    env(c.arg("--yes"));
    let said = says(&mut c)?;
    keep("linux", &said);
    if !said.contains("A test program was built") {
        return Err(format!("the installer didn't build its test program:\n{}", tail(&said)));
    }
    let link = home.join(".local/bin/cargo-c64");
    if std::fs::read_link(&link).ok() != Some(installed.join("bin/cargo-c64")) {
        return Err(format!("{} doesn't point to the installed cargo-c64", link.display()));
    }
    let built = build_projects(dir, &installed, &|args, at| {
        let mut c = Command::new("cargo");
        env(c.args(args).current_dir(at));
        says(&mut c)
    })?;
    let mut c = Command::new(installed.join("uninstall"));
    env(c.args(["--uninstall", "--yes"]));
    says(&mut c)?;
    if installed.exists() || link.symlink_metadata().is_ok() {
        return Err("uninstall left the folder or the link".into());
    }
    Ok(format!("{built}; uninstall left nothing"))
}

/// `cargo c64 new` + `build` of a game, and the acceptance game as it is installed; both with the installed SDK.
fn build_projects(dir: &Path, installed: &Path, cargo: &dyn Fn(&[&str], &Path) -> R<String>) -> R<String> {
    // The documentation came along: its front page, both languages, the API and a page with a tool.
    for page in ["doc/index.html", "doc/en/index.html", "doc/de/index.html", "doc/en/api/index.html", "doc/en/tools/sprite-editor.html", "doc/assets/tools.js", "doc/assets/c64data.js"] {
        if !installed.join(page).is_file() {
            return Err(format!("the installed SDK has no {page}"));
        }
    }
    let work = dir.join("work");
    mkdirs(&work)?;
    cargo(&["c64", "new", "my-game", "--template", "game"], &work)?;
    let manifest = std::fs::read_to_string(work.join("my-game/Cargo.toml")).map_err(|e| e.to_string())?;
    let want = crate_path(installed)?;
    if !manifest.contains(&want) {
        return Err(format!("my-game/Cargo.toml doesn't use the installed SDK ({want}):\n{manifest}"));
    }
    cargo(&["c64", "build"], &work.join("my-game"))?;
    let prg = std::fs::metadata(work.join("my-game/target/c64/my-game.prg")).map_err(|e| format!("my-game.prg: {e}"))?.len();
    let game = installed.join("acceptance/game");
    cargo(&["c64", "build"], &game)?;
    let name = walk(&game.join("target/c64"))?.into_iter().find(|p| p.extension().is_some_and(|x| x == "prg")).ok_or("the acceptance game made no .prg")?;
    let size = std::fs::metadata(&name).map(|m| m.len()).unwrap_or(0);
    Ok(format!("my-game.prg {prg} bytes and acceptance {} {size} bytes from the installed SDK", name.file_name().unwrap().to_string_lossy()))
}

/// How the installed `c64-rs/c64` appears in a new project's Cargo.toml (`cargo-c64/src/new.rs`, `toml_path`): `/`
/// on both systems.
fn crate_path(installed: &Path) -> R<String> {
    let p = if installed.starts_with("/mnt/") {
        output(Command::new("wslpath").arg("-m").arg(installed))?.trim().to_string()
    } else {
        installed.display().to_string()
    };
    Ok(format!("{p}/c64-rs/c64"))
}

fn windows(dir: &Path, setup: &Path) -> R<String> {
    let installed = dir.join("install");
    let win = |p: &Path| -> R<String> { Ok(output(Command::new("wslpath").arg("-w").arg(p))?.trim().to_string()) };
    let said = says(Command::new(setup).current_dir(dir).args(["--yes", "--test-names", "--dir"]).arg(win(&installed)?))?;
    keep("windows", &said);
    if !said.contains("A test program was built") {
        return Err(format!("the installer didn't build its test program:\n{}", tail(&said)));
    }
    let bin = win(&installed.join("bin"))?;
    let registry = || -> R<String> {
        says(Command::new("powershell.exe").args([
            "-NoProfile",
            "-Command",
            "$e = (Get-Item 'HKCU:\\Environment').GetValue('C64SDK_TEST_PATH', '', 'DoNotExpandEnvironmentNames'); \
             $k = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\c64-sdk-test'; \
             $u = if (Test-Path $k) { (Get-ItemProperty $k).UninstallString } else { '' }; \
             Write-Output \"path=$e\"; Write-Output \"uninstall=$u\"",
        ]))
    };
    let r = registry()?;
    if !r.contains(&format!("path={bin}")) || !r.contains("uninstall.exe\" --uninstall") {
        return Err(format!("PATH or the entry of installed apps is missing:\n{r}"));
    }
    let tool = installed.join("bin/cargo-c64.exe");
    let built = build_projects(dir, &installed, &|args, at| says(Command::new(&tool).args(args).current_dir(at)))?;
    says(Command::new(installed.join("uninstall.exe")).current_dir(dir).args(["--uninstall", "--yes", "--test-names"]))?;
    // The rest goes a moment after `uninstall.exe` has ended.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while installed.exists() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let r = registry()?;
    let gone = r.lines().map(str::trim).filter(|l| *l == "path=" || *l == "uninstall=").count() == 2;
    if installed.exists() || !gone {
        return Err(format!("uninstall left something: folder there: {}; registry:\n{r}", installed.exists()));
    }
    Ok(format!("{built}; PATH and installed apps set and removed again; uninstall left nothing"))
}

/// What the installer said, for people to read: `out/test/release-sdk-<os>-installer.txt`.
fn keep(os: &str, said: &str) {
    let dir = crate::util::out().join("test");
    let _ = mkdirs(&dir);
    let _ = std::fs::write(dir.join(format!("release-sdk-{os}-installer.txt")), said);
}
