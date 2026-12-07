//! Where a test run's time goes: spans of the build and run steps, written as
//! the "Time" section of out/test/report.md. Case durations are also kept in
//! the test directory, so the next run starts the longest cases first.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Phase {
    /// `cargo test` of the host crates.
    Host,
    /// Kernel and kernel test binaries (`cargo build` / `cargo test --no-run`).
    KernelBuild,
    /// The ramdisk archive (VICE, its data, reference frames, test programs).
    Ramdisk,
    /// GPT disk images (built, or copied from a base with limine.conf replaced).
    ImageImg,
    /// The hybrid ISO.
    ImageIso,
    /// The MBR disk image.
    ImageMbr,
    /// Other disks and copies (fixtures, stick copies, seeded files).
    ImageOther,
    /// A QEMU process, from start to exit.
    Qemu,
    /// A VirtualBox run.
    Vbox,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Host => "host tests (cargo test)",
            Phase::KernelBuild => "kernel build",
            Phase::Ramdisk => "image build: ramdisk",
            Phase::ImageImg => "image build: GPT .img (built or copied)",
            Phase::ImageIso => "image build: .iso",
            Phase::ImageMbr => "image build: MBR .img",
            Phase::ImageOther => "image build: other disks, copies",
            Phase::Qemu => "QEMU run",
            Phase::Vbox => "VirtualBox run",
        }
    }
}

pub struct Span {
    pub phase: Phase,
    /// The case that ran it (empty: preparation).
    pub case: String,
    pub start: Instant,
    pub end: Instant,
    /// QEMU only: from the first `VICEBOOT-RESULT:` line to the process's end.
    pub after_result: Option<Duration>,
}

static SPANS: Mutex<Vec<Span>> = Mutex::new(Vec::new());
static SECTIONS: Mutex<Option<(Duration, Duration, Duration)>> = Mutex::new(None);

pub fn record(phase: Phase, start: Instant, after_result: Option<Duration>) {
    SPANS.lock().unwrap().push(Span { phase, case: crate::runner::current(), start, end: Instant::now(), after_result });
}

/// Runs `f` and records it as one span. (`_label`: kept at the call sites
/// for reading; spans are grouped by phase and case.)
pub fn time<T>(phase: Phase, _label: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let r = f();
    record(phase, start, None);
    r
}

/// The QEMU suite's parts: preparation (kernel, images), the parallel part,
/// the serial part.
pub fn sections(prep: Duration, parallel: Duration, serial: Duration) {
    *SECTIONS.lock().unwrap() = Some((prep, parallel, serial));
}

fn durations_file() -> std::path::PathBuf {
    crate::util::test_dir().join("durations.tsv")
}

/// Case durations in seconds from earlier runs.
pub fn durations() -> HashMap<String, f64> {
    std::fs::read_to_string(durations_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(n, s)| Some((n.to_string(), s.parse().ok()?)))
        .collect()
}

pub fn save_durations(cases: &[(String, bool, Duration)]) {
    let mut d = durations();
    for (name, _, wall) in cases {
        d.insert(name.clone(), wall.as_secs_f64());
    }
    let mut v: Vec<_> = d.into_iter().collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    let text: String = v.iter().map(|(n, s)| format!("{n}\t{s:.1}\n")).collect();
    let _ = crate::util::mkdirs(&crate::util::test_dir());
    let _ = std::fs::write(durations_file(), text);
}

fn secs(d: Duration) -> String {
    format!("{:.1}", d.as_secs_f64())
}

/// The report section: totals per phase, the suite's parts, then per case
/// (`cases`: name, result, wall time, in report order).
pub fn report(run_start: Instant, cases: &[(String, bool, Duration)]) -> String {
    let spans = SPANS.lock().unwrap();
    let total = run_start.elapsed();
    let mut s = format!("\n## Time\n\nWall clock: **{} s** ({:.1} min).\n", secs(total), total.as_secs_f64() / 60.0);
    if let Some((prep, par, ser)) = *SECTIONS.lock().unwrap() {
        s += &format!("QEMU suite: preparation (kernel, images) {} s, parallel part {} s, serial part {} s.\n", secs(prep), secs(par), secs(ser));
    }
    s += "\nSummed over all cases (parallel cases overlap, so the sum can exceed the wall clock):\n\n| step | time s | count |\n|---|---:|---:|\n";
    let mut phases: Vec<Phase> = spans.iter().map(|p| p.phase).collect();
    phases.sort();
    phases.dedup();
    for ph in phases {
        let (d, n) = spans.iter().filter(|p| p.phase == ph).fold((Duration::ZERO, 0), |(d, n), p| (d + (p.end - p.start), n + 1));
        s += &format!("| {} | {} | {n} |\n", ph.name(), secs(d));
    }
    let after: Duration = spans.iter().filter_map(|p| p.after_result).sum();
    s += &format!("\nQEMU time after the result line (screenshot, quit): {} s.\n", secs(after));

    // Per case: its wall time, the QEMU processes and image copies it ran,
    // and the rest (host-side servers, checks, waiting).
    s += "\n| case | result | wall s | QEMU s | after result s | images s | harness s |\n|---|---|---:|---:|---:|---:|---:|\n";
    for (name, ok, wall) in cases {
        let mine = |ph: Phase| -> Duration { spans.iter().filter(|p| p.phase == ph && &p.case == name).map(|p| p.end - p.start).sum() };
        let q = mine(Phase::Qemu) + mine(Phase::Vbox);
        let img = mine(Phase::ImageOther) + mine(Phase::ImageImg);
        let a: Duration = spans.iter().filter(|p| &p.case == name).filter_map(|p| p.after_result).sum();
        s += &format!(
            "| {name} | {} | {} | {} | {} | {} | {} |\n",
            if *ok { "PASS" } else { "FAIL" },
            secs(*wall),
            secs(q),
            secs(a),
            secs(img),
            secs(wall.saturating_sub(q + img))
        );
    }
    s
}
