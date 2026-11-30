//! `cargo xtask <command>`: the single entry point for building and testing VICEBOOT.
//! Runs inside WSL2 (SETUP.md). See `cargo xtask help`.

mod image;
mod kernel;
mod limine;
mod qemu;
mod qmp;
mod screenshot;
mod util;
mod vbox;

use std::path::{Path, PathBuf};
use std::time::Duration;

use qemu::{Fw, Media};
use util::{R, out};

const HELP: &str = "\
cargo xtask <command>

  build [--release]                 kernel + images -> out/viceboot.img, out/viceboot.iso
  qemu [--bios|--uefi] [--iso]      build, then run interactively (default: --uefi, disk image)
  test qemu                         headless QEMU suite (BIOS+UEFI, disk image + ISO, kernel tests)
  test vbox                         VirtualBox acceptance suite (BIOS+EFI, disk image + ISO)
  test all                          everything that runs without real hardware
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match a.as_slice() {
        ["build", rest @ ..] => cmd_build(rest.contains(&"--release")).map(|_| ()),
        ["qemu", rest @ ..] => cmd_qemu(rest),
        ["test", "qemu"] => cmd_test(true, false),
        ["test", "vbox"] => cmd_test(false, true),
        ["test", "all"] => cmd_test(true, true),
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
}

fn make_images(kernel: &Path, dir: &Path, stem: &str) -> R<Images> {
    make_images_with(kernel, dir, stem, None)
}

fn make_images_with(kernel: &Path, dir: &Path, stem: &str, cmdline: Option<&str>) -> R<Images> {
    util::require_linux()?;
    let limine = limine::ensure()?;
    let selftest = util::cache().join("selftest.bin");
    image::write_selftest_module(&selftest)?;
    let conf = image::limine_conf(cmdline)?;
    let p = image::Payload { kernel, limine: &limine, selftest: &selftest, conf: &conf };
    let img = dir.join(format!("{stem}.img"));
    let iso = dir.join(format!("{stem}.iso"));
    image::build_img(&p, &img)?;
    image::build_iso(&p, &iso)?;
    Ok(Images { img, iso })
}

fn cmd_build(release: bool) -> R<Images> {
    util::require_linux()?;
    let k = kernel::build(release, &[])?;
    let imgs = make_images(&k, &out(), "viceboot")?;
    eprintln!("xtask: built {} and {}", imgs.img.display(), imgs.iso.display());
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
                ("boot.selftest_module: ok", "intact selftest module"),
                ("boot.fb0.pattern: drawn, 0 readback mismatches", "test pattern drawn and read back"),
            ] {
                if !starts(prefix) {
                    return Err(format!("no {what} (`{prefix}...`)"));
                }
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
    if m == Media::Iso { "iso" } else { "img" }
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
    let log_path = qemu::log_path(&name);
    let png = qemu::png_path(&name);
    let _ = std::fs::remove_file(&png);
    // Boot: screenshot required and checked against the test pattern.
    // UnitTests: a screenshot is taken if the binary holds after PASS (expected-panic
    // binaries do, so the panic screen is kept in out/test/); ordinary test binaries
    // leave through isa-debug-exit before that.
    let want_shot = matches!(expect, Expect::Boot | Expect::DebugConsole);
    let take_shot = matches!(expect, Expect::Boot | Expect::UnitTests | Expect::DebugConsole);
    let o = qemu::run_headless(fw, media, image, &log_path, Duration::from_secs(60), &name, take_shot.then_some(png.as_path()), extra)?;
    // Held runs are stopped by QMP `quit` (exit 0); others leave through isa-debug-exit.
    let want_code = match expect {
        Expect::Boot | Expect::DebugConsole => 0,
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
    for want in must_contain {
        if !o.log.contains(want) {
            problems.push(format!("expected `{want}` in the log"));
        }
    }
    let mut shot_note = String::new();
    if !want_shot {
        match &o.screenshot {
            Some(Ok(p)) => shot_note = format!(", screen saved: {}", p.display()),
            Some(Err(e)) => problems.push(format!("screenshot failed: {e}")),
            None => {}
        }
    } else {
        match o.screenshot {
            None => problems.push("no screenshot taken (no PASS line?)".into()),
            Some(Err(e)) => problems.push(format!("screenshot failed: {e}")),
            Some(Ok(p)) => match if matches!(expect, Expect::DebugConsole) {
                screenshot::check_debug_console(&p, &o.log)
            } else {
                screenshot::check_test_pattern(&p, &o.log)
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
        match screenshot::check_test_pattern(&bad, log) {
            Ok(_) => Err("an all-black screenshot was accepted".into()),
            Err(_) => Ok(()),
        }
    })();
    match result {
        Ok(()) => CaseResult { suite: "qemu", name, ok: true, detail: "all-black screenshot rejected".into() },
        Err(e) => CaseResult { suite: "qemu", name, ok: false, detail: e },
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
    let ref_png = qemu::png_path("boot-uefi-img");
    let ref_log = std::fs::read_to_string(qemu::log_path("boot-uefi-img")).unwrap_or_default();
    if ref_png.exists() {
        results.push(screenshot_checker_rejects_wrong_image(&ref_png, &ref_log));
    }

    // 1b. Debug mode (`cmdline: debug`): the on-screen log for PCs without serial (SPEC §4).
    let k = kernel::build(false, &[])?;
    let d = make_images_with(&k, &dir, "debug-console", Some("debug"))?;
    for fw in [Fw::Bios, Fw::Uefi] {
        let name = format!("debug-console-{}", fw_tag(fw));
        results.push(run_qemu_case(name, fw, Media::Img, &d.img, Expect::DebugConsole)?);
    }

    // 2. In-kernel test binaries (custom_test_frameworks), BIOS + UEFI.
    for (test, exe) in kernel::build_tests()? {
        let t = make_images(&exe, &dir, &format!("ktest-{test}"))?;
        for fw in [Fw::Bios, Fw::Uefi] {
            let name = format!("ktest-{test}-{}", fw_tag(fw));
            results.push(run_qemu_case(name, fw, Media::Img, &t.img, Expect::UnitTests)?);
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
                    &["invariant=true"],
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

fn vbox_suite(results: &mut Vec<CaseResult>) -> R<()> {
    eprintln!("xtask: VirtualBox suite (VBoxManage {})", vbox::version()?);
    let imgs = cmd_build(false)?;
    for fw in [Fw::Bios, Fw::Uefi] {
        for (media, image) in [(Media::Img, &imgs.img), (Media::Iso, &imgs.iso)] {
            let name = format!("boot-{}-{}", if fw == Fw::Uefi { "efi" } else { "bios" }, media_tag(media));
            eprintln!("xtask: vbox {name} ...");
            let r = match vbox::run_case(&name, fw, media, image, Duration::from_secs(90)) {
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
                        Some(p) => match screenshot::check_test_pattern(p, &o.log) {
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

    // Kernel test binaries on VirtualBox's platform too (PIIX3, no HPET, xAPIC,
    // different timer behaviour under Hyper-V), EFI only to keep the suite short.
    let dir = out().join("test");
    for (test, exe) in kernel::build_tests()? {
        let t = make_images(&exe, &dir, &format!("ktest-{test}"))?;
        let name = format!("ktest-{test}-efi");
        eprintln!("xtask: vbox {name} ...");
        let r = match vbox::run_case(&name, Fw::Uefi, Media::Img, &t.img, Duration::from_secs(90)) {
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

fn cmd_test(do_qemu: bool, do_vbox: bool) -> R<()> {
    util::require_linux()?;
    let mut results = Vec::new();
    let mut errors = Vec::new();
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

    let mut report = String::from("| suite | case | result | detail |\n|---|---|---|---|\n");
    for r in &results {
        report.push_str(&format!("| {} | {} | {} | {} |\n", r.suite, r.name, if r.ok { "PASS" } else { "FAIL" }, r.detail));
    }
    for e in &errors {
        report.push_str(&format!("| - | - | ERROR | {e} |\n"));
    }
    let failed = results.iter().filter(|r| !r.ok).count() + errors.len();
    println!("\n{report}");
    println!("{} passed, {} failed", results.iter().filter(|r| r.ok).count(), failed);
    let _ = util::mkdirs(&out().join("test"));
    let _ = std::fs::write(out().join("test/report.md"), &report);
    if failed > 0 || results.is_empty() { Err(format!("{failed} test case(s) failed")) } else { Ok(()) }
}
