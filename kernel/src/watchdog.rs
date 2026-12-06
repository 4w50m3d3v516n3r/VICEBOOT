//! Boot watchdog (docs/issues/black-screen-laptop-vega.md, ADR 0026): no more
//! silent black screens. If VICE has not presented its first frame within
//! [`LIMIT_MS`] of the kernel start, the screen shows
//! `VICEBOOT: boot stalled after step <last> (in <current>)` and the newest
//! kernel log lines.
//!
//! The check runs in the timer interrupt of CPU 1 (CPU 0 if there is only
//! one), so it still fires when the boot CPU hangs with interrupts off. The
//! stall screen is drawn straight into the framebuffer without the heap and
//! without waiting for a lock: a lock held by the hung CPU is given up on
//! after ~50 ms (the log is then read as it stands).
//!
//! Covered from the moment the CPUs' timers run (after the `apic` step);
//! a hang before that stays a black screen.
//!
//! Test hook: the command-line word `test.stall=<step>` stops the boot CPU
//! with interrupts off when it enters that step.

use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use spin::Mutex;

use crate::console::TextWriter;
use crate::fb::{FB, GLYPH};
use crate::panic_screen::{BG, FG, TITLE_BG};

/// Kernel start to VICE's first frame, normally ~1-2 s.
pub const LIMIT_MS: u64 = 8_000;

static ARMED: AtomicBool = AtomicBool::new(false);
static FIRED: AtomicBool = AtomicBool::new(false);
static EXTRA_MS: AtomicU64 = AtomicU64::new(0);
/// (last finished step, step in progress).
static STEPS: Mutex<(&str, &str)> = Mutex::new(("none", "start"));
/// Every step entered and when (ms after the kernel start), for the screen.
static TIMELINE: Mutex<([(&str, u64); 24], usize)> = Mutex::new(([("", 0); 24], 0));

/// The normal kernel's boot path (not test binaries): watch for a stall.
pub fn arm() {
    ARMED.store(true, Ordering::SeqCst);
}

/// Paths that never show a VICE frame on purpose (test pattern, input echo).
pub fn disarm() {
    ARMED.store(false, Ordering::SeqCst);
}

/// Debug mode's countdown before VICE: that much longer.
pub fn extend_ms(ms: u64) {
    EXTRA_MS.fetch_add(ms, Ordering::SeqCst);
}

pub fn fired() -> bool {
    FIRED.load(Ordering::SeqCst)
}

/// The boot enters `step` (the previous one is finished). Stalls here with
/// `test.stall=<step>` on the command line.
pub fn enter(step: &'static str) {
    {
        let ms = since_start_ms();
        let mut t = TIMELINE.lock();
        let (list, n) = &mut *t;
        if *n < list.len() {
            list[*n] = (step, ms);
            *n += 1;
        }
    }
    {
        let mut s = STEPS.lock();
        let cur = s.1;
        *s = (cur, step);
    }
    let stall = crate::boot::info().cmdline.split_whitespace().any(|w| w.strip_prefix("test.stall=") == Some(step));
    if stall {
        crate::kprintln!("watchdog.test: stalling in step {step} with interrupts off (test.stall={step})");
        x86_64::instructions::interrupts::disable();
        loop {
            core::hint::spin_loop();
        }
    }
}

/// With a trusted TSC the watchdog measures time in TSC ticks per
/// millisecond: it works from 1 kHz up (review C4). Below that it never
/// fires, and says so once.
///
/// Without a trusted TSC the measured frequency means nothing (VirtualBox
/// on Hyper-V: 22 MHz to 2.5 GHz from boot to boot on the same PC; with
/// 6 MHz, one real second counted as minutes and the stall screen came up
/// over a healthy boot). Then it counts its own CPU's timer ticks, anchored
/// once to the reference clock ([`since_start_by_ticks`]): no timer-device
/// read per tick, still running while CPU 0 hangs, and a lost tick only
/// makes it fire later.
pub fn active(tsc_hz: u64) -> bool {
    tsc_hz >= 1000
}

/// Watchdog CPU's tick count and the reference clock (ms) at its first tick.
static ANCHOR_MS: AtomicU64 = AtomicU64::new(u64::MAX);
static ANCHOR_TICKS: AtomicU64 = AtomicU64::new(0);

/// Milliseconds since the clock was calibrated, by the calling CPU's timer
/// ticks (only the watchdog CPU calls this). Steps before `clock` are not
/// counted: the watchdog then fires that much later (normally < 2 s).
fn since_start_by_ticks() -> u64 {
    let t = crate::percpu::current().ticks.load(Ordering::Relaxed);
    if ANCHOR_MS.load(Ordering::Relaxed) == u64::MAX {
        ANCHOR_TICKS.store(t, Ordering::Relaxed);
        ANCHOR_MS.store(crate::time::now_ns() / 1_000_000, Ordering::Relaxed);
    }
    ANCHOR_MS.load(Ordering::Relaxed) + t.saturating_sub(ANCHOR_TICKS.load(Ordering::Relaxed)) * 1000 / crate::apic::TIMER_HZ
}

/// A deadline `ms` from now that can be checked in an interrupt without a
/// lock: TSC-based when trusted, otherwise by the reference clock
/// (`now_ns` is lock-free).
struct Deadline(u64, bool);

impl Deadline {
    fn in_ms(ms: u64) -> Self {
        if crate::time::tsc_trusted() {
            Deadline(crate::time::rdtsc() + crate::time::tsc_hz() / 1000 * ms, true)
        } else {
            Deadline(crate::time::now_ns() + ms * 1_000_000, false)
        }
    }

    fn passed(&self) -> bool {
        if self.1 { crate::time::rdtsc() > self.0 } else { crate::time::now_ns() > self.0 }
    }
}

/// The clock is calibrated (`clock` step): an armed boot logs whether the
/// watchdog can work. Steps entered before this point are timed 0 ms.
pub fn clock_ready() {
    if !ARMED.load(Ordering::SeqCst) {
        return;
    }
    let hz = crate::time::tsc_hz();
    if !crate::time::tsc_trusted() {
        crate::kprintln!(
            "watchdog: active, stall screen if VICE shows no frame {LIMIT_MS} ms after the clock was calibrated (TSC not trusted: counted in timer ticks)"
        );
    } else if active(hz) {
        crate::kprintln!(
            "watchdog: active, stall screen if VICE shows no frame {LIMIT_MS} ms after the kernel start (steps before `clock` are timed 0 ms)"
        );
    } else {
        crate::kprintln!("watchdog: inactive, no TSC frequency ({hz} Hz): a stalled boot stays a black screen");
    }
}

/// CPU 1's (or the only CPU's) timer tick.
pub fn tick() {
    if !ARMED.load(Ordering::Relaxed) || FIRED.load(Ordering::Relaxed) {
        return;
    }
    if crate::user::dev::FRAMES.load(Ordering::Relaxed) > 0 {
        ARMED.store(false, Ordering::Relaxed);
        return;
    }
    let since_ms = if crate::time::tsc_trusted() {
        let hz = crate::time::tsc_hz();
        if !active(hz) {
            return;
        }
        crate::time::rdtsc().saturating_sub(crate::start_tsc()) / (hz / 1000)
    } else {
        since_start_by_ticks()
    };
    let limit = LIMIT_MS + EXTRA_MS.load(Ordering::Relaxed);
    if since_ms < limit || FIRED.swap(true, Ordering::SeqCst) {
        return;
    }
    fire(since_ms);
}

fn fire(since_ms: u64) {
    let (done, current) = {
        let end = Deadline::in_ms(50);
        loop {
            if let Some(s) = STEPS.try_lock() {
                break *s;
            }
            if end.passed() {
                break ("unknown", "unknown");
            }
            core::hint::spin_loop();
        }
    };
    let mut title = Buf::<96> { buf: [0; 96], len: 0 };
    let _ = write!(title, "VICEBOOT: boot stalled after step {done} (in {current})");
    draw(title.as_str(), since_ms);
    let drawn = crate::panic_screen::verify_drawn_title(title.as_str());
    // The timeline as on the screen, for the log (checked by the stall test).
    let mut steps = Buf::<640> { buf: [0; 640], len: 0 };
    write_timeline(&mut steps);
    if steps.len == 0 {
        let _ = writeln!(steps, "step timeline locked, not shown");
    }
    crate::serial::try_print(
        format_args!(
            "{} at {since_ms} ms, no VICE frame yet{}\nwatchdog: {}watchdog: stall screen {} on {}x{}\n",
            title.as_str(),
            if crate::user::dev::FRAMES.load(Ordering::Relaxed) == 0 { "" } else { " (one came meanwhile)" },
            steps.as_str(),
            if drawn { "drawn" } else { "NOT drawn (no framebuffer?)" },
            FB.get().map_or(0, |f| f.width),
            FB.get().map_or(0, |f| f.height)
        ),
        50,
    );
}

/// Text without the heap (the title, the timeline for serial).
struct Buf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Buf<N> {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("VICEBOOT: boot stalled")
    }
}

impl<const N: usize> Write for Buf<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &b in s.as_bytes() {
            if self.len < self.buf.len() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// Title bar, a line with the time, then as many of the newest log lines as
/// fit (each cut to the screen width).
fn draw(title: &str, since_ms: u64) {
    let Some(fb) = FB.get() else { return };
    let scale = crate::console::scale_for(fb);
    let th = GLYPH * scale * 3;
    fb.fill(BG);
    fb.fill_rect(0, 0, fb.width, th, TITLE_BG);
    let mut t = TextWriter::new(fb, FG, TITLE_BG, GLYPH * scale);
    t.col = 1;
    let _ = t.write_str(title);
    let mut w = TextWriter::new(fb, FG, BG, th + GLYPH * scale);
    w.margin = 1;
    w.col = 1;
    let _ = writeln!(w, "No VICE frame {} s after the kernel start.", since_ms / 1000);
    write_timeline(&mut w);
    let _ = writeln!(w, "Newest log lines:");
    // Rows left below the header (TextWriter clears and restarts at the top
    // when it runs past the bottom: never let it).
    let rows = w.rows().saturating_sub(w.row + 1) as usize;
    let cols = w.cols().saturating_sub(2) as usize;
    crate::serial::with_history_nonblocking(50, |parts| {
        let len: usize = parts.iter().map(|p| p.len()).sum();
        let at = |i: usize| -> u8 {
            let mut i = i;
            for p in parts {
                if i < p.len() {
                    return p[i];
                }
                i -= p.len();
            }
            b'\n'
        };
        // Start of the last `rows` lines.
        let mut start = len;
        let mut lines = 0;
        while start > 0 {
            if at(start - 1) == b'\n' && start != len {
                lines += 1;
                if lines == rows {
                    break;
                }
            }
            start -= 1;
        }
        let mut col = 0;
        for i in start..len {
            let b = at(i);
            if b == b'\n' {
                // Not after the last line: that newline would run past the bottom.
                if i + 1 < len {
                    w.put_char('\n');
                }
                col = 0;
            } else if col < cols {
                w.put_char(if (0x20..0x7F).contains(&b) { b as char } else { '?' });
                col += 1;
            }
        }
    });
}

/// For the step timeline (boot CPU, not in an interrupt): 0 before the
/// clock is calibrated, then the TSC if trusted, else the reference clock.
fn since_start_ms() -> u64 {
    if !crate::time::ready() {
        return 0;
    }
    if !crate::time::tsc_trusted() {
        return crate::time::now_ns() / 1_000_000;
    }
    let hz = crate::time::tsc_hz();
    if !active(hz) {
        return 0;
    }
    crate::time::rdtsc().saturating_sub(crate::start_tsc()) / (hz / 1000)
}

/// `steps (ms): smp 0, fb+acpi 3, ...` without the heap, or nothing if the
/// timeline lock is held.
fn write_timeline(w: &mut impl Write) {
    let end = Deadline::in_ms(50);
    let t = loop {
        if let Some(t) = TIMELINE.try_lock() {
            break t;
        }
        if end.passed() {
            return;
        }
        core::hint::spin_loop();
    };
    let _ = write!(w, "Steps started at (ms, 0 = before the clock was calibrated):");
    for (step, ms) in &t.0[..t.1] {
        let _ = write!(w, " {step} {ms},");
    }
    let _ = writeln!(w);
}
