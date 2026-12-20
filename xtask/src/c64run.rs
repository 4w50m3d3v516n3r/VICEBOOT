//! `cargo c64 run --target`: starts programs and disks over the network, as a user does,
//! with the real tool (ADR 0044 addendum 1).
//!
//! - `c64rs-run-linux`: our x64sc on this PC, with its binary monitor. The joystick in
//!   port 2 moves the game template's basket; the app template's disk brings its file.
//! - `c64rs-run-pointer`: the joystick in port 2 moves the pointer of the example `desk` into a corner and opens a menu.
//! - `c64rs-small`: `cargo c64 build --small`: the same picture as ever, and what a program shows that stops.
//! - `c64rs-debug-linux`: `cargo c64 debug --target` with commands from a file.
//! - `c64rs-debug-local`: `cargo c64 debug` with VICE on this PC, and VICE's own monitor.
//! - `c64rs-test-command`: `cargo c64 test`, with tests that pass, fail, hang and use the disk,
//!   in VICE on this PC and with `--target`.
//! - `c64rs-run-viceboot-bios`: a whole VICEBOOT machine in QEMU.
//! - `c64rs-acceptance-linux`, `c64rs-acceptance-viceboot-bios`: the three projects of `acceptance/`
//!   (`crate::acceptance`), on our x64sc and on VICEBOOT in QEMU.
//! - `c64rs-ramdrive-basic`: the RAM disk's drive from BASIC, typed through the monitor, and the same lines on an
//!   emulated 1541.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::c64examples::{cargo_c64, cargo_c64_env, new_project};
use crate::util::{R, cache, mkdirs};
use crate::vicemon::{self, Bank, Monitor, When};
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

/// `c64rs-run-pointer`: the lines of the joystick, which the test program `ui_pointer` can only imitate.
pub fn pointer() -> Result<String, String> {
    let prg = crate::c64examples::example("desk")?;
    let port = crate::runner::port();
    let _vice = start_vice(port, &["-controlport2device", "37", "-autostartprgmode", "1", "-autostart", &prg.display().to_string()])?;
    let mut m = connect(&format!("127.0.0.1:{port}"))?;
    m.joystick(2, 0)?;
    m.resume()?;
    // Looks until it is as it should be: whether the sprites are on, where the pointer is, and the menu's title, dark or not.
    let until = |m: &mut Monitor, what: &str, there: &dyn Fn(bool, (u16, u8), u8) -> bool| {
        let end = Instant::now() + PATIENCE;
        loop {
            let v = m.read(Bank::Cpu, 0xD000, 0xD015)?;
            let picture = m.read(Bank::Ram, 0xE000, 0xE001)?;
            m.resume()?;
            let at = (v[0] as u16 | (v[16] as u16 & 1) << 8, v[1]);
            if v[17] & 0x20 != 0 && there(v[21] & 3 == 3, at, picture[1]) {
                return Ok(at);
            }
            if Instant::now() > end {
                return Err(format!("{what}: VIC {v:02x?}, picture {picture:02x?}"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    until(&mut m, "the desk, without a pointer", &|on, _, title| !on && title == 0)?;
    let push = |m: &mut Monitor, switches: u8| m.joystick(2, switches).and_then(|_| m.resume());
    push(&mut m, 8)?;
    let right = until(&mut m, "the stick to the right", &|on, (x, y), _| on && x > 200 && y == 150)?;
    push(&mut m, 1 | 4)?;
    until(&mut m, "the stick to the left and up", &|_, at, _| at == (24, 50))?;
    push(&mut m, 16)?;
    until(&mut m, "fire at the menu's title", &|_, _, title| title == 0xFF)?;
    push(&mut m, 0)?;
    Ok(format!("the pointer went to {right:?}, into the corner, and opened the menu"))
}

/// Stops with an index that is too big: without interrupts, KERNAL or I/O, with a tone and another picture.
const FAULTY: &str = r#"#![no_std]
#![no_main]
use c64::prelude::*;
c64::main!(start);

#[inline(never)]
fn third(list: &[u8]) -> u8 {
    list[2]
}

fn start() {
    sid::MODE_VOLUME.write(15);
    VideoLayout::bitmap(0xC000, 0xE000).apply();
    vic::SPRITE_ENABLE.write(vic::Sprites::all());
    let n = mem::with(mem::Config::AllRam, || third(&[1, 2]));
    println!("{n}");
}
"#;

/// `c64rs-small`.
pub fn small() -> Result<String, String> {
    use crate::c64examples::{compare, run_file, write_png};
    let dir = projects("c64rs-small")?;
    let build = |name: &str, code: &str, options: &[&str]| -> R<(PathBuf, usize)> {
        let project = dir.join(name);
        if !project.exists() {
            new_project(&dir, name, "hello")?;
        }
        std::fs::write(project.join("src/main.rs"), code).map_err(|e| e.to_string())?;
        cargo_c64(&project, &[&["build"], options].concat())?;
        let built = crate::c64rs::target_dir().join("c64").join(format!("{name}.prg"));
        let prg = dir.join(format!("{name}{}.prg", options.join("")));
        crate::util::copy(&built, &prg)?;
        Ok((prg.clone(), std::fs::metadata(&prg).map_err(|e| e.to_string())?.len() as usize))
    };

    // The same program, and the same picture.
    let example = crate::util::root().join("c64-rs/c64-ui/examples/new_article.rs");
    let code = std::fs::read_to_string(&example).map_err(|e| e.to_string())?;
    let (_, whole) = build("small-form", &code, &[])?;
    let (prg, size) = build("small-form", &code, &["--small"])?;
    if size + 5000 > whole {
        return Err(format!("--small made {size} bytes of {whole}"));
    }
    let (s, _) = run_file("small-form", &prg, 9_000_000, &[])?;
    let actual = cache().join("c64rs-runs/small-form.png");
    write_png(&actual, s.width, s.height, &s.rgb)?;
    compare(&crate::screenshot::Image::load_png(&example.with_extension("png"))?, s.width, s.height, &s.rgb).map_err(|e| format!("{e}; see {}", actual.display()))?;

    // The one that stops: the address must be that of a JSR to the code that shows it, which begins with SEI and CLD.
    let (prg, _) = build("small-fault", FAULTY, &["--small"])?;
    let port = crate::runner::port();
    let _vice = start_vice(port, &["-warp", "-autostartprgmode", "1", "-autostart", &prg.display().to_string()])?;
    let mut m = connect(&format!("127.0.0.1:{port}"))?;
    m.resume()?;
    let rows = wait_for(&mut m, "SAYS WHAT IS WRONG.", PATIENCE)?;
    let text = rows.join("\n");
    let at = text.split_once("STOPPED AT $").and_then(|(_, t)| u16::from_str_radix(t.get(..4)?, 16).ok()).ok_or_else(|| format!("no address: {text}"))?;
    let jsr = m.read(Bank::Ram, at, at + 2)?;
    let to = u16::from_le_bytes([jsr[1], jsr[2]]);
    let begin = m.read(Bank::Ram, to, to + 1)?;
    if jsr[0] != 0x20 || begin != [0x78, 0xD8] {
        return Err(format!("at ${at:04X} there is {jsr:02x?}, and there {begin:02x?}: not where it stopped"));
    }
    // The VIC's bank, the border, no sprites.
    let (vic, cia) = (m.read(Bank::Cpu, 0xD000, 0xD020)?, m.read(Bank::Cpu, 0xDD00, 0xDD00)?);
    if vic[0x15] != 0 || vic[0x20] & 15 != 2 || vic[0x11] & 0x60 != 0 || cia[0] & 3 != 3 {
        return Err(format!("VIC {vic:02x?}, CIA 2 {cia:02x?}"));
    }
    Ok(format!("{size} bytes instead of {whole}, the same picture; a wrong index: \"stopped at ${at:04X}\", which is right"))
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
    m.stop_at(0xFFD2, 0xFFD2, When::Executed)?;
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

/// `c64rs-acceptance-linux`.
pub fn acceptance_linux() -> Result<String, String> {
    let dirs = crate::acceptance::build()?;
    let port = crate::runner::port();
    let addr = format!("127.0.0.1:{port}");
    // At the C64's speed: the demo's parts wait for its music.
    let _vice = start_vice(port, &[])?;
    drop(connect(&addr)?);
    crate::acceptance::deploy(&addr, &dirs, connect)
}

const DEBUGGED: &str = r#"#![no_std]
#![no_main]
use c64::prelude::*;
c64::main!(start);

zero_page! { static SCORE: u16 = 0; }

#[inline(never)]
fn add(points: u16) {
    SCORE.set(SCORE.get() + points);
}

fn start() {
    for n in 1..=3 {
        add(100 * n);
        breakpoint();
    }
    println!("Done {}", SCORE.get());
}
"#;

/// What is typed, and what must be in the answer (in this order).
const SESSION: &[(&str, &[&str])] = &[
    // The program was started and has come to its first breakpoint().
    ("", &["c64::breakpoint() was called", "PC $", "raster line"]),
    ("m SCORE", &["64 00", "= 100"]),
    ("b add", &["Stop ", "add ($"]),
    ("c", &["Stop: add ($", "add:"]),
    ("f", &["PC $"]),
    ("m SCORE", &["= 300"]),
    ("c", &["c64::breakpoint() was called"]),
    ("set SCORE $E8 3", &[]),
    ("m SCORE 2", &["E8 03"]),
    ("w SCORE", &["when it is written to"]),
    ("b", &["c64_breakpoint", "add", "SCORE"]),
    ("c", &["Stop: add"]),
    ("c", &["Stop: SCORE", "when it is written to", "add+"]),
    ("d all", &[]),
    ("b", &["There are no stops."]),
    ("s 3", &["PC $"]),
    ("n", &["PC $"]),
    ("l $E5CD", &["$E5CD  A5 C6     LDA $C6", "$E5D4  F0 F7     BEQ $E5CD"]),
    ("l add", &["add:"]),
    ("screen", &["|"]),
    ("jump", &["\"jump\" is no command"]),
    ("m lives", &["has no \"lives\""]),
    ("set SCORE 256", &["is no byte"]),
    ("d 99", &["there is no stop 99"]),
    ("m", &["It goes like this:", "m <where> [n]"]),
    ("q", &["goes on without stops"]),
];

fn debugged(name: &str) -> R<PathBuf> {
    let project = new_project(&projects(name)?, "run-debug", "hello")?;
    std::fs::write(project.join("src/main.rs"), DEBUGGED).map_err(|e| e.to_string())?;
    Ok(project)
}

/// A script that starts our x64sc, as the VICE the user has on this PC. `first`: options
/// before those of the tool; `pid`: where it writes its process number.
fn users_vice(script: &Path, first: &str, pid: &Path) -> R<()> {
    use std::os::unix::fs::PermissionsExt;
    let (sys, home) = crate::vice::stage_linux()?;
    // The folder last: -default would forget it.
    let text = format!("#!/bin/sh\necho $$ > {}\nexec env -i HOME={} {} {first} \"$@\" -directory {}\n", pid.display(), home.display(), crate::vice::x64sc()?.display(), sys.display());
    std::fs::write(script, text).and_then(|()| std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755))).map_err(|e| format!("{}: {e}", script.display()))
}

/// `c64rs-debug-local`. The user's VICE is a script here that starts ours, with the text
/// monitor on the network: it answers as the one in VICE's window.
pub fn debug_local() -> Result<String, String> {
    use std::io::{Read, Write};
    let port = crate::runner::port();
    let project = debugged("c64rs-debug-local")?;
    // Without end: the stops before this test is connected go by unseen.
    let endless = DEBUGGED.replace("for n in 1..=3 {\n        add(100 * n);", "loop {\n        add(0);").replace("    println!(\"Done {}\", SCORE.get());\n", "");
    std::fs::write(project.join("src/main.rs"), endless).map_err(|e| e.to_string())?;
    let (script, pid) = (project.join("x64sc"), project.join("pid"));
    users_vice(&script, &format!("-default -sounddev dummy -autostartprgmode 1 -remotemonitor -remotemonitoraddress ip4://127.0.0.1:{port}"), &pid)?;
    let run = || -> R<String> {
        let said = cargo_c64_env(&project, &["debug"], "", &[("C64_VICE", &script)])?;
        if !said.contains("It stops at c64_breakpoint") {
            return Err(format!("cargo c64 debug said: {said}"));
        }
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("the text monitor: {e}"))?;
        s.set_read_timeout(Some(Duration::from_millis(500))).map_err(|e| e.to_string())?;
        let mut all = String::new();
        // Sends a line and waits for `want`.
        let mut ask = |line: &str, want: &str| -> R<()> {
            s.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
            let from = all.len();
            let until = Instant::now() + PATIENCE;
            while !all[from..].contains(want) {
                if Instant::now() > until {
                    return Err(format!("no {want:?} after {line:?}: {}", &all[from..]));
                }
                let mut b = [0; 4096];
                match s.read(&mut b) {
                    Ok(0) => return Err("VICE closed the text monitor".into()),
                    Ok(n) => all += &String::from_utf8_lossy(&b[..n]),
                    Err(_) => {}
                }
            }
            Ok(())
        };
        ask("bk\n", "(Stop on exec)")?;
        ask("shl\n", ".add")?;
        ask("d .add\n", ".add:")?;
        ask("x\n", "60          RTS")?;
        Ok("VICE's monitor has the names and stops at breakpoint()".into())
    };
    let r = run();
    // The tool leaves VICE open, as it should.
    if let Ok(p) = std::fs::read_to_string(&pid) {
        let _ = Command::new("kill").arg(p.trim()).status();
    }
    r
}

/// `c64rs-debug-linux`.
pub fn debug() -> Result<String, String> {
    let port = crate::runner::port();
    let addr = format!("127.0.0.1:{port}");
    let project = debugged("c64rs-debug-linux")?;
    let _vice = start_vice(port, &[])?;
    drop(connect(&addr)?);
    let typed: String = SESSION.iter().skip(1).map(|(t, _)| format!("{t}\n")).collect();
    let said = cargo_c64_env(&project, &["debug", "--target", &addr], &typed, &[])?;
    std::fs::write(cache().join("c64rs-runs/debug-linux.txt"), &said).map_err(|e| e.to_string())?;
    // "> " begins the echo of each command.
    let mut answers = said.split("\n> ");
    for (i, (command, want)) in SESSION.iter().enumerate() {
        let answer = answers.next().ok_or_else(|| format!("the session ended before {command:?}:\n{said}"))?;
        let mut rest = match i {
            0 => answer,
            _ => answer.strip_prefix(command).ok_or_else(|| format!("{answer:?} isn't the answer to {command:?}"))?,
        };
        for w in *want {
            rest = rest.split_once(w).ok_or_else(|| format!("no {w:?} in the answer to {command:?}: {answer}"))?.1;
        }
    }
    // 1000 was written into SCORE, and the last round adds 300.
    let mut m = connect(&addr)?;
    wait_for(&mut m, "DONE 1300", PATIENCE)?;
    Ok(format!("{} commands answered as expected, the changed variable counted", SESSION.len() - 1))
}

/// Passes: the project's own function, the file on its disk, and a new file that is
/// looked for on the disk by the PC.
const TEST_GOOD: &str = r#"#![no_std]
#![no_main]
use c64::prelude::*;

fn doubles() {
    assert_eq!(run_tests::double(4), 8);
}
fn has_its_disk() {
    let mut notes = [0; 40];
    let length = file::load("notes", &mut notes).unwrap();
    assert!(notes.get(..length) == Some(b"call ada\n"));
}
fn saves() {
    static NEW: [u8; 3] = [1, 2, 3];
    file::save("new", &NEW).unwrap();
    // The address of the bytes comes first.
    let address = NEW.as_ptr() as u16;
    c64_test::expect_file(8, "NEW", 0x82, address.to_le_bytes().into_iter().chain(NEW));
    c64_test::expect_no_file(8, "OTHER");
}
c64_test::tests!(doubles, has_its_disk, saves);
"#;

/// The second test fails, the third mustn't run.
const TEST_BAD: &str = r#"#![no_std]
#![no_main]
fn good() {}
fn bad() {
    c64_test::log!("looking at {}\n", 4);
    assert_eq!(run_tests::double(4), 9);
}
fn never() {}
c64_test::tests!(good, bad, never);
"#;

const TEST_HANGS: &str = r#"#![no_std]
#![no_main]
fn waits() {
    loop {}
}
c64_test::tests!(waits);
"#;

/// `c64rs-test-command`.
pub fn test_command() -> Result<String, String> {
    let project = new_project(&projects("c64rs-test-command")?, "run-tests", "app")?;
    let put = |f: &str, t: &str| std::fs::write(project.join(f), t).map_err(|e| format!("{f}: {e}"));
    let script = project.join("x64sc");
    users_vice(&script, "", &project.join("pid"))?;
    let local = |args: &[&str]| cargo_c64_env(&project, args, "", &[("C64_VICE", &script)]);
    // What it says must contain all of these, in this order.
    let check = |said: &str, want: &[&str]| -> R<()> {
        let mut rest = said;
        for w in want {
            rest = rest.split_once(w).ok_or_else(|| format!("no {w:?} in: {said}"))?.1;
        }
        Ok(())
    };
    let failure = |r: R<String>| r.err().ok_or("a test that has to fail has passed".to_string());

    check(&failure(local(&["test"]))?, &["no tests yet", "--new rules"])?;
    local(&["test", "--new", "rules"])?;
    check(&local(&["test"])?, &["the_c64_can_count ... ok", "rules: passed", "Passed: 1 of 1 test programs"])?;

    put("src/lib.rs", "#![no_std]\npub fn double(n: u16) -> u16 {\n    n * 2\n}\n")?;
    for (name, text) in [("good", TEST_GOOD), ("bad", TEST_BAD), ("hangs", TEST_HANGS)] {
        local(&["test", "--new", name])?;
        put(&format!("tests/{name}.rs"), text)?;
    }
    let all = failure(local(&["test", "--seconds", "60"]))?;
    check(&all, &["bad ... looking at 4", "FAILED", "left: 8", "right: 9 at tests/bad.rs:6", "bad: FAILED\n"])?;
    check(&all, &["doubles ... ok", "has_its_disk ... ok", "saves ... ok", "good: passed"])?;
    check(&all, &["hangs: FAILED: no result after 60 seconds", ", in waits", "--seconds 300"])?;
    check(&all, &["2 of 4 test programs failed"])?;
    if all.contains("never ...") {
        return Err(format!("a test ran after one that failed: {all}"));
    }

    // The same over the network.
    let port = crate::runner::port();
    let addr = format!("127.0.0.1:{port}");
    let vice = start_vice(port, &["-warp"])?;
    drop(connect(&addr)?);
    let there = |name: &str| local(&["test", name, "--target", &addr, "--seconds", "30"]);
    check(&there("good")?, &["good: passed", "Passed: 1 of 1 test programs"])?;
    check(&failure(there("bad"))?, &["bad: FAILED: the C64's screen shows:\n  FAILED: bad\n", "left: 8\n", "right: 9\n", "tests/bad.rs:6\n"])?;
    check(&failure(there("hangs"))?, &["hangs: FAILED: no result after 30 seconds"])?;
    drop(vice);

    // Last, because nothing can be built any more then.
    put("tests/lost.rs", TEST_HANGS)?;
    check(&failure(local(&["test", "lost"]))?, &["has no entry in Cargo.toml", "harness = false"])?;
    Ok("tests that pass, fail, hang and use the disk; here and over the network".into())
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

/// `c64rs-acceptance-viceboot-bios`: the three projects of `acceptance/` sent to VICEBOOT.
pub fn acceptance_viceboot(name: &str, fw: Fw, img: &Path, port: u16) -> CaseResult {
    let addr = format!("127.0.0.1:{port}");
    // Compiled before the machine starts.
    let r = crate::acceptance::build().and_then(|dirs| {
        let log = qemu::log_path(name);
        let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{port}-:6502");
        let extra = ["-netdev", netdev.as_str(), "-device", "virtio-net-pci,netdev=n0"];
        let run = qemu::run_session(fw, img, &log, Duration::from_secs(900), name, &extra, "VICEBOOT-HOLD", |_| {
            connect(&addr)?.resume()?;
            crate::acceptance::deploy(&addr, &dirs, connect)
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

const RAMDRIVE: &str = r#"#![no_std]
#![no_main]
use c64::prelude::*;
c64::main!(start, stack_top = 0xCE00);

fn start() {
    let mut found = expansion::find().expect("an expansion");
    if found.claimed("ramdisk").is_none() {
        found.claim("ramdisk", 256 * 1024).expect("room for the disk");
    }
    let ram = expansion::RamDisk::open(&mut found).expect("a RAM disk");
    ram.install_drive(&mut found, 12).expect("room for the drive");
    println!("drive 12 is there");
}
"#;

/// What is typed in BASIC, for each drive: `D` is its number. Lines with a number go into the program and get no
/// READY. INPUT# only works in a program (in direct mode: ?ILLEGAL DIRECT), so the files are written and read by one.
const BASIC: &[&str] = &[
    "NEW",
    "10 PRINT\"HELLO\"",
    "SAVE\"PROG\",D",
    "NEW",
    "LOAD\"PROG\",D",
    "LIST",
    "VERIFY\"PROG\",D",
    "NEW",
    "10 OPEN1,D,2,\"DATA,S,W\":PRINT#1,\"ABC\":CLOSE1",
    "20 OPEN1,D,2,\"DATA,S,R\":INPUT#1,A$:CLOSE1:PRINTA$",
    "30 OPEN15,D,15:INPUT#15,E,E$,T,S:CLOSE15:PRINTE;E$;T;S",
    "40 OPEN15,D,15,\"S:DATA\":INPUT#15,E,E$,T:CLOSE15:PRINTE;E$;T",
    "50 SAVE\"PROG\",D",
    "60 OPEN15,D,15:INPUT#15,E,E$:CLOSE15:PRINTE;E$",
    "RUN",
    "LOAD\"$\",D",
    "LIST",
    "LOAD\"NOPE\",D",
];

/// Types `text` and RETURN into BASIC, ten keys at a time through the keyboard buffer, on a cleared screen; gives the
/// screen's rows once READY. is there again (`ready`), without the empty ones.
fn type_basic(m: &mut Monitor, text: &str, ready: bool) -> R<Vec<String>> {
    let keys: Vec<u8> = [&[0x93][..], text.as_bytes(), b"\r"].concat();
    for chunk in keys.chunks(10) {
        m.write(Bank::Ram, 0x0277, chunk)?;
        m.write(Bank::Ram, 0x00C6, &[chunk.len() as u8])?;
        m.resume()?;
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let left = m.read(Bank::Ram, 0x00C6, 0x00C6)?[0];
            m.resume()?;
            if left == 0 {
                break;
            }
            if Instant::now() > until {
                return Err(format!("BASIC doesn't take the keys of {text:?}"));
            }
        }
    }
    if !ready {
        std::thread::sleep(Duration::from_millis(500));
        return Ok(Vec::new());
    }
    let rows = wait_for(m, "READY.", Duration::from_secs(60)).map_err(|e| format!("{text}: {e}"))?;
    Ok(rows.into_iter().filter(|r| !r.is_empty()).collect())
}

/// `c64rs-ramdrive-basic`: the RAM disk's drive (ADR 0083) used from BASIC as a user does, and the same steps with an
/// emulated 1541 for drive 8: every answer the same, but the directory's head and its blocks free.
pub fn ramdrive_basic() -> Result<String, String> {
    let port = crate::runner::port();
    let addr = format!("127.0.0.1:{port}");
    let project = new_project(&projects("c64rs-ramdrive-basic")?, "ramdrive", "hello")?;
    std::fs::write(project.join("src/main.rs"), RAMDRIVE).map_err(|e| e.to_string())?;
    let _vice = start_vice(port, &["-reu", "-reusize", "512", "-warp"])?;
    let mut m = connect(&addr)?;
    let disk = crate::c64media::d64::Disk::new("test", "rd")?.image();
    m.insert_disk(8, &disk)?;
    m.resume()?;
    drop(m);
    cargo_c64(&project, &["run", "--target", &addr])?;
    let mut m = connect(&addr)?;
    wait_for(&mut m, "DRIVE 12 IS THERE", PATIENCE)?;
    wait_for(&mut m, "READY.", PATIENCE)?;
    let mut answers: Vec<Vec<Vec<String>>> = Vec::new();
    for device in ["12", "8"] {
        let mut said = Vec::new();
        for line in BASIC {
            let text = line.replace(",D", &format!(",{device}"));
            let ready = !line.starts_with(|c: char| c.is_ascii_digit());
            // The line typed (it may take two rows) and READY. aren't the answer.
            let rows = type_basic(&mut m, &text, ready)?;
            let rows: Vec<String> = rows.into_iter().filter(|r| r != "READY." && !text.starts_with(r.as_str()) && !text.contains(r.as_str())).collect();
            said.push(rows);
        }
        answers.push(said);
    }
    let (ram, real) = (&answers[0], &answers[1]);
    // Both sessions, to be read.
    let text: String = BASIC.iter().zip(ram.iter().zip(real)).map(|(l, (a, b))| format!("{l}\n  12: {a:?}\n   8: {b:?}\n")).collect();
    let said = cache().join("c64rs-runs/ramdrive-basic.txt");
    std::fs::write(&said, text).map_err(|e| format!("{}: {e}", said.display()))?;
    let mut report = Vec::new();
    for (i, line) in BASIC.iter().enumerate() {
        let (a, b) = (&ram[i], &real[i]);
        if *line == "LIST" && i == BASIC.len() - 2 {
            // The directory: the files the same; the head (the disk's name) and the blocks free not.
            let files = |rows: &[String]| rows.iter().filter(|r| r.contains("PRG") || r.contains("SEQ")).cloned().collect::<Vec<_>>();
            if files(a) != files(b) || !a.last().is_some_and(|r| r.ends_with("BLOCKS FREE.")) {
                return Err(format!("the directory: drive 12 {a:?}, the 1541 {b:?}"));
            }
            report.push(format!("{} files listed", files(a).len()));
        } else if a != b {
            return Err(format!("{line}: drive 12 {a:?}, the 1541 {b:?}"));
        }
    }
    let wanted: &[(usize, &str)] = &[(5, "10 PRINT\"HELLO\""), (6, "OK"), (14, "ABC"), (14, " 0 OK 0  0"), (14, " 1 FILES SCRATCHED 1"), (14, " 63 FILE EXISTS"), (17, "?FILE NOT FOUND  ERROR")];
    for &(i, text) in wanted {
        if !ram[i].iter().any(|r| r == text) {
            return Err(format!("{}: {:?} doesn't show {text:?}", BASIC[i], ram[i]));
        }
    }
    Ok(format!("{} lines of BASIC, each answered as by the 1541; {}", BASIC.len(), report.join(", ")))
}
