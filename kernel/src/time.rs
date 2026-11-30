//! Monotonic clock (Phase 2c).
//!
//! Reference counter: the HPET main counter if ACPI describes one, otherwise
//! the ACPI PM timer (3.579545 MHz, 24 or 32 bits; extended to 64 bits here).
//! The TSC is calibrated against the reference. If the CPU reports an invariant
//! TSC (CPUID 0x8000_0007 EDX[8]) it drives `now_ns` (cheap, no I/O); otherwise
//! the reference counter does, because a non-invariant TSC can change rate.

use core::arch::x86_64::{__cpuid, _rdtsc};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use spin::{Mutex, Once};

use crate::memory::paging::map_mmio;
use crate::port::inl;

const PM_TIMER_HZ: u64 = 3_579_545;

enum Ref {
    /// Virtual address of the HPET register block, counter frequency in Hz.
    Hpet { regs: u64, hz: u64 },
    /// I/O port of PM_TMR, counter width in bits.
    PmTimer { port: u16, bits: u32 },
}

static REF: Once<Ref> = Once::new();
/// Extension state for the 24/32-bit PM timer: (last raw value, accumulated 64-bit count).
static PM_EXT: Mutex<(u64, u64)> = Mutex::new((0, 0));
static TSC_HZ: AtomicU64 = AtomicU64::new(0);
static TSC_INVARIANT: AtomicBool = AtomicBool::new(false);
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

/// Raw reference counter, extended to 64 bits.
pub fn ref_ticks() -> u64 {
    match REF.get().expect("time::init not called") {
        Ref::Hpet { regs, .. } => hpet_read(*regs, 0xF0),
        Ref::PmTimer { port, bits } => crate::memory::critical(|| {
            // SAFETY: PM_TMR is a read-only counter port described by the FADT.
            let raw = unsafe { inl(*port) } as u64 & ((1u64 << bits) - 1);
            let mut g = PM_EXT.lock();
            let delta = raw.wrapping_sub(g.0) & ((1u64 << bits) - 1);
            g.0 = raw;
            g.1 += delta;
            g.1
        }),
    }
}

pub fn ref_hz() -> u64 {
    match REF.get().expect("time::init not called") {
        Ref::Hpet { hz, .. } => *hz,
        Ref::PmTimer { .. } => PM_TIMER_HZ,
    }
}

pub fn ref_name() -> &'static str {
    match REF.get() {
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

/// Nanoseconds since `init`. Monotonic.
pub fn now_ns() -> u64 {
    if tsc_invariant() {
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
        Ref::Hpet { regs, hz: 1_000_000_000_000_000 / period_fs }
    } else if let Some((port, bits)) = acpi.and_then(|a| a.pm_timer) {
        Ref::PmTimer { port, bits }
    } else {
        return Err("no reference clock: neither HPET nor ACPI PM timer described by ACPI");
    };
    REF.call_once(|| r);
    if let Ref::PmTimer { port, bits } = REF.get().unwrap() {
        // SAFETY: PM_TMR port from the FADT.
        let raw = unsafe { inl(*port) } as u64 & ((1u64 << bits) - 1);
        *PM_EXT.lock() = (raw, 0);
    }

    // (`__cpuid` is safe on x86-64: CPUID always exists.)
    let max_ext = __cpuid(0x8000_0000).eax;
    let invariant = max_ext >= 0x8000_0007 && __cpuid(0x8000_0007).edx & (1 << 8) != 0;

    // Median of three 20 ms measurements.
    let mut m = [measure_tsc_hz(20), measure_tsc_hz(20), measure_tsc_hz(20)];
    m.sort_unstable();
    TSC_HZ.store(m[1], Ordering::Relaxed);
    REF_BASE.store(ref_ticks(), Ordering::Relaxed);
    TSC_BASE.store(rdtsc(), Ordering::Relaxed);
    TSC_INVARIANT.store(invariant, Ordering::Relaxed);
    Ok(())
}
