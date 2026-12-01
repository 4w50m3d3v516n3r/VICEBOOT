//! VirtualBox acceptance runner (Windows VirtualBox driven from WSL via VBoxManage.exe).
//!
//! Each case builds a throw-away VM `viceboot-test-<case>` with its files under
//! out/vbox/, boots it headless with COM1 logged to a file, waits for the
//! kernel's `VICEBOOT-RESULT:` line, takes a screenshot, then powers it off and
//! deletes it. VirtualBox has no isa-debug-exit device, so the serial result
//! line is the only signal.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::qemu::{Fw, Media};
use crate::util::{R, copy, mkdirs, out, output, run};

fn vboxmanage() -> String {
    std::env::var("VBOXMANAGE").unwrap_or_else(|_| "/mnt/c/Program Files/Oracle/VirtualBox/VBoxManage.exe".into())
}

/// vCPUs per test VM (default 4; VICEBOOT_VBOX_CPUS overrides, for experiments).
pub fn cpus() -> u32 {
    std::env::var("VICEBOOT_VBOX_CPUS").ok().and_then(|v| v.parse().ok()).unwrap_or(4)
}

fn vbm() -> Command {
    Command::new(vboxmanage())
}

/// WSL path → Windows path (VBoxManage.exe only understands Windows paths).
fn win(p: &Path) -> R<String> {
    Ok(output(Command::new("wslpath").arg("-w").arg(p))?.trim().to_string())
}

pub fn version() -> R<String> {
    Ok(output(vbm().arg("--version"))?.trim().to_string())
}

fn cleanup(vm: &str) {
    let _ = vbm().args(["controlvm", vm, "poweroff"]).output();
    // Give VirtualBox a moment to release the session lock.
    for _ in 0..20 {
        let o = vbm().args(["showvminfo", vm, "--machinereadable"]).output();
        match o {
            Ok(o) if o.status.success() && String::from_utf8_lossy(&o.stdout).contains("VMState=\"running\"") => {
                std::thread::sleep(Duration::from_millis(250))
            }
            _ => break,
        }
    }
    let _ = vbm().args(["unregistervm", vm, "--delete"]).output();
}

pub struct Outcome {
    pub log: String,
    pub got_result: bool,
    pub elapsed: Duration,
    pub screenshot: Option<PathBuf>,
}

/// When `when` appears in the serial log, send these raw PS/2 set-1 scancodes
/// (hex bytes) with `VBoxManage controlvm … keyboardputscancode`. VirtualBox has
/// no command-line way to inject mouse events.
pub struct KeyInjection {
    pub when: &'static str,
    pub scancodes: Vec<&'static str>,
}

pub fn run_case_with(case: &str, fw: Fw, media: Media, image: &Path, timeout: Duration, keys: &[KeyInjection]) -> R<Outcome> {
    run_case_full(case, fw, media, image, timeout, keys, &[])
}

/// `vm_extra`: additional `modifyvm` arguments (e.g. USB keyboard/tablet).
pub fn run_case_full(case: &str, fw: Fw, media: Media, image: &Path, timeout: Duration, keys: &[KeyInjection], vm_extra: &[&str]) -> R<Outcome> {
    let vm = format!("viceboot-test-{case}");
    let base = out().join("vbox");
    let results = out().join("test");
    mkdirs(&base)?;
    mkdirs(&results)?;
    let log = results.join(format!("vbox-{case}.log"));
    let png = results.join(format!("vbox-{case}.png"));
    let _ = std::fs::remove_file(&log);
    let _ = std::fs::remove_file(&png);

    cleanup(&vm);

    // Medium: VDI converted from the raw image, or a private copy of the ISO
    // (`unregistervm --delete` deletes attached media, never point it at out/viceboot.iso).
    let (medium, kind) = match media {
        Media::Img | Media::ImgWritable | Media::UsbStick => {
            let vdi = base.join(format!("{vm}.vdi"));
            let _ = vbm().args(["closemedium", "disk"]).arg(win(&vdi)?).arg("--delete").output();
            let _ = std::fs::remove_file(&vdi);
            run(vbm().args(["convertfromraw"]).arg(win(image)?).arg(win(&vdi)?).args(["--format", "VDI"]))?;
            (vdi, "hdd")
        }
        Media::Iso => {
            let iso = base.join(format!("{vm}.iso"));
            let _ = vbm().args(["closemedium", "dvd"]).arg(win(&iso)?).output();
            copy(image, &iso)?;
            (iso, "dvddrive")
        }
    };

    run(vbm().args(["createvm", "--name", &vm, "--ostype", "Other_64", "--register", "--basefolder"]).arg(win(&base)?))?;
    run(vbm()
        .args(["modifyvm", &vm])
        .args(["--firmware", if fw == Fw::Uefi { "efi" } else { "bios" }])
        .args(["--memory", "256", "--cpus"])
        .arg(cpus().to_string())
        .args(["--graphicscontroller", "vmsvga"])
        .args(["--audio-enabled", "off", "--nic1", "none"])
        .args(["--usb-xhci", "on"])
        .args(vm_extra)
        .args(["--uart1", "0x3F8", "4", "--uartmode1", "file"])
        .arg(win(&log)?)
        .args(["--boot1", if media == Media::Iso { "dvd" } else { "disk" }, "--boot2", "none", "--boot3", "none", "--boot4", "none"]))?;
    run(vbm().args(["storagectl", &vm, "--name", "SATA", "--add", "sata", "--controller", "IntelAhci", "--portcount", "1"]))?;
    run(vbm()
        .args(["storageattach", &vm, "--storagectl", "SATA", "--port", "0", "--device", "0", "--type", kind, "--medium"])
        .arg(win(&medium)?))?;

    let start = Instant::now();
    let started = run(vbm().args(["startvm", &vm, "--type", "headless"]));
    if let Err(e) = started {
        cleanup(&vm);
        return Err(e);
    }
    let mut text = String::new();
    let mut got_result = false;
    let mut next_key = 0;
    while start.elapsed() < timeout {
        text = std::fs::read_to_string(&log).unwrap_or_default();
        if next_key < keys.len() && text.contains(keys[next_key].when) {
            let k = &keys[next_key];
            let _ = vbm().args(["controlvm", &vm, "keyboardputscancode"]).args(&k.scancodes).output();
            next_key += 1;
        }
        if text.lines().any(|l| l.trim_end().starts_with("VICEBOOT-RESULT:")) {
            got_result = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let elapsed = start.elapsed();
    let screenshot = run(vbm().args(["controlvm", &vm, "screenshotpng"]).arg(win(&png)?)).ok().map(|_| png);
    if !got_result {
        // Keep VirtualBox's view before the VM is deleted: its state and its own log.
        let state = vbm()
            .args(["showvminfo", &vm, "--machinereadable"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.starts_with("VMState")).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let _ = std::fs::write(results.join(format!("vbox-{case}.vmstate")), state);
        let vbox_log = base.join(&vm).join("Logs").join("VBox.log");
        let _ = std::fs::copy(&vbox_log, results.join(format!("vbox-{case}.vboxlog")));
    }
    cleanup(&vm);
    // `unregistervm --delete` removes hard disks (the VDI) but leaves DVD images.
    if media == Media::Iso {
        let _ = vbm().args(["closemedium", "dvd"]).arg(win(&medium)?).output();
        let _ = std::fs::remove_file(&medium);
    }
    Ok(Outcome { log: text, got_result, elapsed, screenshot })
}
