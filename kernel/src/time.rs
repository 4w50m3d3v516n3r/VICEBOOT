//! Monotonic clock (Phase 2c).
//!
//! Reference counter: the HPET main counter if ACPI describes one, otherwise
//! the ACPI PM timer (3.579545 MHz, 24 or 32 bits; extended to 64 bits here).
//! The TSC is calibrated against the reference. If the CPU reports an invariant
//! TSC (CPUID 0x8000_0007 EDX[8]) it drives `now_ns` (cheap, no I/O); otherwise
//! the reference counter does, because a non-invariant TSC can change rate.

use core::arch::x86_64::{__cpuid, _rdtsc};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use spin::Once;

use crate::memory::paging::map_mmio;
use crate::port::inl;

const PM_TIMER_HZ: u64 = 3_579_545;

enum Ref {
    /// Virtual address of the HPET register block, counter frequency in Hz,
    /// counter width (64, or 32 if COUNT_SIZE_CAP is clear).
    Hpet { regs: u64, hz: u64, bits: u32 },
    /// I/O port of PM_TMR, counter width in bits (24 or 32).
    PmTimer { port: u16, bits: u32 },
}

static REF: Once<Ref> = Once::new();
/// Extension state for narrow counters (24/32-bit PM timer, 32-bit HPET):
/// (last raw value, accumulated 64-bit count).
/// Extended 64-bit count; its low `bits` bits equal the last hardware value used.
static EXT: AtomicU64 = AtomicU64::new(0);
static TSC_HZ: AtomicU64 = AtomicU64::new(0);
static TSC_INVARIANT: AtomicBool = AtomicBool::new(false);
/// The TSC passed every check in `trust_tsc` and drives `now_ns`.
static TSC_TRUSTED: AtomicBool = AtomicBool::new(false);
static TSC_VERDICT: Once<&'static str> = Once::new();
static TSC_BASE: AtomicU64 = AtomicU64::new(0);
static REF_BASE: AtomicU64 = AtomicU64::new(0);

pub fn rdtsc() -> u64 {
    // SAFETY: rdtsc is available on every x86-64 CPU.
    unsafe { _rdtsc() }
}

fn hpet_read(regs: u64, off: u64) -> u64 {
    // SAFETY: `regs` is the uncached mapping of the 1 KiB HPET register block.
    unsafe { ((regs + off) as *const u64).read_volatile() }
}

fn hpet_write(regs: u64, off: u64, v: u64) {
    // SAFETY: see hpet_read.
    unsafe { ((regs + off) as *mut u64).write_volatile(v) }
}

/// The hardware counter value, masked to its width.
fn raw_counter(r: &Ref) -> u64 {
    match r {
        Ref::Hpet { regs, bits, .. } => hpet_read(*regs, 0xF0) & mask(*bits),
        // SAFETY: PM_TMR is a read-only counter port described by the FADT.
        Ref::PmTimer { port, bits } => (unsafe { inl(*port) } as u64) & mask(*bits),
    }
}

fn mask(bits: u32) -> u64 {
    if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 }
}

/// Raw reference counter, extended to 64 bits. Lock-free, interrupts stay on.
///
/// Narrow counters (24/32-bit PM timer, 32-bit HPET) are extended with a CAS on
/// one atomic. A reading whose delta to the stored value exceeds half the counter
/// range is *older* than what another CPU already stored (CPUs can read the
/// hardware in one order and update in another): it is discarded instead of being
/// taken as a wrap. History: first version applied out-of-order deltas (20-minute
/// jumps on 4-vCPU VirtualBox); the second used a lock with interrupts disabled
/// around a slow port read (timer interrupts lost when 4 CPUs read the clock).
///
/// Needs a read at least every half wrap period (2.35 s for a 24-bit PM timer):
/// `tick` reads once per second.
pub fn ref_ticks() -> u64 {
    let r = REF.get().expect("time::init not called");
    let bits = match r {
        Ref::Hpet { bits, .. } | Ref::PmTimer { bits, .. } => *bits,
    };
    if bits >= 64 {
        return raw_counter(r);
    }
    let m = mask(bits);
    loop {
        let prev = EXT.load(Ordering::Acquire);
        let raw = raw_counter(r);
        let delta = raw.wrapping_sub(prev & m) & m;
        if delta > m / 2 {
            return prev; // stale reading: someone stored a newer value meanwhile
        }
        let new = prev + delta;
        if EXT.compare_exchange(prev, new, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            return new;
        }
    }
}

/// Called once per second from the boot CPU's timer interrupt: keeps the
/// software extension of narrow counters from missing a wrap.
pub fn tick() {
    if REF.get().is_some() {
        let _ = ref_ticks();
    }
}

/// The fast clock for user programs (Phase 9, ADR 0018): `now_ns` when the TSC
/// drives it (a read costs nothing); otherwise a value the boot CPU's timer
/// tick maintains, so a read touches no timer device. Without a usable TSC,
/// every `now_ns` reads the HPET or PM timer, a VM exit costing 5–100 µs
/// (VirtualBox on Hyper-V: 100 µs), and VICE reads the clock once per raster
/// line: on VirtualBox it managed 19 of 50 frames per second.
///
/// The tick re-anchors to `now_ns` every `FAST_RESYNC` ticks and advances by
/// one tick period in between, at most up to the next re-anchor, so a timer
/// running fast can't build up a lead. Monotonic; resolution one tick.
static FAST_NS: AtomicU64 = AtomicU64::new(0);
static FAST_ANCHOR: AtomicU64 = AtomicU64::new(0);
const FAST_RESYNC: u64 = 4;

pub fn fast_now_ns() -> u64 {
    if tsc_trusted() {
        return now_ns();
    }
    match FAST_NS.load(Ordering::Acquire) {
        0 => now_ns(), // ticks not running yet
        v => v,
    }
}

/// Boot CPU, every timer tick (`tick_ns` apart).
pub fn fast_tick(tick: u64, tick_ns: u64) {
    if tsc_trusted() {
        return;
    }
    let v = if tick % FAST_RESYNC == 0 || FAST_ANCHOR.load(Ordering::Relaxed) == 0 {
        let n = now_ns();
        FAST_ANCHOR.store(n, Ordering::Relaxed);
        n
    } else {
        let anchor = FAST_ANCHOR.load(Ordering::Relaxed);
        let cap = anchor + (FAST_RESYNC - 1) * tick_ns;
        (FAST_NS.load(Ordering::Relaxed) + tick_ns).min(cap)
    };
    FAST_NS.fetch_max(v, Ordering::AcqRel);
}

pub fn ref_hz() -> u64 {
    match REF.get().expect("time::init not called") {
        Ref::Hpet { hz, .. } => *hz,
        Ref::PmTimer { .. } => PM_TIMER_HZ,
    }
}

pub fn ref_name() -> &'static str {
    match REF.get() {
        Some(Ref::Hpet { bits: 32, .. }) => "hpet32",
        Some(Ref::Hpet { .. }) => "hpet",
        Some(Ref::PmTimer { .. }) => "acpi-pm-timer",
        None => "none",
    }
}

pub fn tsc_hz() -> u64 {
    TSC_HZ.load(Ordering::Relaxed)
}

pub fn tsc_invariant() -> bool {
    TSC_INVARIANT.load(Ordering::Relaxed)
}

/// Whether the TSC drives `now_ns`, and why (or why not).
/// The reference clock is set up (`time::init` ran): `now_ns` may be called.
pub fn ready() -> bool {
    REF.get().is_some()
}

pub fn tsc_trusted() -> bool {
    TSC_TRUSTED.load(Ordering::Relaxed)
}

pub fn tsc_verdict() -> &'static str {
    TSC_VERDICT.get().copied().unwrap_or("not checked")
}

/// TSC frequency claimed by the CPU itself: exact from CPUID 0x15 (TSC/crystal
/// ratio and crystal frequency), else approximate (nominal frequency, CPUID 0x16).
/// Returns (Hz, exact).
pub fn cpuid_tsc_hz() -> Option<(u64, bool)> {
    let max = __cpuid(0).eax;
    if max >= 0x15 {
        let l = __cpuid(0x15);
        if l.eax != 0 && l.ebx != 0 && l.ecx != 0 {
            return Some((l.ecx as u64 * l.ebx as u64 / l.eax as u64, true));
        }
    }
    if max >= 0x16 {
        let mhz = __cpuid(0x16).eax & 0xFFFF;
        if mhz != 0 {
            return Some((mhz as u64 * 1_000_000, false));
        }
    }
    None
}

/// Decide whether the TSC may drive the clock. The CPUID "invariant" bit alone is
/// not enough: VirtualBox on Hyper-V with more than one vCPU sets it, yet its TSC
/// doesn't advance at the real-time rate (calibrated 27 MHz instead of 2.5 GHz
/// with 4 vCPUs; ADR 0009).
fn trust_tsc(invariant: bool, short: &[u64; 3], long: u64) -> (bool, &'static str) {
    if !invariant {
        return (false, "not invariant (CPUID 0x80000007)");
    }
    let med = short[1];
    let close = |a: u64, b: u64, permille: u64| a.abs_diff(b) * 1000 <= b * permille;
    if !short.iter().all(|&m| close(m, med, 5)) || !close(long, med, 5) {
        return (false, "unstable: repeated calibrations disagree by more than 0.5 %");
    }
    match cpuid_tsc_hz() {
        Some((hz, true)) if !close(med, hz, 10) => return (false, "differs from CPUID 0x15 by more than 1 %"),
        Some((hz, false)) if !close(med, hz, 100) => return (false, "differs from the nominal frequency (CPUID 0x16) by more than 10 %"),
        Some(_) => return (true, "invariant, stable, matches CPUID"),
        None => {}
    }
    match crate::boot::info().tsc_freq {
        Some(l) if !close(med, l, 20) => (false, "differs from Limine's measurement by more than 2 %"),
        Some(_) => (true, "invariant, stable, matches Limine's measurement"),
        None => (false, "nothing independent to check the calibration against"),
    }
}

/// Nanoseconds since `init`. Monotonic.
pub fn now_ns() -> u64 {
    if tsc_trusted() {
        let d = rdtsc().saturating_sub(TSC_BASE.load(Ordering::Relaxed));
        (d as u128 * 1_000_000_000 / tsc_hz() as u128) as u64
    } else {
        let d = ref_ticks() - REF_BASE.load(Ordering::Relaxed);
        (d as u128 * 1_000_000_000 / ref_hz() as u128) as u64
    }
}

/// Busy-wait for at least `us` microseconds (no scheduler yet).
pub fn busy_wait_us(us: u64) {
    let end = now_ns() + us * 1000;
    while now_ns() < end {
        core::hint::spin_loop();
    }
}

/// Measure the TSC against the reference counter over ~`ms` milliseconds.
fn measure_tsc_hz(ms: u64) -> u64 {
    let rhz = ref_hz();
    let want = rhz * ms / 1000;
    let r0 = ref_ticks();
    let t0 = rdtsc();
    let mut r1;
    loop {
        r1 = ref_ticks();
        if r1 - r0 >= want {
            break;
        }
    }
    let t1 = rdtsc();
    ((t1 - t0) as u128 * rhz as u128 / (r1 - r0) as u128) as u64
}

pub fn init() -> Result<(), &'static str> {
    let acpi = crate::acpi::info();
    let r = if let Some(h) = acpi.and_then(|a| a.hpet.as_ref()) {
        let regs = map_mmio(h.base, 1024);
        let cap = hpet_read(regs, 0x00);
        let period_fs = cap >> 32;
        // HPET spec 1.0a: period must be non-zero and <= 100 ns (>= 10 MHz).
        if period_fs == 0 || period_fs > 100_000_000 {
            return Err("HPET reports an invalid counter period");
        }
        // General config: ENABLE_CNF on, LEG_RT_CNF off (we don't use legacy routing).
        let cfg = hpet_read(regs, 0x10);
        hpet_write(regs, 0x10, (cfg | 1) & !2);
        // COUNT_SIZE_CAP (bit 13): 64-bit main counter.
        let bits = if cap & (1 << 13) != 0 { 64 } else { 32 };
        Ref::Hpet { regs, hz: 1_000_000_000_000_000 / period_fs, bits }
    } else if let Some((port, bits)) = acpi.and_then(|a| a.pm_timer) {
        Ref::PmTimer { port, bits }
    } else {
        return Err("no reference clock: neither HPET nor ACPI PM timer described by ACPI");
    };
    REF.call_once(|| r);
    let raw = raw_counter(REF.get().unwrap());
    EXT.store(raw, Ordering::Release);

    // (`__cpuid` is safe on x86-64: CPUID always exists.)
    let max_ext = __cpuid(0x8000_0000).eax;
    let invariant = max_ext >= 0x8000_0007 && __cpuid(0x8000_0007).edx & (1 << 8) != 0;

    // Median of three 20 ms measurements, plus one 100 ms measurement as a stability check.
    let mut m = [measure_tsc_hz(20), measure_tsc_hz(20), measure_tsc_hz(20)];
    m.sort_unstable();
    let long = measure_tsc_hz(100);
    let (mut trusted, mut verdict) = trust_tsc(invariant, &m, long);
    // Test hook: `test.tsc.khz=<n>` replaces the measurement with a wrong,
    // untrusted frequency, as VirtualBox on Hyper-V presents (22 MHz to
    // 2.5 GHz from boot to boot): nothing may time itself by it.
    if let Some(khz) = crate::boot::info().cmdline.split_whitespace().find_map(|w| w.strip_prefix("test.tsc.khz=")).and_then(|v| v.parse::<u64>().ok()) {
        m[1] = khz * 1000;
        trusted = false;
        verdict = "untrusted: test.tsc.khz on the command line";
    }
    TSC_HZ.store(m[1], Ordering::Relaxed);
    REF_BASE.store(ref_ticks(), Ordering::Relaxed);
    TSC_BASE.store(rdtsc(), Ordering::Relaxed);
    TSC_INVARIANT.store(invariant, Ordering::Relaxed);
    TSC_TRUSTED.store(trusted, Ordering::Relaxed);
    TSC_VERDICT.call_once(|| verdict);
    Ok(())
}
