//! Starts programs: in VICE on this PC, or on another machine over the network.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::monitor::{Bank, Monitor, When};
use crate::{R, output};

/// Addresses the C64's BASIC and KERNAL use (Mapping the Commodore 64).
mod at {
    /// End of the BASIC program; `RUN` puts its variables there.
    pub const VARTAB: u16 = 0x2D;
    /// End of what was loaded last.
    pub const EAL: u16 = 0xAE;
    /// The device used last.
    pub const FA: u16 = 0xBA;
    /// Keys waiting to be read.
    pub const NDX: u16 = 0xC6;
    /// 0: the cursor blinks, BASIC waits for a line.
    pub const BLNSW: u16 = 0xCC;
    pub const KEYD: u16 = 0x0277;
    pub const SCREEN: u16 = 0x0400;
}

/// What to start.
pub enum Start<'a> {
    /// The bytes of a `.prg` file.
    Program(&'a [u8]),
    /// The bytes of a `.d64` file; its first program is started.
    Disk(&'a [u8]),
}

/// Starts a program on the machine `m` is connected to. It runs when this returns. `drives`:
/// disks that go into their drives first (8 to 11; with `Start::Disk` drive 8 gets that one).
/// `stops`: addresses where it will stop; gives their numbers.
pub fn start(m: &mut Monitor, what: &Start, drives: &[(u8, Vec<u8>)], stops: &[u16]) -> R<Vec<u32>> {
    // One of an earlier session would stop the C64, and nobody would be there.
    m.clear_stops()?;
    for (unit, image) in drives {
        m.insert_disk(*unit, image)?;
    }
    let numbers = match what {
        Start::Disk(image) => {
            m.start_disk(image)?;
            set(m, stops)?
        }
        Start::Program(prg) => {
            m.power_cycle()?;
            wait_for_basic(m)?;
            load(m, prg)?;
            set(m, stops)?
        }
    };
    m.resume()?;
    Ok(numbers)
}

fn set(m: &mut Monitor, stops: &[u16]) -> R<Vec<u32>> {
    stops.iter().map(|a| m.stop_at(*a, *a, When::Executed)).collect()
}

/// Waits until BASIC says READY. The C64 stands still then.
fn wait_for_basic(m: &mut Monitor) -> R<()> {
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until {
        // Each look stops the C64 for a moment.
        std::thread::sleep(Duration::from_millis(200));
        let blinks = m.read(Bank::Ram, at::BLNSW, at::BLNSW)? == [0];
        if blinks && is_ready(&m.read(Bank::Ram, at::SCREEN, at::SCREEN + 999)?) {
            return Ok(());
        }
        m.resume()?;
    }
    Err("the C64 was switched off and on, but BASIC didn't say READY. Is there a cartridge in it? Take it out in VICE's menu".into())
}

/// Is there a READY. at the beginning of a line?
fn is_ready(screen: &[u8]) -> bool {
    screen.chunks(40).any(|l| l.starts_with(&[18, 5, 1, 4, 25, 46]))
}

/// Does what `LOAD` does, only faster, and types `RUN`.
fn load(m: &mut Monitor, prg: &[u8]) -> R<()> {
    let [lo, hi, data @ ..] = prg else { return Err("the program is empty".into()) };
    let first = u16::from_le_bytes([*lo, *hi]);
    let end = u16::try_from(first as usize + data.len()).map_err(|_| "the program is too big for the C64's memory")?.to_le_bytes();
    m.write(Bank::Ram, first, data)?;
    m.write(Bank::Ram, at::VARTAB, &end)?;
    m.write(Bank::Ram, at::EAL, &end)?;
    m.write(Bank::Ram, at::FA, &[8])?;
    let keys = b"RUN\r";
    m.write(Bank::Ram, at::KEYD, keys)?;
    m.write(Bank::Ram, at::NDX, &[keys.len() as u8])
}

/// The VICE on this PC: `C64_VICE` says where, otherwise `x64sc` from the PATH. With WSL that
/// can be the one of Windows.
pub fn find_vice() -> R<PathBuf> {
    if let Some(v) = std::env::var_os("C64_VICE").filter(|v| !v.is_empty()) {
        let v = PathBuf::from(v);
        return if v.is_file() { Ok(v) } else { Err(format!("C64_VICE says that VICE is {}, but there is no such file", v.display())) };
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    in_path(std::env::split_paths(&path).collect()).ok_or_else(|| {
        format!(
            "there is no VICE (x64sc) on this PC, or it isn't in the PATH. Get it from https://vice-emu.sourceforge.io \
             and say where it is, for example: {SAY_WHERE}. \
             Or start the program on a VICEBOOT machine: cargo c64 run --target <its IP address>"
        )
    })
}

/// How to tell us where VICE is, in this PC's shell.
const SAY_WHERE: &str = if cfg!(windows) { r#"$env:C64_VICE="C:\vice\bin\x64sc.exe""# } else { "export C64_VICE=/mnt/c/vice/bin/x64sc.exe" };

/// One for Linux first: it starts faster and has no trouble with Linux's paths.
fn in_path(dirs: Vec<PathBuf>) -> Option<PathBuf> {
    ["x64sc", "x64sc.exe"].iter().find_map(|n| dirs.iter().map(|d| d.join(n)).find(|p| p.is_file()))
}

/// The path as this VICE understands it: under WSL, the VICE of Windows needs Windows' paths.
pub(crate) fn path_for(vice: &Path, file: &Path) -> R<OsString> {
    if cfg!(unix) && vice.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        return Ok(output(Command::new("wslpath").arg("-w").arg(file))?.trim_end().into());
    }
    Ok(file.into())
}

/// The options that put disks into their drives (8 to 11), each a 1541.
pub fn drive_options(vice: &Path, drives: &[(u8, PathBuf)]) -> R<Vec<OsString>> {
    let mut v = Vec::new();
    for (unit, path) in drives {
        v.extend([format!("-drive{unit}type"), "1541".into(), format!("-drive{unit}truedrive"), format!("-{unit}")].map(OsString::from));
        v.push(path_for(vice, path)?);
    }
    Ok(v)
}

/// Opens VICE's window with a program or a disk and leaves it open. `drives`: disks for their
/// drives (a disk in `file` goes into drive 8 by itself). `log`: where VICE's messages go.
/// `commands`: a file with commands for VICE's monitor.
pub fn start_here(vice: &Path, file: &Path, drives: &[(u8, PathBuf)], log: &Path, commands: Option<&Path>) -> R<()> {
    let out = std::fs::File::create(log).map_err(|e| format!("cannot write {}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| format!("{}: {e}", log.display()))?;
    let mut c = Command::new(vice);
    if let Some(f) = commands {
        c.arg("-moncommands").arg(path_for(vice, f)?);
    }
    if file.extension().is_some_and(|e| e == "prg") {
        // Straight into memory; otherwise VICE may put it on a disk of its own, in drive 8.
        c.args(["-autostartprgmode", "1"]);
    }
    c.args(drive_options(vice, drives)?).arg("-autostart").arg(path_for(vice, file)?).stdin(Stdio::null()).stdout(out).stderr(err);
    // Ctrl-C in this terminal is not meant for VICE.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    // CREATE_NEW_PROCESS_GROUP: Windows' Ctrl-C then doesn't reach it either.
    #[cfg(windows)]
    {
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0000_0200);
        own_handles_only();
    }
    let mut child = c.spawn().map_err(|e| format!("cannot start {}: {e}", vice.display()))?;
    // Does it give up at once? (No display, a wrong option in its settings.)
    std::thread::sleep(Duration::from_millis(1500));
    match child.try_wait() {
        Ok(Some(s)) if !s.success() => Err(format!("VICE stopped at once ({s}). Its messages are in {}", log.display())),
        _ => Ok(()),
    }
}

/// Windows gives a new program every handle of ours that may be inherited, our own output
/// as well: whoever reads it (a pipe, an editor's task) would then wait until VICE is
/// closed. Rust gives programs that share our output a copy of their own (`Stdio::inherit`).
#[cfg(windows)]
fn own_handles_only() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    // STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE: -10, -11, -12.
    for which in [-10i32, -11, -12] {
        // SAFETY: both only look at the handle; one that is missing or invalid gives an error, which changes nothing.
        unsafe {
            let h = GetStdHandle(which as u32);
            if !h.is_null() && h as isize != -1 {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_begins_a_line() {
        let mut s = vec![32; 1000];
        assert!(!is_ready(&s));
        s[203..209].copy_from_slice(&[18, 5, 1, 4, 25, 46]);
        assert!(!is_ready(&s));
        s[240..246].copy_from_slice(&[18, 5, 1, 4, 25, 46]);
        assert!(is_ready(&s));
    }

    #[test]
    fn linux_vice_first() {
        let d = std::env::temp_dir().join(format!("cargo-c64-vice-{}", std::process::id()));
        let (a, b) = (d.join("a"), d.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        assert_eq!(in_path(vec![a.clone(), b.clone()]), None);
        std::fs::write(a.join("x64sc.exe"), "").unwrap();
        assert_eq!(in_path(vec![a.clone(), b.clone()]), Some(a.join("x64sc.exe")));
        std::fs::write(b.join("x64sc"), "").unwrap();
        assert_eq!(in_path(vec![a, b.clone()]), Some(b.join("x64sc")));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
