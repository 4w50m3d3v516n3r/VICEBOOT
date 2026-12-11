//! VICE x64sc on VICEBOOT (Phase 9, ADR 0018): the static binary from
//! `/bin/x64sc` runs in ring 3 with VICE's system directory `/vice` (ROMs
//! included), draws through `/dev/vbvideo`, plays through `/dev/vbaudio`.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use kernel::{fs, kprintln, user};

kernel::test_entry!(test_main);

const HOME: &str = "/disks/vicehome";

fn prepare_home() {
    for d in ["", "/.cache", "/.cache/vice", "/.config", "/.config/vice", "/.local", "/.local/state", "/.local/state/vice", "/.local/share", "/.local/share/vice"] {
        let _ = fs::create_dir(&format!("{HOME}{d}"));
    }
}

/// Runs x64sc with `extra` and `-directory /vice` (last: `-default` resets
/// it); `env` is added to HOME.
fn run_vice(extra: &[&str], env: &[&str]) -> (user::Exit, String) {
    prepare_home();
    let mut args: Vec<&str> = alloc::vec!["/bin/x64sc"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["-directory", "/vice"]);
    let home = format!("HOME={HOME}");
    let mut envs: Vec<&str> = alloc::vec![&home];
    envs.extend_from_slice(env);
    let t0 = kernel::time::now_ns();
    let e = user::run("/bin/x64sc", &args, &envs).expect("start x64sc");
    let ms = (kernel::time::now_ns() - t0) / 1_000_000;
    kprintln!("vice: exit {} after {ms} ms, fault {:?}, {} bytes of log", e.code, e.fault, e.output.len() + e.errout.len());
    let log = format!("{}{}", e.output, e.errout);
    for l in log.lines().filter(|l| l.contains("VICEBOOT") || l.contains("rror") || l.contains("arning")) {
        kprintln!("vice| {l}");
    }
    assert!(e.fault.is_none(), "x64sc crashed: {:?}", e.fault);
    (e, log)
}

/// Runs 5 C64 seconds and returns (frames, frames per second between the
/// first and the last frame).
fn real_time_run(sounddev: &str) -> (u64, f64, String) {
    user::dev::reset_frame_stats();
    kernel::gfx::reset_stats();
    user::sys::reset_call_stats();
    user::dev::NULL_UNDERRUNS.store(0, Ordering::Relaxed);
    // PAL: 985248 cycles per second; at the limit VICE exits with 1.
    let ticks0 = cpu_ticks();
    let t0 = kernel::time::now_ns();
    let (e, log) = run_vice(&["-default", "+vbfastboot", "-limitcycles", "4926240", "-sounddev", sounddev], &[]);
    let run_ms = (kernel::time::now_ns() - t0) / 1_000_000;
    let ticks: Vec<u64> = cpu_ticks().iter().zip(&ticks0).map(|(a, b)| a - b).collect();
    kprintln!("vice: -sounddev {sounddev}: timer ticks in {run_ms} ms per CPU {ticks:?} (TSC trusted: {})", kernel::time::tsc_trusted());
    assert!(log.contains("cycle limit reached"), "x64sc did not run to the cycle limit (exit {})", e.code);
    assert_eq!(e.code, 1, "exit status after the cycle limit");
    let frames = user::dev::FRAMES.load(Ordering::Relaxed);
    let last = user::dev::LAST_FRAME_NS.load(Ordering::Relaxed);
    let span = last - user::dev::FIRST_FRAME_NS.load(Ordering::Relaxed);
    // From frame 50 on: start-up work (one long gap early on) is not the frame rate.
    let span50 = last - user::dev::FRAME50_NS.load(Ordering::Relaxed);
    let fps = (frames - 51) as f64 * 1e9 / span50 as f64;
    kprintln!(
        "vice: -sounddev {sounddev}: {frames} frames in {} ms; from frame 50: {:.3} frames/s; longest gap {} ms before frame {}",
        span / 1_000_000,
        fps,
        user::dev::MAX_GAP_NS.load(Ordering::Relaxed) / 1_000_000,
        user::dev::MAX_GAP_FRAME.load(Ordering::Relaxed)
    );
    kprintln!("vice: -sounddev {sounddev}: null sink ran empty {} times", user::dev::NULL_UNDERRUNS.load(Ordering::Relaxed));
    frame_timeline(sounddev, frames);
    for (nr, n, ns) in user::sys::call_stats().into_iter().take(8) {
        kprintln!("vice: syscall {nr:>3}: {n:>7} calls, {:>6} ms, {} ns each", ns / 1_000_000, ns / n);
    }
    kprintln!("vice: nanosleep asked for {} ms in total", user::sys::SLEEP_ASKED_NS.load(Ordering::Relaxed) / 1_000_000);
    let g = kernel::gfx::stats();
    if g.frames > 0 {
        let (w, h) = kernel::fb::FB.get().map_or((0, 0), |f| (f.width, f.height));
        kprintln!(
            "vice: present on {w}x{h}: scale {} us avg / {} us max, blit {} us avg / {} us max",
            g.scale_ns_total / g.frames / 1000,
            g.scale_ns_max / 1000,
            g.blit_ns_total / g.frames / 1000,
            g.blit_ns_max / 1000
        );
    }
    (frames, fps, log)
}

fn cpu_ticks() -> Vec<u64> {
    (0..kernel::percpu::count()).map(|i| kernel::percpu::cpu(i).map_or(0, |c| c.ticks.load(Ordering::Relaxed))).collect()
}

/// Frames from 50 on against an ideal 50.125 Hz timeline that starts at
/// frame 50: how late or early each one came, the end offset, gaps > 30 ms,
/// and the most the fast clock (what VICE reads) lagged behind `now_ns`.
fn frame_timeline(sounddev: &str, frames: u64) {
    let n = (frames as usize).min(user::dev::FRAME_TIMES);
    let t: Vec<i64> = (0..n).map(|k| user::dev::FRAME_NS[k].load(Ordering::Relaxed) as i64).collect();
    if n <= 51 {
        return;
    }
    let period = 1e9 / 50.125;
    let off = |k: usize| t[k] - t[50] - ((k - 50) as f64 * period) as i64;
    let (late_k, late) = (50..n).map(|k| (k, off(k))).max_by_key(|x| x.1).unwrap();
    let (early_k, early) = (50..n).map(|k| (k, off(k))).min_by_key(|x| x.1).unwrap();
    let gaps: Vec<(usize, i64)> = (51..n).map(|k| (k, (t[k] - t[k - 1]) / 1_000_000)).filter(|g| g.1 > 30).collect();
    kprintln!(
        "vice: -sounddev {sounddev}: timeline from frame 50: end {:+} ms (frame {}), latest {:+} ms (frame {late_k}), earliest {:+} ms (frame {early_k}); gaps > 30 ms {gaps:?}; fast clock lag max {} us",
        off(n - 1) / 1_000_000,
        n - 1,
        late / 1_000_000,
        early / 1_000_000,
        user::dev::FAST_LAG_MAX_NS.load(Ordering::Relaxed) / 1000
    );
}

#[test_case]
fn x64sc_runs_in_real_time_and_presents_frames() {
    // Both before judging either: the numbers together tell where a problem is.
    let (frames, fps, log) = real_time_run("viceboot");
    let (_, fps_dummy, _) = real_time_run("dummy");
    // Drive ROMs for other drive types (1571, 1581, ...) aren't shipped; VICE notes that.
    let errors: Vec<&str> = log.lines().filter(|l| l.contains("rror") && !l.contains("DriveROM") && !l.contains("cycle limit reached")).collect();
    assert!(errors.is_empty(), "VICE reported errors: {errors:?}");
    assert!(log.contains("VICEBOOT: first frame (384x272)"), "no 384x272 frame presented");
    // PAL VIC-II: 985248 Hz / (312 lines * 63 cycles) = 50.125 frames/s.
    assert!((245..=255).contains(&frames), "{frames} frames for 5 C64 seconds");
    assert!((fps - 50.125).abs() < 0.25, "-sounddev viceboot: {fps:.3} frames/s, want 50.125");
    assert!((fps_dummy - 50.125).abs() < 0.25, "-sounddev dummy: {fps_dummy:.3} frames/s, want 50.125");
}

#[test_case]
fn serial_output_cost() {
    kernel::serial::flush();
    let line = "0123456789012345678901234567890123456789012345678901234567890123456789012345678\n";
    let t0 = kernel::time::now_ns();
    for _ in 0..20 {
        kernel::kprint!("{line}");
    }
    let t1 = kernel::time::now_ns();
    kernel::serial::flush();
    let t2 = kernel::time::now_ns();
    kprintln!(
        "vice: serial: 1620 bytes: printing {} us, then sending the rest {} us ({} ns per byte overall)",
        (t1 - t0) / 1000,
        (t2 - t1) / 1000,
        (t2 - t0) / 1620
    );
}

#[test_case]
fn the_clock_is_monotonic_and_smooth() {
    let mut last = kernel::time::now_ns();
    let (mut back, mut gap, mut n) = (0u64, 0u64, 0u64);
    let end = last + 2_000_000_000;
    while last < end {
        let t = kernel::time::now_ns();
        if t < last {
            back = back.max(last - t);
        } else {
            gap = gap.max(t - last);
        }
        last = t;
        n += 1;
    }
    kprintln!("vice: clock: {n} reads in 2 s, largest step back {back} ns, largest gap {gap} ns");
    // VICE paces itself with this clock: no step back, no long stall.
    assert_eq!(back, 0, "the clock went backwards");
    assert!(gap < 50_000_000, "the clock (or this CPU) stalled for {gap} ns");
    // The fast clock user programs read (no timer device access without a
    // usable TSC): monotonic and never far from the precise one.
    // Each fast reading is bracketed by two precise ones; a bracket longer
    // than 200 us means the vCPU was descheduled in between (the host runs
    // other QEMUs): that sample says nothing about the clock and is skipped.
    // (2026-12-11: an unbracketed sample measured an 8.3 ms host pause.)
    let (mut last, mut worst, mut back) = (kernel::time::fast_now_ns(), 0u64, 0u64);
    let end = kernel::time::now_ns() + 2_000_000_000;
    let (mut reads, mut skipped) = (0u64, 0u64);
    while kernel::time::now_ns() < end {
        let p0 = kernel::time::now_ns();
        let f = kernel::time::fast_now_ns();
        let p1 = kernel::time::now_ns();
        back = back.max(last.saturating_sub(f));
        last = f;
        if p1 - p0 > 200_000 {
            skipped += 1;
            continue;
        }
        worst = worst.max(p0.saturating_sub(f).max(f.saturating_sub(p1)));
        reads += 1;
    }
    kprintln!("vice: fast clock: {reads} comparisons ({skipped} interrupted, skipped), largest distance to the precise clock {} us, step back {back} ns", worst / 1000);
    assert!(reads > 1000, "only {reads} uninterrupted comparisons");
    assert_eq!(back, 0, "the fast clock went backwards");
    assert!(worst < 5_000_000, "the fast clock is {worst} ns away from the precise one");
}

#[test_case]
fn appending_small_lines_to_a_file_is_fast() {
    let path = "/disks/append-test.log";
    let _ = fs::remove(path);
    let mut f = fs::open(path, fs::OpenMode::Write { create: true, truncate: true }).expect("create");
    let line = [b'x'; 50];
    let t0 = kernel::time::now_ns();
    let mut off = 0u64;
    for _ in 0..100 {
        f.write_at(off, &line).expect("append");
        off += 50;
    }
    let us = (kernel::time::now_ns() - t0) / 1000;
    kprintln!("vice: 100 appends of 50 bytes: {} us each", us / 100);
    // VICE appends its log line by line while emulating.
    assert!(us / 100 < 2000, "{} us per append", us / 100);
    let _ = fs::remove(path);
}

#[test_case]
fn x64sc_draws_the_same_frame_as_on_linux() {
    let args = String::from_utf8(fs::read("/vice-test/args").expect("/vice-test/args (no C64 ROMs in roms/?)")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    let want = fs::read("/vice-test/last.frame").expect("reference frame");
    let out = "/disks/vice-last.frame";
    let env = format!("VICEBOOT_LASTFRAME={out}");
    let (e, log) = run_vice(&args, &[&env]);
    assert!(log.contains("cycle limit reached"), "x64sc did not run to the cycle limit (exit {})", e.code);
    let got = fs::read(out).expect("frame dump");
    assert_eq!(got.len(), want.len(), "frame size differs from Linux");
    let diff = got.iter().zip(&want).filter(|(a, b)| a != b).count();
    assert!(diff == 0, "{diff} bytes of the frame differ from the Linux run");
    kprintln!("vice: frame after {:?} identical to Linux ({} bytes)", args, got.len());
}

/// Phase 10 (ADR 0019): every settings menu screen, opened by a key script,
/// must be the frame x64sc drew for the same script on Linux.
#[test_case]
fn settings_menu_screens_are_the_same_as_on_linux() {
    let list = String::from_utf8(fs::read("/vice-test/ui/list").expect("/vice-test/ui/list")).unwrap();
    let mut lines = list.lines();
    let base: Vec<&str> = lines.next().expect("argument line").split('\t').collect();
    let out = "/disks/vice-ui.frame";
    let env = format!("VICEBOOT_LASTFRAME={out}");
    let mut n = 0;
    for l in lines.filter(|l| !l.is_empty()) {
        let (name, script) = l.split_once('\t').expect("name<TAB>script");
        let want = fs::read(&format!("/vice-test/ui/{name}.frame")).expect("reference frame");
        let _ = fs::remove(out);
        let mut args = base.clone();
        args.extend_from_slice(&["-vbuiscript", script]);
        let (e, log) = run_vice(&args, &[&env]);
        assert!(log.contains("VICEBOOT: UI script done"), "menu `{name}`: script did not finish (exit {})", e.code);
        let got = fs::read(out).expect("frame dump");
        assert_eq!(got.len(), want.len(), "menu `{name}`: frame size differs from Linux");
        let diff = got.iter().zip(&want).filter(|(a, b)| a != b).count();
        if diff != 0 {
            for r in log.lines().filter(|r| r.starts_with("VBUI|")) {
                kprintln!("{r}");
            }
        }
        assert!(diff == 0, "menu `{name}`: {diff} bytes differ from the Linux frame");
        n += 1;
    }
    assert!(n >= 10, "only {n} menu screens listed");
    kprintln!("vice: {n} settings menu screens identical to Linux");
}

/// The system info screen shows what the kernel logged (text dump).
#[test_case]
fn settings_menu_system_info_shows_the_kernel_log() {
    // System info is the 13th main menu item; its first entry is "Hardware and drivers".
    let (e, log) = run_vice(&["-default", "-sounddev", "dummy", "-vbuiscript", &format!("{}RET,RET", "DOWN,".repeat(15))], &[]);
    assert!(log.contains("VICEBOOT: UI script done"), "script did not finish (exit {})", e.code);
    let rows: Vec<&str> = log.lines().filter(|r| r.starts_with("VBUI|")).collect();
    for r in &rows {
        kprintln!("{r}");
    }
    // The caption is in the frame's top line ("## System info ###...").
    assert!(rows.iter().any(|r| r.starts_with("VBUI|## System info ")), "not the system info screen");
    assert!(!rows.iter().any(|r| r.contains("not running on VICEBOOT")), "kernel log not read");
    assert!(rows.iter().any(|r| r.contains("boot.firmware:")), "no boot.firmware line from the kernel log");
    assert!(rows.iter().any(|r| r.contains("fs.boot-volume:")), "where the settings are stored is not shown");
}

/// Settings changed in the menu are saved when it closes and loaded by the
/// next start of VICE (vicerc under $HOME, which is /config on a normal boot).
#[test_case]
fn settings_menu_changes_persist() {
    let rc = format!("{HOME}/.config/vice/vicerc");
    let _ = fs::remove(&rc);
    // Video > Scanlines (2nd item) on, then F12 closes the menu (saves); the end of the script ends VICE.
    let video = "DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,RET";
    let (e, log) = run_vice(&["-default", "-sounddev", "dummy", "-limitcycles", "8000000", "-vbuiscript", &format!("{video},DOWN,RET,EXIT")], &[]);
    assert!(log.contains("VICEBOOT: settings saved"), "first run did not save the settings (exit {})", e.code);
    let saved = String::from_utf8(fs::read(&rc).expect("vicerc written")).unwrap();
    assert!(saved.contains("VicebootScanlines=1"), "vicerc without VicebootScanlines=1:\n{saved}");
    let (_, log) = run_vice(&["-sounddev", "dummy", "-vbuiscript", video], &[]);
    let row = log.lines().find(|r| r.starts_with("VBUI|") && r.contains("Scanlines")).unwrap_or("");
    kprintln!("vice: after restart: {row}");
    assert!(row.trim_end_matches(['#', '|']).ends_with("On"), "Scanlines not On after restart: `{row}`");
    let _ = fs::remove(&rc);
}

/// "Save settings" saves at once and says where; with "Save settings on
/// exit" off, closing the menu after a change saves nothing.
#[test_case]
fn settings_menu_save_item() {
    let rc = format!("{HOME}/.config/vice/vicerc");
    let _ = fs::remove(&rc);
    // Main menu from the top: UP wraps to the last items (Default, Load, Save on exit, Save).
    let video = "DOWN,DOWN,DOWN,DOWN,DOWN,DOWN,RET";
    let on_exit_off = "UP,UP,UP,RET";
    // Save on exit off, Scanlines on, close: nothing saved.
    let (_, log) = run_vice(&["-default", "-sounddev", "dummy", "-vbuiscript", &format!("{on_exit_off},HOME,{video},DOWN,RET,EXIT")], &[]);
    assert!(!log.contains("VICEBOOT: settings saved"), "saved although Save settings on exit was off");
    assert!(fs::metadata(&rc).is_err(), "vicerc written although Save settings on exit was off");
    // The same, then "Save settings": saved, and the screen says where.
    let (_, log) = run_vice(&["-default", "-sounddev", "dummy", "-vbuiscript", &format!("{on_exit_off},HOME,{video},DOWN,RET,STOP,HOME,UP,UP,UP,UP,RET")], &[]);
    let rows: Vec<&str> = log.lines().filter(|r| r.starts_with("VBUI|")).collect();
    for r in &rows {
        kprintln!("{r}");
    }
    assert!(log.contains("VICEBOOT: settings saved"), "Save settings did not save");
    assert!(rows.iter().any(|r| r.contains("Saved to")), "no confirmation on the screen");
    let saved = String::from_utf8(fs::read(&rc).expect("vicerc written")).unwrap();
    assert!(saved.contains("VicebootScanlines=1") && saved.contains("VicebootAutoSave=0"), "vicerc:\n{saved}");
    let _ = fs::remove(&rc);
}

/// Phase 10: Network → Address from / Static address / Gateway / DNS
/// servers → Save network settings writes /config/network.conf as the
/// kernel reads it at the next start; an invalid entry is refused.
#[test_case]
fn settings_menu_writes_the_network_settings() {
    use kernel::net::netconf::{self, Setting};
    let _ = fs::remove(netconf::PATH);
    // Main menu: Network is the 10th section. In it: IP address, Address
    // from, Static address, Gateway, DNS servers, Save network settings.
    let network = format!("{}RET", "DOWN,".repeat(9));
    let script = format!(
        "{network},DOWN,RET,DOWN,RET,T:10.0.2.15/24,RET,DOWN,RET,T:10.0.2.300,RET,RET,RET,T:10.0.2.2,RET,DOWN,RET,T:10.0.2.3 1.1.1.1,RET,DOWN,RET,DUMP,RET,DUMP"
    );
    let (_, log) = run_vice(&["-default", "-sounddev", "dummy", "-vbuiscript", &script], &[]);
    let rows: Vec<&str> = log.lines().filter(|r| r.starts_with("VBUI|")).collect();
    for r in rows.iter().filter(|r| r.contains("ddress") || r.contains("ateway") || r.contains("DNS") || r.contains("aved") || r.contains("valid")) {
        kprintln!("{r}");
    }
    assert!(log.contains("VICEBOOT: network settings saved to /config/network.conf (mode=static)"), "not saved");
    assert!(rows.iter().any(|r| r.contains("Saved to /config/network.conf")), "no confirmation on the screen");
    let text = String::from_utf8(fs::read(netconf::PATH).expect("network.conf written")).unwrap();
    kprintln!("vice: network.conf:
{text}");
    let p = netconf::parse(&text).unwrap_or_else(|e| panic!("the kernel can't read what the menu wrote ({e}):
{text}"));
    let ip = smoltcp::wire::Ipv4Address::new;
    // 10.0.2.300 was refused, so the gateway is the one typed after it.
    assert_eq!(
        p.setting,
        Setting::Static {
            address: smoltcp::wire::Ipv4Cidr::new(ip(10, 0, 2, 15), 24),
            gateway: Some(ip(10, 0, 2, 2)),
            dns: alloc::vec![ip(10, 0, 2, 3), ip(1, 1, 1, 1)]
        }
    );
    assert!(p.unknown.is_empty(), "unknown keys {:?}", p.unknown);
    // The menu reads the file back: switching to DHCP keeps the static values.
    let (_, log) = run_vice(&["-default", "-sounddev", "dummy", "-vbuiscript", &format!("{network},DOWN,RET,DUMP,DOWN,DOWN,DOWN,DOWN,RET,RET")], &[]);
    let rows: Vec<&str> = log.lines().filter(|r| r.starts_with("VBUI|")).collect();
    assert!(rows.iter().any(|r| r.contains("Static address") && r.contains("10.0.2.15/24")), "the menu did not read the file back");
    let text = String::from_utf8(fs::read(netconf::PATH).expect("network.conf")).unwrap();
    assert!(text.contains("mode=dhcp") && text.contains("address=10.0.2.15/24"), "after switching to DHCP:
{text}");
    assert_eq!(netconf::parse(&text).unwrap().setting, Setting::Dhcp);
    let _ = fs::remove(netconf::PATH);
}

/// ADR 0034: Network → IP address says when there is no network card, and
/// Enter on it explains what doesn't work then. QEMU runs this with a
/// network card, the VirtualBox suite without one.
#[test_case]
fn settings_menu_shows_the_network_card_state() {
    let present = kernel::net::off_reason().is_none() && kernel::net::stack::config().is_some();
    let network = format!("{}RET", "DOWN,".repeat(9));
    let (e, log) = run_vice(&["-default", "-sounddev", "dummy", "-vbuiscript", &format!("{network},DUMP,RET,DUMP,RET")], &[]);
    assert!(log.contains("VICEBOOT: UI script done"), "script did not finish (exit {})", e.code);
    let rows: Vec<&str> = log.lines().filter(|r| r.starts_with("VBUI|")).collect();
    let ip_row = rows.iter().find(|r| r.contains("IP address")).copied().unwrap_or("");
    kprintln!("vice: network card {}: {ip_row}", if present { "present" } else { "absent" });
    if present {
        assert!(!ip_row.contains("no network card") && !ip_row.contains("network off"), "network card present, but `{ip_row}`");
        assert!(!rows.iter().any(|r| r.contains("No network card was detected")), "the explanation showed with a network card");
    } else {
        assert!(ip_row.contains("no network card") || ip_row.contains("network off"), "no network card, but `{ip_row}`");
        assert!(rows.iter().any(|r| r.contains("WiC64")), "Enter on the IP address row did not explain what doesn't work");
    }
}

/// The settings menu's system info reads the boot report from the kernel log
/// history: it must survive any amount of later output (it once did not:
/// late in a test run the 64 KiB ring had dropped it).
#[test_case]
fn the_log_history_keeps_the_boot_report() {
    let line = "log filler 0123456789012345678901234567890123456789012345678901234567890123\n";
    for _ in 0..(kernel::serial::HISTORY_MAX / line.len() + 10) {
        kernel::kprint!("{line}");
    }
    kprintln!("log: newest line");
    let h = String::from_utf8_lossy(&kernel::serial::history()).into_owned();
    assert!(h.len() <= kernel::serial::HISTORY_MAX, "history is {} bytes", h.len());
    assert!(h.contains("\nboot.firmware:"), "boot report dropped from the log history");
    assert!(h.contains("[... older kernel log lines dropped ...]"), "no marker where text was dropped");
    assert!(h.ends_with("log: newest line\n"), "newest line missing");
    kprintln!("vice: log history {} bytes, boot report kept", h.len());
}
