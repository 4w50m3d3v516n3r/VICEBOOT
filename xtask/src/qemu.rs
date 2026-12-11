//! QEMU runner: headless test runs and interactive runs.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::qmp::Qmp;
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
    /// The disk image without snapshot: the run's writes stay (persistence tests).
    ImgWritable,
    /// The disk image as a USB stick (xHCI + usb-storage), the only drive: what
    /// real PCs boot VICEBOOT from.
    UsbStick,
}

pub fn kvm_available() -> bool {
    OpenOptions::new().read(true).write(true).open("/dev/kvm").is_ok()
}

/// `own_accel`: the case chooses its accelerator itself (e.g. TCG for an AMD CPU
/// model on an Intel host); then don't add one here.
fn base_args(c: &mut Command, fw: Fw, media: Media, image: &Path, tag: &str, own_accel: bool) -> R<()> {
    // 4 CPUs: every run exercises SMP bring-up (ADR 0009).
    c.args(["-machine", "q35", "-m", "256M", "-smp", "4", "-no-reboot"]);
    c.args(["-device", "isa-debug-exit,iobase=0xf4,iosize=0x04"]);
    if own_accel {
    } else if kvm_available() {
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
        // The boot disk gets bootindex 0, so firmware never tries a test fixture disk first.
        Media::Img | Media::ImgWritable => c
            .arg("-drive")
            .arg(format!(
                "if=none,id=bootdisk,format=raw,file={},snapshot={}",
                image.display(),
                if media == Media::Img { "on" } else { "off" }
            ))
            .args(["-device", "ide-hd,drive=bootdisk,bus=ide.0,bootindex=0"]),
        Media::Iso => c.arg("-cdrom").arg(image).args(["-boot", "d"]),
        Media::UsbStick => c
            .args(["-device", "qemu-xhci,id=xhci"])
            .arg("-drive")
            .arg(format!("if=none,id=bootdisk,format=raw,file={},snapshot=on", image.display()))
            .args(["-device", "usb-storage,bus=xhci.0,port=1,drive=bootdisk,bootindex=0"]),
    };
    Ok(())
}

pub struct Outcome {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub log: String,
    pub elapsed: Duration,
    /// Result of the screenshot step, if one was requested.
    pub screenshot: Option<R<PathBuf>>,
    /// Interactions performed, and the first QMP error (if any).
    pub interactions_done: usize,
    pub interaction_error: Option<String>,
}

/// When `when` appears in the serial log, send `commands` (QMP command, arguments)
/// to QEMU, in order. Used to inject keyboard/mouse input at the moment the
/// kernel is ready for it (it prints a marker such as `VICEBOOT-INPUT-READY: keys`).
pub struct Interaction {
    pub when: &'static str,
    pub commands: Vec<(&'static str, serde_json::Value)>,
}

fn result_line(log: &str) -> Option<&str> {
    log.lines().map(str::trim_end).find(|l| l.starts_with("VICEBOOT-RESULT:"))
}

/// Headless run with serial captured to `serial_log`; killed after `timeout`.
///
/// Kernels that exit by themselves (test binaries, failures) just run to the end.
/// A kernel that holds prints `VICEBOOT-RESULT: PASS` and then `VICEBOOT-HOLD`. Then,
/// if `screenshot` is set, the screen is saved via QMP and QEMU is told to quit.
pub fn run_headless(
    fw: Fw,
    media: Media,
    image: &Path,
    serial_log: &Path,
    timeout: Duration,
    tag: &str,
    screenshot: Option<&Path>,
    extra: &[&str],
    interactions: &[Interaction],
) -> R<Outcome> {
    if let Some(d) = serial_log.parent() {
        mkdirs(d)?;
    }
    let _ = std::fs::remove_file(serial_log);
    // QEMU writes the serial port byte by byte. On /mnt/f (9P to Windows) every
    // write costs ~200 us, which the guest feels: a 6 KB boot report took over a
    // second (Phase 9). So QEMU writes to the Linux filesystem; the log is copied
    // to `serial_log` at the end.
    let live = cache().join("serial").join(format!("{tag}.log"));
    mkdirs(live.parent().unwrap())?;
    let _ = std::fs::remove_file(&live);
    // Unix sockets don't work on /mnt/f (9P), so the QMP socket lives in the cache.
    let sock = cache().join(format!("qmp-{tag}.sock"));
    let _ = std::fs::remove_file(&sock);
    let mut c = Command::new("qemu-system-x86_64");
    base_args(&mut c, fw, media, image, tag, extra.contains(&"-accel"))?;
    // Per-case machine variations (e.g. no HPET, invariant TSC); later options win.
    c.args(extra);
    c.args(["-display", "none", "-monitor", "none"]);
    c.arg("-serial").arg(format!("file:{}", live.display()));
    c.arg("-qmp").arg(format!("unix:{},server=on,wait=off", sock.display()));
    // stderr to a file: an unread pipe would block QEMU once its buffer fills.
    let stderr = std::fs::File::create(serial_log.with_extension("stderr")).map_err(|e| e.to_string())?;
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr);
    let start = Instant::now();
    let mut child = c.spawn().map_err(|e| format!("cannot start qemu: {e}"))?;
    let mut shot: Option<R<PathBuf>> = None;
    let mut quit_sent: Option<Instant> = None;
    // One QMP connection for interactions and the screenshot (QEMU serves one client at a time).
    let mut qmp: Option<Qmp> = None;
    let mut next_interaction = 0;
    let mut interaction_error: Option<String> = None;
    let mut hang_report: Option<String> = None;
    // Timing: when the result line first showed up.
    let mut result_seen: Option<Instant> = None;
    let (exit_code, timed_out) = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break (st.code(), false);
        }
        // QEMU acknowledged `quit` but is still there after 5 s: don't wait for the timeout.
        if quit_sent.is_some_and(|t| t.elapsed() > Duration::from_secs(5)) {
            let _ = child.kill();
            let st = child.wait().map_err(|e| e.to_string())?;
            break (st.code(), false);
        }
        if start.elapsed() > timeout {
            // Where the guest hangs, before it is gone.
            let report = match qmp.take() {
                Some(q) => Ok(q),
                None => Qmp::connect(&sock, Duration::from_secs(5)),
            }
            .map(|mut q| q.cpu_report());
            hang_report = Some(report.unwrap_or_else(|e| format!("no CPU report: {e}\n")));
            let _ = child.kill();
            let _ = child.wait();
            break (None, true);
        }
        if result_seen.is_none() && std::fs::read_to_string(&live).is_ok_and(|l| result_line(&l).is_some()) {
            result_seen = Some(Instant::now());
        }
        if next_interaction < interactions.len() && interaction_error.is_none() {
            let log = std::fs::read_to_string(&live).unwrap_or_default();
            let i = &interactions[next_interaction];
            if log.contains(i.when) {
                let r = (|| -> R<()> {
                    if qmp.is_none() {
                        qmp = Some(Qmp::connect(&sock, Duration::from_secs(5))?);
                    }
                    let q = qmp.as_mut().unwrap();
                    for (cmd, args) in &i.commands {
                        q.execute(cmd, args.clone())?;
                    }
                    Ok(())
                })();
                match r {
                    Ok(()) => next_interaction += 1,
                    Err(e) => interaction_error = Some(format!("after `{}`: {e}", i.when)),
                }
            }
        }
        if let Some(path) = screenshot {
            if shot.is_none() {
                let log = std::fs::read_to_string(&live).unwrap_or_default();
                // Only kernels that announce VICEBOOT-HOLD stay up; others are about to exit.
                let holding = log.lines().any(|l| l.trim_end() == "VICEBOOT-HOLD");
                if result_line(&log) == Some("VICEBOOT-RESULT: PASS") && holding {
                    let r = match qmp.take() {
                        Some(q) => Ok(q),
                        None => Qmp::connect(&sock, Duration::from_secs(5)),
                    }
                    .and_then(|mut q| {
                        let r = q.screendump_png(path).map(|_| path.to_path_buf());
                        q.quit().and(r)
                    });
                    if r.is_err() {
                        let _ = child.kill();
                    }
                    quit_sent = Some(Instant::now());
                    shot = Some(r);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let elapsed = start.elapsed();
    crate::timing::record(crate::timing::Phase::Qemu, start, result_seen.map(|t| t.elapsed()));
    let _ = std::fs::remove_file(&sock);
    let mut log = std::fs::read_to_string(&live).unwrap_or_default();
    if let Some(r) = hang_report {
        log += &format!("\nxtask: timed out after {} s; the CPUs when it was stopped (resolve with addr2line -f -C -e <test executable>):\n{r}", timeout.as_secs());
    }
    std::fs::write(serial_log, &log).map_err(|e| format!("write {}: {e}", serial_log.display()))?;
    Ok(Outcome { exit_code, timed_out, log, elapsed, screenshot: shot, interactions_done: next_interaction, interaction_error })
}

/// A QEMU run for tests that talk to the running guest (Phase 9c): waits until
/// `marker` is in the serial log, then calls `session` with the QMP connection,
/// then quits QEMU. Returns the serial log and what `session` returned.
pub fn run_session<T>(
    fw: Fw,
    image: &Path,
    serial_log: &Path,
    timeout: Duration,
    tag: &str,
    extra: &[&str],
    marker: &str,
    session: impl FnOnce(&mut Qmp) -> R<T>,
) -> R<(String, R<T>)> {
    run_session_on(fw, Media::Img, image, serial_log, timeout, tag, extra, marker, session)
}

/// `run_session` on `media`: `Media::ImgWritable` keeps what the guest
/// wrote (its logs on the boot partition) in `image`.
#[allow(clippy::too_many_arguments)]
pub fn run_session_on<T>(
    fw: Fw,
    media: Media,
    image: &Path,
    serial_log: &Path,
    timeout: Duration,
    tag: &str,
    extra: &[&str],
    marker: &str,
    session: impl FnOnce(&mut Qmp) -> R<T>,
) -> R<(String, R<T>)> {
    if let Some(d) = serial_log.parent() {
        mkdirs(d)?;
    }
    let live = cache().join("serial").join(format!("{tag}.log"));
    mkdirs(live.parent().unwrap())?;
    let _ = std::fs::remove_file(&live);
    let sock = cache().join(format!("qmp-{tag}.sock"));
    let _ = std::fs::remove_file(&sock);
    let mut c = Command::new("qemu-system-x86_64");
    base_args(&mut c, fw, media, image, tag, extra.contains(&"-accel"))?;
    c.args(extra);
    c.args(["-display", "none", "-monitor", "none"]);
    c.arg("-serial").arg(format!("file:{}", live.display()));
    c.arg("-qmp").arg(format!("unix:{},server=on,wait=off", sock.display()));
    let stderr = std::fs::File::create(serial_log.with_extension("stderr")).map_err(|e| e.to_string())?;
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(stderr);
    let start = Instant::now();
    let mut child = c.spawn().map_err(|e| format!("cannot start qemu: {e}"))?;
    let result = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break Err(format!("QEMU ended (status {:?}) before `{marker}`", st.code()));
        }
        if start.elapsed() > timeout {
            break Err(format!("no `{marker}` within {} s", timeout.as_secs()));
        }
        let log = std::fs::read_to_string(&live).unwrap_or_default();
        // Only once the marker's line is complete: a session that reads the
        // log right away must not see half a line (net-failover once saw
        // "net: dhcp lease ... dns [1" without its device).
        if log.find(marker).is_some_and(|i| log[i..].contains('\n')) {
            break Qmp::connect(&sock, Duration::from_secs(5)).and_then(|mut q| {
                let r = session(&mut q);
                let _ = q.quit();
                Ok(r)
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().map_err(|e| e.to_string())?.is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    crate::timing::record(crate::timing::Phase::Qemu, start, None);
    let _ = std::fs::remove_file(&sock);
    let log = std::fs::read_to_string(&live).unwrap_or_default();
    std::fs::write(serial_log, &log).map_err(|e| format!("write {}: {e}", serial_log.display()))?;
    Ok((log, result?))
}

/// Interactive run (window via WSLg, serial on the terminal).
pub fn run_interactive(fw: Fw, media: Media, image: &Path) -> R<()> {
    let mut c = Command::new("qemu-system-x86_64");
    base_args(&mut c, fw, media, image, "interactive", false)?;
    c.args(["-serial", "stdio"]);
    let st = c.status().map_err(|e| format!("cannot start qemu: {e}"))?;
    // A passing normal boot holds until the window is closed; only FAIL (35) is an error.
    match st.code() {
        Some(EXIT_FAIL) => Err("kernel reported FAIL (see serial output)".into()),
        _ => Ok(()),
    }
}

pub fn log_path(name: &str) -> PathBuf {
    crate::util::test_dir().join(format!("qemu-{name}.log"))
}

pub fn png_path(name: &str) -> PathBuf {
    crate::util::test_dir().join(format!("qemu-{name}.png"))
}
