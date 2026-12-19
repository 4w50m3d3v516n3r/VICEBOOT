//! `c64-sdk-setup`: installs the C64 SDK for Rust for the user who runs it, without administrator rights (ADR 0078).
//!
//! ```text
//! c64-sdk-setup [--dir <folder>] [--yes] [--no-compiler]
//! c64-sdk-setup --uninstall [--dir <folder>] [--yes]
//! ```
//!
//! Windows: `%LOCALAPPDATA%\Programs\c64-sdk`, its `bin` in the user's `PATH`, an entry under "Installed apps".
//! Linux: `~/.local/share/c64-sdk`, and `~/.local/bin/cargo-c64` points to it. Then, if wanted, it fetches the compiler
//! for the C64 and builds a small program, which shows that everything is there.
//!
//! The SDK is appended to this program by `cargo xtask release`: a tar archive, its FNV-1a checksum (8 bytes), its
//! length (8 bytes) and [`MARK`].

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

type R<T> = Result<T, String>;

/// The last 8 bytes of a program that carries an SDK.
const MARK: &[u8; 8] = b"C64SDK\x00\x01";
/// Written into the folder; a folder with it may be replaced and removed.
const OURS: &str = "c64-sdk-setup.txt";
const EXE: &str = std::env::consts::EXE_SUFFIX;

#[derive(Debug, Default, PartialEq)]
struct Opts {
    dir: Option<PathBuf>,
    yes: bool,
    no_compiler: bool,
    uninstall: bool,
    /// Tests: another variable than `PATH` and another entry of installed apps, so a test changes nothing of the
    /// user's.
    test_names: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n\n{}", HELP.trim_end());
            std::process::exit(2);
        }
    };
    let result = if opts.uninstall { uninstall(&opts) } else { install(&opts) };
    if let Err(e) = &result {
        eprintln!("\nStopped: {e}");
    }
    // A double click opens a window that would close at once.
    if !opts.yes {
        print!("\nPress Enter to close this window. ");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    std::process::exit(if result.is_ok() { 0 } else { 1 });
}

const HELP: &str = "\
c64-sdk-setup: installs the C64 SDK for Rust (cargo c64) for you alone.

  c64-sdk-setup                  asks where, and whether to fetch the compiler now
  c64-sdk-setup --yes            no questions: the usual folder, with the compiler
  c64-sdk-setup --dir <folder>   into another folder
  c64-sdk-setup --no-compiler    the compiler comes with your first `cargo c64 build`
  c64-sdk-setup --uninstall      takes the SDK away again (not your programs)
";

fn parse(args: &[String]) -> R<Opts> {
    let mut o = Opts::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dir" => o.dir = Some(it.next().ok_or("--dir needs a folder")?.into()),
            "--yes" | "-y" => o.yes = true,
            "--no-compiler" => o.no_compiler = true,
            "--uninstall" => o.uninstall = true,
            "--test-names" => o.test_names = true,
            "--help" | "-h" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            _ => return Err(format!("\"{a}\" isn't something this installer knows")),
        }
    }
    Ok(o)
}

fn install(o: &Opts) -> R<()> {
    let exe = std::fs::read(std::env::current_exe().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let (program, archive) = split(&exe)?;
    let items = untar(archive)?;
    let version = items.iter().find(|i| i.path == "VERSION.txt").map(|i| String::from_utf8_lossy(&archive[i.data.clone()]).trim().to_string()).unwrap_or_default();
    println!("The C64 SDK for Rust {version}: cargo c64 and the crates of c64-rs.\n");
    let dir = choose_dir(o)?;
    if dir.exists() && !dir.join(OURS).exists() && std::fs::read_dir(&dir).map_err(|e| e.to_string())?.next().is_some() {
        return Err(format!("{} has other files in it. Choose an empty or new folder: --dir <folder>", dir.display()));
    }
    // A new version over an old one: only what the installer put there goes.
    if dir.join(OURS).exists() {
        println!("Replacing the SDK in {}", dir.display());
        remove_ours(&dir)?;
    }
    println!("Installing into {}", dir.display());
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for i in &items {
        let to = dir.join(&i.path);
        if i.dir {
            std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
            continue;
        }
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        std::fs::write(&to, &archive[i.data.clone()]).map_err(|e| format!("{}: {e}", to.display()))?;
        if i.path.starts_with("bin/") {
            executable(&to)?;
        }
    }
    // The uninstaller: this program without the SDK.
    let un = dir.join(format!("uninstall{EXE}"));
    std::fs::write(&un, program).map_err(|e| format!("{}: {e}", un.display()))?;
    executable(&un)?;
    let tops: Vec<&str> = items.iter().filter_map(|i| i.path.split('/').next()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    std::fs::write(dir.join(OURS), format!("{version}\nMade by c64-sdk-setup; `uninstall{EXE}` removes this folder.\n{}\n", tops.join("\n"))).map_err(|e| e.to_string())?;
    println!("  {} files", items.iter().filter(|i| !i.dir).count());

    let bin = dir.join("bin");
    platform::add(&dir, &bin, &version, o.test_names)?;
    if let Some(other) = other_cargo_c64(&bin) {
        println!("\nNote: another cargo-c64 comes first in your PATH: {}. `cargo c64` starts that one.", other.display());
    }

    let cargo = Command::new("cargo").arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
    if !cargo {
        println!("\nRust is missing: `cargo c64` needs it. Install it from https://rustup.rs (on Windows say yes when");
        println!("its installer offers Microsoft's C++ build tools), then start this installer again or just");
        println!("`cargo c64 new my-game`.");
    } else if !o.no_compiler && ask(o, "\nFetch the compiler for the C64 now and build a small program with it (about 700 MB, once)?", true) {
        check_build(&bin)?;
    }
    println!("\nDone. Open a new terminal, then:\n");
    println!("    cargo c64 new my-game --template game");
    println!("    cd my-game");
    println!("    cargo c64 run\n");
    println!("The documentation: {}", dir.join("doc").join("c64").join("index.html").display());
    Ok(())
}

fn uninstall(o: &Opts) -> R<()> {
    let dir = match &o.dir {
        Some(d) => d.clone(),
        // Started as `uninstall` from the folder itself, or as the installer.
        None => match std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf())) {
            Some(d) if d.join(OURS).exists() => d,
            _ => default_dir()?,
        },
    };
    if !dir.join(OURS).exists() {
        return Err(format!("there is no SDK of this installer in {}", dir.display()));
    }
    if !ask(o, &format!("Remove the C64 SDK from {}? Your own programs stay.", dir.display()), true) {
        return Err("nothing removed".into());
    }
    platform::remove(&dir, &dir.join("bin"), o.test_names)?;
    // Out of the folder before it goes.
    let _ = std::env::set_current_dir(std::env::temp_dir());
    let inside = std::env::current_exe().ok().is_some_and(|e| e.starts_with(&dir));
    if inside && cfg!(windows) {
        // Windows doesn't delete a running program: everything else now, the rest when this one has ended.
        remove_ours(&dir)?;
        platform::remove_later(&dir)?;
    } else {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    println!("Removed. The compiler for the C64 stays in {} (shared with other tools; delete it by hand if you like).", compiler_cache().display());
    Ok(())
}

/// Removes what the installer put into `dir` (the names in [`OURS`]), and nothing else.
fn remove_ours(dir: &Path) -> R<()> {
    let list = std::fs::read_to_string(dir.join(OURS)).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = list.lines().skip(2).map(str::to_string).collect();
    names.push(format!("uninstall{EXE}"));
    names.push(OURS.into());
    for n in names.iter().filter(|n| !n.is_empty() && !n.contains(['/', '\\']) && *n != "..") {
        let p = dir.join(n);
        let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        match r {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && !(cfg!(windows) && n.starts_with("uninstall")) => return Err(format!("{}: {e}", p.display())),
            _ => {}
        }
    }
    Ok(())
}

fn choose_dir(o: &Opts) -> R<PathBuf> {
    let usual = match &o.dir {
        Some(d) => return std::path::absolute(d).map_err(|e| e.to_string()),
        None => default_dir()?,
    };
    if o.yes {
        return Ok(usual);
    }
    print!("Where? Press Enter for {}, or type another folder: ", usual.display());
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    let line = line.trim().trim_matches('"');
    if line.is_empty() { Ok(usual) } else { std::path::absolute(line).map_err(|e| e.to_string()) }
}

fn default_dir() -> R<PathBuf> {
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").ok_or("the environment variable LOCALAPPDATA isn't set")?;
        Ok(Path::new(&local).join("Programs").join("c64-sdk"))
    } else {
        Ok(home()?.join(".local/share/c64-sdk"))
    }
}

fn home() -> R<PathBuf> {
    Ok(std::env::var_os("HOME").ok_or("the environment variable HOME isn't set")?.into())
}

/// Where cargo-c64 keeps the compiler (`cargo-c64/src/toolchain.rs`).
fn compiler_cache() -> PathBuf {
    if let Some(p) = std::env::var_os("VICEBOOT_CACHE") {
        return p.into();
    }
    match std::env::var_os(if cfg!(windows) { "LOCALAPPDATA" } else { "HOME" }) {
        Some(p) if cfg!(windows) => Path::new(&p).join("viceboot"),
        Some(p) => Path::new(&p).join(".cache/viceboot"),
        None => PathBuf::from("?"),
    }
}

/// `cargo c64 new` and `build` in a folder of its own: fetches the compiler (cargo-c64 does that) and shows that the
/// linker and the SDK are there.
fn check_build(bin: &Path) -> R<()> {
    let tmp = std::env::temp_dir().join(format!("c64-sdk-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let path = std::env::join_paths(std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).map_err(|e| e.to_string())?;
    let run = |args: &[&str], at: &Path| -> R<()> {
        let s = Command::new("cargo").args(args).current_dir(at).env("PATH", &path).status().map_err(|e| format!("cargo: {e}"))?;
        if s.success() { Ok(()) } else { Err(format!("`cargo {}` didn't work (see above)", args.join(" "))) }
    };
    // `new` quietly (its advice is for a project of the user's); `build` shows the download and the program.
    let new = |at: &Path| -> R<()> {
        let o = Command::new("cargo").args(["c64", "new", "hello"]).current_dir(at).env("PATH", &path).output().map_err(|e| format!("cargo: {e}"))?;
        if o.status.success() { Ok(()) } else { Err(format!("`cargo c64 new hello` didn't work:\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))) }
    };
    let r = new(&tmp).and_then(|_| run(&["c64", "build"], &tmp.join("hello")));
    let prg = tmp.join("hello/target/c64/hello.prg");
    let r = r.and_then(|_| if prg.exists() { Ok(()) } else { Err(format!("{} wasn't made", prg.display())) });
    let _ = std::fs::remove_dir_all(&tmp);
    r?;
    println!("A test program was built: everything is there.");
    Ok(())
}

/// The first `cargo-c64` in `PATH`, if it isn't ours.
fn other_cargo_c64(bin: &Path) -> Option<PathBuf> {
    let first = std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(format!("cargo-c64{EXE}"))).find(|p| p.is_file())?;
    let ours = |p: &Path| std::fs::canonicalize(p).ok();
    if ours(&first) == ours(&bin.join(format!("cargo-c64{EXE}"))) { None } else { Some(first) }
}

fn ask(o: &Opts, question: &str, default: bool) -> bool {
    if o.yes {
        return default;
    }
    print!("{question} [{}] ", if default { "Y/n" } else { "y/N" });
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
        return default;
    }
    match line.trim().to_lowercase().as_str() {
        "" => default,
        a => a.starts_with('y') || a.starts_with('j'),
    }
}

#[cfg(unix)]
fn executable(p: &Path) -> R<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(not(unix))]
fn executable(_: &Path) -> R<()> {
    Ok(())
}

/// The program and the SDK appended to it; checks the checksum.
fn split(exe: &[u8]) -> R<(&[u8], &[u8])> {
    let n = exe.len();
    if n < 24 || &exe[n - 8..] != MARK {
        return Err("this program carries no SDK. Take c64-sdk-setup from a release".into());
    }
    let len = u64::from_le_bytes(exe[n - 16..n - 8].try_into().unwrap());
    let sum = u64::from_le_bytes(exe[n - 24..n - 16].try_into().unwrap());
    let damaged = "the SDK in this program is damaged. Download it again";
    let start = (n as u64 - 24).checked_sub(len).ok_or(damaged)? as usize;
    let archive = &exe[start..n - 24];
    if fnv(archive) != sum {
        return Err(damaged.into());
    }
    Ok((&exe[..start], archive))
}

/// FNV-1a, 64 bits: enough to notice a damaged download (the release's SHA256SUMS is for the rest).
fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// What `cargo xtask release` appends.
#[cfg(test)]
fn append(program: &[u8], archive: &[u8]) -> Vec<u8> {
    let mut v = program.to_vec();
    v.extend_from_slice(archive);
    v.extend_from_slice(&fnv(archive).to_le_bytes());
    v.extend_from_slice(&(archive.len() as u64).to_le_bytes());
    v.extend_from_slice(MARK);
    v
}

#[derive(Debug)]
struct Item {
    path: String,
    dir: bool,
    data: std::ops::Range<usize>,
}

/// A ustar archive as `shared/ustar`'s writer makes it: files and folders, names up to 255 bytes, relative, without
/// `..`.
fn untar(ar: &[u8]) -> R<Vec<Item>> {
    let damaged = || "the SDK in this program is damaged. Download it again".to_string();
    let mut at = 0;
    let mut items = Vec::new();
    while at + 512 <= ar.len() {
        let h = &ar[at..at + 512];
        if h.iter().all(|&b| b == 0) {
            return Ok(items);
        }
        let field = |a: usize, b: usize| {
            let f = &h[a..b];
            std::str::from_utf8(&f[..f.iter().position(|&c| c == 0).unwrap_or(f.len())]).map_err(|_| damaged())
        };
        let (name, prefix) = (field(0, 100)?, field(345, 500)?);
        let size = usize::from_str_radix(field(124, 136)?.trim(), 8).map_err(|_| damaged())?;
        let path = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
        let path = path.trim_end_matches('/').to_string();
        if path.is_empty() || path.starts_with('/') || path.contains(['\\', ':']) || path.split('/').any(|p| p == ".." || p == ".") {
            return Err(format!("the SDK has a strange name in it: {path:?}"));
        }
        let start = at + 512;
        let end = start.checked_add(size).filter(|&e| e <= ar.len()).ok_or_else(damaged)?;
        items.push(Item { path, dir: h[156] == b'5', data: start..end });
        at = start + size.div_ceil(512) * 512;
    }
    Err(damaged())
}

#[cfg(windows)]
mod platform {
    //! `PATH` and "Installed apps" through PowerShell: the values go in as environment variables, never as text of
    //! the script. `PATH` is read and written in the registry as it is (`%USERPROFILE%` stays), and a change of a
    //! variable of our own then tells running programs (Explorer) that the environment has changed.
    use super::R;
    use std::path::Path;
    use std::process::Command;

    const ADD: &str = r#"
$ErrorActionPreference = 'Stop'
$e = Get-Item -Path 'HKCU:\Environment'
$p = $e.GetValue($env:C64SDK_VAR, '', 'DoNotExpandEnvironmentNames')
$parts = @($p -split ';' | Where-Object { $_ -ne '' })
if ($parts -notcontains $env:C64SDK_BIN) {
  New-ItemProperty -Path 'HKCU:\Environment' -Name $env:C64SDK_VAR -Value (($parts + $env:C64SDK_BIN) -join ';') -PropertyType ExpandString -Force | Out-Null
}
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\' + $env:C64SDK_KEY
New-Item -Path $k -Force | Out-Null
Set-ItemProperty -Path $k -Name DisplayName -Value 'C64 SDK for Rust'
Set-ItemProperty -Path $k -Name DisplayVersion -Value $env:C64SDK_VERSION
Set-ItemProperty -Path $k -Name InstallLocation -Value $env:C64SDK_DIR
Set-ItemProperty -Path $k -Name UninstallString -Value ('"' + $env:C64SDK_DIR + '\uninstall.exe" --uninstall')
New-ItemProperty -Path $k -Name NoModify -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $k -Name NoRepair -Value 1 -PropertyType DWord -Force | Out-Null
[Environment]::SetEnvironmentVariable('C64SDK_SETUP_CHANGED', $null, 'User')
"#;

    const REMOVE: &str = r#"
$ErrorActionPreference = 'Stop'
$e = Get-Item -Path 'HKCU:\Environment'
$p = $e.GetValue($env:C64SDK_VAR, $null, 'DoNotExpandEnvironmentNames')
if ($p -ne $null) {
  $parts = @($p -split ';' | Where-Object { $_ -ne '' -and $_ -ne $env:C64SDK_BIN })
  if ($parts.Count -eq 0 -and $env:C64SDK_VAR -ne 'Path') { Remove-ItemProperty -Path 'HKCU:\Environment' -Name $env:C64SDK_VAR }
  else { New-ItemProperty -Path 'HKCU:\Environment' -Name $env:C64SDK_VAR -Value ($parts -join ';') -PropertyType ExpandString -Force | Out-Null }
}
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\' + $env:C64SDK_KEY
if (Test-Path $k) { Remove-Item -Path $k -Recurse }
[Environment]::SetEnvironmentVariable('C64SDK_SETUP_CHANGED', $null, 'User')
"#;

    fn powershell(script: &str, dir: &Path, bin: &Path, version: &str, test: bool) -> R<()> {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let ps = Path::new(&root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        let out = Command::new(ps)
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
            .env("C64SDK_VAR", if test { "C64SDK_TEST_PATH" } else { "Path" })
            .env("C64SDK_KEY", if test { "c64-sdk-test" } else { "c64-sdk" })
            .env("C64SDK_BIN", bin)
            .env("C64SDK_DIR", dir)
            .env("C64SDK_VERSION", version)
            .output()
            .map_err(|e| format!("PowerShell: {e}"))?;
        if out.status.success() { Ok(()) } else { Err(format!("PATH and Installed apps: {}", String::from_utf8_lossy(&out.stderr).trim())) }
    }

    pub fn add(dir: &Path, bin: &Path, version: &str, test: bool) -> R<()> {
        powershell(ADD, dir, bin, version, test)?;
        println!("  {} is in your PATH now (in new terminals)", bin.display());
        Ok(())
    }

    pub fn remove(dir: &Path, bin: &Path, test: bool) -> R<()> {
        powershell(REMOVE, dir, bin, "", test)
    }

    /// Deletes `dir` a moment after this program has ended.
    pub fn remove_later(dir: &Path) -> R<()> {
        use std::os::windows::process::CommandExt;
        const DETACHED: u32 = 0x0000_0008;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        Command::new(Path::new(&root).join("System32\\cmd.exe"))
            .raw_arg(format!("/c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", dir.display()))
            .creation_flags(DETACHED)
            .current_dir(std::env::temp_dir())
            .spawn()
            .map_err(|e| format!("cmd: {e}"))?;
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    //! `~/.local/bin/cargo-c64`, a link to the installed program: most Linux systems have `~/.local/bin` in `PATH`.
    use super::{R, home};
    use std::path::Path;

    fn link() -> R<std::path::PathBuf> {
        Ok(home()?.join(".local/bin/cargo-c64"))
    }

    pub fn add(_dir: &Path, bin: &Path, _version: &str, _test: bool) -> R<()> {
        let link = link()?;
        let target = bin.join("cargo-c64");
        match std::fs::read_link(&link) {
            Ok(_) => std::fs::remove_file(&link).map_err(|e| format!("{}: {e}", link.display()))?,
            Err(_) if link.exists() => {
                println!("  {} exists and isn't a link; left as it is. Ours: {}", link.display(), target.display());
                return Ok(());
            }
            Err(_) => {}
        }
        std::fs::create_dir_all(link.parent().unwrap()).map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(&target, &link).map_err(|e| format!("{}: {e}", link.display()))?;
        println!("  {} -> {}", link.display(), target.display());
        let dir = link.parent().unwrap();
        if !std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|p| p == dir) {
            println!("  {} isn't in your PATH yet. Add it, for example:", dir.display());
            println!("    echo 'export PATH=\"$HOME/.local/bin:$PATH\"' >> ~/.profile");
        }
        Ok(())
    }

    pub fn remove(dir: &Path, _bin: &Path, _test: bool) -> R<()> {
        let link = link()?;
        if std::fs::read_link(&link).is_ok_and(|t| t.starts_with(dir)) {
            std::fs::remove_file(&link).map_err(|e| format!("{}: {e}", link.display()))?;
        }
        Ok(())
    }

    pub fn remove_later(_dir: &Path) -> R<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive() -> Vec<u8> {
        let mut w = ustar::Writer::new();
        w.dir("sdk").unwrap();
        w.file("VERSION.txt", b"v9.9.9\n").unwrap();
        w.file("bin/cargo-c64", b"#!").unwrap();
        let long = format!("doc/{}/{}.html", "a".repeat(120), "b".repeat(90));
        w.file(&long, &[7; 1000]).unwrap();
        w.finish()
    }

    #[test]
    fn reads_what_xtask_writes() {
        let ar = archive();
        let items = untar(&ar).unwrap();
        let names: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(names[..3], ["sdk", "VERSION.txt", "bin/cargo-c64"]);
        assert!(items[0].dir && !items[1].dir);
        assert_eq!(&ar[items[1].data.clone()], b"v9.9.9\n");
        assert!(items[3].path.len() > 200 && ar[items[3].data.clone()] == [7; 1000]);
    }

    #[test]
    fn finds_the_sdk_and_notices_damage() {
        let ar = archive();
        let exe = append(b"PROGRAM", &ar);
        let (program, found) = split(&exe).unwrap();
        assert_eq!((program, found), (&b"PROGRAM"[..], &ar[..]));
        let mut bad = exe.clone();
        bad[20] ^= 1;
        assert!(split(&bad).unwrap_err().contains("damaged"));
        assert!(split(b"PROGRAM").unwrap_err().contains("carries no SDK"));
        assert!(split(&exe[..exe.len() - 1]).is_err());
    }

    #[test]
    fn refuses_names_outside_the_folder() {
        for bad in ["../x", "a/../../x", "/etc/x", "c:/x", "a\\b"] {
            let mut w = ustar::Writer::new();
            w.file("ok", b"").unwrap();
            let mut ar = w.finish();
            // The writer refuses such names itself; write one into the header by hand.
            ar[..100].fill(0);
            ar[..bad.len()].copy_from_slice(bad.as_bytes());
            assert!(untar(&ar).unwrap_err().contains("strange name"), "{bad}");
        }
    }

    #[test]
    fn options() {
        let a = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(parse(&a("--yes --dir x --no-compiler")).unwrap(), Opts { dir: Some("x".into()), yes: true, no_compiler: true, ..Opts::default() });
        assert!(parse(&a("--uninstall")).unwrap().uninstall);
        assert!(parse(&a("--dir")).is_err() && parse(&a("--quick")).is_err());
    }
}
