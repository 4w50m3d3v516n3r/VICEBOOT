//! QEMU runner: headless test runs and interactive runs.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::util::{R, cache, copy, mkdirs};

const OVMF_CODE: &str = "/usr/share/OVMF/OVMF_CODE_4M.fd";
const OVMF_VARS: &str = "/usr/share/OVMF/OVMF_VARS_4M.fd";

/// QEMU's exit status for `isa-debug-exit` writes of 0x10 / 0x11 (see kernel/src/exit.rs).
pub const EXIT_PASS: i32 = 33;
pub const EXIT_FAIL: i32 = 35;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fw {
    Bios,
    Uefi,
}

impl Fw {
    /// Value the kernel prints as `boot.firmware:`.
    pub fn kernel_name(self) -> &'static str {
        match self {
            Fw::Bios => "bios",
            Fw::Uefi => "uefi",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Media {
    Img,
    Iso,
}

pub fn kvm_available() -> bool {
    OpenOptions::new().read(true).write(true).open("/dev/kvm").is_ok()
}

fn base_args(c: &mut Command, fw: Fw, media: Media, image: &Path, tag: &str) -> R<()> {
    c.args(["-machine", "q35", "-m", "256M", "-smp", "1", "-no-reboot"]);
    c.args(["-device", "isa-debug-exit,iobase=0xf4,iosize=0x04"]);
    if kvm_available() {
        c.args(["-accel", "kvm"]);
    } else {
        c.args(["-accel", "tcg"]);
    }
    if fw == Fw::Uefi {
        // Own copy of the NVRAM vars per run: no state shared between runs.
        let vars = cache().join(format!("ovmf-vars-{tag}.fd"));
        mkdirs(&cache())?;
        copy(Path::new(OVMF_VARS), &vars)?;
        c.arg("-drive").arg(format!("if=pflash,format=raw,unit=0,readonly=on,file={OVMF_CODE}"));
        c.arg("-drive").arg(format!("if=pflash,format=raw,unit=1,file={}", vars.display()));
    }
    match media {
        // snapshot=on: the run never modifies the image.
        Media::Img => c.arg("-drive").arg(format!("format=raw,file={},snapshot=on", image.display())),
        Media::Iso => c.arg("-cdrom").arg(image).args(["-boot", "d"]),
    };
    Ok(())
}

pub struct Outcome {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub log: String,
    pub elapsed: Duration,
}

/// Headless run with serial captured to `serial_log`; killed after `timeout`.
pub fn run_headless(fw: Fw, media: Media, image: &Path, serial_log: &Path, timeout: Duration, tag: &str) -> R<Outcome> {
    if let Some(d) = serial_log.parent() {
        mkdirs(d)?;
    }
    let _ = std::fs::remove_file(serial_log);
    let mut c = Command::new("qemu-system-x86_64");
    base_args(&mut c, fw, media, image, tag)?;
    c.args(["-display", "none", "-monitor", "none"]);
    c.arg("-serial").arg(format!("file:{}", serial_log.display()));
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let start = Instant::now();
    let mut child = c.spawn().map_err(|e| format!("cannot start qemu: {e}"))?;
    let (exit_code, timed_out) = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break (st.code(), false);
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break (None, true);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let elapsed = start.elapsed();
    let log = std::fs::read_to_string(serial_log).unwrap_or_default();
    Ok(Outcome { exit_code, timed_out, log, elapsed })
}

/// Interactive run (window via WSLg, serial on the terminal).
pub fn run_interactive(fw: Fw, media: Media, image: &Path) -> R<()> {
    let mut c = Command::new("qemu-system-x86_64");
    base_args(&mut c, fw, media, image, "interactive")?;
    c.args(["-serial", "stdio"]);
    let st = c.status().map_err(|e| format!("cannot start qemu: {e}"))?;
    match st.code() {
        Some(EXIT_PASS) | Some(0) => Ok(()),
        other => Err(format!("qemu exited with {other:?}")),
    }
}

pub fn log_path(name: &str) -> PathBuf {
    crate::util::out().join("test").join(format!("qemu-{name}.log"))
}
