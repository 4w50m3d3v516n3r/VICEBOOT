use std::path::{Path, PathBuf};
use std::process::Command;

pub type R<T> = Result<T, String>;

/// Repository root (parent of xtask/).
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// Build cache on the WSL-native filesystem (fast), not on /mnt/f (SETUP.md §3).
/// Override with VICEBOOT_CACHE.
pub fn cache() -> PathBuf {
    if let Ok(p) = std::env::var("VICEBOOT_CACHE") {
        return PathBuf::from(p);
    }
    let home = std::env::var("HOME").expect("HOME not set");
    PathBuf::from(home).join(".cache/viceboot")
}

pub fn out() -> PathBuf {
    root().join("out")
}

/// Where QEMU test runs keep their images, logs and screenshots: the WSL
/// disk (writes to /mnt/f go over 9P and through Windows' virus scanner).
/// out/test gets report.md and the files of failed cases.
pub fn test_dir() -> PathBuf {
    cache().join("test")
}

pub fn require_linux() -> R<()> {
    if cfg!(target_os = "linux") {
        Ok(())
    } else {
        Err("xtask must run inside WSL2 (Ubuntu 24.04), see SETUP.md. \
             From Windows: wsl -d Ubuntu-24.04 --cd /mnt/f/src/c64power -- cargo xtask ..."
            .into())
    }
}

fn describe(cmd: &Command) -> String {
    let mut s = cmd.get_program().to_string_lossy().into_owned();
    for a in cmd.get_args() {
        s.push(' ');
        s.push_str(&a.to_string_lossy());
    }
    s
}

/// Run a command; fail with its stderr if it exits non-zero.
pub fn run(cmd: &mut Command) -> R<()> {
    let d = describe(cmd);
    if std::env::var_os("XTASK_VERBOSE").is_some() {
        eprintln!("+ {d}");
    }
    let out = cmd.output().map_err(|e| format!("cannot start `{d}`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`{d}` failed ({}):\n{}{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Run a command and return its stdout.
pub fn output(cmd: &mut Command) -> R<String> {
    let d = describe(cmd);
    let out = cmd.output().map_err(|e| format!("cannot start `{d}`: {e}"))?;
    if !out.status.success() {
        return Err(format!("`{d}` failed ({}):\n{}{}", out.status, String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn mkdirs(p: &Path) -> R<()> {
    std::fs::create_dir_all(p).map_err(|e| format!("mkdir {}: {e}", p.display()))
}

pub fn copy(from: &Path, to: &Path) -> R<()> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| format!("copy {} -> {}: {e}", from.display(), to.display()))
}
