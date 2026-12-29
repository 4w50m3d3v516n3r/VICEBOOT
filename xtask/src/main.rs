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
mod timing;
mod runner;
mod release;
mod mos;
mod c64examples;
mod c64rs;
mod c64run;
mod acceptance;
mod sdkrelease;
mod site;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use qemu::{Fw, Media};
use timing::Phase;
use util::{R, cache, out};

const HELP: &str = "\
cargo xtask <command>

  build [--release]                 kernel + images -> out/viceboot.img, out/viceboot.iso
  qemu [--bios|--uefi] [--iso]      build, then run interactively (default: --uefi, disk image)
  c64 [<example>...] [--doc] [--site] [--pictures] [--templates]
                                    C64 example programs -> out/c64/*.prg; --doc: the documentation of
                                    c64-rs -> out/c64/doc; --site: the documentation site (ADR 0080)
                                    -> out/c64/site; --pictures: take the stored pictures again;
                                    --templates: those of `cargo c64 new`
  release <vX.Y.Z>                  release images without ROMs -> out/release/<version>/ (zips, SHA256SUMS)
  test qemu                         headless QEMU suite (BIOS+UEFI, disk image + ISO, kernel tests)
  test vbox                         VirtualBox acceptance suite (BIOS+EFI, disk image + ISO)
  test all                          everything that runs without real hardware
  test quick [--area <a>[,<a>]]     host tests, boot-uefi-img, boot-bios-usb-mbr, plus the cases of the
                                    areas a change touches (default: derived from `git status`);
                                    areas: net usb audio vice user fs time video input core c64 sdk
    test ... --only <text>[,<text>] only cases whose name contains one of the texts (e.g. --only ktest-time)
    test ... --small                the C64's programs with repeated code as subroutines, as cargo c64 build --small
    test ... --jobs <n>             QEMU cases at a time (default 3); timing-sensitive cases always run alone
";

/// Case selection: `None` = every case; else the case names that contain one of the texts.
static FILTER: std::sync::OnceLock<Option<Vec<String>>> = std::sync::OnceLock::new();

/// Options of `cargo xtask test ...`.
#[derive(Default)]
struct TestOpts {
    only: Option<Vec<String>>,
    jobs: Option<usize>,
    areas: Option<Vec<String>>,
}

fn parse_test_opts(rest: &[&str]) -> R<TestOpts> {
    let mut o = TestOpts::default();
    let list = |s: &str| s.split(',').filter(|t| !t.is_empty()).map(String::from).collect::<Vec<_>>();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().copied().ok_or_else(|| format!("{a} needs a value"));
        match *a {
            "--only" => o.only = Some(list(val()?)),
            "--jobs" => o.jobs = Some(val()?.parse().ok().filter(|&n: &usize| n >= 1).ok_or("--jobs needs a number >= 1")?),
            "--area" => o.areas = Some(list(val()?)),
            "--small" => c64rs::SMALL.store(true, std::sync::atomic::Ordering::Relaxed),
            _ => return Err(format!("unknown test option: {a}\n\n{HELP}")),
        }
    }
    Ok(o)
}

/// Whether a case is selected (`--only`, `test quick`).
fn selected(name: &str) -> bool {
    FILTER.get().and_then(|f| f.as_ref()).is_none_or(|f| f.iter().any(|t| name.contains(t.as_str())))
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
        ["c64", rest @ ..] => c64examples::cmd(rest),
        ["release", version] => release::cmd_release(version),
        ["test", "qemu", rest @ ..] => parse_test_opts(rest).and_then(|o| cmd_test(&o, true, false)),
        ["test", "vbox", rest @ ..] => parse_test_opts(rest).and_then(|o| cmd_test(&o, false, true)),
        ["test", "all", rest @ ..] => parse_test_opts(rest).and_then(|o| cmd_test(&o, true, true)),
        ["test", "quick", rest @ ..] => parse_test_opts(rest).and_then(|o| cmd_quick(o)),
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

/// Everything an image carries besides the kernel and limine.conf. Made once
/// per xtask run: the ramdisk's inputs (VICE, its data, the reference
/// frames, ROMs) don't change while it runs.
struct PayloadFiles {
    limine: PathBuf,
    selftest: PathBuf,
    ramdisk: PathBuf,
}

fn payload_files() -> R<&'static PayloadFiles> {
    static P: std::sync::OnceLock<Result<PayloadFiles, String>> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        util::require_linux()?;
        let limine = limine::ensure()?;
        let selftest = util::cache().join("selftest.bin");
        image::write_selftest_module(&selftest)?;
        let ramdisk = util::cache().join("ramdisk.tar");
        let roms = timing::time(Phase::Ramdisk, "ramdisk", || image::write_ramdisk(&ramdisk))?;
        if roms.is_empty() {
            eprintln!("xtask: note: roms/ is empty, the ramdisk has no ROMs (see roms/README.md)");
        } else {
            eprintln!("xtask: ramdisk ROMs: {}", roms.join(" "));
        }
        Ok(PayloadFiles { limine, selftest, ramdisk })
    })
    .as_ref()
    .map_err(|e| e.clone())
}

fn make_images_conf(kernel: &Path, dir: &Path, stem: &str, conf: PathBuf) -> R<Images> {
    let f = payload_files()?;
    let p = image::Payload { kernel, limine: &f.limine, selftest: &f.selftest, ramdisk: &f.ramdisk, conf: &conf };
    let img = dir.join(format!("{stem}.img"));
    let iso = dir.join(format!("{stem}.iso"));
    timing::time(Phase::ImageImg, stem, || image::build_img(&p, &img))?;
    timing::time(Phase::ImageIso, stem, || image::build_iso(&p, &iso))?;
    // The MBR image: delivered (Windows gives its partition a drive letter,
    // ADR 0022), booted by the boot tests, and saved to by ktest-persist.
    let img_mbr = match stem {
        "viceboot" | "ktest-persist" => {
            let m = dir.join(format!("{stem}-mbr.img"));
            timing::time(Phase::ImageMbr, stem, || image::build_img_mbr(&p, &m))?;
            Some(m)
        }
        _ => None,
    };
    Ok(Images { img, iso, img_mbr })
}

/// The QEMU suite's images, on the WSL disk (`util::test_dir()`): one GPT
/// image per kernel; images that differ only in limine.conf are sparse
/// copies of it with limine.conf replaced; ISO and MBR images only for the
/// cases that boot one. Each is made once per run.
struct TestImages {
    dir: PathBuf,
    made: std::collections::HashMap<String, PathBuf>,
}

impl TestImages {
    fn new() -> R<Self> {
        let dir = util::test_dir();
        util::mkdirs(&dir)?;
        // Images left by earlier runs (failed cases keep theirs).
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "img" || x == "iso") {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        Ok(Self { dir, made: Default::default() })
    }

    fn build(&mut self, file: String, label: &str, phase: Phase, f: impl FnOnce(&Path) -> R<()>) -> R<PathBuf> {
        if let Some(p) = self.made.get(&file) {
            return Ok(p.clone());
        }
        let p = self.dir.join(&file);
        timing::time(phase, label, || f(&p))?;
        self.made.insert(file, p.clone());
        Ok(p)
    }

    /// `<stem>.img`: `kernel` with the normal limine.conf.
    fn base(&mut self, kernel: &Path, stem: &str) -> R<PathBuf> {
        let conf = image::limine_conf(None)?;
        let pf = payload_files()?;
        self.build(format!("{stem}.img"), stem, Phase::ImageImg, |p| {
            image::build_img(&image::Payload { kernel, limine: &pf.limine, selftest: &pf.selftest, ramdisk: &pf.ramdisk, conf: &conf }, p)
        })
    }

    /// `<stem>.iso`: the hybrid ISO of `kernel`.
    fn iso(&mut self, kernel: &Path, stem: &str) -> R<PathBuf> {
        let conf = image::limine_conf(None)?;
        let pf = payload_files()?;
        self.build(format!("{stem}.iso"), stem, Phase::ImageIso, |p| {
            image::build_iso(&image::Payload { kernel, limine: &pf.limine, selftest: &pf.selftest, ramdisk: &pf.ramdisk, conf: &conf }, p)
        })
    }

    /// `<stem>-mbr.img`: the same boot filesystem on an MBR disk (ADR 0022).
    fn mbr(&mut self, kernel: &Path, stem: &str) -> R<PathBuf> {
        let conf = image::limine_conf(None)?;
        let pf = payload_files()?;
        self.build(format!("{stem}-mbr.img"), stem, Phase::ImageMbr, |p| {
            image::build_img_mbr(&image::Payload { kernel, limine: &pf.limine, selftest: &pf.selftest, ramdisk: &pf.ramdisk, conf: &conf }, p)
        })
    }

    /// `<stem>.img`: base image `<base>.img` with a kernel command line.
    fn variant(&mut self, kernel: &Path, base: &str, stem: &str, cmdline: Option<&str>) -> R<PathBuf> {
        self.variant_conf(kernel, base, stem, image::limine_conf(cmdline)?)
    }

    /// `<stem>.img`: base image `<base>.img` with `conf` as limine.conf: a
    /// sparse copy (reflink where the filesystem has it), limine.conf
    /// replaced with mtools. Nothing else on the image differs.
    fn variant_conf(&mut self, kernel: &Path, base: &str, stem: &str, conf: PathBuf) -> R<PathBuf> {
        if base == stem {
            return Err(format!("image variant {stem} has its base's name"));
        }
        let b = self.base(kernel, base)?;
        self.build(format!("{stem}.img"), stem, Phase::ImageImg, |p| {
            let _ = std::fs::remove_file(p);
            util::run(std::process::Command::new("cp").args(["--sparse=always", "--reflink=auto"]).arg(&b).arg(p))?;
            util::run(
                std::process::Command::new("mcopy")
                    .env("MTOOLS_SKIP_CHECK", "1")
                    .args(["-o", "-i", &format!("{}@@{}", p.display(), 2048 * 512)])
                    .arg(&conf)
                    .arg("::/boot/limine/limine.conf")
                    .stdin(std::process::Stdio::null()),
            )
        })
    }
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
        vicemon::screen(&mut mon)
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
/// Linux; cursor down and RETURN lead to the real floppy drive's menu (ADR
/// 0086), again as on Linux; STOP (Esc) twice closes it and VICE's start
/// screen comes back. Its screenshots `-menu` and `-real` are the pictures
/// in `docs/images/` (docs/resources.md).
fn vice_settings_menu_case(name: &str, fw: Fw, img: &Path) -> CaseResult {
    let log_path = qemu::log_path(name);
    let live = cache().join("serial").join(format!("{name}.log"));
    let (menu_png, back_png) = (qemu::png_path(&format!("{name}-menu")), qemu::png_path(&format!("{name}-back")));
    let real_png = qemu::png_path(&format!("{name}-real"));
    let (main, real) = match vice_menu_reference("main").and_then(|m| Ok((m, vice_menu_reference("real")?))) {
        Ok(f) => f,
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
        // One key at a time: QEMU holds a key for 100 ms, and the next one
        // sent meanwhile would let go of it early.
        for _ in 0..vice::REAL_MENU_ROW {
            key(q, "down")?;
            std::thread::sleep(Duration::from_millis(250));
        }
        key(q, "ret")?;
        settle(q, &real_png, 10, &|p, l| screenshot::check_vice_frame(p, l, &real, false).map(|n| n.to_string())).map_err(|e| format!("the real drive's menu: {e}"))?;
        key(q, "esc")?;
        std::thread::sleep(Duration::from_millis(500));
        key(q, "esc")?;
        settle(q, &back_png, 10, &|p, l| screenshot::check_vice_screen(p, l, &start)).map_err(|e| format!("after STOP: {e}"))?;
        Ok(n)
    });
    let (ok, detail) = match run {
        Err(e) => (false, e),
        Ok((_, Err(e))) => (false, format!("{e} (screens: {}, {}, {})", menu_png.display(), real_png.display(), back_png.display())),
        Ok((_, Ok(n))) => (
            true,
            format!("{:.1} s; F12: main menu as on Linux ({n} pixels); the real drive's menu as on Linux; STOP twice: start screen back", t0.elapsed().as_secs_f64()),
        ),
    };
    CaseResult { suite: "qemu", name: name.to_string(), ok, detail }
}

/// A screen of the settings menu (`vice::ui_screens`) as x64sc renders it on
/// Linux. Once per run: `vice::x64sc()` syncs and makes VICE, which two cases
/// running at the same time must not do.
fn vice_menu_reference(screen: &str) -> R<Vec<u8>> {
    static REF: std::sync::OnceLock<Result<Vec<(String, String, Vec<u8>)>, String>> = std::sync::OnceLock::new();
    let refs = REF.get_or_init(|| vice::x64sc().and_then(|x| vice::ui_reference_frames(&x))).clone()?;
    refs.into_iter().find(|(n, _, _)| n == screen).map(|(_, _, f)| f).ok_or_else(|| format!("no `{screen}` menu reference"))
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

/// The results in suite order, with each case's wall time (timing).
struct Results {
    v: Vec<CaseResult>,
    walls: Vec<Duration>,
    last: Instant,
}

impl Results {
    fn new() -> Self {
        Self { v: Vec::new(), walls: Vec::new(), last: Instant::now() }
    }

    /// A case of a sequential suite: its time is the time since the last one.
    fn push(&mut self, r: CaseResult) {
        let now = Instant::now();
        self.push_timed(r, now - self.last);
    }

    fn push_timed(&mut self, r: CaseResult, wall: Duration) {
        self.v.push(r);
        self.walls.push(wall);
        self.last = Instant::now();
    }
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
    // `vicereal` runs VICE three times for a minute of C64 time each, and waits several times for the 5 s that
    // `/real` keeps a drive after its file was closed.
    let limit = Duration::from_secs(if name.starts_with("ktest-testprogs") {
        600
    } else if name.starts_with("ktest-vicereal") {
        240
    } else {
        60
    });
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
        let bad = util::test_dir().join("harness-black.png");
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
    let disk = util::test_dir().join(format!("{name}-rw.img"));
    timing::time(Phase::ImageOther, &name, || util::copy(img, &disk))?;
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
    let label = img.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    timing::time(Phase::ImageOther, &label, || seed_boot_file_now(img, path, data))
}

fn seed_boot_file_now(img: &Path, path: &str, data: &[u8]) -> R<()> {
    let part = format!("{}@@{}", img.display(), 2048 * 512);
    let tmp = cache().join("seed-boot-file.tmp");
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    if let Some((dir, _)) = path.rsplit_once('/') {
        // Each level in turn (mmd makes only the last one). `-D s`: skip when
        // the folder exists (mmd asks on the terminal otherwise, and a test
        // run hangs there); stdin closed for the same reason.
        let mut at = String::new();
        for level in dir.split('/') {
            at = if at.is_empty() { level.to_string() } else { format!("{at}/{level}") };
            let _ = std::process::Command::new("mmd").env("MTOOLS_SKIP_CHECK", "1").args(["-D", "s", "-i", &part, &format!("::/{at}")]).stdin(std::process::Stdio::null()).output();
        }
    }
    let o = std::process::Command::new("mcopy").env("MTOOLS_SKIP_CHECK", "1").args(["-o", "-i", &part]).arg(&tmp).stdin(std::process::Stdio::null()).arg(format!("::/{path}")).output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!("mcopy {path}: {}", String::from_utf8_lossy(&o.stderr)));
    }
    Ok(())
}

/// Copies the local folder `from` into `to` (e.g. `roms`) on the boot
/// partition, with everything below it (`mcopy -s`).
fn seed_boot_dir(img: &Path, from: &Path, to: &str) -> R<()> {
    let part = format!("{}@@{}", img.display(), 2048 * 512);
    let _ = std::process::Command::new("mmd").env("MTOOLS_SKIP_CHECK", "1").args(["-D", "s", "-i", &part, &format!("::/{to}")]).stdin(std::process::Stdio::null()).output();
    let o = std::process::Command::new("mcopy")
        .env("MTOOLS_SKIP_CHECK", "1")
        .args(["-s", "-o", "-i", &part])
        .arg(from)
        .arg(format!("::/{to}/"))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!("mcopy -s {}: {}", from.display(), String::from_utf8_lossy(&o.stderr)));
    }
    Ok(())
}

/// A file from the boot partition of a disk image (`None` if it isn't there).
fn boot_file(img: &Path, path: &str) -> Option<Vec<u8>> {
    let part = format!("{}@@{}", img.display(), 2048 * 512);
    let o = std::process::Command::new("mtype").env("MTOOLS_SKIP_CHECK", "1").args(["-i", &part, &format!("::/{path}")]).stdin(std::process::Stdio::null()).output().ok()?;
    o.status.success().then_some(o.stdout)
}

/// VICE for Windows' folder layout, made from `vice/data` (the zip's
/// `GTK3VICE-3.10-win64` has the same machine folders, copied from
/// `data/` by `make-bindist_win32.sh`), without the Makefiles. Returns the
/// folder, staged once per run.
fn vice_windows_folder() -> R<PathBuf> {
    let top = util::test_dir().join("vicewin").join("GTK3VICE-3.10-win64");
    let _ = std::fs::remove_dir_all(&top);
    let data = util::root().join("vice/data");
    for m in std::fs::read_dir(&data).map_err(|e| e.to_string())?.flatten().filter(|e| e.path().is_dir()) {
        let to = top.join(m.file_name());
        util::mkdirs(&to)?;
        for f in std::fs::read_dir(m.path()).map_err(|e| e.to_string())?.flatten().filter(|e| e.path().is_file()) {
            if !f.file_name().to_string_lossy().starts_with("Makefile") {
                std::fs::copy(f.path(), to.join(f.file_name())).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(top)
}

/// The ROMs `romset` recognises in VICE's C64 and DRIVES folders.
fn vice_rom_count() -> usize {
    ["C64", "DRIVES"]
        .iter()
        .flat_map(|d| std::fs::read_dir(util::root().join("vice/data").join(d)).into_iter().flatten().flatten())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".bin"))
        .count()
}

/// ADR 0035, the release image (no ROMs) as downloaded: VICE can't start,
/// the message screen says why and how to add the ROMs, the kernel log
/// reaches the stick, and the stick has the read-me files and the `roms`
/// folder the README talks about. `seed` puts files into `roms` first:
/// then `want` lists the log lines (`roms: ...`) that must appear.
fn release_message_case(name: &str, img: &Path, seed: &[(&str, Vec<u8>)], want: &[String]) -> R<CaseResult> {
    let name = name.to_string();
    let fail = |name: String, detail: String| Ok(CaseResult { suite: "qemu", name, ok: false, detail });
    let disk = util::test_dir().join(format!("{name}-rw.img"));
    timing::time(Phase::ImageOther, &name, || util::copy(img, &disk))?;
    for (path, data) in seed {
        seed_boot_file(&disk, path, data)?;
    }
    let png = qemu::png_path(&name);
    let r = qemu::run_session_on(Fw::Uefi, Media::ImgWritable, &disk, &qemu::log_path(&name), Duration::from_secs(40), &name, &[], "VICEBOOT-HOLD", |q| {
        q.screendump_png(&png)?;
        screenshot::check_message_screen(&png)
    });
    let (log, screen) = match r {
        Ok(x) => x,
        Err(e) => return fail(name, e),
    };
    let mut problems = Vec::new();
    match &screen {
        // Title, then the body: "Missing", 4 English and 4 German lines,
        // instructions wrapped over two lines each, the details line.
        Ok(rows) if *rows >= 14 => {}
        Ok(rows) => problems.push(format!("message screen has {rows} text rows, want >= 14 ({})", png.display())),
        Err(e) => problems.push(format!("message screen: {e} ({})", png.display())),
    }
    let mut must: Vec<String> = vec!["vice: cannot start".into(), "klog: saving to /logs/kernel.log".into()];
    must.extend(want.iter().cloned());
    for w in &must {
        if !log.contains(w.as_str()) {
            problems.push(format!("kernel log lacks {w:?}"));
        }
    }
    if log.contains("vice.ready: READY") {
        problems.push("VICE started".into());
    }
    match boot_file(&disk, "logs/kernel.log") {
        Some(k) if String::from_utf8_lossy(&k).contains("roms: /vol/boot/roms") => {}
        Some(_) => problems.push("/logs/kernel.log on the stick lacks the roms: lines".into()),
        None => problems.push("no /logs/kernel.log on the stick".into()),
    }
    for f in ["README.txt", "LIESMICH.txt", "LICENSE.txt", "THIRD-PARTY-NOTICES.txt", "VERSION.txt", "roms/LIES-MICH_READ-ME.txt"] {
        if boot_file(&disk, f).is_none_or(|d| d.len() < 10) {
            problems.push(format!("the stick lacks {f}"));
        }
    }
    let _ = std::fs::remove_file(&disk);
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("message screen ({} text rows), roms: lines in the saved kernel.log, read-me files on the stick", screen.unwrap_or(0)) }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: problems.join("; ") }
    })
}

/// ADR 0035: the release image with ROMs copied as the README says, from
/// VICE for Windows' folder: `copy` is what goes into `roms` (the folders
/// C64 and DRIVES, or the whole GTK3VICE-3.10-win64). VICE must start with
/// the screen identical to x64sc on Linux, every ROM recognised.
fn release_roms_case(name: &str, fw: Fw, media: Media, img: &Path, copy: &[PathBuf]) -> R<CaseResult> {
    let name = name.to_string();
    let fail = |name: String, detail: String| Ok(CaseResult { suite: "qemu", name, ok: false, detail });
    let start = match vice_reference() {
        Ok(f) => f,
        Err(e) => return fail(name, e),
    };
    let disk = util::test_dir().join(format!("{name}-rw.img"));
    timing::time(Phase::ImageOther, &name, || util::copy(img, &disk))?;
    for c in copy {
        timing::time(Phase::ImageOther, &name, || seed_boot_dir(&disk, c, "roms"))?;
    }
    let live = cache().join("serial").join(format!("{name}.log"));
    let png = qemu::png_path(&name);
    let r = qemu::run_session_on(fw, media, &disk, &qemu::log_path(&name), Duration::from_secs(60), &name, &[], "vice.ready: READY", |q| {
        settle_screen(q, &png, &live, 10, &|p, l| screenshot::check_vice_screen(p, l, &start)).map_err(|e| format!("{e} ({})", png.display()))
    });
    let _ = std::fs::remove_file(&disk);
    let (log, screen) = match r {
        Ok(x) => x,
        Err(e) => return fail(name, e),
    };
    let mut problems = Vec::new();
    if let Err(e) = &screen {
        problems.push(e.clone());
    }
    let n = vice_rom_count();
    for w in [format!("{n} VICE ROMs recognised, 0 other ROM files, 0 damaged; missing for x64sc: none"), "roms: recognised: ".into()] {
        if !log.contains(&w) {
            problems.push(format!("kernel log lacks {w:?} (has {:?})", log.lines().find(|l| l.contains("roms: /vol")).unwrap_or("no roms: line")));
        }
    }
    if let Some(l) = log.lines().find(|l| l.contains("roms: no 1541 ROM") || l.contains("not the original")) {
        problems.push(format!("kernel log has {l:?}"));
    }
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("{n} ROMs from the stick; {}", screen.unwrap_or_default()) }
    } else {
        CaseResult { suite: "qemu", name, ok: false, detail: problems.join("; ") }
    })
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

/// Takes screenshots of a running session until `check` accepts one (frames
/// arrive at 50 Hz, the guest may be busy), for up to `secs` seconds.
fn settle_screen(q: &mut qmp::Qmp, png: &Path, live_log: &Path, secs: u64, check: &dyn Fn(&Path, &str) -> R<String>) -> R<String> {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        q.screendump_png(png)?;
        let log = std::fs::read_to_string(live_log).unwrap_or_default();
        match check(png, &log) {
            Ok(s) => return Ok(s),
            Err(e) if Instant::now() > until => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(300)),
        }
    }
}

/// ADR 0034: a PC without a network card. QEMU without any (`-nic none`),
/// and a saved `vicerc` with VICE's telnet monitor switched on. VICE must
/// show the "no network card" notice in the bottom border (everything else
/// as on Linux), then the start screen exactly as on Linux once the notice's
/// 10 s are over. Its log (read from the disk afterwards) must say why, and
/// the saved settings must be in use (`SidModel=0`). The monitors' `listen`
/// itself is checked by `ktest-user-nonic-uefi` (listen.c): VICE reports a
/// failed one before its log file is open.
fn nonic_case(fw: Fw, img: &Path) -> R<CaseResult> {
    let name = format!("nonic-{}", fw_tag(fw));
    if !selected(&name) {
        return Ok(skipped(name));
    }
    let fail = |name: String, detail: String| Ok(CaseResult { suite: "qemu", name, ok: false, detail });
    let start = match vice_reference() {
        Ok(f) => f,
        Err(e) => return fail(name, e),
    };
    let disk = util::test_dir().join(format!("{name}-rw.img"));
    timing::time(Phase::ImageOther, &name, || util::copy(img, &disk))?;
    seed_boot_file(&disk, "config/vice/.config/vice/vicerc", b"[Version]\nConfigVersion=3.10\n\n[C64SC]\nMonitorServer=1\nSidModel=0\n")?;
    let live = cache().join("serial").join(format!("{name}.log"));
    let (notice_png, after_png) = (qemu::png_path(&name), qemu::png_path(&format!("{name}-after")));
    let r = qemu::run_session_on(fw, Media::ImgWritable, &disk, &qemu::log_path(&name), Duration::from_secs(60), &name, &["-nic", "none"], "vice.ready: READY", |q| {
        let t0 = Instant::now();
        let notice = settle_screen(q, &notice_png, &live, 4, &|p, l| screenshot::check_vice_notice(p, l, &start)).map_err(|e| format!("notice: {e} ({})", notice_png.display()))?;
        let gone = settle_screen(q, &after_png, &live, 15, &|p, l| screenshot::check_vice_screen(p, l, &start)).map_err(|e| format!("after the notice: {e} ({})", after_png.display()))?;
        let detail = format!("{notice}; {:.1} s after READY: {gone}", t0.elapsed().as_secs_f64());
        // The kernel's write cache reaches the disk with its log saves; the
        // first scheduled one (15 s after boot) comes after the notice's line.
        let until = Instant::now() + Duration::from_secs(25);
        while !std::fs::read_to_string(&live).unwrap_or_default().contains("(scheduled)") {
            if Instant::now() > until {
                return Err("no scheduled kernel log save (it writes vice.log to the disk too)".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        std::thread::sleep(Duration::from_millis(500));
        Ok(detail)
    });
    let (log, screens) = match r {
        Ok((log, s)) => (log, s),
        Err(e) => return fail(name, e),
    };
    let mut problems = Vec::new();
    if let Err(e) = &screens {
        problems.push(e.clone());
    }
    for want in ["net.ip: none (no network device)", "vice.ready: READY"] {
        if !log.contains(want) {
            problems.push(format!("kernel log lacks {want:?}"));
        }
    }
    let part = format!("{}@@{}", disk.display(), 2048 * 512);
    let read = std::process::Command::new("mtype").env("MTOOLS_SKIP_CHECK", "1").args(["-i", &part, "::/logs/vice.log"]).output().map_err(|e| e.to_string())?;
    let vlog = String::from_utf8_lossy(&read.stdout).into_owned();
    let _ = std::fs::write(qemu::log_path(&format!("{name}-vice")), &vlog);
    if !read.status.success() {
        problems.push(format!("no /logs/vice.log on the disk: {}", String::from_utf8_lossy(&read.stderr).trim()));
    } else {
        if !vlog.contains("VICEBOOT: no network card detected") {
            problems.push("vice.log lacks \"VICEBOOT: no network card detected\"".into());
        }
        // The SID model is logged after the log file is open (8580 is the
        // default): the saved settings were read.
        if !vlog.contains("reSID: MOS6581") {
            problems.push(format!("the saved settings were not used (vicerc has SidModel=0, vice.log: {:?})", vlog.lines().find(|l| l.contains("reSID:")).unwrap_or("no reSID line")));
        }
        for unwanted in ["listen() failed", "could not initialize listening socket", "Cannot assign value", "Network is down"] {
            if let Some(l) = vlog.lines().find(|l| l.contains(unwanted)) {
                problems.push(format!("vice.log has {l:?}"));
            }
        }
    }
    let _ = std::fs::remove_file(&disk);
    Ok(if problems.is_empty() {
        CaseResult { suite: "qemu", name, ok: true, detail: format!("{}; vice.log: reason logged, saved settings in use (MOS6581)", screens.unwrap_or_default()) }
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
    let (qemu_port, peer_port) = (runner::port(), runner::port());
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
    let disk = util::test_dir().join(format!("{name}-rw.img"));
    timing::time(Phase::ImageOther, &name, || util::copy(mbr_img, &disk))?;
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

/// The devices and the fixture disk files they use (deleted after the cases pass).
fn qemu_devices_for(test: &str) -> R<(Vec<String>, Vec<PathBuf>)> {
    if test == "storage" {
        let mut v = Vec::new();
        let mut files = Vec::new();
        for (tag, bs, _, args) in STORAGE_FIXTURES {
            let file = util::test_dir().join(format!("fixture-{}.img", tag.to_lowercase()));
            files.push(file.clone());
            let label = format!("fixture-{}", tag.to_lowercase());
            if *tag == "MBR" {
                timing::time(Phase::ImageOther, &label, || image::storage_fixture_mbr(&file, tag))?;
            } else {
                timing::time(Phase::ImageOther, &label, || image::storage_fixture(&file, tag, *bs))?;
            }
            v.extend(args.replace("{file}", &file.display().to_string()).split(' ').map(String::from));
        }
        return Ok((v, files));
    }
    Ok((match test {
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
    .collect(), Vec::new()))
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

/// Cases that measure rates, gaps or timeouts in the guest: they run alone,
/// after the parallel part, so the load of other cases can't make them fail.
/// (`harness-rejects-wrong-screenshot` needs `boot-uefi-img`'s screenshot.)
const SERIAL_CASES: &[&str] = &[
    "ktest-vice-",          // frame rate (50.125 ± 0.25 frames/s)
    "ktest-audio",          // tone gap, DMA pacing, WAV checked
    "ktest-time",           // clock rates
    "ktest-apic",           // timer ticks in 200 ms, ±10 %
    "ktest-smp",            // timer ticks per CPU in 100 ms, ±15 %
    "ktest-acpi",           // PM timer rate ±5 %
    "ktest-net-",           // ≥ 100 polls in 200 ms
    "ktest-usernet",        // TCP idle and dead-peer timeouts
    "ktest-tcprto",         // TCP retransmission timeouts
    "ktest-vicemedia",      // SID tone recorded and checked
    "debug-console-bios",   // chime recorded
    "debug-console-uefi",   // chime recorded
    "ktest-rxtest",         // 1000 frames/s, every frame counted
    "watchdog-",            // stall detection timing, 10 s without a stall
    "net-failover",         // 2 s flap kept, switch after the 5 s grace
    "harness-rejects-wrong-screenshot",
];

fn is_serial(name: &str) -> bool {
    SERIAL_CASES.iter().any(|p| name.starts_with(p))
}

/// Host ports compiled into guest programs: cases sharing one never run at
/// the same time (the runner holds the lock while the case runs).
fn locks_for(name: &str) -> Vec<&'static str> {
    let mut v = Vec::new();
    if name.starts_with("ktest-net-") {
        v.push("nethost 47007-47008"); // nethost::GUEST_TO_HOST_*
    }
    if name.starts_with("ktest-usernet") {
        v.push("sockhost"); // sockhost::TCP_ECHO, UDP_ECHO
    }
    if name.starts_with("ktest-wic64-") && !name.contains("offline") {
        v.push("wic64 47031-47034"); // wic64test::HTTP_PORT..DNS_PORT
    }
    if name.starts_with("ktest-vicedevices") {
        v.push("rs232 tcp 47034");
    }
    v
}

/// One case for the runner; an error from `run` is a failed result.
fn job(name: &str, images: Vec<PathBuf>, run: impl FnOnce() -> R<CaseResult> + Send + 'static) -> runner::Job {
    let n = name.to_string();
    runner::Job {
        name: name.to_string(),
        serial: is_serial(name),
        locks: locks_for(name),
        images,
        run: Box::new(move || run().unwrap_or_else(|e| CaseResult { suite: "qemu", name: n, ok: false, detail: e })),
    }
}

/// A unit-test case on UEFI with extra QEMU arguments and required log lines.
fn uefi_variant_job(name: String, img: &Path, extra: &'static [&'static str], must: &'static [&'static str]) -> runner::Job {
    let (n, img) = (name.clone(), img.to_path_buf());
    job(&name, vec![img.clone()], move || run_qemu_case_with(n, Fw::Uefi, Media::Img, &img, Expect::UnitTests, extra, must))
}

const NETCONF_STATIC: &[u8] = b"# VICEBOOT network settings
mode=static
address=10.0.2.15/24
gateway=10.0.2.2
dns=10.0.2.3
";
const NETCONF_DHCP: &[u8] = b"# VICEBOOT network settings
mode=dhcp
address=10.0.2.99/24
gateway=10.0.2.2
dns=10.0.2.3
";

/// The QEMU suite: builds the images the selected cases need (on the WSL
/// disk), then runs the cases (`parallel` at a time, the serial ones alone).
fn qemu_suite(results: &mut Results, parallel: usize) -> R<()> {
    eprintln!(
        "xtask: QEMU suite (accel: {}; {parallel} cases at a time, then the timing-sensitive ones alone)",
        if qemu::kvm_available() { "kvm" } else { "tcg" }
    );
    let t_prep = Instant::now();
    let mut im = TestImages::new()?;
    let mut jobs: Vec<runner::Job> = Vec::new();

    // 1. Boot smoke: the real kernel, all four firmware × media combinations.
    let k = kernel::build(false, &[])?;
    for fw in [Fw::Bios, Fw::Uefi] {
        for media in [Media::Img, Media::Iso] {
            let name = format!("boot-{}-{}", fw_tag(fw), media_tag(media));
            if !selected(&name) {
                continue;
            }
            let image = if media == Media::Iso { im.iso(&k, "viceboot")? } else { im.base(&k, "viceboot")? };
            let n = name.clone();
            jobs.push(job(&name, vec![image.clone()], move || run_qemu_case(n, fw, media, &image, Expect::Boot)));
        }
    }
    // 1a. Booted from a USB stick (the image as the only drive, on xHCI): the
    //     kernel must find its partition on the stick through the USB storage driver.
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("boot-{}-usb", fw_tag(fw));
        if selected(&name) {
            let img = im.base(&k, "viceboot")?;
            let n = name.clone();
            jobs.push(job(&name, vec![img.clone()], move || {
                run_qemu_case_with(n, fw, Media::UsbStick, &img, Expect::Boot, &[], &["fs.boot-volume: usb0.s1.l0 #1 \"VICEBOOT\" found by partition GUID from Limine"])
            }));
        }
        // The same on an MBR stick (what Rufus makes in ISO mode; LAPTOP-VEGA, 2026-12-01).
        let name = format!("boot-{}-usb-mbr", fw_tag(fw));
        if selected(&name) {
            let mbr = im.mbr(&k, "viceboot")?;
            let n = name.clone();
            jobs.push(job(&name, vec![mbr.clone()], move || {
                let want = format!("disk id {:08x}", image::MBR_DISK_ID);
                run_qemu_case_with(
                    n,
                    fw,
                    Media::UsbStick,
                    &mbr,
                    Expect::Boot,
                    &[],
                    &["fs.boot-volume: usb0.s1.l0 #1 \"VICEBOOT\" found by MBR disk ID + partition number from Limine", "MBR type 0x0c", &want],
                )
            }));
        }
    }
    // 1b. The owner's stick (2026-12-03): the MBR image on a disk that keeps a
    //     stale backup GPT at its end. The MBR must win (gpt::read_table).
    let name = "boot-uefi-usb-mbr-stale-gpt";
    if selected(name) {
        let mbr = im.mbr(&k, "viceboot")?;
        let stick = im.dir.join("ktest-stale-gpt-stick.img");
        timing::time(Phase::ImageOther, "ktest-stale-gpt-stick", || image::stale_gpt_stick(&mbr, &stick, 1024))?;
        jobs.push(job(name, vec![stick.clone()], move || {
            let want = format!("disk id {:08x}", image::MBR_DISK_ID);
            run_qemu_case_with(
                name.to_string(),
                Fw::Uefi,
                Media::UsbStick,
                &stick,
                Expect::Boot,
                &[],
                &["fs.boot-volume: usb0.s1.l0 #1 \"VICEBOOT\" found by MBR disk ID + partition number from Limine", "MBR type 0x0c", &want],
            )
        }));
    }
    // 1c. ADR 0025: the kernel log is saved onto the boot partition.
    if selected("boot-kernel-log-uefi") {
        let mbr = im.mbr(&k, "viceboot")?;
        jobs.push(job("boot-kernel-log-uefi", vec![mbr.clone()], move || kernel_log_case(Fw::Uefi, &mbr)));
    }
    if selected("ktest-rxtest-uefi") {
        let img = im.base(&k, "viceboot")?;
        jobs.push(job("ktest-rxtest-uefi", vec![img.clone()], move || rxtest_case(Fw::Uefi, &img)));
    }
    // 1d. Phase 9c: keyboard through the whole chain (PS/2 -> kernel -> c64keymap ->
    //     /dev/vbinput -> VICE -> BASIC) and VICE's binary monitor over TCP: type
    //     `PRINT 42`, then read the C64's screen memory over the monitor.
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("vice-keyboard-monitor-{}", fw_tag(fw));
        if selected(&name) {
            let img = im.base(&k, "viceboot")?;
            let n = name.clone();
            jobs.push(job(&name, vec![img.clone()], move || Ok(vice_keyboard_monitor_case(&n, fw, &img, runner::port()))));
        }
    }
    // 1d'. `cargo c64 run --target`: a program and a disk over the network.
    let name = "c64rs-run-viceboot-bios";
    if selected(name) {
        let img = im.base(&k, "viceboot")?;
        jobs.push(job(name, vec![img.clone()], move || Ok(c64run::viceboot_case(name, Fw::Bios, &img, runner::port()))));
    }
    // 1d'. The acceptance of c64-rs: its demo, game and shop over the network (ADR 0075).
    let name = "c64rs-acceptance-viceboot-bios";
    if selected(name) {
        let img = im.base(&k, "viceboot")?;
        jobs.push(job(name, vec![img.clone()], move || Ok(c64run::acceptance_viceboot(name, Fw::Bios, &img, runner::port()))));
    }
    // 1d'. VICE's text monitor, switched on in the menu (one firmware is enough).
    let name = "vice-text-monitor-bios";
    if selected(name) {
        let img = im.base(&k, "viceboot")?;
        jobs.push(job(name, vec![img.clone()], move || Ok(vice_text_monitor_case(name, Fw::Bios, &img, runner::port()))));
    }
    // 1d''. The Audio menu's sound card settings reach the codecs (ADR 0023).
    let name = "vice-audio-menu-bios";
    if selected(name) {
        let img = im.base(&k, "viceboot")?;
        jobs.push(job(name, vec![img.clone()], move || Ok(vice_audio_menu_case(name, Fw::Bios, &img))));
    }
    // 1e. Phase 10: the settings menu (F12) end to end.
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("vice-settings-menu-{}", fw_tag(fw));
        if selected(&name) {
            let img = im.base(&k, "viceboot")?;
            let n = name.clone();
            jobs.push(job(&name, vec![img.clone()], move || Ok(vice_settings_menu_case(&n, fw, &img))));
        }
    }
    // Harness self-check on `boot-uefi-img`'s screenshot (serial: runs after it).
    let name = "harness-rejects-wrong-screenshot";
    if selected(name) && selected("boot-uefi-img") {
        jobs.push(job(name, vec![], move || {
            let ref_png = qemu::png_path("boot-uefi-img");
            if !ref_png.exists() {
                return Err("no screenshot from boot-uefi-img (it failed?)".into());
            }
            let ref_log = std::fs::read_to_string(qemu::log_path("boot-uefi-img")).unwrap_or_default();
            Ok(screenshot_checker_rejects_wrong_image(&ref_png, &ref_log))
        }));
    }

    // 1b. Debug mode (`cmdline: debug`): the on-screen log for PCs without serial (SPEC §4).
    //     Boot watchdog and `nonet` (ADR 0026): same kernel, other command lines.
    if selected("watchdog-stall-uefi") {
        let w = im.variant(&k, "viceboot", "watchdog-stall", Some("test.stall=net"))?;
        jobs.push(job("watchdog-stall-uefi", vec![w.clone()], move || watchdog_case(Fw::Uefi, &w)));
    }
    if selected("net-failover-uefi") {
        let w = im.base(&k, "viceboot")?;
        jobs.push(job("net-failover-uefi", vec![w.clone()], move || failover_case(Fw::Uefi, &w)));
    }
    // VirtualBox's TSC calibrates to nonsense (6 MHz on a 2.5 GHz CPU); the
    // watchdog timed itself by it and fired over healthy boots. Same here:
    if selected("watchdog-bad-tsc-uefi") {
        let w = im.variant(&k, "viceboot", "watchdog-bad-tsc", Some("test.tsc.khz=6000"))?;
        jobs.push(job("watchdog-bad-tsc-uefi", vec![w.clone()], move || bad_tsc_case(Fw::Uefi, &w)));
    }
    if selected("nonic-uefi") {
        let w = im.base(&k, "viceboot")?;
        jobs.push(job("nonic-uefi", vec![w.clone()], move || nonic_case(Fw::Uefi, &w)));
    }
    // ADR 0035: the release image (no ROMs), with and without the ROMs
    // copied onto the stick as README.md says.
    let release_cases = ["release-noroms-uefi", "release-damaged-uefi", "release-vicewin-usb-uefi", "release-wholefolder-bios"];
    if release_cases.iter().any(|n| selected(n)) {
        let rel = timing::time(Phase::ImageOther, "release", || release::build_images(&k, &im.dir, "release-test", "test"))?;
        let img = rel.img;
        if selected("release-noroms-uefi") {
            let w = img.clone();
            let want = vec![
                "roms: /vol/boot/roms searched: 0 VICE ROMs recognised, 0 other ROM files, 0 damaged; missing for x64sc: kernal-901227-03.bin basic-901226-01.bin chargen-901225-01.bin".to_string(),
                "roms: no 1541 ROM".to_string(),
            ];
            jobs.push(job("release-noroms-uefi", vec![img.clone()], move || release_message_case("release-noroms-uefi", &w, &[], &want)));
        }
        if selected("release-damaged-uefi") {
            let w = img.clone();
            let rom = |n: &str| std::fs::read(util::root().join("vice/data").join(n)).map_err(|e| format!("{n}: {e}"));
            let mut kernal = rom("C64/kernal-901227-03.bin")?;
            kernal[0x1000] ^= 0x01; // one bit off
            let seed = vec![
                ("roms/basic-901226-01.bin", rom("C64/basic-901226-01.bin")?),
                ("roms/chargen-901225-01.bin", rom("C64/chargen-901225-01.bin")?),
                ("roms/kernal-901227-03.bin", kernal),
            ];
            let want = vec![
                "roms: /vol/boot/roms/kernal-901227-03.bin: not the original kernal-901227-03.bin".to_string(),
                "2 VICE ROMs recognised, 0 other ROM files, 1 damaged; missing for x64sc: kernal-901227-03.bin".to_string(),
            ];
            jobs.push(job("release-damaged-uefi", vec![img.clone()], move || {
                let seed: Vec<(&str, Vec<u8>)> = seed.into_iter().collect();
                release_message_case("release-damaged-uefi", &w, &seed, &want)
            }));
        }
        if selected("release-vicewin-usb-uefi") || selected("release-wholefolder-bios") {
            let top = vice_windows_folder()?;
            if selected("release-vicewin-usb-uefi") {
                let (w, copy) = (img.clone(), vec![top.join("C64"), top.join("DRIVES")]);
                jobs.push(job("release-vicewin-usb-uefi", vec![img.clone()], move || release_roms_case("release-vicewin-usb-uefi", Fw::Uefi, Media::UsbStick, &w, &copy)));
            }
            if selected("release-wholefolder-bios") {
                let (w, copy) = (img.clone(), vec![top.clone()]);
                jobs.push(job("release-wholefolder-bios", vec![img.clone()], move || release_roms_case("release-wholefolder-bios", Fw::Bios, Media::ImgWritable, &w, &copy)));
            }
        }
    }
    if selected("nonet-uefi") {
        let w = im.variant(&k, "viceboot", "nonet", Some("nonet"))?;
        jobs.push(job("nonet-uefi", vec![w.clone()], move || nonet_case(Fw::Uefi, &w)));
    }
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("debug-console-{}", fw_tag(fw));
        if !selected(&name) {
            continue;
        }
        let d = im.variant(&k, "viceboot", "debug-console", Some("debug"))?;
        let wav = im.dir.join(format!("qemu-{name}.wav"));
        let n = name.clone();
        jobs.push(job(&name, vec![d.clone()], move || {
            // With an HDA controller: debug mode plays its chime (Phase 6).
            let dev = format!("wav,id=snd0,path={},out.frequency=48000,out.channels=2,out.format=s16", wav.display());
            let devs = ["-audiodev", dev.as_str(), "-device", "intel-hda,id=hda", "-device", "hda-output,audiodev=snd0,bus=hda.0,use-timer=false"];
            run_qemu_case_full(n, fw, Media::Img, &d, Expect::DebugConsole, &devs, &["audio: chime played"], &[])
        }));
    }
    // 1b''. The debug image ends in the C64 too (after a 10 s pause for a photo
    //       of the log): VICE must reach READY.
    let name = "debug-console-vice-uefi";
    if selected(name) {
        let d = im.variant(&k, "viceboot", "debug-console", Some("debug"))?;
        jobs.push(job(name, vec![d.clone()], move || {
            let t0 = Instant::now();
            let r = qemu::run_session(Fw::Uefi, &d, &qemu::log_path(name), Duration::from_secs(60), name, &[], "vice.ready: READY", |_| Ok(()));
            let (ok, detail) = match r {
                Ok((log, Ok(()))) => (true, format!("{:.1} s; {}", t0.elapsed().as_secs_f64(), log.lines().find(|l| l.starts_with("vice.ready:")).unwrap_or(""))),
                Ok((_, Err(e))) | Err(e) => (false, e),
            };
            Ok(CaseResult { suite: "qemu", name: name.into(), ok, detail })
        }));
    }

    // 1c. `cmdline: video-test` (out/viceboot-video.img for real screens): keys 2
    //     (full borders) and S (scanlines) are typed through QMP; the screenshot
    //     must then be the expected screen for those settings, status line aside.
    // 1b'. `cmdline: test-pattern`: the Phase 1 pattern (framebuffer written and
    //      read back) instead of VICE.
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("test-pattern-{}", fw_tag(fw));
        if selected(&name) {
            let tp = im.variant(&k, "viceboot", "test-pattern", Some("test-pattern"))?;
            let n = name.clone();
            jobs.push(job(&name, vec![tp.clone()], move || run_qemu_case(n, fw, Media::Img, &tp, Expect::TestPattern)));
        }
    }
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("video-test-{}", fw_tag(fw));
        if selected(&name) {
            let v = im.variant(&k, "viceboot", "video-test", Some("video-test hold-after=2"))?;
            let n = name.clone();
            jobs.push(job(&name, vec![v.clone()], move || {
                let keys = vec![qemu::Interaction { when: "VICEBOOT-INPUT-READY: video-test", commands: vec![key_cmd("2"), key_cmd("s")] }];
                let must = ["borders full aspect off scanlines on standard pal"];
                run_qemu_case_full(n, fw, Media::Img, &v, Expect::VideoTest, &[], &must, &keys)
            }));
        }
    }

    // 2. In-kernel test binaries (custom_test_frameworks), BIOS + UEFI.
    for (test, exe) in kernel::build_tests()? {
        let stem = format!("ktest-{test}");
        if test == "video" {
            // Other screen sizes: scale 3 (1080p), 2 with a narrow margin (800x600),
            // 1 (640x480). Limine sets the mode (`resolution:`); the test and the
            // screenshot check follow whatever size the kernel reports.
            for (w, h, fws) in [(1920u32, 1080u32, &[Fw::Uefi, Fw::Bios][..]), (800, 600, &[Fw::Uefi][..]), (640, 480, &[Fw::Uefi][..])] {
                for &fw in fws {
                    let name = format!("ktest-video-{w}x{h}-{}", fw_tag(fw));
                    if !selected(&name) {
                        continue;
                    }
                    let r = im.variant_conf(&exe, &stem, &format!("ktest-video-{w}x{h}"), image::limine_conf_resolution(w, h)?)?;
                    let n = name.clone();
                    jobs.push(job(&name, vec![r.clone()], move || {
                        let want = format!("video: final screen {w}x{h} ");
                        run_qemu_case_full(n, fw, Media::Img, &r, Expect::UnitTests, &[], &[&want], &[])
                    }));
                }
            }
        }
        if test == "usernet" {
            // Phase 8b: socket programs in ring 3 against the host side (sockhost).
            // Review N1: the same with every 4th send refused (`test.net.txbusy=4`).
            // Review N3: a short TCP timeout for the dead-peer test.
            for (fw, busy, name) in [(Fw::Bios, false, "ktest-usernet-bios"), (Fw::Uefi, false, "ktest-usernet-uefi"), (Fw::Uefi, true, "ktest-usernet-txbusy-uefi")] {
                if !selected(name) {
                    continue;
                }
                let img = if busy { im.variant(&exe, &stem, "ktest-usernet-txbusy", Some("test.net.txbusy=4 test.net.tcptimeout=3000"))? } else { im.base(&exe, &stem)? };
                jobs.push(job(name, vec![img.clone()], move || usernet_case(name, fw, &img)));
            }
            continue;
        }
        if test == "net" {
            // Phase 7: each NIC model on QEMU user-mode NAT, with the host side
            // (server for the guest, echo client through a port forward).
            // Review M1: the I/O CPU never polls (CPU 99): CPU 0 must take over.
            // Phase 10: /config/network.conf as the settings menu writes it,
            // read at boot. The DHCP file carries a static address that must
            // not be used.
            let cases = NET_MODELS.iter().map(|&(fw, m)| (fw, m, "")).chain([
                (Fw::Uefi, "virtio-net-pci", "static"),
                (Fw::Uefi, "virtio-net-pci", "iocpu-fallback"),
                (Fw::Uefi, "virtio-net-pci", "conf-static"),
                (Fw::Bios, "virtio-net-pci", "conf-dhcp"),
            ]);
            for (fw, model, variant) in cases {
                let name = if variant.is_empty() { format!("ktest-net-{}-{}", model.replace("-pci", ""), fw_tag(fw)) } else { format!("ktest-net-{variant}-{}", fw_tag(fw)) };
                if !selected(&name) {
                    continue;
                }
                let img = match variant {
                    "static" => im.variant(&exe, &stem, "ktest-net-static", Some("net=static:10.0.2.15/24,10.0.2.2"))?,
                    "iocpu-fallback" => im.variant(&exe, &stem, "ktest-net-iocpu-fallback", Some("test.net.iocpu=99"))?,
                    "conf-static" => {
                        let p = im.variant(&exe, &stem, "ktest-net-conf-static", Some("test.net.want=static"))?;
                        seed_boot_file(&p, "config/network.conf", NETCONF_STATIC)?;
                        p
                    }
                    "conf-dhcp" => {
                        let p = im.variant(&exe, &stem, "ktest-net-conf-dhcp", Some("test.net.want=dhcp"))?;
                        seed_boot_file(&p, "config/network.conf", NETCONF_DHCP)?;
                        p
                    }
                    _ => im.base(&exe, &stem)?,
                };
                let n = name.clone();
                jobs.push(job(&name, vec![img.clone()], move || net_case(n, fw, model, variant, &img)));
            }
            continue;
        }
        if test == "audio" {
            // Phase 6: QEMU records what the guest plays; the WAV is checked here.
            // ICH6 HDA + output-only codec (BIOS and UEFI), ICH9 HDA + duplex codec (UEFI).
            // ADR 0023: the same with verbs through the Immediate Command interface
            // (`hda=immediate`) and with the position from LPIB (`hda=lpib`).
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
                    "immediate" => im.variant(&exe, &stem, "ktest-audio-immediate", Some("hda=immediate"))?,
                    "lpib" => im.variant(&exe, &stem, "ktest-audio-lpib", Some("hda=lpib"))?,
                    _ => im.base(&exe, &stem)?,
                };
                let wav = im.dir.join(format!("qemu-{name}.wav"));
                let n = name.clone();
                jobs.push(job(&name, vec![img.clone()], move || audio_case(n, fw, ctrl, codec, &img, &wav)));
            }
            continue;
        }
        if test == "persist" {
            for fw in [Fw::Bios, Fw::Uefi] {
                for mbr in [false, true] {
                    let name = format!("ktest-persist-{}{}", fw_tag(fw), if mbr { "-mbr" } else { "" });
                    if !selected(&name) {
                        continue;
                    }
                    // The MBR image (ADR 0022): settings saved where Windows sees them.
                    let img = if mbr { im.mbr(&exe, &stem)? } else { im.base(&exe, &stem)? };
                    jobs.push(job(&name, vec![img.clone()], move || persist_case(fw, &img, mbr)));
                }
            }
            continue;
        }
        if test == "drives" {
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-drives-{}", fw_tag(fw));
                if selected(&name) {
                    let img = im.base(&exe, &stem)?;
                    let n = name.clone();
                    jobs.push(job(&name, vec![img.clone()], move || drives_case(n, fw, &img)));
                }
            }
            continue;
        }
        if test == "vicedevices" {
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-vicedevices-{}", fw_tag(fw));
                if selected(&name) {
                    let img = im.base(&exe, &stem)?;
                    let n = name.clone();
                    jobs.push(job(&name, vec![img.clone()], move || vicedevices_case(n, fw, &img)));
                }
            }
            continue;
        }
        if test == "wic64" {
            // WiC64 (docs/vice-features.md §2): the C64 program against the host side.
            // Review T1: DNS goes to the host's responder (`test.net.dns`, port 53 needs root).
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-wic64-{}", fw_tag(fw));
                if selected(&name) {
                    let img = im.variant(&exe, &stem, "ktest-wic64-dns", Some(&format!("test.net.dns=10.0.2.2:{}", wic64test::DNS_PORT)))?;
                    let n = name.clone();
                    jobs.push(job(&name, vec![img.clone()], move || wic64_case(n, fw, &img)));
                }
            }
            // Review V1: without a network the WiC64 reports 0.0.0.0.
            let name = "ktest-wic64-offline-uefi";
            if selected(name) {
                let img = im.variant(&exe, &stem, "ktest-wic64-offline", Some("nonet"))?;
                jobs.push(job(name, vec![img.clone()], move || wic64_offline_case(name, &img)));
            }
            continue;
        }
        if test == "vicemedia" {
            // Phase 9c: disk image + cartridge (exit codes, in the kernel test) and
            // a SID tone through HD Audio, recorded by QEMU and checked here.
            for fw in [Fw::Bios, Fw::Uefi] {
                let name = format!("ktest-vicemedia-{}", fw_tag(fw));
                if selected(&name) {
                    let img = im.base(&exe, &stem)?;
                    let wav = im.dir.join(format!("qemu-{name}.wav"));
                    let n = name.clone();
                    jobs.push(job(&name, vec![img.clone()], move || vicemedia_case(n, fw, &img, &wav)));
                }
            }
            continue;
        }
        if test == "testprogs" {
            // VICE's emulation doesn't depend on the firmware: one run. With the
            // invariant TSC (what real PCs have) reading the clock is cheap, and VICE
            // reads it every raster line in warp; with QEMU's HPET this case takes
            // 9 minutes instead of about 2 (ADR 0018).
            let (name, extra): (&str, &'static [&'static str]) =
                if qemu::kvm_available() { ("ktest-testprogs-invtsc-uefi", &["-cpu", "host,+invtsc"]) } else { ("ktest-testprogs-uefi", &[]) };
            if selected(name) {
                let img = im.base(&exe, &stem)?;
                jobs.push(uefi_variant_job(name.into(), &img, extra, &[]));
            }
            continue;
        }
        // Storage fixtures and other devices, built once for both firmwares.
        let mut devs: Option<(Vec<String>, Vec<PathBuf>)> = None;
        for fw in [Fw::Bios, Fw::Uefi] {
            let name = format!("ktest-{test}-{}", fw_tag(fw));
            if !selected(&name) {
                continue;
            }
            if devs.is_none() {
                devs = Some(qemu_devices_for(&test)?);
            }
            let (d, fixtures) = devs.clone().unwrap();
            let img = im.base(&exe, &stem)?;
            let inter = interactions_for(&test);
            let must = must_contain_for(&test);
            let mut images = vec![img.clone()];
            images.extend(fixtures);
            let n = name.clone();
            jobs.push(job(&name, images, move || {
                let d: Vec<&str> = d.iter().map(String::as_str).collect();
                let must: Vec<&str> = must.iter().map(String::as_str).collect();
                run_qemu_case_full(n, fw, Media::Img, &img, Expect::UnitTests, &d, &must, &inter)
            }));
        }
        let mut extra = |name: String, args: &'static [&'static str], must: &'static [&'static str]| -> R<()> {
            if selected(&name) {
                let img = im.base(&exe, &stem)?;
                jobs.push(uefi_variant_job(name, &img, args, must));
            }
            Ok(())
        };
        if test == "user" {
            // ADR 0034: no network card at all (QEMU's default NIC removed):
            // the programs must still behave as on Linux (listen.c: a server
            // socket without a network).
            extra("ktest-user-nonic-uefi".into(), &["-nic", "none"], &[])?;
        }
        if test == "apic" {
            // Both local APIC access modes (Phase 2d). Without x2APIC in CPUID: MMIO xAPIC.
            extra("ktest-apic-xapic-uefi".into(), &["-cpu", "qemu64,-x2apic"], &["apic: mode=xapic"])?;
            if qemu::kvm_available() {
                extra("ktest-apic-x2apic-uefi".into(), &["-cpu", "host"], &["apic: mode=x2apic"])?;
            }
        }
        if matches!(test.as_str(), "boot" | "smp" | "time" | "apic") {
            // AMD CPU (ADR 0010): no CPUID 0x15, different topology. TCG: an AMD model can't
            // run under KVM on an Intel host. Must report the AMD vendor to count.
            extra(format!("ktest-{test}-amd-uefi"), &["-accel", "tcg", "-cpu", "EPYC-v4"], &["cpu: vendor=AuthenticAMD"])?;
        }
        if test == "random" {
            // Review N6: with RDSEED/RDRAND (QEMU's default CPU model has neither).
            extra("ktest-random-rdrand-uefi".into(), &["-cpu", "max"], &["random: ChaCha20 seeded from rd"])?;
        }
        if test == "smp" {
            // Concurrent clock reads on the narrow-counter path (QEMU's 24-bit PM timer).
            extra("ktest-smp-pmtimer-uefi".into(), &["-machine", "hpet=off"], &["time: ref=acpi-pm-timer"])?;
        }
        if test == "vice" && qemu::kvm_available() {
            // VICE with the clock real PCs have (invariant TSC: reading it costs no VM exit).
            extra("ktest-vice-invtsc-uefi".into(), &["-cpu", "host,+invtsc"], &["clock=tsc"])?;
        }
        if test == "pci" {
            // Legacy-only config access (Phase 2e): i440FX has no MCFG/ECAM.
            extra("ktest-pci-i440fx-uefi".into(), &["-machine", "pc"], &["pci: config access legacy"])?;
        }
        if test == "time" {
            // The other two clock paths (Phase 2c): no HPET -> ACPI PM timer as reference.
            extra("ktest-time-pmtimer-uefi".into(), &["-machine", "hpet=off"], &["time: ref=acpi-pm-timer"])?;
            // Invariant TSC drives the clock (what real PCs have). Needs KVM's `-cpu host`.
            if qemu::kvm_available() {
                extra("ktest-time-invtsc-uefi".into(), &["-cpu", "host,+invtsc"], &["clock=tsc"])?;
            } else if selected("ktest-time-invtsc-uefi") {
                jobs.push(job("ktest-time-invtsc-uefi", vec![], || Err("not run: needs KVM (-cpu host,+invtsc); see SETUP.md KVM section".into())));
            }
        }
    }

    // 3. Harness self-check: a red kernel must give a red result.
    let name = "harness-detects-failure";
    if selected(name) {
        let k = kernel::build(false, &["selftest-fail"])?;
        let t = im.base(&k, "selftest-fail")?;
        jobs.push(job(name, vec![t.clone()], move || run_qemu_case(name.into(), Fw::Uefi, Media::Img, &t, Expect::MustFail)));
    }

    // Made once, before cases run at the same time (`vice::x64sc()` syncs
    // and makes VICE); a failure shows in the cases that need them.
    if !jobs.is_empty() {
        let _ = vice_reference();
    }
    if jobs.iter().any(|j| j.name.starts_with("vice-settings-menu")) {
        let _ = vice_menu_reference("main");
    }
    // Base images only their variants were copied from: not needed any more.
    let booted: std::collections::HashSet<&PathBuf> = jobs.iter().flat_map(|j| &j.images).collect();
    for p in im.made.values().filter(|p| !booted.contains(p)) {
        let _ = std::fs::remove_file(p);
    }
    let prep = t_prep.elapsed();
    eprintln!("xtask: {} cases prepared in {:.1} s ({} serial)", jobs.len(), prep.as_secs_f64(), jobs.iter().filter(|j| j.serial).count());
    let (done, par, ser) = runner::run(jobs, parallel, &timing::durations());
    timing::sections(prep, par, ser);
    for d in done {
        results.push_timed(d.result, d.wall);
    }
    Ok(())
}

/// Phase 8b: one `ktest-usernet` run against the host side (sockhost).
fn usernet_case(name: &str, fw: Fw, img: &Path) -> R<CaseResult> {
    let hp = runner::port();
    let host = sockhost::start(hp, Duration::from_secs(60)).map_err(|e| format!("sockets host side: {e}"))?;
    let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{hp}-:{}", sockhost::GUEST_LISTEN);
    let devs = ["-netdev", netdev.as_str(), "-device", "virtio-net-pci,netdev=n0"];
    let must: &[&str] = if name.contains("txbusy") { &["(refusals injected)", "user: dead peer: idle "] } else { &[] };
    let mut r = run_qemu_case_full(name.to_string(), fw, Media::Img, img, Expect::UnitTests, &devs, must, &[])?;
    let (served, attempts) = host.finish_with_log();
    if served.as_deref() != Some("HELLO SERVER") {
        r.ok = false;
        r.detail = format!("the host client got {served:?} from the guest's server (attempts: {attempts}); {}", r.detail);
    } else {
        r.detail = format!("{}; guest server answered the host", r.detail);
    }
    Ok(r)
}

/// Phase 7: one `ktest-net` run on a NIC model, with the host side.
fn net_case(name: String, fw: Fw, model: &str, variant: &str, img: &Path) -> R<CaseResult> {
    let host = nethost::start(Duration::from_secs(60)).map_err(|e| format!("net host side: {e}"))?;
    let netdev = format!("user,id=n0,hostfwd=tcp:127.0.0.1:{}-:7", host.echo_port);
    let nic = if model == "usb-net" { format!("{model},netdev=n0,bus=xhci.0") } else { format!("{model},netdev=n0") };
    let mut devs = vec!["-netdev", netdev.as_str(), "-device", nic.as_str()];
    if model == "usb-net" {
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
    let order = match model {
        "virtio-net-pci" => Some("virtio0: reset, queues set up, then bus master on"),
        "e1000" | "e1000e" | "igb" => Some("e1000-0: reset, rings at "),
        "rtl8139" => Some("rtl8139-0: reset, buffers at "),
        _ => None,
    };
    let must: Vec<&str> = must.iter().copied().chain(order).collect();
    let mut r = run_qemu_case_full(name, fw, Media::Img, img, Expect::UnitTests, &devs, &must, &[])?;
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
    Ok(r)
}

/// Phase 6: one `ktest-audio` run; QEMU records what the guest plays.
fn audio_case(name: String, fw: Fw, ctrl: &str, codec: &str, img: &Path, wav: &Path) -> R<CaseResult> {
    let _ = std::fs::remove_file(wav);
    let dev = format!("wav,id=snd0,path={},out.frequency=48000,out.channels=2,out.format=s16", wav.display());
    // use-timer=false: the audio backend pulls the data. With QEMU's default
    // timer-driven pacing, the emulated DMA sometimes runs ~4 % fast and QEMU
    // drops 2048-frame chunks of what the guest played (observed 2026-12-01).
    let codec_dev = format!("{codec},audiodev=snd0,bus=hda.0,use-timer=false");
    let ctrl_dev = format!("{ctrl},id=hda");
    let devs = ["-audiodev", dev.as_str(), "-device", ctrl_dev.as_str(), "-device", codec_dev.as_str()];
    let mut r = run_qemu_case_full(name, fw, Media::Img, img, Expect::UnitTests, &devs, &["audio: tone sequence done", "audio: volume and mute done"], &[])?;
    if r.ok {
        match wav::check_tone_sequence(wav) {
            Ok(s) => r.detail = format!("{}; recorded: {s}", r.detail),
            Err(e) => {
                r.ok = false;
                r.detail = format!("recording ({}): {e}", wav.display());
            }
        }
    }
    Ok(r)
}

/// The owner's setup: a FAT32 partition of their own on the boot stick
/// (read-only under /disks/MYDISK), plus a PC disk whose EFI system
/// partition must not be shown. The run writes to a copy of the image;
/// the user partition must be byte for byte the same afterwards.
fn drives_case(name: String, fw: Fw, img: &Path) -> R<CaseResult> {
    let dir = util::test_dir();
    let disk = dir.join(format!("{name}-stick.img"));
    let pc = dir.join(format!("{name}-pcdisk.img"));
    let files = [("TEST.PRG", c64media::exit_prg(44)), ("C64/HELLO.TXT", b"HELLO FROM WINDOWS\r\n".to_vec())];
    let offset = timing::time(Phase::ImageOther, &name, || -> R<u64> {
        util::copy(img, &disk)?;
        let offset = image::add_user_partition(&disk, 64, "MYDISK", &files)?;
        image::esp_disk(&pc, 64, "PCESP")?;
        Ok(offset)
    })?;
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
    Ok(r)
}

/// Printer, RS232, screenshot, sound recording (docs/vice-features.md).
/// Host side for RS232: a TCP server that answers 'P' once the C64's text
/// has arrived.
fn vicedevices_case(name: String, fw: Fw, img: &Path) -> R<CaseResult> {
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
    let r = run_qemu_case_full(name, fw, Media::Img, img, Expect::UnitTests, &[], &[], &[]);
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let got = server.join().unwrap_or_default();
    let mut r = r?;
    r.detail = format!("{}; RS232 host got {:?}", r.detail, got);
    Ok(r)
}

/// WiC64 (docs/vice-features.md §2): the C64 program against the host side.
fn wic64_case(name: String, fw: Fw, img: &Path) -> R<CaseResult> {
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
    Ok(r)
}

/// Review V1: without a network the WiC64 reports 0.0.0.0.
fn wic64_offline_case(name: &str, img: &Path) -> R<CaseResult> {
    let mut r = run_qemu_case_full(name.to_string(), Fw::Uefi, Media::Img, img, Expect::UnitTests, &[], &["wic64: offline: version, IP 0.0.0.0: passed"], &[])?;
    let log = std::fs::read_to_string(qemu::log_path(&r.name)).unwrap_or_default();
    if let Some(code) = log.lines().find_map(|l| l.strip_prefix("wic64: exit ")).and_then(|r| r.split_whitespace().next()).and_then(|c| c.parse::<i64>().ok()) {
        r.detail = format!("{}; {}", r.detail, wic64test::explain(code));
    }
    if let Some(l) = log.lines().find(|l| l.starts_with("wic64: exit ")) {
        r.detail = format!("{}; {l}", r.detail);
    }
    Ok(r)
}

/// Phase 9c: disk image + cartridge (exit codes, in the kernel test) and a
/// SID tone through HD Audio, recorded by QEMU and checked here.
fn vicemedia_case(name: String, fw: Fw, img: &Path, wav: &Path) -> R<CaseResult> {
    let _ = std::fs::remove_file(wav);
    let dev = format!("wav,id=snd0,path={},out.frequency=48000,out.channels=2,out.format=s16", wav.display());
    let devs = ["-audiodev", dev.as_str(), "-device", "intel-hda,id=hda", "-device", "hda-output,audiodev=snd0,bus=hda.0,use-timer=false"];
    let mut r = run_qemu_case_full(name, fw, Media::Img, img, Expect::UnitTests, &devs, &["vicemedia: tone program done"], &[])?;
    if r.ok {
        match wav::check_steady_tone(wav, 440.0, 3000.0) {
            Ok(s) => r.detail = format!("{}; SID tone recorded: {s}", r.detail),
            Err(e) => {
                r.ok = false;
                r.detail = format!("SID tone recording ({}): {e}", wav.display());
            }
        }
    }
    Ok(r)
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
/// Owner decision 2026-12-11: VirtualBox is not the main target, so its known
/// VirtualBox-only failures are not run there (PROGRESS "Known failures"):
/// `ktest-net-virtio-net-efi` (host side's replies get lost now and then) and
/// `ktest-vicemedia-efi` (the 1351 mouse test sees no movement). Both run in QEMU.
const VBOX_NOT_MAIN_TARGET: &str = "known VirtualBox-only failure; VirtualBox is not the main target (owner, 2026-12-11); runs in QEMU";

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

/// How long a VirtualBox case may take. `vicereal` runs VICE four times for up to a minute of C64 time each, and
/// waits several times for the seconds `/real` keeps a drive (as in QEMU, where it has 240 s too).
fn vbox_limit(name: &str) -> u64 {
    if name.starts_with("ktest-vicereal") { 240 } else { 90 }
}

fn run_vbox_case(name: &str, fw: Fw, media: Media, image: &Path) -> R<vbox::Outcome> {
    let keys = vbox_keys_for(name);
    let extra = vbox_extra_for(name);
    let limit = Duration::from_secs(vbox_limit(name));
    let o = timing::time(Phase::Vbox, name, || vbox::run_case_full(name, fw, media, image, limit, &keys, &extra))?;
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
    timing::time(Phase::Vbox, name, || vbox::run_case_full(name, fw, media, image, limit, &keys, &extra))
}

fn vbox_suite(results: &mut Results) -> R<()> {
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
                        // The VMs have no network card (`--nic1 none`): for its first
                        // 10 s VICE shows the "no network card" notice (ADR 0034), so
                        // the screen is VICE's Linux start screen with or without it.
                        Some(p) => match vice_reference().and_then(|r| {
                            screenshot::check_vice_notice(p, &o.log, &r).or_else(|notice| screenshot::check_vice_screen(p, &o.log, &r).map_err(|plain| format!("{plain} (with the notice: {notice})")))
                        }) {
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
                if tag == "virtio-net" {
                    SKIPPED.lock().unwrap().push((name, VBOX_NOT_MAIN_TARGET));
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
        if test == "vicemedia" {
            SKIPPED.lock().unwrap().push((name, VBOX_NOT_MAIN_TARGET));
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
        if test != "storage" && !qemu_devices_for(&test)?.0.is_empty() {
            // Needs QEMU's specific device set (e.g. qemu-xhci + usb-kbd/mouse/tablet/hub).
            SKIPPED.lock().unwrap().push((name, "needs QEMU's device set; not run on VirtualBox"));
            continue;
        }
        eprintln!("xtask: vbox {name} ...");
        let r = match run_vbox_case(&name, Fw::Uefi, Media::Img, &t.img) {
            Ok(o) => {
                let mut problems = Vec::new();
                if !o.got_result {
                    problems.push(format!("no VICEBOOT-RESULT line within {} s", vbox_limit(&name)));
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

/// A QEMU run starts by removing the disk images from out/test (earlier
/// runs built them there; 128 MiB each). Other files stay: only files a
/// case of this run writes are replaced (`keep_failed_qemu_files`), so logs
/// kept under other names survive.
fn clean_out_test() {
    let dir = out().join("test");
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().is_some_and(|x| x == "img" || x == "iso") {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

/// QEMU cases write to the WSL disk (`util::test_dir()`). For each case of
/// this run, its files of the same names in out/test (from earlier runs)
/// are removed; a failed case's files (serial log, stderr, screenshots,
/// recordings) are copied there, and its detail points there.
fn keep_failed_qemu_files(results: &mut [CaseResult]) {
    let (from, to) = (util::test_dir(), out().join("test"));
    let _ = util::mkdirs(&to);
    let files: Vec<PathBuf> = std::fs::read_dir(&from).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    for r in results.iter_mut().filter(|r| r.suite == "qemu") {
        let prefix = format!("qemu-{}", r.name);
        for f in &files {
            let n = f.file_name().unwrap_or_default().to_string_lossy();
            if !n.starts_with(&prefix) || f.extension().is_some_and(|x| x == "img" || x == "iso") {
                continue;
            }
            let _ = std::fs::remove_file(to.join(&*n));
            if !r.ok {
                let _ = std::fs::copy(f, to.join(&*n));
            }
        }
        if !r.ok {
            r.detail = r.detail.replace(&from.display().to_string(), &to.display().to_string());
        }
    }
}

/// `cargo xtask test quick`: host tests, two boots, and the cases of the
/// areas a change touches (`--area`, or from `git status`).
fn cmd_quick(mut o: TestOpts) -> R<()> {
    let areas = match o.areas.take() {
        Some(a) => {
            for x in &a {
                if !AREAS.iter().any(|(n, _, _)| n == x) {
                    return Err(format!("unknown area {x}; areas: {}", AREAS.iter().map(|a| a.0).collect::<Vec<_>>().join(" ")));
                }
            }
            (a, Vec::new())
        }
        None => areas_from_changes()?,
    };
    let (areas, extra) = areas;
    let mut patterns: Vec<String> = ["host-", "boot-uefi-img", "boot-bios-usb-mbr"].map(String::from).to_vec();
    for a in &areas {
        if let Some((_, _, cases)) = AREAS.iter().find(|(n, _, _)| n == a) {
            patterns.extend(cases.iter().map(|c| c.to_string()));
        }
    }
    patterns.extend(extra);
    patterns.extend(o.only.take().unwrap_or_default());
    eprintln!("xtask: quick: areas {}; cases matching {}", if areas.is_empty() { "none".to_string() } else { areas.join(" ") }, patterns.join(" "));
    let _ = FILTER.set(Some(patterns));
    cmd_test(&o, true, false)
}

/// Areas for `test quick`: (name, source paths it covers, case-name texts).
/// `core` is for kernel files no other area claims.
const AREAS: &[(&str, &[&str], &[&str])] = &[
    ("c64", &["c64-rs/", "cargo-c64/", "xtask/src/mos.rs", "xtask/src/c64rs.rs", "xtask/src/c64examples.rs", "xtask/src/c64run.rs"], &["c64rs-"]),
    // The SDK's documentation site (ADR 0080).
    ("docs", &["xtask/src/site/", "docs/sdk/", "tools/site-check.js"], &["c64rs-site", "c64rs-doc"]),
    // The SDK in a release, installed on Linux and Windows (ADR 0078).
    ("sdk", &["c64-sdk-setup/", "xtask/src/sdkrelease.rs", "cargo-c64/src/new.rs", "cargo-c64/Cargo.toml"], &["release-sdk-"]),
    (
        "net",
        &["kernel/src/net/", "userland/nettests/", "xtask/src/nethost.rs", "xtask/src/sockhost.rs", "tools/rx_blaster.py"],
        &["ktest-net-", "ktest-usernet", "ktest-tcprto", "net-failover", "nonet-", "nonic-", "ktest-rxtest", "boot-kernel-log", "ktest-wic64"],
    ),
    ("usb", &["kernel/src/usb/", "shared/iecbridge/", "userland/iectests/", "vice-port/vbui/opencbm_vb.c", "vice-port/include/opencbm_vb.h", "vice-port/arch/shared/dynlib.c", "kernel/tests/iec.rs", "kernel/tests/viceiec.rs", "kernel/tests/vicereal.rs", "kernel/src/fs/realfs.rs", "vice-port/patches/0009-lazy-slow-disk-images.patch"], &["ktest-usb-", "ktest-iec", "ktest-viceiec", "ktest-vicereal", "host-iecbridge", "ktest-hid-", "ktest-storage-", "boot-bios-usb", "boot-uefi-usb", "ktest-net-usb-net"]),
    ("audio", &["kernel/src/audio/", "shared/hda/", "xtask/src/wav.rs"], &["ktest-audio", "vice-audio-menu", "debug-console-", "ktest-vicemedia"]),
    (
        "vice",
        &["vice-port/", "vice/", "kernel/src/vicerun.rs", "kernel/src/romset.rs", "shared/romset/", "xtask/src/release.rs", "README", "xtask/src/vice.rs", "xtask/src/c64media.rs", "xtask/src/testprogs.rs", "xtask/src/vicemon.rs", "xtask/src/wic64test.rs", "xtask/src/screenshot.rs"],
        &["ktest-vice", "vice-", "ktest-wic64", "ktest-testprogs", "debug-console-vice", "harness-rejects-wrong-screenshot", "nonic-", "release-", "c64rs-run-"],
    ),
    ("user", &["kernel/src/user/", "userland/", "xtask/src/userland.rs", "xtask/src/musl.rs", "xtask/src/cxx.rs"], &["ktest-user-", "ktest-usernet", "ktest-vicerun", "ktest-vice-", "nonic-"]),
    (
        "fs",
        &["kernel/src/fs/", "kernel/src/block/", "kernel/src/logsave.rs", "kernel/src/klog.rs", "shared/fat32/", "shared/gpt/", "shared/ustar/", "xtask/src/image.rs"],
        &["ktest-fs-", "ktest-persist", "ktest-drives", "ktest-storage", "boot-kernel-log", "boot-uefi-usb-mbr-stale-gpt", "ktest-net-conf"],
    ),
    ("time", &["kernel/src/time.rs", "kernel/src/apic.rs", "kernel/src/rtc.rs", "kernel/src/watchdog.rs"], &["ktest-time", "ktest-apic", "ktest-smp", "watchdog-"]),
    (
        "video",
        &["kernel/src/fb.rs", "kernel/src/gfx.rs", "kernel/src/igpu.rs", "kernel/src/console.rs", "kernel/src/panic_screen.rs", "shared/video/", "shared/testpattern/"],
        &["ktest-video", "test-pattern-", "video-test-", "debug-console-", "watchdog-stall"],
    ),
    ("input", &["kernel/src/ps2.rs", "kernel/src/input.rs", "shared/c64keymap/"], &["ktest-ps2", "ktest-hid", "vice-keyboard-monitor", "video-test-"]),
    (
        "core",
        &["kernel/src/", "kernel/Cargo", "kernel/build.rs", "kernel/x86_64", "boot/"],
        &["ktest-boot-", "ktest-memory", "ktest-smp", "ktest-cpu", "ktest-acpi", "ktest-pci", "ktest-reclaim", "ktest-panic", "ktest-random", "ktest-user-", "harness-"],
    ),
];

/// Areas touched by the uncommitted changes (`git status`), plus
/// `ktest-<name>-` for each changed kernel/tests/<name>.rs.
fn areas_from_changes() -> R<(Vec<String>, Vec<String>)> {
    let st = util::output(std::process::Command::new("git").current_dir(util::root()).args(["status", "--porcelain=v1", "-uall"]))?;
    let mut areas: Vec<String> = Vec::new();
    let mut extra = Vec::new();
    for line in st.lines() {
        let path = line.get(3..).unwrap_or("").rsplit(" -> ").next().unwrap_or("").trim_matches('"');
        if let Some(t) = path.strip_prefix("kernel/tests/").and_then(|f| f.strip_suffix(".rs")) {
            extra.push(format!("ktest-{t}-"));
            continue;
        }
        let specific = AREAS.iter().filter(|(n, _, _)| *n != "core").find(|(_, paths, _)| paths.iter().any(|p| path.starts_with(p)));
        let area = specific.or_else(|| AREAS.iter().find(|(n, paths, _)| *n == "core" && paths.iter().any(|p| path.starts_with(p))));
        if let Some((n, _, _)) = area {
            if !areas.iter().any(|a| a == n) {
                areas.push(n.to_string());
            }
        }
    }
    Ok((areas, extra))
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
fn host_suite(results: &mut Results) {
    for krate in ["testpattern", "c64keymap", "ustar", "gpt", "fat32", "video", "hda", "chacha", "romset", "iecbridge", "cargo-c64", "xtask", "c64-data"] {
        let name = format!("host-{krate}");
        if !selected(&name) {
            continue;
        }
        let out = timing::time(Phase::Host, &name, || {
            let mut c = std::process::Command::new("cargo");
            c.current_dir(util::root()).args(["test", "-q"]);
            if krate == "c64-data" {
                // The C64's source, with disk drives that only exist in memory: a workspace of its own.
                c.args(["--manifest-path", "c64-rs/c64-data/host/Cargo.toml"]).env("CARGO_TARGET_DIR", util::cache().join("c64data-host"));
            } else {
                c.args(["-p", krate]);
            }
            c.output()
        });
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

fn cmd_test(o: &TestOpts, do_qemu: bool, do_vbox: bool) -> R<()> {
    util::require_linux()?;
    if FILTER.get().is_none() {
        let _ = FILTER.set(o.only.clone());
    }
    let run_start = Instant::now();
    let mut results = Results::new();
    let mut errors = Vec::new();
    if do_qemu {
        clean_out_test();
    }
    // Host unit tests of the shared crates (pattern, keymap): fast, run with every suite.
    host_suite(&mut results);
    // The c64-rs test programs in x64sc (Step 2, ADR 0036).
    c64rs::suite(&mut results);
    c64examples::suite(&mut results);
    // The SDK in a release, installed and used (ADR 0078).
    sdkrelease::suite(&mut results);
    if do_qemu {
        if let Err(e) = qemu_suite(&mut results, o.jobs.unwrap_or(3)) {
            errors.push(format!("qemu suite aborted: {e}"));
        }
    }
    if do_vbox {
        if let Err(e) = vbox_suite(&mut results) {
            errors.push(format!("vbox suite aborted: {e}"));
        }
    }

    let cases: Vec<(String, bool, Duration)> =
        results.v.iter().zip(&results.walls).filter(|(r, _)| r.suite != "skip").map(|(r, &t)| (r.name.clone(), r.ok, t)).collect();
    timing::save_durations(&cases);
    let mut results = results.v;
    results.retain(|r| r.suite != "skip");
    keep_failed_qemu_files(&mut results);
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
    let report = report + &timing::report(run_start, &cases);
    let _ = std::fs::write(out().join("test/report.md"), &report);
    if failed > 0 || results.is_empty() { Err(format!("{failed} test case(s) failed")) } else { Ok(()) }
}
