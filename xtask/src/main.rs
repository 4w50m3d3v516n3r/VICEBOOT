//! `cargo xtask <command>`: the single entry point for building and testing VICEBOOT.
//! Runs inside WSL2 (SETUP.md). See `cargo xtask help`.

mod image;
mod kernel;
mod limine;
mod qemu;
mod qmp;
mod roms;
mod screenshot;
mod sockhost;
mod testprogs;
mod util;
mod c64media;
mod cxx;
mod musl;
mod nethost;
mod userland;
mod vbox;
mod vicemon;
mod vice;
mod wav;
mod asm6502;
mod wic64test;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use qemu::{Fw, Media};
use util::{R, cache, out};

const HELP: &str = "\
cargo xtask <command>

  build [--release]                 kernel + images -> out/viceboot.img, out/viceboot.iso
  qemu [--bios|--uefi] [--iso]      build, then run interactively (default: --uefi, disk image)
  test qemu                         headless QEMU suite (BIOS+UEFI, disk image + ISO, kernel tests)
  test vbox                         VirtualBox acceptance suite (BIOS+EFI, disk image + ISO)
  test all                          everything that runs without real hardware
    test ... --only <text>[,<text>] only cases whose name contains one of the texts (e.g. --only ktest-time)
";

static FILTER: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

fn set_filter(rest: &[&str]) -> R<()> {
    let f = match rest {
        [] => None,
        ["--only", s] => Some(s.to_string()),
        _ => return Err(format!("unknown test options: {}", rest.join(" "))),
    };
    let _ = FILTER.set(f);
    Ok(())
}

/// Whether a case is selected by `--only` (comma-separated: any of them).
fn selected(name: &str) -> bool {
    FILTER.get().and_then(|f| f.as_deref()).is_none_or(|f| f.split(',').any(|t| !t.is_empty() && name.contains(t)))
}

/// Placeholder for a case skipped by `--only` (dropped from the report).
fn skipped(name: String) -> CaseResult {
    CaseResult { suite: "skip", name, ok: true, detail: String::new() }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match a.as_slice() {
        ["build", rest @ ..] => cmd_build(rest.contains(&"--release")).map(|_| ()),
        ["qemu", rest @ ..] => cmd_qemu(rest),
        ["test", "qemu", rest @ ..] => set_filter(rest).and_then(|_| cmd_test(true, false)),
        ["test", "vbox", rest @ ..] => set_filter(rest).and_then(|_| cmd_test(false, true)),
        ["test", "all", rest @ ..] => set_filter(rest).and_then(|_| cmd_test(true, true)),
        ["help"] | ["--help"] | ["-h"] | [] => {
            print!("{HELP}");
            Ok(())
        }
        _ => Err(format!("unknown command: {}\n\n{HELP}", args.join(" "))),
    };
    if let Err(e) = r {
        eprintln!("xtask: error: {e}");
        std::process::exit(1);
    }
}

struct Images {
    img: PathBuf,
    iso: PathBuf,
    /// The production image's content on an MBR disk (only for the `viceboot` stem).
    img_mbr: Option<PathBuf>,
}

fn make_images(kernel: &Path, dir: &Path, stem: &str) -> R<Images> {
    make_images_with(kernel, dir, stem, None)
}

fn make_images_with(kernel: &Path, dir: &Path, stem: &str, cmdline: Option<&str>) -> R<Images> {
    make_images_conf(kernel, dir, stem, image::limine_conf(cmdline)?)
}

fn make_images_conf(kernel: &Path, dir: &Path, stem: &str, conf: PathBuf) -> R<Images> {
    util::require_linux()?;
    let limine = limine::ensure()?;
    let selftest = util::cache().join("selftest.bin");
    image::write_selftest_module(&selftest)?;
    let ramdisk = util::cache().join("ramdisk.tar");
    let roms = image::write_ramdisk(&ramdisk)?;
    static NOTED: std::sync::Once = std::sync::Once::new();
    NOTED.call_once(|| {
        if roms.is_empty() {
            eprintln!("xtask: note: roms/ is empty, the ramdisk has no ROMs (see roms/README.md)");
        } else {
            eprintln!("xtask: ramdisk ROMs: {}", roms.join(" "));
        }
    });
    let p = image::Payload { kernel, limine: &limine, selftest: &selftest, ramdisk: &ramdisk, conf: &conf };
    let img = dir.join(format!("{stem}.img"));
    let iso = dir.join(format!("{stem}.iso"));
    image::build_img(&p, &img)?;
    image::build_iso(&p, &iso)?;
    // The MBR image: delivered (Windows gives its partition a drive letter,
    // ADR 0022), booted by the boot tests, and saved to by ktest-persist.
    let img_mbr = match stem {
        "viceboot" | "ktest-persist" => {
            let m = dir.join(format!("{stem}-mbr.img"));
            image::build_img_mbr(&p, &m)?;
            Some(m)
        }
        _ => None,
    };
    Ok(Images { img, iso, img_mbr })
}

fn cmd_build(release: bool) -> R<Images> {
    util::require_linux()?;
    let k = kernel::build(release, &[])?;
    let imgs = make_images(&k, &out(), "viceboot")?;
    eprintln!("xtask: built {} and {}", imgs.img.display(), imgs.iso.display());
    if let Some(m) = &imgs.img_mbr {
        eprintln!("xtask: built {} (MBR: the stick's partition gets a drive letter in Windows)", m.display());
    }
    // Same kernel with `cmdline: debug` (kernel log on screen) for real PCs: Windows
    // gives the stick's EFI system partition no drive letter, so limine.conf can't
    // simply be edited there.
    let dbg = make_images_with(&k, &out(), "viceboot-debug", Some("debug"))?;
    eprintln!("xtask: built {} and {} (debug: kernel log on screen)", dbg.img.display(), dbg.iso.display());
    // `cmdline: video-test`: the Phase 5 C64 test picture with key controls, for real screens.
    let vid = make_images_with(&k, &out(), "viceboot-video", Some("video-test"))?;
    eprintln!("xtask: built {} (video test picture)", vid.img.display());
    // `cmdline: debug input-echo`: kernel log, then every key, mouse and gamepad
    // event on screen (checks input hardware on a real PC without VICE).
    let inp = make_images_with(&k, &out(), "viceboot-input", Some("debug input-echo"))?;
    eprintln!("xtask: built {} (input echo)", inp.img.display());
    Ok(imgs)
}

fn cmd_qemu(flags: &[&str]) -> R<()> {
    let imgs = cmd_build(false)?;
    let fw = if flags.contains(&"--bios") { Fw::Bios } else { Fw::Uefi };
    let (media, image) = if flags.contains(&"--iso") { (Media::Iso, &imgs.iso) } else { (Media::Img, &imgs.img) };
    qemu::run_interactive(fw, media, image)
}

// ---------------------------------------------------------------- test suite

/// What a run must show on serial to count as a pass.
#[derive(Clone, Copy)]
enum Expect {
    /// Normal kernel: boot report matches the firmware, ends in PASS.
    Boot,
    /// In-kernel test binary: additionally all `#[test_case]`s ran ok.
    UnitTests,
    /// Harness self-check: a deliberately failing kernel must be reported as FAIL.
    MustFail,
    /// Normal kernel booted with `cmdline: debug`: on-screen log instead of the pattern.
    DebugConsole,
    /// Normal kernel with `cmdline: test-pattern`: the Phase 1 test pattern instead
    /// of VICE, drawn, read back and checked on the screenshot.
    TestPattern,
    /// Normal kernel with `cmdline: video-test hold-after=N`: the C64 test picture,
    /// changed by injected keys, then compared with the expected screen.
    VideoTest,
}

fn check_log(log: &str, fw: Fw, expect: Expect) -> Result<(), String> {
    let has = |s: &str| log.lines().any(|l| l.trim_end() == s);
    let starts = |p: &str| log.lines().any(|l| l.starts_with(p));
    let want_loader = format!("boot.loader: Limine {}", limine::VERSION);
    if !has(&want_loader) {
        return Err(format!("missing `{want_loader}`"));
    }
    let want_fw = format!("boot.firmware: {}", fw.kernel_name());
    if !has(&want_fw) {
        return Err(format!("missing `{want_fw}` (booted with the wrong firmware?)"));
    }
    match expect {
        Expect::Boot => {
            // Phase 1: what Limine hands over must be there and valid.
            for (prefix, what) in [
                ("boot.memmap: ", "memory map"),
                ("boot.rsdp: ok", "valid RSDP"),
                ("acpi.cpus: ", "ACPI MADT (CPU list)"),
                ("acpi.ioapic: ", "I/O APIC from the MADT"),
                ("time: ref=", "calibrated clock"),
                ("pci.dev: 00:00.0 ", "PCI host bridge at 00:00.0"),
                ("mem.reclaimed: true", "bootloader memory reclaimed"),
                // Test VMs have 4 CPUs (QEMU -smp 4, VirtualBox --cpus 4); all must come up.
                ("smp: 4 CPUs online of 4", "all 4 CPUs online"),
                ("boot.selftest_module: ok", "intact selftest module"),
                ("fs.mount: / ramfs", "ramdisk mounted at / (Phase 4a)"),
                ("video.mode: ", "video mode report (Phase 5)"),
                ("video.native: ", "native-resolution report (Phase 5)"),
                ("audio.out: ", "sound output report (Phase 6)"),
                ("net.ip: ", "network report (Phase 7)"),
                // Phase 9: straight into VICE; the kernel reports when READY is up.
                ("vice: start 1: x64sc ", "VICE started"),
                ("vice.ready: READY on screen ", "READY prompt reached (boot time)"),
                ("vice: screen ", "the screen layout after READY"),
            ] {
                if !starts(prefix) {
                    return Err(format!("no {what} (`{prefix}...`)"));
                }
            }
            // Phase 4b: booted from the disk image, the kernel finds its own partition
            // (through the SATA driver) and mounts the writable directories. From the
            // ISO there is nothing writable, and the kernel must say so.
            if starts("boot.media: type=disk partition=1 ") {
                for (prefix, what) in [
                    ("fs.mount: /config fat32", "/config on the boot partition"),
                    ("fs.mount: /disks fat32", "/disks on the boot partition"),
                    ("fs.mount: /logs fat32", "/logs on the boot partition"),
                ] {
                    if !starts(prefix) {
                        return Err(format!("no {what} (`{prefix}...`)"));
                    }
                }
                // GPT disks: by partition GUID; MBR sticks: by disk ID + partition number
                // (the cases that boot an MBR image require that one explicitly).
                if !log.lines().any(|l| {
                    l.starts_with("fs.boot-volume: ")
                        && (l.contains("found by partition GUID from Limine") || l.contains("found by MBR disk ID + partition number from Limine"))
                }) {
                    return Err("boot partition not identified by what Limine reported".into());
                }
            } else if starts("boot.media: type=optical") {
                if !starts("fs.boot-volume: none (booted from CD/ISO") {
                    return Err("ISO boot: no `fs.boot-volume: none (booted from CD/ISO...` line".into());
                }
            } else {
                return Err("no `boot.media: type=disk partition=1` or `type=optical` line".into());
            }
            // Negative control for the boot watchdog: a normal boot never shows it.
            if log.contains("VICEBOOT: boot stalled") {
                return Err("the boot watchdog fired on a normal boot".into());
            }
            // Review C4: the watchdog says whether it can work.
            if !log.contains("watchdog: active, ") {
                return Err("no `watchdog: active, ...` line (the boot watchdog can't measure time)".into());
            }
            if !has("VICEBOOT-RESULT: PASS") {
                return Err("no `VICEBOOT-RESULT: PASS`".into());
            }
        }
        Expect::UnitTests => {
            // Normal test binaries end with the summary line; expected-panic binaries
            // end with the panic handler's confirmation instead.
            let finished = starts("test result: ok.") || has("expected panic: ok, panic screen drawn");
            if !finished || !has("VICEBOOT-RESULT: PASS") {
                return Err("kernel tests did not all pass".into());
            }
        }
        Expect::VideoTest => {
            if !has("VICEBOOT-RESULT: PASS") || !log.contains("video: final screen ") {
                return Err("video-test did not report its final screen".into());
            }
        }
        Expect::TestPattern => {
            if !starts("boot.fb0.pattern: drawn, 0 readback mismatches") || !has("VICEBOOT-RESULT: PASS") {
                return Err("test pattern not drawn and read back".into());
            }
        }
        Expect::DebugConsole => {
            if !has("debug mode: on-screen log active, test pattern skipped") || !has("VICEBOOT-RESULT: PASS") {
                return Err("kernel did not report the debug-mode on-screen log".into());
            }
        }
        Expect::MustFail => {
            if !log.lines().any(|l| l.starts_with("VICEBOOT-RESULT: FAIL") && l.contains("selftest-fail")) {
                return Err("deliberately failing kernel was not reported as FAIL".into());
            }
        }
    }
    Ok(())
}

/// Phase 9c: type `PRINT 42` + RETURN on the booted C64 and read the result
/// from screen memory through VICE's binary monitor.
fn vice_keyboard_monitor_case(name: &str, fw: Fw, img: &Path, port: u16) -> CaseResult {
    let log_path = qemu::log_path(name);
    let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{port}-:6502");
    let extra = ["-netdev", netdev.as_str(), "-device", "virtio-net-pci,netdev=n0"];
    let t0 = Instant::now();
    let run = qemu::run_session(fw, img, &log_path, Duration::from_secs(60), name, &extra, "VICEBOOT-HOLD", |q| {
        for k in ["p", "r", "i", "n", "t", "spc", "4", "2", "ret"] {
            q.execute("send-key", serde_json::json!({ "keys": [{"type": "qcode", "data": k}] }))?;
            std::thread::sleep(Duration::from_millis(150));
        }
        std::thread::sleep(Duration::from_secs(1));
        // The monitor may need a moment (DHCP, listen socket): retry for 10 s.
        let addr = format!("127.0.0.1:{port}");
        let until = Instant::now() + Duration::from_secs(10);
        let mut mon = loop {
            match vicemon::Monitor::connect(&addr, Duration::from_secs(5)) {
                Ok(m) => break m,
                Err(e) if Instant::now() > until => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(500)),
            }
        };
        let mem = mon.read_memory(0x0400, 0x07E7)?;
        mon.exit()?;
        Ok(vicemon::screen_text(&mem))
    });
    let (ok, detail) = match run {
        Err(e) => (false, e),
        Ok((_, Err(e))) => (false, format!("{e} (log: {})", log_path.display())),
        Ok((_, Ok(rows))) => {
            let typed = rows.iter().position(|r| r == "PRINT 42");
            match typed {
                Some(i) if rows.get(i + 1).map(String::as_str) == Some(" 42") => {
                    (true, format!("{:.1} s; typed `PRINT 42`, the monitor read ` 42` on row {} of the C64 screen", t0.elapsed().as_secs_f64(), i + 2))
                }
                _ => (false, format!("screen over the monitor doesn't show PRINT 42 / 42: {:?}", rows.iter().filter(|r| !r.is_empty()).collect::<Vec<_>>())),
            }
        }
    };
    CaseResult { suite: "qemu", name: name.to_string(), ok, detail }
}

/// VICE's text monitor over telnet (TCP 6510): switched on in the settings
/// menu as a user would (F12 > Network > Telnet monitor), then a memory dump
/// of the C64 screen from the host.
fn vice_text_monitor_case(name: &str, fw: Fw, img: &Path, port: u16) -> CaseResult {
    use std::io::{Read, Write};
    let log_path = qemu::log_path(name);
    let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{port}-:6510");
    let extra = ["-netdev", netdev.as_str(), "-device", "virtio-net-pci,netdev=n0"];
    let t0 = Instant::now();
    let run = qemu::run_session(fw, img, &log_path, Duration::from_secs(60), name, &extra, "VICEBOOT-HOLD", |q| {
        let key = |q: &mut qmp::Qmp, k: &str| -> R<()> {
            q.execute("send-key", serde_json::json!({ "keys": [{"type": "qcode", "data": k}] }))?;
            std::thread::sleep(Duration::from_millis(150));
            Ok(())
        };
        std::thread::sleep(Duration::from_secs(2));
        key(q, "f12")?;
        std::thread::sleep(Duration::from_secs(1));
        // Main menu row 9 = Network; eight rows down = Telnet monitor (IP
        // address, Address from, Static address, Gateway, DNS servers, Save,
        // Binary monitor, Monitor address; separators and titles are
        // skipped); F12 closes the menu.
        for k in ["down"; 9].into_iter().chain(["ret"]).chain(["down"; 8]).chain(["ret", "f12"]) {
            key(q, k)?;
        }
        let addr = format!("127.0.0.1:{port}");
        let until = Instant::now() + Duration::from_secs(10);
        let mut out = Vec::new();
        loop {
            // QEMU's forwarding accepts the connection even when nothing
            // listens in the guest (then it closes at once): retry until the
            // monitor answers.
            if let Ok(mut c) = std::net::TcpStream::connect(&addr) {
                c.set_read_timeout(Some(Duration::from_secs(3))).map_err(|e| e.to_string())?;
                if c.write_all(b"m 0400 0427\n").is_ok() {
                    let mut buf = [0u8; 1024];
                    while let Ok(n) = c.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        out.extend_from_slice(&buf[..n]);
                        if String::from_utf8_lossy(&out).contains(">C:0420") {
                            break;
                        }
                    }
                    let _ = c.write_all(b"x\n");
                }
                if !out.is_empty() {
                    break;
                }
            }
            if Instant::now() > until {
                return Err("no answer from the telnet monitor on TCP 6510".to_string());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    });
    let (ok, detail) = match run {
        Err(e) => (false, e),
        Ok((_, Err(e))) => (false, format!("{e} (log: {})", log_path.display())),
        Ok((_, Ok(text))) => {
            let rows: Vec<&str> = text.lines().filter(|l| l.contains(">C:04")).collect();
            if rows.len() >= 3 {
                (true, format!("{:.1} s; menu switched it on, `m 0400 0427` over telnet: {:?}", t0.elapsed().as_secs_f64(), rows[0].trim()))
            } else {
                (false, format!("unexpected monitor answer: {text:?}"))
            }
        }
    };
    CaseResult { suite: "qemu", name: name.to_string(), ok, detail }
}

/// ADR 0023: the sound card settings in the Audio menu reach the codec. QEMU
/// gets two codecs on one controller (`hda-output` at address 0, `hda-micro`
/// at 1), so there are two outputs and the "Output jack" item appears. Mute is
/// toggled, then the second output chosen; the kernel logs each change.
fn vice_audio_menu_case(name: &str, fw: Fw, img: &Path) -> CaseResult {
    let log_path = qemu::log_path(name);
    let extra = [
        "-audiodev",
        "none,id=snd0",
        "-device",
        "intel-hda,id=hda",
        "-device",
        "hda-output,audiodev=snd0,bus=hda.0,cad=0",
        "-device",
        "hda-micro,audiodev=snd0,bus=hda.0,cad=1",
    ];
    let t0 = Instant::now();
    let run = qemu::run_session(fw, img, &log_path, Duration::from_secs(60), name, &extra, "VICEBOOT-HOLD", |q| {
        let key = |q: &mut qmp::Qmp, k: &str| -> R<()> {
            q.execute("send-key", serde_json::json!({ "keys": [{"type": "qcode", "data": k}] }))?;
            std::thread::sleep(Duration::from_millis(150));
            Ok(())
        };
        std::thread::sleep(Duration::from_secs(2));
        key(q, "f12")?;
        std::thread::sleep(Duration::from_secs(1));
        // Main menu row 7 = Audio; row 3 = Mute sound card; row 4 = Output
        // jack, whose row 2 is the second output; F12 closes the menu.
        let keys = ["down"; 7].into_iter().chain(["ret", "down", "down", "down", "ret", "down", "ret", "down", "down", "ret", "f12"]);
        for k in keys {
            key(q, k)?;
        }
        std::thread::sleep(Duration::from_secs(2));
        Ok(())
    });
    let (ok, detail) = match run {
        Err(e) => (false, e),
        Ok((_, Err(e))) => (false, format!("{e} (log: {})", log_path.display())),
        Ok((log, Ok(()))) => {
            let paths: Vec<&str> = log.lines().filter(|l| l.starts_with("audio.path: ")).collect();
            let settings: Vec<&str> = log.lines().filter(|l| l.starts_with("audio.settings: ")).collect();
            let want = ["audio.settings: volume 100 %, mute on, output all", "audio.settings: volume 100 %, mute on, output codec 1 pin "];
            if paths.len() != 2 {
                (false, format!("want 2 output paths (two codecs), got {paths:?}"))
            } else if settings.len() != 2 || !settings.iter().zip(want).all(|(s, w)| s.starts_with(w)) {
                (false, format!("menu changes reached the kernel as {settings:?}, want {want:?}"))
            } else {
                (true, format!("{:.1} s; {}; {}", t0.elapsed().as_secs_f64(), paths.join(", "), settings.join(", ")))
            }
        }
    };
    CaseResult { suite: "qemu", name: name.to_string(), ok, detail }
}

/// Phase 10 (ADR 0019): the settings menu end to end. F12 over QMP (PS/2)
/// opens it: the screen must be the main menu exactly as x64sc draws it on
/// Linux; STOP (Esc) closes it and VICE's start screen comes back.
fn vice_settings_menu_case(name: &str, fw: Fw, img: &Path) -> CaseResult {
    let log_path = qemu::log_path(name);
    let live = cache().join("serial").join(format!("{name}.log"));
    let (menu_png, back_png) = (qemu::png_path(&format!("{name}-menu")), qemu::png_path(&format!("{name}-back")));
    let refs = vice::x64sc().and_then(|x| vice::ui_reference_frames(&x));
    let main = match refs.map(|r| r.into_iter().find(|(n, _, _)| n == "main").map(|(_, _, f)| f)) {
        Ok(Some(f)) => f,
        Ok(None) => return CaseResult { suite: "qemu", name: name.to_string(), ok: false, detail: "no `main` menu reference".into() },
        Err(e) => return CaseResult { suite: "qemu", name: name.to_string(), ok: false, detail: e },
    };
    let start = match vice_reference() {
        Ok(f) => f,
        Err(e) => return CaseResult { suite: "qemu", name: name.to_string(), ok: false, detail: e },
    };
    let t0 = Instant::now();
    let key = |q: &mut qmp::Qmp, k: &str| q.execute("send-key", serde_json::json!({ "keys": [{"type": "qcode", "data": k}] })).map(|_| ());
    // Retries a screenshot check for up to `secs` seconds (frames arrive at 50 Hz,
    // the guest may be busy).
    let settle = |q: &mut qmp::Qmp, png: &Path, secs: u64, check: &dyn Fn(&Path, &str) -> R<String>| -> R<String> {
        let until = Instant::now() + Duration::from_secs(secs);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            q.screendump_png(png)?;
            let log = std::fs::read_to_string(&live).unwrap_or_default();
            match check(png, &log) {
                Ok(s) => return Ok(s),
                Err(e) if Instant::now() > until => return Err(e),
                Err(_) => {}
            }
        }
    };
    let run = qemu::run_session(fw, img, &log_path, Duration::from_secs(60), name, &[], "VICEBOOT-HOLD", |q| {
        settle(q, &back_png, 20, &|p, l| screenshot::check_vice_screen(p, l, &start)).map_err(|e| format!("before F12: {e}"))?;
        key(q, "f12")?;
        let n = settle(q, &menu_png, 10, &|p, l| screenshot::check_vice_frame(p, l, &main, false).map(|n| n.to_string())).map_err(|e| format!("after F12: {e}"))?;
        key(q, "esc")?;
        settle(q, &back_png, 10, &|p, l| screenshot::check_vice_screen(p, l, &start)).map_err(|e| format!("after STOP: {e}"))?;
        Ok(n)
    });
    let (ok, detail) = match run {
        Err(e) => (false, e),
        Ok((_, Err(e))) => (false, format!("{e} (screens: {}, {})", menu_png.display(), back_png.display())),
        Ok((_, Ok(n))) => (true, format!("{:.1} s; F12: main menu as on Linux ({n} pixels); STOP: start screen back", t0.elapsed().as_secs_f64())),
    };
    CaseResult { suite: "qemu", name: name.to_string(), ok, detail }
}

/// VICE's start screen as x64sc renders it on Linux (Phase 9 boot checks).
fn vice_reference() -> R<Vec<u8>> {
    static REF: std::sync::OnceLock<Result<Vec<u8>, String>> = std::sync::OnceLock::new();
    REF.get_or_init(|| vice::x64sc().and_then(|x| vice::reference_frame(&x)).and_then(|f| f.ok_or_else(|| "no C64 ROMs in roms/: no VICE reference frame".to_string())))
        .clone()
}

struct CaseResult {
    suite: &'static str,
    name: String,
    ok: bool,
    detail: String,
}

fn fw_tag(fw: Fw) -> &'static str {
    if fw == Fw::Uefi { "uefi" } else { "bios" }
}
fn media_tag(m: Media) -> &'static str {
    match m {
        Media::Iso => "iso",
        Media::UsbStick => "usb",
        _ => "img",
    }
}

fn run_qemu_case(name: String, fw: Fw, media: Media, image: &Path, expect: Expect) -> R<CaseResult> {
    run_qemu_case_with(name, fw, media, image, expect, &[], &[])
}

/// Like `run_qemu_case`, with extra QEMU arguments and serial lines that must appear
/// (proves the machine variation took the intended code path).
fn run_qemu_case_with(
    name: String,
    fw: Fw,
    media: Media,
    image: &Path,
    expect: Expect,
    extra: &[&str],
    must_contain: &[&str],
) -> R<CaseResult> {
    run_qemu_case_full(name, fw, media, image, expect, extra, must_contain, &[])
}

/// Like `run_qemu_case_with`, plus input injection at kernel-announced moments.
#[allow(clippy::too_many_arguments)]
fn run_qemu_case_full(
    name: String,
    fw: Fw,
    media: Media,
    image: &Path,
    expect: Expect,
    extra: &[&str],
    must_contain: &[&str],
    interactions: &[qemu::Interaction],
) -> R<CaseResult> {
    if !selected(&name) {
        return Ok(skipped(name));
    }
    let log_path = qemu::log_path(&name);
    let png = qemu::png_path(&name);
    let _ = std::fs::remove_file(&png);
    // Boot: screenshot required and checked against the test pattern.
    // UnitTests: a screenshot is taken if the binary holds after PASS (expected-panic
    // binaries do, so the panic screen is kept in out/test/); ordinary test binaries
    // leave through isa-debug-exit before that.
    let want_shot = matches!(expect, Expect::Boot | Expect::DebugConsole | Expect::VideoTest | Expect::TestPattern);
    let take_shot = matches!(expect, Expect::Boot | Expect::UnitTests | Expect::DebugConsole | Expect::VideoTest | Expect::TestPattern);
    // The testprogs accuracy check starts VICE 66 times.
    let limit = Duration::from_secs(if name.starts_with("ktest-testprogs") { 600 } else { 60 });
    let o = qemu::run_headless(fw, media, image, &log_path, limit, &name, take_shot.then_some(png.as_path()), extra, interactions)?;
    // Held runs are stopped by QMP `quit` (exit 0); others leave through isa-debug-exit.
    let want_code = match expect {
        Expect::Boot | Expect::DebugConsole | Expect::VideoTest | Expect::TestPattern => 0,
        Expect::UnitTests if o.screenshot.is_some() => 0,
        Expect::UnitTests => qemu::EXIT_PASS,
        Expect::MustFail => qemu::EXIT_FAIL,
    };
    let mut problems = Vec::new();
    if o.timed_out {
        problems.push("timed out after 60 s".to_string());
    } else if o.exit_code != Some(want_code) {
        problems.push(format!("exit code {:?}, want {want_code}", o.exit_code));
    }
    if let Err(e) = check_log(&o.log, fw, expect) {
        problems.push(e);
    }
    if let Some(e) = &o.interaction_error {
        problems.push(format!("input injection failed {e}"));
    } else if o.interactions_done < interactions.len() {
        problems.push(format!("only {} of {} input injections happened (marker not printed?)", o.interactions_done, interactions.len()));
    }
    for want in must_contain {
        if !o.log.contains(want) {
            problems.push(format!("expected `{want}` in the log"));
        }
    }
    let mut shot_note = String::new();
    if !want_shot {
        match &o.screenshot {
            Some(Ok(p)) => {
                shot_note = format!(", screen saved: {}", p.display());
                // Phase 5: the video test leaves its picture up; it must match the
                // expected screen exactly.
                if o.log.contains("video: final screen ") {
                    match screenshot::check_video_screen(p, &o.log) {
                        Ok(s) => shot_note = format!(", {s}"),
                        Err(e) => problems.push(format!("{e} ({})", p.display())),
                    }
                }
            }
            Some(Err(e)) => problems.push(format!("screenshot failed: {e}")),
            None => {}
        }
    } else {
        match o.screenshot {
            None => problems.push("no screenshot taken (no PASS line?)".into()),
            Some(Err(e)) => problems.push(format!("screenshot failed: {e}")),
            Some(Ok(p)) => match if matches!(expect, Expect::DebugConsole) {
                screenshot::check_debug_console(&p, &o.log)
            } else if matches!(expect, Expect::VideoTest) {
                screenshot::check_video_screen(&p, &o.log)
            } else if matches!(expect, Expect::TestPattern) {
                screenshot::check_test_pattern(&p, &o.log)
            } else {
                vice_reference().and_then(|r| screenshot::check_vice_screen(&p, &o.log, &r))
            } {
                Ok(s) => shot_note = format!(", {s}"),
                Err(e) => problems.push(format!("{e} ({})", p.display())),
            },
        }
    }
    let ok = problems.is_empty();
    let detail = if ok {
        format!("{:.1} s{shot_note}", o.elapsed.as_secs_f64())
    } else {
        format!("{} (log: {})", problems.join("; "), log_path.display())
    };
    Ok(CaseResult { suite: "qemu", name, ok, detail })
}

/// Harness self-check: the screenshot comparison must reject a wrong picture.
fn screenshot_checker_rejects_wrong_image(good_png: &Path, log: &str) -> CaseResult {
    let name = "harness-rejects-wrong-screenshot".to_string();
    let result = (|| -> R<()> {
        let img = screenshot::Image::load_png(good_png)?;
        let bad = out().join("test/harness-black.png");
        let f = std::fs::File::create(&bad).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.width, img.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&vec![0u8; (img.width * img.height * 3) as usize]).map_err(|e| e.to_string())?;
        drop(w);
        match screenshot::check_vice_screen(&bad, log, &vice_reference()?) {
            Ok(_) => Err("an all-black screenshot was accepted".into()),
            Err(_) => Ok(()),
        }
    })();
    match result {
        Ok(()) => CaseResult { suite: "qemu", name, ok: true, detail: "all-black screenshot rejected".into() },
        Err(e) => CaseResult { suite: "qemu", name, ok: false, detail: e },
    }
}

/// Extra QEMU devices a test binary needs (Phase 3).
/// Phase 4b: boot `tests/persist.rs` twice from one writable copy of its image.
/// Boot 1 writes, boot 2 must find it; mtools and fsck.fat check the image after
/// each boot (the host tools are the reference for "really on the disk").
fn persist_case(fw: Fw, img: &Path, mbr: bool) -> R<CaseResult> {
    let name = format!("ktest-persist-{}{}", fw_tag(fw), if mbr { "-mbr" } else { "" });
    // The FAT32 partition starts at sector 2048 on both; it ends before the
    // backup GPT (33 sectors) on GPT, at the end of the disk on MBR.
    let part_end: usize = if mbr { 262_144 } else { 262_111 };
    if !selected(&name) {
        return Ok(skipped(name));
    }
    let disk = out().join("test").join(format!("{name}-rw.img"));
    util::copy(img, &disk)?;
    let mut problems = Vec::new();
    let part = format!("{}@@{}", disk.display(), 2048 * 512);
    let host_read = |p: &str| -> R<String> {
        let o = std::process::Command::new("mtype").env("MTOOLS_SKIP_CHECK", "1").args(["-i", &part, p]).output().map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(format!("mtype {p}: {}", String::from_utf8_lossy(&o.stderr)));
        }
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let fsck = || -> R<()> {
        let vol = cache().join(format!("{name}.fat"));
        let data = std::fs::read(&disk).map_err(|e| e.to_string())?;
        std::fs::write(&vol, &data[2048 * 512..part_end * 512]).map_err(|e| e.to_string())?;
        let o = std::process::Command::new("fsck.fat").arg("-n").arg(&vol).output().map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&vol);
        if o.status.success() { Ok(()) } else { Err(format!("fsck.fat: {}", String::from_utf8_lossy(&o.stdout).lines().take(6).collect::<Vec<_>>().join(" / "))) }
    };
    // The first kernel line may follow the harness's "test name ... " on the same line.
    let token_after = |log: &str, marker: &str| log.lines().find_map(|l| l.find(marker).map(|i| l[i + marker.len()..].trim().to_string()));
    let mut detail = String::new();
    for boot in 1..=2 {
        let case = format!("{name}-boot{boot}");
        let log_path = qemu::log_path(&case);
        let o = qemu::run_headless(fw, Media::ImgWritable, &disk, &log_path, Duration::from_secs(60), &case, None, &[], &[])?;
        if o.timed_out || o.exit_code != Some(qemu::EXIT_PASS) {
            problems.push(format!("boot {boot}: exit {:?}{}", o.exit_code, if o.timed_out { " (timeout)" } else { "" }));
        }
        if let Err(e) = check_log(&o.log, fw, Expect::UnitTests) {
            problems.push(format!("boot {boot}: {e}"));
        }
        let expect_tok = if boot == 1 {
            token_after(&o.log, "persist: wrote ")
        } else {
            let found = token_after(&o.log, "persist: found ");
            let written = token_after(&std::fs::read_to_string(qemu::log_path(&format!("{name}-boot1"))).unwrap_or_default(), "persist: wrote ");
            if found.is_none() || found != written {
                problems.push(format!("boot 2 found {found:?}, boot 1 wrote {written:?}"));
            }
            token_after(&o.log, "persist: replaced with ")
        };
        match (expect_tok, host_read("::/config/persist.txt")) {
            (Some(t), Ok(h)) if h == t => detail.push_str(&format!("boot {boot}: {t} on disk; ")),
            (t, h) => problems.push(format!("boot {boot}: kernel says {t:?}, mtools reads {h:?}")),
        }
        if let Err(e) = fsck() {
            problems.push(format!("after boot {boot}: {e}"));
        }
    }
    let _ = std::fs::remove_file(&disk);
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("{detail}fsck clean") }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: problems.join("; ") }
    })
}

/// Boot watchdog (docs/issues/black-screen-laptop-vega.md, ADR 0026):
/// `test.stall=net` stops the boot CPU with interrupts off as it enters the
/// network step; CPU 1's watchdog must put the stall screen up (title naming
/// the step, the kernel log below) and say so on serial.
fn watchdog_case(fw: Fw, img: &Path) -> R<CaseResult> {
    let name = format!("watchdog-stall-{}", fw_tag(fw));
    if !selected(&name) {
        return Ok(skipped(name));
    }
    let png = qemu::png_path(&name);
    let _ = std::fs::remove_file(&png);
    let p = png.clone();
    let r = qemu::run_session(fw, img, &qemu::log_path(&name), Duration::from_secs(40), &name, &[], "watchdog: stall screen", move |q| q.screendump_png(&p));
    let (log, shot) = match r {
        Ok(x) => x,
        Err(e) => return Ok(CaseResult { suite: "qemu", name, ok: false, detail: e }),
    };
    let mut problems = Vec::new();
    for want in [
        "watchdog: active, ",
        "watchdog.test: stalling in step net with interrupts off",
        "VICEBOOT: boot stalled after step audio (in net) at ",
        // Review C4: the screen's timeline says what 0 ms means.
        "watchdog: Steps started at (ms, 0 = before the clock was calibrated): smp 0, fb+acpi 0, clock 0, apic ",
        "watchdog: stall screen drawn",
    ] {
        if !log.contains(want) {
            problems.push(format!("log lacks {want:?}"));
        }
    }
    let screen = shot.and_then(|_| screenshot::check_stall_screen(&png, &log));
    match &screen {
        Ok(_) => {}
        Err(e) => problems.push(e.clone()),
    }
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("{}; {}", log.lines().find(|l| l.starts_with("VICEBOOT: boot stalled")).unwrap_or(""), screen.unwrap_or_default()) }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: problems.join("; ") }
    })
}

/// Review N4: two NICs on separate user-mode NATs. After the first DHCP lease
/// the active NIC's link goes down (QMP `set_link`); after 5 s the stack
/// drops the address, switches to the other NIC and gets a new lease there.
fn failover_case(fw: Fw, img: &Path) -> R<CaseResult> {
    let name = format!("net-failover-{}", fw_tag(fw));
    if !selected(&name) {
        return Ok(skipped(name));
    }
    let extra = ["-netdev", "user,id=n0", "-device", "virtio-net-pci,netdev=n0,id=nic0", "-netdev", "user,id=n1", "-device", "e1000,netdev=n1,id=nic1"];
    let live = cache().join("serial").join(format!("{name}.log"));
    let t0 = Instant::now();
    let r = qemu::run_session(fw, img, &qemu::log_path(&name), Duration::from_secs(60), &name, &extra, "net: dhcp lease ", |q| {
        let log = std::fs::read_to_string(&live).unwrap_or_default();
        let first = log.lines().find(|l| l.starts_with("net: dhcp lease ")).ok_or("no lease line")?.to_string();
        let (id, other) = if first.ends_with(" on e1000-0") { ("nic1", "virtio") } else if first.contains(" on virtio") { ("nic0", "e1000") } else { return Err(format!("lease on an unexpected device: {first}")) };
        // A short outage (2 s, under the 5 s grace) keeps the address.
        q.execute("set_link", serde_json::json!({ "name": id, "up": false }))?;
        std::thread::sleep(Duration::from_secs(2));
        q.execute("set_link", serde_json::json!({ "name": id, "up": true }))?;
        std::thread::sleep(Duration::from_secs(4));
        let log = std::fs::read_to_string(&live).unwrap_or_default();
        let flap: Vec<&str> = log.lines().skip_while(|l| *l != first).filter(|l| l.starts_with("net: ")).collect();
        if flap.iter().any(|l| l.contains(" dropped at ") || l.contains("switching")) || !flap.iter().any(|l| l.contains(" link up at ")) {
            return Err(format!("2 s link flap: {flap:?}"));
        }
        let mark = flap.last().map(|l| l.to_string()).unwrap_or(first.clone());
        q.execute("set_link", serde_json::json!({ "name": id, "up": false }))?;
        let down = Instant::now();
        loop {
            let log = std::fs::read_to_string(&live).unwrap_or_default();
            let after: Vec<&str> = log.lines().skip_while(|l| *l != mark).skip(1).collect();
            if let Some(l) = after.iter().find(|l| l.starts_with("net: dhcp lease ") && l.contains(&format!(" on {other}"))) {
                return Ok((first.clone(), l.to_string(), down.elapsed()));
            }
            if down.elapsed() > Duration::from_secs(25) {
                return Err(format!("no new lease on {other} 25 s after the link went down: {:?}", after.iter().filter(|l| l.starts_with("net: ")).collect::<Vec<_>>()));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    let (log, first, second, took) = match r {
        Ok((log, Ok((a, b, t)))) => (log, a, b, t),
        Ok((_, Err(e))) | Err(e) => return Ok(CaseResult { suite: "qemu", name, ok: false, detail: e }),
    };
    let mut problems = Vec::new();
    for want in ["net: address 10.0.2.15/24 dropped at ", "has no link, ", ": switching at "] {
        if !log.contains(want) {
            problems.push(format!("log lacks {want:?}"));
        }
    }
    if took < Duration::from_secs(5) {
        problems.push(format!("switched after {:.1} s, before the 5 s grace", took.as_secs_f64()));
    }
    if log.contains("VICEBOOT: boot stalled") {
        problems.push("boot stalled".into());
    }
    let ok = problems.is_empty();
    let detail = if ok { format!("{:.1} s; {first} -> 2 s flap kept it -> link down -> {second} after {:.1} s", t0.elapsed().as_secs_f64(), took.as_secs_f64()) } else { problems.join("; ") };
    Ok(CaseResult { suite: "qemu", name, ok, detail })
}

/// `nonet` (ADR 0026): with a virtio NIC attached, no network device is
/// registered, the network says it is off, and VICE still reaches READY.
/// Writes `data` to `path` (e.g. `config/network.conf`) on the boot
/// partition of a built image (FAT32 from sector 2048), with mtools.
fn seed_boot_file(img: &Path, path: &str, data: &[u8]) -> R<()> {
    let part = format!("{}@@{}", img.display(), 2048 * 512);
    let tmp = cache().join("seed-boot-file.tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    if let Some((dir, _)) = path.rsplit_once('/') {
        // `-D s`: skip when the folder exists (mmd asks on the terminal
        // otherwise, and a test run hangs there); stdin closed for the same reason.
        let _ = std::process::Command::new("mmd").env("MTOOLS_SKIP_CHECK", "1").args(["-D", "s", "-i", &part, &format!("::/{dir}")]).stdin(std::process::Stdio::null()).output();
    }
    let o = std::process::Command::new("mcopy").env("MTOOLS_SKIP_CHECK", "1").args(["-o", "-i", &part]).arg(&tmp).stdin(std::process::Stdio::null()).arg(format!("::/{path}")).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!("mcopy {path}: {}", String::from_utf8_lossy(&o.stderr)));
    }
    Ok(())
}

/// A wrong, untrusted TSC frequency (`test.tsc.khz=6000`): the boot must
/// reach READY without the stall screen, the watchdog counting timer ticks.
fn bad_tsc_case(fw: Fw, img: &Path) -> R<CaseResult> {
    let name = format!("watchdog-bad-tsc-{}", fw_tag(fw));
    let r = qemu::run_session(fw, img, &qemu::log_path(&name), Duration::from_secs(40), &name, &[], "vice.ready: READY", |_| {
        // VICE's first frame came; give a mistimed watchdog its chance anyway.
        std::thread::sleep(Duration::from_secs(10));
        Ok(())
    });
    let log = match r {
        Ok((log, Ok(()))) => log,
        Ok((_, Err(e))) | Err(e) => return Ok(CaseResult { suite: "qemu", name, ok: false, detail: e }),
    };
    let mut problems = Vec::new();
    for want in ["tsc=6000 kHz", "untrusted: test.tsc.khz", "watchdog: active, ", "counted in timer ticks", "vice.ready: READY"] {
        if !log.contains(want) {
            problems.push(format!("log lacks {want:?}"));
        }
    }
    if log.contains("VICEBOOT: boot stalled") {
        problems.push("the watchdog fired on a normal boot".into());
    }
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("no stall screen 10 s after READY; {}", log.lines().find(|l| l.starts_with("vice.ready:")).unwrap_or("")) }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: problems.join("; ") }
    })
}

fn nonet_case(fw: Fw, img: &Path) -> R<CaseResult> {
    let name = format!("nonet-{}", fw_tag(fw));
    if !selected(&name) {
        return Ok(skipped(name));
    }
    let extra = ["-netdev", "user,id=n0", "-device", "virtio-net-pci,netdev=n0"];
    let r = qemu::run_session(fw, img, &qemu::log_path(&name), Duration::from_secs(40), &name, &extra, "vice.ready: READY", |_| Ok(()));
    let log = match r {
        Ok((log, Ok(()))) => log,
        Ok((_, Err(e))) | Err(e) => return Ok(CaseResult { suite: "qemu", name, ok: false, detail: e }),
    };
    let mut problems = Vec::new();
    for want in ["net: off: nonet on the command line", "net.ip: - off (nonet", "pci.quiesce: ", "vice.ready: READY"] {
        if !log.contains(want) {
            problems.push(format!("log lacks {want:?}"));
        }
    }
    for unwanted in ["net.dev: ", "net: dhcp lease", "VICEBOOT: boot stalled"] {
        if log.contains(unwanted) {
            problems.push(format!("log has {unwanted:?}"));
        }
    }
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("{}; {}", log.lines().find(|l| l.starts_with("net: off:")).unwrap_or(""), log.lines().find(|l| l.starts_with("vice.ready:")).unwrap_or("")) }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: problems.join("; ") }
    })
}

/// ADR 0025 addendum 7: the receive acceptance test end to end. QEMU gets a
/// virtio NIC on a UDP socket backend; `tools/rx_blaster.py --qemu` sends its
/// frames there as raw Ethernet broadcasts (steady 1000/s for 3 s, a burst of
/// 100 (virtio has 128 receive buffers and no overrun counter), the end
/// marker). The kernel must count every frame whole and log
/// `rxtest: PASS`. (The r8169-only counters, guard page and descriptor
/// unavailable, stay 0 on virtio.)
fn rxtest_case(fw: Fw, img: &Path) -> R<CaseResult> {
    let name = format!("ktest-rxtest-{}", fw_tag(fw));
    if !selected(&name) {
        return Ok(skipped(name));
    }
    // Ports per firmware, so parallel cases do not collide.
    let (qemu_port, peer_port) = if fw == Fw::Uefi { (47181, 47182) } else { (47183, 47184) };
    let netdev = format!("socket,id=n0,udp=127.0.0.1:{peer_port},localaddr=127.0.0.1:{qemu_port}");
    let extra = ["-netdev", netdev.as_str(), "-device", "virtio-net-pci,netdev=n0"];
    let blaster = util::root().join("tools").join("rx_blaster.py");
    // Start the sender with a delay (boot + VICE start take a few seconds).
    let child = std::process::Command::new("bash")
        .arg("-c")
        .arg(format!("sleep 6 && python3 {b} --qemu 127.0.0.1:{qemu_port} --rate 1000 --seconds 3 --burst 100 && (timeout -s INT 7 python3 {b} --loop --qemu 127.0.0.1:{qemu_port} --rate 500; true)", b = blaster.display()))
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let log_path = qemu::log_path(&name);
    let o = qemu::run_headless(fw, Media::Img, img, &log_path, Duration::from_secs(25), &name, None, &extra, &[]);
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let o = o?;
    let log = o.log.clone();
    let mut problems = Vec::new();
    if !out.status.success() {
        problems.push(format!("rx_blaster failed: {}", String::from_utf8_lossy(&out.stdout).trim()));
    }
    // --loop (ADR 0025 addendum 8): status lines every 5 s count the stream.
    let stream_ok = log.lines().any(|l| {
        l.starts_with("rxtest: status at")
            && l.split("stream received ").nth(1).and_then(|t| t.split(' ').next()).and_then(|n| n.parse::<u64>().ok()).is_some_and(|n| n >= 500)
            && l.contains(", corrupt 0,")
    });
    if !stream_ok {
        problems.push("no rxtest status line with >= 500 stream frames received and none corrupt".into());
    }
    for want in ["rxtest: steady: 3000 sent, ok 3000, corrupt 0, duplicate 0, missing 0", "rxtest: burst: 100 sent, ok 100, corrupt 0, duplicate 0, missing 0", "rxtest: PASS"] {
        if !log.contains(want) {
            problems.push(format!("log lacks {want:?}"));
        }
    }
    let result: Vec<&str> = log.lines().filter(|l| l.contains("rxtest:")).collect();
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("{}", result.iter().skip(1).take(2).copied().collect::<Vec<_>>().join(" / ")) }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: format!("{}; {}", problems.join("; "), result.join(" / ")) }
    })
}

/// ADR 0025: the normal image saves the kernel log to `/logs/kernel.log` on its
/// boot partition (so the owner can send it like `vice.log`). Boot a writable
/// copy of the MBR image with a network card for 35 s, then read the file
/// with mtools: it must hold the IOMMU line, the network report (DHCP lease, frame counters)
/// and the save lines; fsck.fat must find the FAT clean.
fn kernel_log_case(fw: Fw, mbr_img: &Path) -> R<CaseResult> {
    let name = format!("boot-kernel-log-{}", fw_tag(fw));
    if !selected(&name) {
        return Ok(skipped(name));
    }
    let disk = out().join("test").join(format!("{name}-rw.img"));
    util::copy(mbr_img, &disk)?;
    // An emulated Intel IOMMU (ACPI DMAR): kernel/src/iommu.rs reads it; the
    // network must work with it present.
    let extra = ["-device", "intel-iommu", "-netdev", "user,id=n0", "-device", "virtio-net-pci,netdev=n0"];
    let log_path = qemu::log_path(&name);
    let o = qemu::run_headless(fw, Media::ImgWritable, &disk, &log_path, Duration::from_secs(35), &name, None, &extra, &[])?;
    let part = format!("{}@@{}", disk.display(), 2048 * 512);
    let read = std::process::Command::new("mtype").env("MTOOLS_SKIP_CHECK", "1").args(["-i", &part, "::/logs/kernel.log"]).output().map_err(|e| e.to_string())?;
    let mut problems = Vec::new();
    if !o.timed_out {
        problems.push(format!("the normal image stopped by itself (exit {:?})", o.exit_code));
    }
    let text = String::from_utf8_lossy(&read.stdout).into_owned();
    if !read.status.success() {
        problems.push(format!("no /logs/kernel.log on the disk: {}", String::from_utf8_lossy(&read.stderr).trim()));
    }
    for want in ["iommu: unit ", "vice: start 1", "net: dhcp lease 10.0.2.15/24", "net.stack: frames in ", "klog: saving to /logs/kernel.log", "(VICE starts)", "(network event)", "(scheduled)"] {
        if read.status.success() && !text.contains(want) {
            problems.push(format!("kernel.log lacks {want:?}"));
        }
    }
    let vol = cache().join(format!("{name}.fat"));
    let data = std::fs::read(&disk).map_err(|e| e.to_string())?;
    std::fs::write(&vol, &data[2048 * 512..]).map_err(|e| e.to_string())?;
    let f = std::process::Command::new("fsck.fat").arg("-n").arg(&vol).output().map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&vol);
    if !f.status.success() {
        problems.push(format!("fsck.fat: {}", String::from_utf8_lossy(&f.stdout).lines().take(6).collect::<Vec<_>>().join(" / ")));
    }
    let _ = std::fs::remove_file(&disk);
    let saves = text.matches("klog: saving to").count();
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("/logs/kernel.log: {} bytes, {saves} saves, lease and frame counters in it; fsck clean", text.len()) }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: problems.join("; ") }
    })
}

/// NIC models the network test runs on (Phase 7): (firmware, QEMU device).
/// `ktest-net-static-uefi` (virtio with `net=static:` instead of DHCP) is extra.
const NET_MODELS: &[(Fw, &str)] = &[
    (Fw::Bios, "virtio-net-pci"),
    (Fw::Uefi, "virtio-net-pci"),
    // Intel e1000 family (Phase 7b): 82540EM, 82574L, 82576.
    (Fw::Bios, "e1000"),
    (Fw::Uefi, "e1000"),
    (Fw::Uefi, "e1000e"),
    (Fw::Uefi, "igb"),
    // Realtek (Phase 7c).
    (Fw::Bios, "rtl8139"),
    (Fw::Uefi, "rtl8139"),
    // USB Ethernet, CDC ECM (Phase 7d): QEMU usb-net behind xHCI.
    (Fw::Bios, "usb-net"),
    (Fw::Uefi, "usb-net"),
];

/// Storage fixture disks (Phase 4b): (tag, block size, QEMU arguments that
/// attach `{file}`). Each must show up as `storage: fixture VBTEST-<tag> ok on <device>`.
const STORAGE_FIXTURES: &[(&str, usize, &str, &str)] = &[
    // Second port of the q35 chipset's own AHCI controller (port 0 = boot disk, 2 = CD).
    ("SATA", 512, "ahci", "-drive if=none,id=fxsata,format=raw,snapshot=on,file={file} -device ide-hd,drive=fxsata,bus=ide.1"),
    // A separate AHCI controller (SPEC device profile `ahci`).
    ("AHCI2", 512, "ahci", "-device ahci,id=ahci2 -drive if=none,id=fxahci,format=raw,snapshot=on,file={file} -device ide-hd,drive=fxahci,bus=ahci2.0"),
    // NVMe (SPEC device profile `nvme`), 512 B and 4 KiB logical blocks.
    ("NVME", 512, "nvme", "-drive if=none,id=fxnvme,format=raw,snapshot=on,file={file} -device nvme,serial=vbnvme1,drive=fxnvme"),
    ("NVME4K", 4096, "nvme", "-drive if=none,id=fxnvme4k,format=raw,snapshot=on,file={file} -device nvme,serial=vbnvme2,drive=fxnvme4k,logical_block_size=4096,physical_block_size=4096"),
    // An MBR disk (tag in the FAT label), on the chipset AHCI controller.
    ("MBR", 512, "ahci", "-drive if=none,id=fxmbr,format=raw,snapshot=on,file={file} -device ide-hd,drive=fxmbr,bus=ide.3"),
    // USB mass storage (SPEC device profile `usb-storage`): on a root port and behind a hub.
    ("USB", 512, "usb", "-device qemu-xhci,id=xhci -drive if=none,id=fxusb,format=raw,snapshot=on,file={file} -device usb-storage,bus=xhci.0,port=1,drive=fxusb"),
    ("USBHUB", 512, "usb", "-device usb-hub,bus=xhci.0,port=2 -drive if=none,id=fxusbhub,format=raw,snapshot=on,file={file} -device usb-storage,bus=xhci.0,port=2.1,drive=fxusbhub"),
];

fn must_contain_for(test: &str) -> Vec<String> {
    match test {
        "storage" => STORAGE_FIXTURES.iter().map(|(tag, bs, dev, _)| format!("storage: fixture VBTEST-{tag} ok ({bs} B blocks) on {dev}")).collect(),
        _ => Vec::new(),
    }
}

fn qemu_devices_for(test: &str) -> R<Vec<String>> {
    if test == "storage" {
        let mut v = Vec::new();
        for (tag, bs, _, args) in STORAGE_FIXTURES {
            let file = out().join("test").join(format!("fixture-{}.img", tag.to_lowercase()));
            if *tag == "MBR" {
                image::storage_fixture_mbr(&file, tag)?;
            } else {
                image::storage_fixture(&file, tag, *bs)?;
            }
            v.extend(args.replace("{file}", &file.display().to_string()).split(' ').map(String::from));
        }
        return Ok(v);
    }
    Ok(match test {
        // xHCI with keyboard, mouse, tablet on root ports and a hub with a keyboard behind it.
        "usb" => vec![
            "-device", "qemu-xhci,id=xhci",
            "-device", "usb-kbd,bus=xhci.0,port=1",
            "-device", "usb-mouse,bus=xhci.0,port=2",
            "-device", "usb-tablet,bus=xhci.0,port=3",
            "-device", "usb-hub,bus=xhci.0,port=4",
            "-device", "usb-kbd,bus=xhci.0,port=4.1",
        ],
        // HID: devices with IDs so input can be aimed at exactly one of them.
        "hid" => vec![
            "-device", "qemu-xhci,id=xhci",
            "-device", "usb-kbd,bus=xhci.0,port=1,id=ukbd",
            "-device", "usb-mouse,bus=xhci.0,port=2,id=umouse",
            "-device", "usb-tablet,bus=xhci.0,port=3,id=utab",
        ],
        _ => Vec::new(),
    }
    .into_iter()
    .map(String::from)
    .collect())
}

/// QMP input injection for test binaries that wait for it (Phase 3).
/// QMP `send-key` for one key (QEMU qcode).
fn key_cmd(q: &'static str) -> (&'static str, serde_json::Value) {
    ("send-key", serde_json::json!({ "keys": [{"type": "qcode", "data": q}] }))
}

fn interactions_for(test: &str) -> Vec<qemu::Interaction> {
    use serde_json::json;
    let key = |k: &[&str]| ("send-key", json!({ "keys": k.iter().map(|q| json!({"type": "qcode", "data": q})).collect::<Vec<_>>() }));
    let ev = |e: serde_json::Value| ("input-send-event", json!({ "events": [e] }));
    match test {
        "ps2" => vec![
            qemu::Interaction {
                when: "VICEBOOT-INPUT-READY: keys",
                commands: vec![
                    key(&["a"]),
                    key(&["shift", "1"]),
                    key(&["up"]),
                    key(&["f1"]),
                    key(&["ctrl_r"]),
                    key(&["kp_enter"]),
                    key(&["less"]),
                ],
            },
            qemu::Interaction {
                when: "VICEBOOT-INPUT-READY: mouse",
                commands: vec![
                    ev(json!({"type": "rel", "data": {"axis": "x", "value": 20}})),
                    ev(json!({"type": "rel", "data": {"axis": "y", "value": 10}})),
                    ev(json!({"type": "btn", "data": {"down": true, "button": "left"}})),
                    ev(json!({"type": "btn", "data": {"down": false, "button": "left"}})),
                ],
            },
            // After the guest read the four packets above (QEMU's PS/2 queue holds 16 bytes).
            qemu::Interaction {
                when: "VICEBOOT-INPUT-READY: wheel",
                // One command: the guest finishes on the first wheel packet, and QEMU may be
                // gone before a second command.
                commands: vec![(
                    "input-send-event",
                    json!({ "events": [
                        {"type": "btn", "data": {"down": true, "button": "wheel-up"}},
                        {"type": "btn", "data": {"down": false, "button": "wheel-up"}},
                    ] }),
                )],
            },
        ],
        "hid" => {
            // No `device`: in QEMU 8.2 it names a *display* device and aborts with -display none.
            // Input goes to the most recently added handler: the USB keyboard (added after the
            // machine's PS/2 keyboard), the USB mouse for relative and the tablet for absolute events.
            let to = |_dev: &str, events: serde_json::Value| ("input-send-event", json!({ "events": events }));
            let k = |q: &str, down: bool| json!({"type": "key", "data": {"down": down, "key": {"type": "qcode", "data": q}}});
            let b = |btn: &str, down: bool| json!({"type": "btn", "data": {"down": down, "button": btn}});
            vec![
                qemu::Interaction {
                    when: "VICEBOOT-INPUT-READY: usb-keys",
                    commands: vec![
                        to("ukbd", json!([k("shift", true)])),
                        to("ukbd", json!([k("a", true)])),
                        to("ukbd", json!([k("a", false)])),
                        to("ukbd", json!([k("shift", false)])),
                        to("ukbd", json!([k("up", true)])),
                        to("ukbd", json!([k("up", false)])),
                        to("ukbd", json!([k("ctrl_r", true)])),
                        to("ukbd", json!([k("ctrl_r", false)])),
                    ],
                },
                qemu::Interaction {
                    when: "VICEBOOT-INPUT-READY: usb-mouse",
                    commands: vec![
                        to("umouse", json!([{"type": "rel", "data": {"axis": "x", "value": 15}}, {"type": "rel", "data": {"axis": "y", "value": -7}}])),
                        to("umouse", json!([b("right", true)])),
                        to("umouse", json!([b("right", false)])),
                        to("umouse", json!([b("wheel-down", true)])),
                        to("umouse", json!([b("wheel-down", false)])),
                    ],
                },
                qemu::Interaction {
                    when: "VICEBOOT-INPUT-READY: usb-tablet",
                    commands: vec![to(
                        "utab",
                        json!([{"type": "abs", "data": {"axis": "x", "value": 16384}}, {"type": "abs", "data": {"axis": "y", "value": 8192}}]),
                    )],
                },
            ]
        }
        _ => Vec::new(),
    }
}

fn qemu_suite(results: &mut Vec<CaseResult>) -> R<()> {
    eprintln!("xtask: QEMU suite (accel: {})", if qemu::kvm_available() { "kvm" } else { "tcg" });
    let dir = out().join("test");

    // 1. Boot smoke: the real kernel, all four firmware × media combinations.
    let imgs = cmd_build(false)?;
    for fw in [Fw::Bios, Fw::Uefi] {
        for (media, image) in [(Media::Img, &imgs.img), (Media::Iso, &imgs.iso)] {
            let name = format!("boot-{}-{}", fw_tag(fw), media_tag(media));
            results.push(run_qemu_case(name, fw, media, image, Expect::Boot)?);
        }
    }
    // 1a. Booted from a USB stick (the image as the only drive, on xHCI): the
    //     kernel must find its partition on the stick through the USB storage driver.
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("boot-{}-usb", fw_tag(fw));
        results.push(run_qemu_case_with(name, fw, Media::UsbStick, &imgs.img, Expect::Boot, &[], &["fs.boot-volume: usb0.s1.l0 #1 \"VICEBOOT\" found by partition GUID from Limine"])?);
        // The same on an MBR stick (what Rufus makes in ISO mode; LAPTOP-VEGA, 2026-12-01).
        let name = format!("boot-{}-usb-mbr", fw_tag(fw));
        let mbr = imgs.img_mbr.as_ref().ok_or("no MBR image built")?;
        let want = format!("disk id {:08x}", image::MBR_DISK_ID);
        results.push(run_qemu_case_with(
            name,
            fw,
            Media::UsbStick,
            mbr,
            Expect::Boot,
            &[],
            &["fs.boot-volume: usb0.s1.l0 #1 \"VICEBOOT\" found by MBR disk ID + partition number from Limine", "MBR type 0x0c", &want],
        )?);
    }
    // 1b. The owner's stick (2026-12-03): the MBR image on a disk that keeps a
    //     stale backup GPT at its end. The MBR must win (gpt::read_table).
    {
        let mbr = imgs.img_mbr.as_ref().ok_or("no MBR image built")?;
        let stick = mbr.with_file_name("ktest-stale-gpt-stick.img");
        image::stale_gpt_stick(mbr, &stick, 1024)?;
        let want = format!("disk id {:08x}", image::MBR_DISK_ID);
        results.push(run_qemu_case_with(
            "boot-uefi-usb-mbr-stale-gpt".to_string(),
            Fw::Uefi,
            Media::UsbStick,
            &stick,
            Expect::Boot,
            &[],
            &["fs.boot-volume: usb0.s1.l0 #1 \"VICEBOOT\" found by MBR disk ID + partition number from Limine", "MBR type 0x0c", &want],
        )?);
    }
    // 1c. ADR 0025: the kernel log is saved onto the boot partition.
    {
        let mbr = imgs.img_mbr.as_ref().ok_or("no MBR image built")?;
        results.push(kernel_log_case(Fw::Uefi, mbr)?);
        results.push(rxtest_case(Fw::Uefi, &imgs.img)?);
    }
    // 1d. Phase 9c: keyboard through the whole chain (PS/2 -> kernel -> c64keymap ->
    //     /dev/vbinput -> VICE -> BASIC) and VICE's binary monitor on TCP 6502: type
    //     `PRINT 42`, then read the C64's screen memory over the monitor.
    for (fw, port) in [(Fw::Bios, 46502u16), (Fw::Uefi, 46503)] {
        let name = format!("vice-keyboard-monitor-{}", fw_tag(fw));
        if selected(&name) {
            results.push(vice_keyboard_monitor_case(&name, fw, &imgs.img, port));
        }
    }
    // 1d'. VICE's text monitor, switched on in the menu (one firmware is enough).
    if selected("vice-text-monitor-bios") {
        results.push(vice_text_monitor_case("vice-text-monitor-bios", Fw::Bios, &imgs.img, 46510));
    }
    // 1d''. The Audio menu's sound card settings reach the codecs (ADR 0023).
    if selected("vice-audio-menu-bios") {
        results.push(vice_audio_menu_case("vice-audio-menu-bios", Fw::Bios, &imgs.img));
    }
    // 1e. Phase 10: the settings menu (F12) end to end.
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("vice-settings-menu-{}", fw_tag(fw));
        if selected(&name) {
            results.push(vice_settings_menu_case(&name, fw, &imgs.img));
        }
    }
    let ref_png = qemu::png_path("boot-uefi-img");
    let ref_log = std::fs::read_to_string(qemu::log_path("boot-uefi-img")).unwrap_or_default();
    if ref_png.exists() && selected("harness-rejects-wrong-screenshot") {
        results.push(screenshot_checker_rejects_wrong_image(&ref_png, &ref_log));
    }

    // 1b. Debug mode (`cmdline: debug`): the on-screen log for PCs without serial (SPEC §4).
    let k = kernel::build(false, &[])?;
    let d = make_images_with(&k, &dir, "debug-console", Some("debug"))?;
    // Boot watchdog and `nonet` (ADR 0026): same kernel, other command lines.
    if selected("watchdog-stall-uefi") {
        let w = make_images_with(&k, &dir, "watchdog-stall", Some("test.stall=net"))?;
        results.push(watchdog_case(Fw::Uefi, &w.img)?);
    }
    if selected("net-failover-uefi") {
        let w = make_images_with(&k, &dir, "net-failover", None)?;
        results.push(failover_case(Fw::Uefi, &w.img)?);
    }
    // VirtualBox's TSC calibrates to nonsense (6 MHz on a 2.5 GHz CPU); the
    // watchdog timed itself by it and fired over healthy boots. Same here:
    if selected("watchdog-bad-tsc-uefi") {
        let w = make_images_with(&k, &dir, "watchdog-bad-tsc", Some("test.tsc.khz=6000"))?;
        results.push(bad_tsc_case(Fw::Uefi, &w.img)?);
    }
    if selected("nonet-uefi") {
        let w = make_images_with(&k, &dir, "nonet", Some("nonet"))?;
        results.push(nonet_case(Fw::Uefi, &w.img)?);
    }
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("debug-console-{}", fw_tag(fw));
        // With an HDA controller: debug mode plays its chime (Phase 6).
        let wav = cache().join(format!("{name}.wav"));
        let dev = format!("wav,id=snd0,path={},out.frequency=48000,out.channels=2,out.format=s16", wav.display());
        let devs = ["-audiodev", dev.as_str(), "-device", "intel-hda,id=hda", "-device", "hda-output,audiodev=snd0,bus=hda.0,use-timer=false"];
        results.push(run_qemu_case_full(name, fw, Media::Img, &d.img, Expect::DebugConsole, &devs, &["audio: chime played"], &[])?);
    }
    // 1b''. The debug image ends in the C64 too (after a 10 s pause for a photo
    //       of the log): VICE must reach READY.
    if selected("debug-console-vice-uefi") {
        let name = "debug-console-vice-uefi";
        let t0 = Instant::now();
        let r = qemu::run_session(Fw::Uefi, &d.img, &qemu::log_path(name), Duration::from_secs(60), name, &[], "vice.ready: READY", |_| Ok(()));
        let (ok, detail) = match r {
            Ok((log, Ok(()))) => (true, format!("{:.1} s; {}", t0.elapsed().as_secs_f64(), log.lines().find(|l| l.starts_with("vice.ready:")).unwrap_or(""))),
            Ok((_, Err(e))) | Err(e) => (false, e),
        };
        results.push(CaseResult { suite: "qemu", name: name.into(), ok, detail });
    }

    // 1c. `cmdline: video-test` (out/viceboot-video.img for real screens): keys 2
    //     (full borders) and S (scanlines) are typed through QMP; the screenshot
    //     must then be the expected screen for those settings, status line aside.
    // 1b'. `cmdline: test-pattern`: the Phase 1 pattern (framebuffer written and
    //      read back) instead of VICE.
    let tp = make_images_with(&k, &dir, "test-pattern", Some("test-pattern"))?;
    for fw in [Fw::Bios, Fw::Uefi] {
        results.push(run_qemu_case(format!("test-pattern-{}", fw_tag(fw)), fw, Media::Img, &tp.img, Expect::TestPattern)?);
    }
    let v = make_images_with(&k, &dir, "video-test", Some("video-test hold-after=2"))?;
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("video-test-{}", fw_tag(fw));
        let keys = vec![qemu::Interaction { when: "VICEBOOT-INPUT-READY: video-test", commands: vec![key_cmd("2"), key_cmd("s")] }];
        let must = ["borders full aspect off scanlines on standard pal"];
        results.push(run_qemu_case_full(name, fw, Media::Img, &v.img, Expect::VideoTest, &[], &must, &keys)?);
    }

    // 2. In-kernel test binaries (custom_test_frameworks), BIOS + UEFI.
    for (test, exe) in kernel::build_tests()? {
        let t = make_images(&exe, &dir, &format!("ktest-{test}"))?;
        if test == "video" {
            // Other screen sizes: scale 3 (1080p), 2 with a narrow margin (800x600),
            // 1 (640x480). Limine sets the mode (`resolution:`); the test and the
            // screenshot check follow whatever size the kernel reports.
            for (w, h, fws) in [(1920u32, 1080u32, &[Fw::Uefi, Fw::Bios][..]), (800, 600, &[Fw::Uefi][..]), (640, 480, &[Fw::Uefi][..])] {
                let conf = image::limine_conf_resolution(w, h)?;
                let r = make_images_conf(&exe, &dir, &format!("ktest-video-{w}x{h}"), conf)?;
                for &fw in fws {
                    let name = format!("ktest-video-{w}x{h}-{}", fw_tag(fw));
                    let want = format!("video: final screen {w}x{h} ");
                    results.push(run_qemu_case_full(name, fw, Media::Img, &r.img, Expect::UnitTests, &[], &[&want], &[])?);
                }
            }
        }
        if test == "usernet" {
            // Phase 8b: socket programs in ring 3 against the host side (sockhost).
            // Review N1: the same with every 4th send refused (`test.net.txbusy=4`).
            // Review N3: a short TCP timeout for the dead-peer test.
            let busy = make_images_with(&exe, &dir, "ktest-usernet-txbusy", Some("test.net.txbusy=4 test.net.tcptimeout=3000"))?;
            for (fw, img, name) in [(Fw::Bios, &t.img, "ktest-usernet-bios"), (Fw::Uefi, &t.img, "ktest-usernet-uefi"), (Fw::Uefi, &busy.img, "ktest-usernet-txbusy-uefi")] {
                let name = name.to_string();
                if !selected(&name) {
                    continue;
                }
                let hp = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
                let host = sockhost::start(hp, Duration::from_secs(60)).map_err(|e| format!("sockets host side: {e}"))?;
                let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{hp}-:{}", sockhost::GUEST_LISTEN);
                let devs = ["-netdev", netdev.as_str(), "-device", "virtio-net-pci,netdev=n0"];
                let must: &[&str] = if name.contains("txbusy") { &["(refusals injected)", "user: dead peer: idle "] } else { &[] };
                let mut r = run_qemu_case_full(name, fw, Media::Img, img, Expect::UnitTests, &devs, must, &[])?;
                let (served, attempts) = host.finish_with_log();
                if served.as_deref() != Some("HELLO SERVER") {
                    r.ok = false;
                    r.detail = format!("the host client got {served:?} from the guest's server (attempts: {attempts}); {}", r.detail);
                } else {
                    r.detail = format!("{}; guest server answered the host", r.detail);
                }
                results.push(r);
            }
            continue;
        }
        if test == "net" {
            // Phase 7: each NIC model on QEMU user-mode NAT, with the host side
            // (server for the guest, echo client through a port forward).
            let static_img = make_images_with(&exe, &dir, "ktest-net-static", Some("net=static:10.0.2.15/24,10.0.2.2"))?;
            // Review M1: the I/O CPU never polls (CPU 99): CPU 0 must take over.
            let fallback_img = make_images_with(&exe, &dir, "ktest-net-iocpu-fallback", Some("test.net.iocpu=99"))?;
            // Phase 10: /config/network.conf as the settings menu writes it,
            // read at boot. The DHCP file carries a static address that must
            // not be used.
            let conf_static_img = make_images_with(&exe, &dir, "ktest-net-conf-static", Some("test.net.want=static"))?;
            seed_boot_file(&conf_static_img.img, "config/network.conf", b"# VICEBOOT network settings
mode=static
address=10.0.2.15/24
gateway=10.0.2.2
dns=10.0.2.3
")?;
            let conf_dhcp_img = make_images_with(&exe, &dir, "ktest-net-conf-dhcp", Some("test.net.want=dhcp"))?;
            seed_boot_file(&conf_dhcp_img.img, "config/network.conf", b"# VICEBOOT network settings
mode=dhcp
address=10.0.2.99/24
gateway=10.0.2.2
dns=10.0.2.3
")?;
            let cases = NET_MODELS.iter().map(|&(fw, m)| (fw, m, "")).chain([
                (Fw::Uefi, "virtio-net-pci", "static"),
                (Fw::Uefi, "virtio-net-pci", "iocpu-fallback"),
                (Fw::Uefi, "virtio-net-pci", "conf-static"),
                (Fw::Bios, "virtio-net-pci", "conf-dhcp"),
            ]);
            for (fw, model, variant) in cases {
                let (fw, model) = (&fw, &model);
                let name = if variant.is_empty() { format!("ktest-net-{}-{}", model.replace("-pci", ""), fw_tag(*fw)) } else { format!("ktest-net-{variant}-{}", fw_tag(*fw)) };
                let img = match variant {
                    "static" => &static_img.img,
                    "iocpu-fallback" => &fallback_img.img,
                    "conf-static" => &conf_static_img.img,
                    "conf-dhcp" => &conf_dhcp_img.img,
                    _ => &t.img,
                };
                if !selected(&name) {
                    continue;
                }
                let host = nethost::start(Duration::from_secs(60)).map_err(|e| format!("net host side: {e}"))?;
                let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{}-:7", host.echo_port);
                let nic = if *model == "usb-net" { format!("{model},netdev=n0,bus=xhci.0") } else { format!("{model},netdev=n0") };
                let mut devs = vec!["-netdev", netdev.as_str(), "-device", nic.as_str()];
                if *model == "usb-net" {
                    devs.splice(0..0, ["-device", "qemu-xhci,id=xhci"]);
                }
                let nonce = host.nonce.clone();
                let must: &[&str] = match variant {
                    "static" => &["net: echo test done", "(static)"],
                    "iocpu-fallback" => &["net: echo test done", "net: CPU 99 stopped polling the network; CPU 0 takes over"],
                    "conf-static" => &["net: echo test done", "net.conf: static 10.0.2.15/24 gateway Some(10.0.2.2) dns [10.0.2.3] from /config/network.conf", "(static)"],
                    "conf-dhcp" => &["net: echo test done", "net.conf: DHCP from /config/network.conf", "(dhcp)"],
                    _ => &["net: echo test done"],
                };
                // Review C3: the PCI drivers switch bus mastering on after reset and rings.
                let order = match *model {
                    "virtio-net-pci" => Some("virtio0: reset, queues set up, then bus master on"),
                    "e1000" | "e1000e" | "igb" => Some("e1000-0: reset, rings at "),
                    "rtl8139" => Some("rtl8139-0: reset, buffers at "),
                    _ => None,
                };
                let must: Vec<&str> = must.iter().copied().chain(order).collect();
                let mut r = run_qemu_case_full(name, *fw, Media::Img, img, Expect::UnitTests, &devs, &must, &[])?;
                let res = host.finish();
                let log = std::fs::read_to_string(qemu::log_path(&r.name)).unwrap_or_default();
                let mut problems = Vec::new();
                if !log.contains(&format!("net: host replied: HOST {nonce}")) {
                    problems.push(format!("guest did not get the host's nonce (host saw hello from {:?})", res.hello_from));
                }
                if !log.contains(&format!("net: host replied over UDP: HOST-UDP {nonce}")) {
                    problems.push(format!("no UDP round trip (host saw a datagram from {:?})", res.udp_from));
                }
                match &res.echo {
                    Some(e) => r.detail = format!("{}; {e} ({} attempts); guest reached the host", r.detail, res.echo_attempts),
                    None => problems.push(format!("echo through the port forward failed: {:?} after {} attempts", res.last_echo_error, res.echo_attempts)),
                }
                if !problems.is_empty() {
                    r.ok = false;
                    r.detail = format!("{}; {}", problems.join("; "), r.detail);
                }
                results.push(r);
            }
            continue;
        }
        if test == "audio" {
            // Phase 6: QEMU records what the guest plays; the WAV is checked here.
            // ICH6 HDA + output-only codec (BIOS and UEFI), ICH9 HDA + duplex codec (UEFI).
            // ADR 0023: the same with verbs through the Immediate Command interface
            // (`hda=immediate`) and with the position from LPIB (`hda=lpib`).
            let immediate = make_images_with(&exe, &dir, "ktest-audio-immediate", Some("hda=immediate"))?;
            let lpib = make_images_with(&exe, &dir, "ktest-audio-lpib", Some("hda=lpib"))?;
            for (fw, ctrl, codec, variant) in [
                (Fw::Bios, "intel-hda", "hda-output", ""),
                (Fw::Uefi, "intel-hda", "hda-output", ""),
                (Fw::Uefi, "ich9-intel-hda", "hda-duplex", ""),
                (Fw::Uefi, "intel-hda", "hda-output", "immediate"),
                (Fw::Bios, "ich9-intel-hda", "hda-duplex", "lpib"),
            ] {
                let base = if ctrl == "intel-hda" { "ktest-audio".to_string() } else { "ktest-audio-ich9-duplex".to_string() };
                let name = if variant.is_empty() { format!("{base}-{}", fw_tag(fw)) } else { format!("{base}-{variant}-{}", fw_tag(fw)) };
                if !selected(&name) {
                    continue;
                }
                let img = match variant {
                    "immediate" => &immediate.img,
                    "lpib" => &lpib.img,
                    _ => &t.img,
                };
                let wav = out().join("test").join(format!("qemu-{name}.wav"));
                let _ = std::fs::remove_file(&wav);
                let dev = format!("wav,id=snd0,path={},out.frequency=48000,out.channels=2,out.format=s16", wav.display());
                // use-timer=false: the audio backend pulls the data. With QEMU's default
                // timer-driven pacing, the emulated DMA sometimes runs ~4 % fast and QEMU
                // drops 2048-frame chunks of what the guest played (observed 2026-12-01).
                let codec_dev = format!("{codec},audiodev=snd0,bus=hda.0,use-timer=false");
                let ctrl_dev = format!("{ctrl},id=hda");
                let devs = ["-audiodev", dev.as_str(), "-device", ctrl_dev.as_str(), "-device", codec_dev.as_str()];
                let mut r = run_qemu_case_full(name, fw, Media::Img, img, Expect::UnitTests, &devs, &["audio: tone sequence done", "audio: volume and mute done"], &[])?;
                if r.ok {
                    match wav::check_tone_sequence(&wav) {
                        Ok(s) => r.detail = format!("{}; recorded: {s}", r.detail),
                        Err(e) => {
                            r.ok = false;
                            r.detail = format!("recording ({}): {e}", wav.display());
                        }
                    }
                }
                results.push(r);
            }
            continue;
        }
        if test == "persist" {
            for fw in [Fw::Bios, Fw::Uefi] {
                results.push(persist_case(fw, &t.img, false)?);
                // The MBR image (ADR 0022): settings saved where Windows sees them.
                results.push(persist_case(fw, t.img_mbr.as_ref().ok_or("no MBR test image")?, true)?);
            }
            continue;
        }
        if test == "drives" {
            // The owner's setup: a FAT32 partition of their own on the boot stick
            // (read-only under /disks/MYDISK), plus a PC disk whose EFI system
            // partition must not be shown. The run writes to a copy of the image;
            // the user partition must be byte for byte the same afterwards.
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-drives-{}", fw_tag(fw));
                if !selected(&name) {
                    continue;
                }
                let dir = out().join("test");
                let disk = dir.join(format!("{name}-stick.img"));
                let pc = dir.join(format!("{name}-pcdisk.img"));
                util::copy(&t.img, &disk)?;
                let files = [("TEST.PRG", c64media::exit_prg(44)), ("C64/HELLO.TXT", b"HELLO FROM WINDOWS\r\n".to_vec())];
                let offset = image::add_user_partition(&disk, 64, "MYDISK", &files)?;
                image::esp_disk(&pc, 64, "PCESP")?;
                let region = |p: &Path| -> R<Vec<u8>> { std::fs::read(p).map(|d| d[offset as usize..].to_vec()).map_err(|e| e.to_string()) };
                let before = region(&disk)?;
                let pcdrive = format!("if=none,id=pcdisk,format=raw,file={},snapshot=on", pc.display());
                let devs = ["-drive", pcdrive.as_str(), "-device", "ide-hd,drive=pcdisk,bus=ide.1"];
                let mut r = run_qemu_case_full(name, fw, Media::ImgWritable, &disk, Expect::UnitTests, &devs, &[], &[])?;
                let after = region(&disk)?;
                if before != after {
                    let first = before.iter().zip(&after).position(|(a, b)| a != b).unwrap_or(0) as u64 + offset;
                    r.ok = false;
                    r.detail = format!("the user partition was changed (first difference at byte {first}); {}", r.detail);
                } else {
                    r.detail = format!("{}; user partition untouched", r.detail);
                }
                let _ = std::fs::remove_file(&disk);
                let _ = std::fs::remove_file(&pc);
                results.push(r);
            }
            continue;
        }
        if test == "vicedevices" {
            // Printer, RS232, screenshot, sound recording (docs/vice-features.md).
            // Host side for RS232: a TCP server that answers 'P' once the C64's
            // text has arrived.
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-vicedevices-{}", fw_tag(fw));
                if !selected(&name) {
                    continue;
                }
                let l = std::net::TcpListener::bind(("127.0.0.1", 47034)).map_err(|e| format!("bind 47034: {e}"))?;
                l.set_nonblocking(true).map_err(|e| e.to_string())?;
                let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let stop2 = stop.clone();
                let server = std::thread::spawn(move || -> String {
                    use std::io::{Read, Write};
                    let mut got = Vec::new();
                    while !stop2.load(std::sync::atomic::Ordering::SeqCst) {
                        let Ok((mut c, _)) = l.accept() else {
                            std::thread::sleep(Duration::from_millis(20));
                            continue;
                        };
                        c.set_nonblocking(false).ok();
                        c.set_read_timeout(Some(Duration::from_millis(200))).ok();
                        let mut b = [0u8; 256];
                        // Like a remote system: answer a moment after the text, and
                        // again every 300 ms (the KERNAL may miss a byte that arrives
                        // while it still sends), until the C64 hangs up.
                        let mut next_reply: Option<std::time::Instant> = None;
                        while !stop2.load(std::sync::atomic::Ordering::SeqCst) {
                            match c.read(&mut b) {
                                Ok(0) => break,
                                Ok(n) => got.extend_from_slice(&b[..n]),
                                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                                Err(_) => break,
                            }
                            if next_reply.is_none() && got.windows(c64media::RS232_TEXT.len()).any(|w| w == c64media::RS232_TEXT.as_bytes()) {
                                next_reply = Some(std::time::Instant::now() + Duration::from_millis(300));
                            }
                            if let Some(t) = next_reply.filter(|t| std::time::Instant::now() >= *t) {
                                if c.write_all(&[c64media::RS232_REPLY]).is_err() {
                                    break;
                                }
                                next_reply = Some(t + Duration::from_millis(300));
                            }
                        }
                    }
                    String::from_utf8_lossy(&got).into_owned()
                });
                let mut r = run_qemu_case_full(name, fw, Media::Img, &t.img, Expect::UnitTests, &[], &[], &[])?;
                stop.store(true, std::sync::atomic::Ordering::SeqCst);
                let got = server.join().unwrap_or_default();
                r.detail = format!("{}; RS232 host got {:?}", r.detail, got);
                results.push(r);
            }
            continue;
        }
        if test == "wic64" {
            // WiC64 (docs/vice-features.md §2): the C64 program against the host side.
            // Review T1: DNS goes to the host's responder (`test.net.dns`, port 53 needs root).
            let dns_cmdline = format!("test.net.dns=10.0.2.2:{}", wic64test::DNS_PORT);
            let mut wic64_img = None;
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-wic64-{}", fw_tag(fw));
                if !selected(&name) {
                    continue;
                }
                if wic64_img.is_none() {
                    wic64_img = Some(make_images_with(&exe, &dir, "ktest-wic64", Some(&dns_cmdline))?.img);
                }
                let img = wic64_img.as_ref().unwrap();
                let host = wic64test::Wic64Host::start().map_err(|e| format!("WiC64 host side: {e}"))?;
                let mut r = run_qemu_case_full(name, fw, Media::Img, img, Expect::UnitTests, &[], &["net: test hook: DNS queries go to 10.0.2.2:"], &[])?;
                let served = host.finish();
                let log = std::fs::read_to_string(qemu::log_path(&r.name)).unwrap_or_default();
                if let Some(code) = log.lines().find_map(|l| l.strip_prefix("wic64: exit ")).and_then(|r| r.split_whitespace().next()).and_then(|c| c.parse::<i64>().ok()) {
                    r.detail = format!("{}; {}", r.detail, wic64test::explain(code));
                }
                // Review M4: both GETs of /hello over one connection (curl share handle).
                match wic64test::same_connection(&served) {
                    Ok(n) => r.detail = format!("{}; {n} GETs over one connection", r.detail),
                    Err(e) => {
                        r.ok = false;
                        r.detail = format!("{}; {e}", r.detail);
                    }
                }
                // Review T1: two GETs by host name, one A query (curl's DNS cache, M4).
                match wic64test::a_queries(&served) {
                    1 => r.detail = format!("{}; 1 DNS lookup for 2 GETs by name", r.detail),
                    n => {
                        r.ok = false;
                        r.detail = format!("{}; {n} A queries for {} (want 1)", r.detail, wic64test::HOST_NAME);
                    }
                }
                r.detail = format!("{}; host side: {served}", r.detail);
                results.push(r);
            }
            // Review V1: without a network the WiC64 reports 0.0.0.0.
            let name = "ktest-wic64-offline-uefi".to_string();
            if selected(&name) {
                let offline = make_images_with(&exe, &dir, "ktest-wic64-offline", Some("nonet"))?;
                let mut r = run_qemu_case_full(name, Fw::Uefi, Media::Img, &offline.img, Expect::UnitTests, &[], &["wic64: offline: version, IP 0.0.0.0: passed"], &[])?;
                let log = std::fs::read_to_string(qemu::log_path(&r.name)).unwrap_or_default();
                if let Some(code) = log.lines().find_map(|l| l.strip_prefix("wic64: exit ")).and_then(|r| r.split_whitespace().next()).and_then(|c| c.parse::<i64>().ok()) {
                    r.detail = format!("{}; {}", r.detail, wic64test::explain(code));
                }
                if let Some(l) = log.lines().find(|l| l.starts_with("wic64: exit ")) {
                    r.detail = format!("{}; {l}", r.detail);
                }
                results.push(r);
            }
            continue;
        }
        if test == "vicemedia" {
            // Phase 9c: disk image + cartridge (exit codes, in the kernel test) and
            // a SID tone through HD Audio, recorded by QEMU and checked here.
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-vicemedia-{}", fw_tag(fw));
                if !selected(&name) {
                    continue;
                }
                let wav = out().join("test").join(format!("qemu-{name}.wav"));
                let _ = std::fs::remove_file(&wav);
                let dev = format!("wav,id=snd0,path={},out.frequency=48000,out.channels=2,out.format=s16", wav.display());
                let devs = ["-audiodev", dev.as_str(), "-device", "intel-hda,id=hda", "-device", "hda-output,audiodev=snd0,bus=hda.0,use-timer=false"];
                let mut r = run_qemu_case_full(name, fw, Media::Img, &t.img, Expect::UnitTests, &devs, &["vicemedia: tone program done"], &[])?;
                if r.ok {
                    match wav::check_steady_tone(&wav, 440.0, 3000.0) {
                        Ok(s) => r.detail = format!("{}; SID tone recorded: {s}", r.detail),
                        Err(e) => {
                            r.ok = false;
                            r.detail = format!("SID tone recording ({}): {e}", wav.display());
                        }
                    }
                }
                results.push(r);
            }
            continue;
        }
        if test == "testprogs" {
            // VICE's emulation doesn't depend on the firmware: one run. With the
            // invariant TSC (what real PCs have) reading the clock is cheap, and VICE
            // reads it every raster line in warp; with QEMU's HPET this case takes
            // 9 minutes instead of about 2 (ADR 0018).
            let (name, extra): (&str, &[&str]) =
                if qemu::kvm_available() { ("ktest-testprogs-invtsc-uefi", &["-cpu", "host,+invtsc"]) } else { ("ktest-testprogs-uefi", &[]) };
            results.push(run_qemu_case_with(name.into(), Fw::Uefi, Media::Img, &t.img, Expect::UnitTests, extra, &[])?);
            continue;
        }
        for fw in [Fw::Bios, Fw::Uefi] {
            let name = format!("ktest-{test}-{}", fw_tag(fw));
            let inter = interactions_for(&test);
            let devs = qemu_devices_for(&test)?;
            let devs: Vec<&str> = devs.iter().map(String::as_str).collect();
            let must = must_contain_for(&test);
            let must: Vec<&str> = must.iter().map(String::as_str).collect();
            results.push(run_qemu_case_full(name, fw, Media::Img, &t.img, Expect::UnitTests, &devs, &must, &inter)?);
        }
        if test == "apic" {
            // Both local APIC access modes (Phase 2d). Without x2APIC in CPUID: MMIO xAPIC.
            results.push(run_qemu_case_with(
                "ktest-apic-xapic-uefi".into(),
                Fw::Uefi,
                Media::Img,
                &t.img,
                Expect::UnitTests,
                &["-cpu", "qemu64,-x2apic"],
                &["apic: mode=xapic"],
            )?);
            if qemu::kvm_available() {
                results.push(run_qemu_case_with(
                    "ktest-apic-x2apic-uefi".into(),
                    Fw::Uefi,
                    Media::Img,
                    &t.img,
                    Expect::UnitTests,
                    &["-cpu", "host"],
                    &["apic: mode=x2apic"],
                )?);
            }
        }
        if matches!(test.as_str(), "boot" | "smp" | "time" | "apic") {
            // AMD CPU (ADR 0010): no CPUID 0x15, different topology. TCG: an AMD model can't
            // run under KVM on an Intel host. Must report the AMD vendor to count.
            results.push(run_qemu_case_with(
                format!("ktest-{test}-amd-uefi"),
                Fw::Uefi,
                Media::Img,
                &t.img,
                Expect::UnitTests,
                &["-accel", "tcg", "-cpu", "EPYC-v4"],
                &["cpu: vendor=AuthenticAMD"],
            )?);
        }
        if test == "random" {
            // Review N6: with RDSEED/RDRAND (QEMU's default CPU model has neither).
            results.push(run_qemu_case_with(
                "ktest-random-rdrand-uefi".into(),
                Fw::Uefi,
                Media::Img,
                &t.img,
                Expect::UnitTests,
                &["-cpu", "max"],
                &["random: ChaCha20 seeded from rd"],
            )?);
        }
        if test == "smp" {
            // Concurrent clock reads on the narrow-counter path (QEMU's 24-bit PM timer).
            results.push(run_qemu_case_with(
                "ktest-smp-pmtimer-uefi".into(),
                Fw::Uefi,
                Media::Img,
                &t.img,
                Expect::UnitTests,
                &["-machine", "hpet=off"],
                &["time: ref=acpi-pm-timer"],
            )?);
        }
        if test == "vice" && qemu::kvm_available() {
            // VICE with the clock real PCs have (invariant TSC: reading it costs no VM exit).
            results.push(run_qemu_case_with(
                "ktest-vice-invtsc-uefi".into(),
                Fw::Uefi,
                Media::Img,
                &t.img,
                Expect::UnitTests,
                &["-cpu", "host,+invtsc"],
                &["clock=tsc"],
            )?);
        }
        if test == "pci" {
            // Legacy-only config access (Phase 2e): i440FX has no MCFG/ECAM.
            results.push(run_qemu_case_with(
                "ktest-pci-i440fx-uefi".into(),
                Fw::Uefi,
                Media::Img,
                &t.img,
                Expect::UnitTests,
                &["-machine", "pc"],
                &["pci: config access legacy"],
            )?);
        }
        if test == "time" {
            // The other two clock paths (Phase 2c): no HPET -> ACPI PM timer as reference.
            results.push(run_qemu_case_with(
                "ktest-time-pmtimer-uefi".into(),
                Fw::Uefi,
                Media::Img,
                &t.img,
                Expect::UnitTests,
                &["-machine", "hpet=off"],
                &["time: ref=acpi-pm-timer"],
            )?);
            // Invariant TSC drives the clock (what real PCs have). Needs KVM's `-cpu host`.
            if qemu::kvm_available() {
                results.push(run_qemu_case_with(
                    "ktest-time-invtsc-uefi".into(),
                    Fw::Uefi,
                    Media::Img,
                    &t.img,
                    Expect::UnitTests,
                    &["-cpu", "host,+invtsc"],
                    &["clock=tsc"],
                )?);
            } else {
                results.push(CaseResult {
                    suite: "qemu",
                    name: "ktest-time-invtsc-uefi".into(),
                    ok: false,
                    detail: "not run: needs KVM (-cpu host,+invtsc); see SETUP.md KVM section".into(),
                });
            }
        }
    }

    // 3. Harness self-check: a red kernel must give a red result.
    let k = kernel::build(false, &["selftest-fail"])?;
    let t = make_images(&k, &dir, "selftest-fail")?;
    results.push(run_qemu_case("harness-detects-failure".into(), Fw::Uefi, Media::Img, &t.img, Expect::MustFail)?);
    Ok(())
}

/// Keyboard injection for VirtualBox runs: the same keys as the QEMU QMP sequence
/// (raw set-1 scancodes). For the mouse step VirtualBox can't inject anything, so
/// it sends Escape: the test treats that as "no mouse injection on this host".
fn vbox_keys_for(case: &str) -> Vec<vbox::KeyInjection> {
    if !case.starts_with("ktest-ps2") {
        return Vec::new();
    }
    vec![
        vbox::KeyInjection {
            when: "VICEBOOT-INPUT-READY: keys",
            scancodes: vec![
                "1e", "9e", // a
                "2a", "02", "82", "aa", // shift + 1
                "e0", "48", "e0", "c8", // up
                "3b", "bb", // f1
                "e0", "1d", "e0", "9d", // right ctrl
                "e0", "1c", "e0", "9c", // keypad enter
                "56", "d6", // ISO <>
            ],
        },
        vbox::KeyInjection { when: "VICEBOOT-INPUT-READY: mouse", scancodes: vec!["01", "81"] },
    ]
}

/// Cases deliberately not run on a platform, listed in the report (not counted as passed).
static SKIPPED: std::sync::Mutex<Vec<(String, &'static str)>> = std::sync::Mutex::new(Vec::new());

/// VirtualBox cases that hung before Limine ran (no serial output at all) and were retried once.
static VBOX_RETRIES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Run one VirtualBox case. If the VM produced *no serial output at all* (it hung
/// in VirtualBox's own UEFI firmware, observed in `CpuMpPei.efi` with several
/// vCPUs, 2 of ~40 boots), keep that attempt's logs in out/test/failed/ and retry
/// once. Any case that printed something is never retried.
/// Extra VirtualBox settings per case: the audio test gets VirtualBox's HDA with
/// its STAC9221 codec and the null backend (Phase 6).
fn vbox_extra_for(name: &str) -> Vec<&'static str> {
    if name.starts_with("ktest-audio") {
        vec!["--audio-enabled", "on", "--audio-controller", "hda", "--audio-codec", "stac9221", "--audio-driver", "null", "--audio-out", "on"]
    } else {
        Vec::new()
    }
}

fn run_vbox_case(name: &str, fw: Fw, media: Media, image: &Path) -> R<vbox::Outcome> {
    let keys = vbox_keys_for(name);
    let extra = vbox_extra_for(name);
    let o = vbox::run_case_full(name, fw, media, image, Duration::from_secs(90), &keys, &extra)?;
    if o.got_result || !o.log.trim().is_empty() {
        return Ok(o);
    }
    let dir = out().join("test/failed");
    let _ = std::fs::create_dir_all(&dir);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    for ext in ["log", "png", "vmstate", "vboxlog"] {
        let src = out().join("test").join(format!("vbox-{name}.{ext}"));
        let _ = std::fs::copy(&src, dir.join(format!("{stamp}-vbox-{name}-firmware-hang.{ext}")));
    }
    eprintln!("xtask: vbox {name}: no output at all (VM firmware hang?), retrying once");
    VBOX_RETRIES.lock().unwrap().push(name.to_string());
    vbox::run_case_full(name, fw, media, image, Duration::from_secs(90), &keys, &extra)
}

fn vbox_suite(results: &mut Vec<CaseResult>) -> R<()> {
    eprintln!("xtask: VirtualBox suite (VBoxManage {})", vbox::version()?);
    let imgs = cmd_build(false)?;
    for fw in [Fw::Bios, Fw::Uefi] {
        for (media, image) in [(Media::Img, &imgs.img), (Media::Iso, &imgs.iso)] {
            let name = format!("boot-{}-{}", if fw == Fw::Uefi { "efi" } else { "bios" }, media_tag(media));
            if !selected(&name) {
                continue;
            }
            eprintln!("xtask: vbox {name} ...");
            let r = match run_vbox_case(&name, fw, media, image) {
                Ok(o) => {
                    let mut problems = Vec::new();
                    if !o.got_result {
                        problems.push("no VICEBOOT-RESULT line within 90 s".to_string());
                    }
                    if let Err(e) = check_log(&o.log, fw, Expect::Boot) {
                        problems.push(e);
                    }
                    let shot = match &o.screenshot {
                        None => {
                            problems.push("no screenshot".into());
                            String::new()
                        }
                        Some(p) => match vice_reference().and_then(|r| screenshot::check_vice_screen(p, &o.log, &r)) {
                            Ok(s) => s,
                            Err(e) => {
                                problems.push(e);
                                p.display().to_string()
                            }
                        },
                    };
                    if problems.is_empty() {
                        CaseResult { suite: "vbox", name, ok: true, detail: format!("{:.1} s, {shot}", o.elapsed.as_secs_f64()) }
                    } else {
                        CaseResult { suite: "vbox", name, ok: false, detail: format!("{}; {shot}", problems.join("; ")) }
                    }
                }
                Err(e) => CaseResult { suite: "vbox", name, ok: false, detail: e },
            };
            results.push(r);
        }
    }

    // USB HID on VirtualBox's own xHCI: its emulated USB keyboard and tablet must be
    // enumerated and classified (Phase 3c; the QEMU-specific `hid` test is skipped here).
    let name = "boot-efi-usb-hid".to_string();
    if selected(&name) {
        eprintln!("xtask: vbox {name} ...");
        let r = match vbox::run_case_full(&name, Fw::Uefi, Media::Img, &imgs.img, Duration::from_secs(90), &[], &["--keyboard", "usb", "--mouse", "usbtablet"]) {
            Ok(o) => {
                let mut problems = Vec::new();
                if !o.got_result {
                    problems.push("no VICEBOOT-RESULT line within 90 s".to_string());
                }
                if let Err(e) = check_log(&o.log, Fw::Uefi, Expect::Boot) {
                    problems.push(e);
                }
                for want in ["Keyboard", "Tablet"] {
                    if !o.log.lines().any(|l| l.starts_with("usb.hid: ") && l.trim_end().ends_with(want)) {
                        problems.push(format!("no USB HID {want} in the boot report"));
                    }
                }
                if problems.is_empty() {
                    CaseResult { suite: "vbox", name, ok: true, detail: format!("{:.1} s, USB keyboard + tablet classified", o.elapsed.as_secs_f64()) }
                } else {
                    CaseResult { suite: "vbox", name, ok: false, detail: problems.join("; ") }
                }
            }
            Err(e) => CaseResult { suite: "vbox", name, ok: false, detail: e },
        };
        results.push(r);
    }

    // Kernel test binaries on VirtualBox's platform too (PIIX3, no HPET, xAPIC,
    // different timer behaviour under Hyper-V), EFI only to keep the suite short.
    let dir = out().join("test");
    for (test, exe) in kernel::build_tests()? {
        let t = make_images(&exe, &dir, &format!("ktest-{test}"))?;
        let name = format!("ktest-{test}-efi");
        if !selected(&name) {
            continue;
        }
        if test == "net" {
            // Phase 7 on VirtualBox NAT: its Intel 82540EM and its virtio NIC. The
            // guest reaches the host server via 10.0.2.2 (Windows localhost, forwarded
            // into WSL); the echo client runs on Windows (nethost::Client::Windows).
            for (nictype, tag) in [("82540EM", "e1000"), ("virtio", "virtio-net")] {
                let name = format!("ktest-net-{tag}-efi");
                if !selected(&name) {
                    continue;
                }
                eprintln!("xtask: vbox {name} ...");
                let host = nethost::start_with(Duration::from_secs(90), nethost::Client::Windows).map_err(|e| format!("net host side: {e}"))?;
                let natpf = format!("echo,tcp,127.0.0.1,{},,7", host.echo_port);
                // VirtualBox 7 blocks guest access to the host loopback unless asked.
                let extra = ["--nic1", "nat", "--nictype1", nictype, "--natpf1", natpf.as_str(), "--nat-localhostreachable1", "on"];
                let nonce = host.nonce.clone();
                let o = vbox::run_case_full(&name, Fw::Uefi, Media::Img, &t.img, Duration::from_secs(90), &[], &extra);
                let res = host.finish();
                let r = match o {
                    Ok(o) => {
                        let mut problems = Vec::new();
                        if let Err(e) = check_log(&o.log, Fw::Uefi, Expect::UnitTests) {
                            problems.push(e);
                        }
                        if !o.log.contains(&format!("net: host replied: HOST {nonce}")) {
                            problems.push(format!("guest did not get the host's nonce (host saw hello from {:?})", res.hello_from));
                        }
                        if !o.log.contains(&format!("net: host replied over UDP: HOST-UDP {nonce}")) {
                            problems.push(format!("no UDP round trip (host saw a datagram from {:?})", res.udp_from));
                        }
                        if res.echo.is_none() {
                            problems.push(format!("echo through the port forward failed: {:?} after {} attempts", res.last_echo_error, res.echo_attempts));
                        }
                        let model = o.log.lines().find_map(|l| l.strip_prefix("net.dev: ")).unwrap_or("?").to_string();
                        if problems.is_empty() {
                            CaseResult { suite: "vbox", name, ok: true, detail: format!("{:.1} s; {model}; {}", o.elapsed.as_secs_f64(), res.echo.unwrap_or_default()) }
                        } else {
                            CaseResult { suite: "vbox", name, ok: false, detail: format!("{} (log: out/test/vbox-{test}…)", problems.join("; ")) }
                        }
                    }
                    Err(e) => CaseResult { suite: "vbox", name, ok: false, detail: e },
                };
                results.push(r);
            }
            continue;
        }
        // storage: its boot-partition tests run on VirtualBox's SATA controller too; the
        // fixture disks are QEMU-only (and checked only there).
        if test == "usernet" {
            SKIPPED.lock().unwrap().push((name, "needs QEMU's user-mode NAT and the WSL host side; ktest-net covers VirtualBox's network"));
            continue;
        }
        if test == "vicedevices" || test == "wic64" {
            SKIPPED.lock().unwrap().push((name, "needs the host-side servers (RS232 / WiC64 HTTP and DNS) that only the QEMU harness starts; ktest-net covers VirtualBox's network"));
            continue;
        }
        if test == "drives" {
            SKIPPED.lock().unwrap().push((name, "needs the QEMU-only fixtures (MYDISK user partition on a copy of the image, a second PC disk)"));
            continue;
        }
        if test == "testprogs" {
            SKIPPED.lock().unwrap().push((name, "emulation accuracy doesn't depend on the hypervisor; runs in QEMU (66 VICE starts exceed VirtualBox's 90 s)"));
            continue;
        }
        if test != "storage" && !qemu_devices_for(&test)?.is_empty() {
            // Needs QEMU's specific device set (e.g. qemu-xhci + usb-kbd/mouse/tablet/hub).
            SKIPPED.lock().unwrap().push((name, "needs QEMU's device set; not run on VirtualBox"));
            continue;
        }
        eprintln!("xtask: vbox {name} ...");
        let r = match run_vbox_case(&name, Fw::Uefi, Media::Img, &t.img) {
            Ok(o) => {
                let mut problems = Vec::new();
                if !o.got_result {
                    problems.push("no VICEBOOT-RESULT line within 90 s".to_string());
                }
                if let Err(e) = check_log(&o.log, Fw::Uefi, Expect::UnitTests) {
                    problems.push(e);
                }
                if problems.is_empty() {
                    CaseResult { suite: "vbox", name, ok: true, detail: format!("{:.1} s", o.elapsed.as_secs_f64()) }
                } else {
                    CaseResult { suite: "vbox", name, ok: false, detail: format!("{} (log: out/test/vbox-{test}…)", problems.join("; ")) }
                }
            }
            Err(e) => CaseResult { suite: "vbox", name, ok: false, detail: e },
        };
        results.push(r);
    }
    Ok(())
}

/// Copy the serial log (and screenshot) of every failed case to out/test/failed/,
/// so a later passing run doesn't overwrite the evidence.
fn preserve_failure_logs(results: &[CaseResult]) {
    let dir = out().join("test/failed");
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    for r in results.iter().filter(|r| !r.ok) {
        for ext in ["log", "png", "stderr", "vmstate", "vboxlog"] {
            let src = out().join("test").join(format!("{}-{}.{ext}", r.suite, r.name));
            if src.exists() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::copy(&src, dir.join(format!("{stamp}-{}-{}.{ext}", r.suite, r.name)));
            }
        }
    }
}

/// `cargo test` of the host-testable shared crates; one result row per crate.
fn host_suite(results: &mut Vec<CaseResult>) {
    for krate in ["testpattern", "c64keymap", "ustar", "gpt", "fat32", "video", "hda", "chacha", "xtask"] {
        let name = format!("host-{krate}");
        if !selected(&name) {
            continue;
        }
        let out = std::process::Command::new("cargo").current_dir(util::root()).args(["test", "-q", "-p", krate]).output();
        let r = match out {
            Ok(o) => {
                let text = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
                let summary = text.lines().find(|l| l.starts_with("test result:") && !l.contains(" 0 passed")).unwrap_or("").to_string();
                if o.status.success() {
                    CaseResult { suite: "host", name, ok: true, detail: summary }
                } else {
                    let fails: Vec<&str> = text.lines().filter(|l| l.contains("FAILED") || l.contains("panicked")).take(4).collect();
                    CaseResult { suite: "host", name, ok: false, detail: fails.join(" / ") }
                }
            }
            Err(e) => CaseResult { suite: "host", name, ok: false, detail: format!("cannot run cargo: {e}") },
        };
        results.push(r);
    }
}

fn cmd_test(do_qemu: bool, do_vbox: bool) -> R<()> {
    util::require_linux()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();
    // Host unit tests of the shared crates (pattern, keymap): fast, run with every suite.
    host_suite(&mut results);
    if do_qemu {
        if let Err(e) = qemu_suite(&mut results) {
            errors.push(format!("qemu suite aborted: {e}"));
        }
    }
    if do_vbox {
        if let Err(e) = vbox_suite(&mut results) {
            errors.push(format!("vbox suite aborted: {e}"));
        }
    }

    results.retain(|r| r.suite != "skip");
    preserve_failure_logs(&results);
    let mut report = String::from("| suite | case | result | detail |\n|---|---|---|---|\n");
    for r in &results {
        report.push_str(&format!("| {} | {} | {} | {} |\n", r.suite, r.name, if r.ok { "PASS" } else { "FAIL" }, r.detail));
    }
    for e in &errors {
        report.push_str(&format!("| - | - | ERROR | {e} |\n"));
    }
    for (name, why) in SKIPPED.lock().unwrap().iter() {
        report.push_str(&format!("| vbox | {name} | SKIP | {why} |\n"));
    }
    for name in VBOX_RETRIES.lock().unwrap().iter() {
        report.push_str(&format!("| vbox | {name} | RETRIED | first attempt: no output at all (firmware hang); logs in out/test/failed/ |\n"));
    }
    let failed = results.iter().filter(|r| !r.ok).count() + errors.len();
    println!("\n{report}");
    println!("{} passed, {} failed", results.iter().filter(|r| r.ok).count(), failed);
    let _ = util::mkdirs(&out().join("test"));
    let _ = std::fs::write(out().join("test/report.md"), &report);
    if failed > 0 || results.is_empty() { Err(format!("{failed} test case(s) failed")) } else { Ok(()) }
}
