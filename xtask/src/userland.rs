//! User test programs (Phase 8): `userland/tests/*.c`, built static against
//! musl, and their expected results, taken by running the *same binary* on
//! Linux (WSL). The kernel test (`tests/user.rs`) runs them on VICEBOOT and
//! must produce exactly the same exit status, stdout and stderr.
//!
//! Every program is run as `argv = [/bin/tests/NAME, SCRATCH]` with
//! `VICEBOOT_TEST=1` as the whole environment; SCRATCH is a writable directory
//! (a temporary directory here, `/disks` on VICEBOOT) that the program must
//! not print.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::musl;
use crate::util::{R, cache, mkdirs, root};

pub struct UserTest {
    pub name: String,
    pub elf: Vec<u8>,
    /// `exit N\n--- stdout\n...--- stderr\n...`
    pub expected: String,
}

fn sources() -> R<Vec<PathBuf>> {
    sources_in("userland/tests")
}

fn sources_in(rel: &str) -> R<Vec<PathBuf>> {
    let dir = root().join(rel);
    let mut v: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "c" || x == "cc"))
        .collect();
    v.sort();
    Ok(v)
}

/// The expected result of a run, in the format the kernel test compares.
pub fn format_result(code: i32, out: &[u8], err: &[u8]) -> String {
    format!("exit {code}\n--- stdout\n{}--- stderr\n{}", String::from_utf8_lossy(out), String::from_utf8_lossy(err))
}

fn run_on_linux(elf: &Path) -> R<String> {
    let scratch = cache().join(format!("utest-scratch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    mkdirs(&scratch)?;
    let r = run_with_args(elf, &[scratch.to_string_lossy().as_ref()]);
    let _ = std::fs::remove_dir_all(&scratch);
    r
}

fn run_with_args(elf: &Path, args: &[&str]) -> R<String> {
    let o = Command::new(elf)
        .args(args)
        .env_clear()
        .env("VICEBOOT_TEST", "1")
        .output()
        .map_err(|e| format!("running {} on Linux: {e}", elf.display()))?;
    use std::os::unix::process::ExitStatusExt;
    let code = o.status.code().unwrap_or_else(|| 128 + o.status.signal().unwrap_or(0));
    Ok(format_result(code, &o.stdout, &o.stderr))
}

/// Network test programs (`userland/nettests`, Phase 8b), with their Linux
/// result taken against the host side (`sockhost`) on localhost. On VICEBOOT
/// they run as `NAME 10.0.2.2 TCP_ECHO UDP_ECHO GUEST_LISTEN`.
pub fn net_tests() -> R<&'static [UserTest]> {
    static CACHE: std::sync::OnceLock<Vec<UserTest>> = std::sync::OnceLock::new();
    if let Some(v) = CACHE.get() {
        return Ok(v);
    }
    let out = cache().join("unettests");
    mkdirs(&out)?;
    let mut v = Vec::new();
    for src in sources_in("userland/nettests")? {
        let name = src.file_stem().unwrap().to_string_lossy().into_owned();
        let elf = out.join(&name);
        musl::build_c(&[&src], &elf, &[])?;
        let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
        let host = crate::sockhost::start(port, std::time::Duration::from_secs(30)).map_err(|e| format!("sockets host side: {e}"))?;
        let expected = run_with_args(&elf, &["127.0.0.1", &crate::sockhost::TCP_ECHO.to_string(), &crate::sockhost::UDP_ECHO.to_string(), &port.to_string()]);
        let served = host.finish();
        let expected = expected?;
        if served.as_deref() != Some("HELLO SERVER") {
            return Err(format!("{name} on Linux: the host client got {served:?} from the program's server
{expected}"));
        }
        v.push(UserTest { name, elf: std::fs::read(&elf).map_err(|e| e.to_string())?, expected });
    }
    Ok(CACHE.get_or_init(|| v))
}

/// Programs for `/dev/iec0` (`userland/iectests`, Phase 11.1, ADR 0031), each
/// built together with VICE's OpenCBM functions (`vice-port/vbui/opencbm_vb.c`).
/// Linux has no such device file, so there is no Linux result to compare: the
/// kernel test `tests/iec.rs` holds what they must print.
pub fn iec_tests() -> R<&'static [(String, Vec<u8>)]> {
    static CACHE: std::sync::OnceLock<Vec<(String, Vec<u8>)>> = std::sync::OnceLock::new();
    if let Some(v) = CACHE.get() {
        return Ok(v);
    }
    let out = cache().join("uiectests");
    mkdirs(&out)?;
    let shim = root().join("vice-port/vbui/opencbm_vb.c");
    let include = format!("-I{}", root().join("vice-port/include").display());
    let mut v = Vec::new();
    for src in sources_in("userland/iectests")? {
        let name = src.file_stem().unwrap().to_string_lossy().into_owned();
        let elf = out.join(&name);
        musl::build_c(&[&src, &shim], &elf, &[&include])?;
        v.push((name, std::fs::read(&elf).map_err(|e| e.to_string())?));
    }
    Ok(CACHE.get_or_init(|| v))
}

/// `build_tests`, once per xtask run (every image's ramdisk carries them).
pub fn tests() -> R<&'static [UserTest]> {
    static CACHE: std::sync::OnceLock<Vec<UserTest>> = std::sync::OnceLock::new();
    if let Some(v) = CACHE.get() {
        return Ok(v);
    }
    let v = build_tests()?;
    Ok(CACHE.get_or_init(|| v))
}

/// Builds every test program and records its result on Linux.
pub fn build_tests() -> R<Vec<UserTest>> {
    let out = cache().join("utests");
    mkdirs(&out)?;
    let mut v = Vec::new();
    for src in sources()? {
        let name = src.file_stem().unwrap().to_string_lossy().into_owned();
        let elf = out.join(&name);
        if src.extension().is_some_and(|x| x == "cc") {
            crate::cxx::build_cxx(&[&src], &elf, &[])?;
        } else {
            musl::build_c(&[&src], &elf, &[])?;
        }
        let expected = run_on_linux(&elf)?;
        v.push(UserTest { name, elf: std::fs::read(&elf).map_err(|e| e.to_string())?, expected });
    }
    Ok(v)
}
