//! `cargo xtask <command>`: the single entry point for building and testing VICEBOOT.
//! Runs inside WSL2 (SETUP.md). See `cargo xtask help`.

mod image;
mod kernel;
mod limine;
mod qemu;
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
    util::require_linux()?;
    let limine = limine::ensure()?;
    let p = image::Payload { kernel, limine: &limine };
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
}

fn check_log(log: &str, fw: Fw, expect: Expect) -> Result<(), String> {
    let has = |s: &str| log.lines().any(|l| l.trim_end() == s);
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
            if !has("VICEBOOT-RESULT: PASS") {
                return Err("no `VICEBOOT-RESULT: PASS`".into());
            }
        }
        Expect::UnitTests => {
            if !log.lines().any(|l| l.starts_with("test result: ok.")) || !has("VICEBOOT-RESULT: PASS") {
                return Err("kernel tests did not all pass".into());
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
    let log_path = qemu::log_path(&name);
    let o = qemu::run_headless(fw, media, image, &log_path, Duration::from_secs(60), &name)?;
    let want_code = if matches!(expect, Expect::MustFail) { qemu::EXIT_FAIL } else { qemu::EXIT_PASS };
    let mut problems = Vec::new();
    if o.timed_out {
        problems.push("timed out after 60 s".to_string());
    } else if o.exit_code != Some(want_code) {
        problems.push(format!("exit code {:?}, want {want_code}", o.exit_code));
    }
    if let Err(e) = check_log(&o.log, fw, expect) {
        problems.push(e);
    }
    let ok = problems.is_empty();
    let detail = if ok {
        format!("{:.1} s", o.elapsed.as_secs_f64())
    } else {
        format!("{} (log: {})", problems.join("; "), log_path.display())
    };
    Ok(CaseResult { suite: "qemu", name, ok, detail })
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

    // 2. In-kernel test binaries (custom_test_frameworks), BIOS + UEFI.
    for (i, exe) in kernel::build_tests()?.iter().enumerate() {
        let t = make_images(exe, &dir, &format!("kernel-tests-{i}"))?;
        for fw in [Fw::Bios, Fw::Uefi] {
            let name = format!("kernel-tests-{i}-{}", fw_tag(fw));
            results.push(run_qemu_case(name, fw, Media::Img, &t.img, Expect::UnitTests)?);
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
                    let shot = o.screenshot.map(|p| p.display().to_string()).unwrap_or_else(|| "no screenshot".into());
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
