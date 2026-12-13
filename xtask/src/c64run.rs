//! `cargo c64 run --target`: starts programs and disks over the network, as a user does,
//! with the real tool (ADR 0044 addendum 1).
//!
//! - `c64rs-run-linux`: our x64sc on this PC, with its binary monitor. The joystick in
//!   port 2 moves the game template's basket; the app template's disk brings its file.
//! - `c64rs-run-viceboot-bios`: a whole VICEBOOT machine in QEMU.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::c64examples::{cargo_c64, new_project};
use crate::util::{R, cache, mkdirs};
use crate::vicemon::{self, Bank, Monitor};
use crate::{CaseResult, Fw, qemu};

const PATIENCE: Duration = Duration::from_secs(10);

/// Ends VICE also when a test fails.
struct Vice(Child);

impl Drop for Vice {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `more`: `-warp`, when nothing has to be moved by hand.
fn start_vice(port: u16, more: &[&str]) -> R<Vice> {
    let x64sc = crate::vice::x64sc()?;
    let (sys, home) = crate::vice::stage_linux()?;
    let dir = cache().join("c64rs-runs");
    mkdirs(&dir)?;
    let log = std::fs::File::create(dir.join("run-linux.vice.log")).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    Command::new(&x64sc)
        .current_dir(&dir)
        .env_clear()
        .env("HOME", &home)
        .args(["-default", "-seed", "1", "-sounddev", "dummy", "-drive8type", "1541", "-drive8truedrive"])
        .args(more)
        .args(["-binarymonitor", "-binarymonitoraddress", &format!("ip4://127.0.0.1:{port}")])
        .arg("-directory")
        .arg(&sys)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .spawn()
        .map(Vice)
        .map_err(|e| format!("run {}: {e}", x64sc.display()))
}

/// VICE may need a moment until it listens.
fn connect(addr: &str) -> R<Monitor> {
    let until = Instant::now() + PATIENCE;
    loop {
        match Monitor::connect(addr, Duration::from_secs(5)) {
            Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(300)),
            r => return r,
        }
    }
}

/// Waits until a line of the screen contains `text`.
fn wait_for(m: &mut Monitor, text: &str, time: Duration) -> R<Vec<String>> {
    let until = Instant::now() + time;
    loop {
        let rows = vicemon::screen(m)?;
        if rows.iter().any(|r| r.contains(text)) {
            return Ok(rows);
        }
        if Instant::now() > until {
            return Err(format!("the screen doesn't show {text:?}: {:?}", rows.iter().filter(|r| !r.is_empty()).collect::<Vec<_>>()));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Where the basket is: sprite 0, 9 bits.
fn basket(m: &mut Monitor) -> R<u16> {
    let v = m.read(Bank::Cpu, 0xD000, 0xD010)?;
    m.resume()?;
    Ok(v[0] as u16 | (v[16] as u16 & 1) << 8)
}

/// Holds the stick in port 2 until the basket is where `there` says.
fn steer(m: &mut Monitor, switches: u8, there: impl Fn(u16) -> bool) -> R<u16> {
    m.joystick(2, switches)?;
    m.resume()?;
    let until = Instant::now() + PATIENCE;
    let x = loop {
        std::thread::sleep(Duration::from_millis(50));
        let x = basket(m)?;
        if there(x) || Instant::now() > until {
            break x;
        }
    };
    m.joystick(2, 0)?;
    m.resume()?;
    if there(x) { Ok(x) } else { Err(format!("the stick (switches {switches:#x}) left the basket at {x}")) }
}

/// An empty folder.
fn projects(name: &str) -> R<PathBuf> {
    let dir = cache().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    mkdirs(&dir)?;
    Ok(dir)
}

/// `c64rs-run-linux`.
pub fn linux() -> Result<String, String> {
    let port = crate::runner::port();
    let addr = format!("127.0.0.1:{port}");
    let dir = projects("c64rs-run-linux")?;
    let (game, app) = (new_project(&dir, "run-game", "game")?, new_project(&dir, "run-app", "app")?);
    // 37: the joystick the monitor can move.
    let vice = start_vice(port, &["-controlport2device", "37"])?;

    // Somebody was connected before and left a stop in the KERNAL's print routine: with it
    // the C64 wouldn't get as far as READY.
    let mut m = connect(&addr)?;
    m.stop_at(0xFFD2)?;
    m.joystick(2, 0)?;
    m.resume()?;
    drop(m);

    cargo_c64(&game, &["run", "--target", &addr])?;
    let mut m = connect(&addr)?;
    wait_for(&mut m, "APPLES: 0", PATIENCE)?;
    let begin = basket(&mut m)?;
    let right = steer(&mut m, 8, |x| x > begin)?;
    let left = steer(&mut m, 4, |x| x < begin)?;
    drop(m);
    drop(vice);

    // With a file for the disk, the disk is started.
    let port = crate::runner::port();
    let addr = format!("127.0.0.1:{port}");
    let _vice = start_vice(port, &["-warp"])?;
    drop(connect(&addr)?);
    cargo_c64(&app, &["run", "--target", &addr])?;
    let mut m = connect(&addr)?;
    wait_for(&mut m, "CALL ADA", Duration::from_secs(90))?;
    Ok(format!("game sent, basket with the stick in port 2: {begin} -> {right} -> {left}; disk sent, its file is on the screen"))
}

/// `c64rs-run-viceboot-*`.
pub fn viceboot_case(name: &str, fw: Fw, img: &Path, port: u16) -> CaseResult {
    let addr = format!("127.0.0.1:{port}");
    let r = projects_for(name).and_then(|hello| {
        let log = qemu::log_path(name);
        let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{port}-:6502");
        let extra = ["-netdev", netdev.as_str(), "-device", "virtio-net-pci,netdev=n0"];
        let run = qemu::run_session(fw, img, &log, Duration::from_secs(240), name, &extra, "VICEBOOT-HOLD", |_| {
            connect(&addr)?.resume()?;
            let t = Instant::now();
            cargo_c64(&hello, &["run", "--target", &addr])?;
            let mut m = connect(&addr)?;
            wait_for(&mut m, "WHAT IS YOUR NAME", PATIENCE)?;
            drop(m);
            let program = t.elapsed();
            let t = Instant::now();
            cargo_c64(&hello, &["run", "--d64", "--target", &addr])?;
            let mut m = connect(&addr)?;
            // BASIC first: the last program is gone.
            wait_for(&mut m, "SEARCHING FOR", Duration::from_secs(20))?;
            wait_for(&mut m, "WHAT IS YOUR NAME", Duration::from_secs(120))?;
            Ok(format!("program on the screen after {:.1} s, from a disk after {:.1} s", program.as_secs_f64(), t.elapsed().as_secs_f64()))
        });
        run?.1.map_err(|e| format!("{e} (log: {})", log.display()))
    });
    let (ok, detail) = r.map_or_else(|e| (false, e), |d| (true, d));
    CaseResult { suite: "qemu", name: name.to_string(), ok, detail }
}

fn projects_for(name: &str) -> R<PathBuf> {
    let hello = new_project(&projects(name)?, "run-hello", "hello")?;
    // Compiled before the machine starts.
    cargo_c64(&hello, &["build"])?;
    Ok(hello)
}
