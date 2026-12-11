//! Boot into VICE (Phase 9, ADR 0018): start `/bin/x64sc`, and start it again
//! whenever it ends. A crash (CPU exception in VICE, or an exit status that
//! isn't 0) shows an error screen with the log's path for a few seconds,
//! writes `/logs/crash.txt`, then restarts.
//!
//! VICE's home (its `vicerc`, caches) is `/config/vice`, its log
//! `/logs/vice.log`: on the boot partition, or in RAM after an ISO boot.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use crate::console::TextWriter;
use crate::fb::{FB, GLYPH};
use crate::{fs, kprintln, user};

pub const HOME: &str = "/config/vice";
pub const LOG: &str = "/logs/vice.log";
pub const CRASH_LOG: &str = "/logs/crash.txt";
/// How long the error screen stays before VICE starts again.
const ERROR_SCREEN_MS: u64 = 5000;

/// Title + text on the C64-blue screen (same look as the panic screen).
pub fn message_screen(title: &str, body: &str) {
    use crate::panic_screen::{BG, FG, TITLE_BG};
    let Some(fb) = FB.get() else { return };
    // Large letters only if the longest line fits (1024 pixels wide: 64
    // columns at scale 2; the ROM instructions are 70 wide).
    let widest = body.lines().chain([title]).map(|l| l.chars().count() as u32).max().unwrap_or(0) + 2;
    let scale = if widest * GLYPH * 2 <= fb.width { crate::console::scale_for(fb) } else { 1 };
    let th = GLYPH * scale * 3;
    fb.fill(BG);
    fb.fill_rect(0, 0, fb.width, th, TITLE_BG);
    let mut t = TextWriter::new(fb, FG, TITLE_BG, GLYPH * scale);
    t.col = 1;
    let _ = t.write_str(title);
    let mut w = TextWriter::new(fb, FG, BG, th + GLYPH * scale);
    w.margin = 1;
    w.col = 1;
    let _ = w.write_str(body);
    // The next frame must repaint the whole screen, borders included.
    crate::gfx::invalidate();
}

fn create_dirs(path: &str) {
    let mut at = String::new();
    for p in path.split('/').filter(|p| !p.is_empty()) {
        at.push('/');
        at.push_str(p);
        let _ = fs::create_dir(&at);
    }
}

/// What VICE needs before it can start, or why it can't.
fn check() -> Result<(), String> {
    if fs::metadata("/bin/x64sc").is_err() {
        return Err("/bin/x64sc is missing from the ramdisk.".into());
    }
    // The ROMs: built into the ramdisk (development images) or from the
    // stick's `roms` folder (ADR 0035).
    let r = crate::romset::load();
    if !r.missing.is_empty() {
        return Err(crate::romset::missing_text(&r));
    }
    Ok(())
}

/// The arguments VICE runs with on VICEBOOT.
pub fn args() -> Vec<&'static str> {
    alloc::vec![
        "x64sc",
        "-sounddev",
        "viceboot",
        "-logfile",
        LOG,
        // The binary monitor for development tools (SPEC §5: TCP port 6502) is
        // on by default on VICEBOOT (overlay ui.c), not forced here: the
        // settings menu can turn it off and that is saved (ADR 0019).
        // VICE's own data (and the ROMs of development images), then the ROMs
        // from the stick's `roms` folder (ADR 0035).
        "-directory",
        "/vice:/romset",
    ]
}

/// The last `lines` lines of `s`.
fn tail(s: &str, lines: usize) -> &str {
    let mut idx = s.len();
    for _ in 0..lines {
        match s[..idx].rfind('\n') {
            Some(i) => idx = i,
            None => return s,
        }
    }
    &s[idx + 1..]
}

/// What one run ended with.
pub struct Ended {
    pub exit: user::Exit,
    pub secs: u64,
}

/// Runs `path` with `args` again and again: `runs` times (tests), or forever.
/// After a crash or an exit status other than 0 the error screen shows for
/// `error_ms`, and `/logs/crash.txt` describes what happened.
pub fn supervise(path: &str, args: &[&str], env: &[&str], runs: Option<u32>, error_ms: u64) -> Vec<Ended> {
    let mut ended = Vec::new();
    let mut run = 0u32;
    while runs.is_none_or(|n| run < n) {
        run += 1;
        kprintln!("vice: start {run}: {}", args.join(" "));
        crate::logsave::save("VICE starts");
        let t0 = crate::time::now_ns();
        let e = match user::run(path, args, env) {
            Ok(e) => e,
            Err(e) => {
                kprintln!("vice: could not start: {e}");
                message_screen("VICEBOOT: CANNOT START VICE", &e);
                if runs.is_some() {
                    return ended;
                }
                loop {
                    crate::cpu::idle();
                }
            }
        };
        let secs = (crate::time::now_ns() - t0) / 1_000_000_000;
        kprintln!("vice: ended after {secs} s: exit {}, fault {:?}", e.code, e.fault);
        crate::logsave::save("VICE ended");
        if e.code == 0 && e.fault.is_none() {
            kprintln!("vice: ended normally after {secs} s; starting it again");
            ended.push(Ended { exit: e, secs });
            continue;
        }
        let why = match &e.fault {
            Some(f) => format!("VICE crashed: {}", f.lines().next().unwrap_or(f)),
            None => format!("VICE ended with exit status {}", e.code),
        };
        kprintln!("vice: {why} after {secs} s");
        // A fault's further lines: code addresses from the stack (user::kill_on_fault).
        let detail = e.fault.as_deref().and_then(|f| f.split_once('\n')).map_or(String::new(), |(_, rest)| format!("{rest}\n"));
        let report = format!(
            "{why}\nafter {secs} s (start {run})\n{detail}\n--- last output\n{}\n--- last errors\n{}\n",
            tail(&e.output, 30),
            tail(&e.errout, 30)
        );
        if let Err(err) = fs::write_atomic(CRASH_LOG, report.as_bytes()) {
            kprintln!("vice: could not write {CRASH_LOG}: {err:?}");
        }
        message_screen(
            "VICE STOPPED",
            &format!("{why}.\n\nVICE's log: {LOG}\nThis report: {CRASH_LOG}\n\nRestarting in {} seconds...", error_ms.div_ceil(1000)),
        );
        kprintln!("vice: error screen shown, restarting in {error_ms} ms");
        let until = crate::time::now_ns() + error_ms * 1_000_000;
        while crate::time::now_ns() < until {
            crate::cpu::idle();
        }
        ended.push(Ended { exit: e, secs });
    }
    ended
}

/// Creates VICE's home and log directories.
pub fn prepare() {
    for d in [".cache/vice", ".config/vice", ".local/state/vice", ".local/share/vice"] {
        create_dirs(&format!("{HOME}/{d}"));
    }
    create_dirs("/logs");
}

/// Starts VICE and keeps it running. Never returns.
pub fn run_forever() -> ! {
    crate::watchdog::enter("vice");
    if let Err(e) = check() {
        kprintln!("vice: cannot start: {}", e.lines().next().unwrap_or(""));
        crate::watchdog::disarm();
        message_screen("VICEBOOT: CANNOT START VICE", &e);
        // The `roms:` lines onto the stick, for a bug report (no process
        // runs, so no system call saves it later).
        crate::logsave::enable();
        crate::logsave::save("VICE cannot start");
        crate::exit::announce_pass_hold();
        loop {
            crate::cpu::idle();
        }
    }
    let t0 = crate::time::now_ns();
    prepare();
    kprintln!("vice: home and log directories ready at {} ms ({} ms)", crate::time::now_ns() / 1_000_000, (crate::time::now_ns() - t0) / 1_000_000);
    let home = format!("HOME={HOME}");
    // The kernel log goes to /logs/kernel.log from now on (ADR 0025).
    crate::logsave::enable();
    supervise("/bin/x64sc", &args(), &[&home], None, ERROR_SCREEN_MS);
    unreachable!("supervise without a run limit returned")
}
