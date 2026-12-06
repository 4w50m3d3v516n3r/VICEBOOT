//! Local APIC, I/O APIC, legacy PIC (Phase 2d).
//!
//! - Local APIC in x2APIC mode (MSRs) when the CPU supports it, else xAPIC (MMIO).
//!   If firmware already switched to x2APIC we must stay there (can't go back).
//! - The 8259 PICs are remapped to vectors 0x20–0x2F and fully masked, so their
//!   spurious IRQ7/IRQ15 can't land on CPU-exception vectors.
//! - I/O APIC: all inputs masked at init; `route_isa_irq` / `route_gsi` program
//!   one entry (destination = the boot CPU), honouring MADT overrides.
//! - APIC timer: calibrated against `time::now_ns`, periodic at `TIMER_HZ`.

use alloc::vec::Vec;
use core::arch::x86_64::__cpuid;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use spin::{Mutex, Once};
use x86_64::registers::model_specific::Msr;

use crate::interrupts::{self, vectors};
use crate::memory::paging::map_mmio;
use crate::port::{inb, outb};
use crate::{acpi, kprintln, time};

pub const TIMER_HZ: u64 = 1000;

// Local APIC register offsets (xAPIC MMIO offsets; x2APIC MSR = 0x800 + off/16).
const REG_ID: u32 = 0x020;
const REG_VERSION: u32 = 0x030;
const REG_TPR: u32 = 0x080;
const REG_EOI: u32 = 0x0B0;
const REG_SVR: u32 = 0x0F0;
const REG_ESR: u32 = 0x280;
const REG_ICR_LOW: u32 = 0x300;
const REG_ICR_HIGH: u32 = 0x310;
const REG_LVT_TIMER: u32 = 0x320;
const REG_LVT_ERROR: u32 = 0x370;
const REG_TIMER_INIT: u32 = 0x380;
const REG_TIMER_CURRENT: u32 = 0x390;
const REG_TIMER_DIVIDE: u32 = 0x3E0;
const X2APIC_SELF_IPI: u32 = 0x83F;

const LVT_MASKED: u32 = 1 << 16;
const LVT_PERIODIC: u32 = 1 << 17;

static X2APIC: AtomicBool = AtomicBool::new(false);
static XAPIC_BASE: AtomicU64 = AtomicU64::new(0);
/// APIC timer counts per millisecond at divide-by-16.
static TIMER_PER_MS: AtomicU64 = AtomicU64::new(0);
/// (max - min) / median of the three calibration runs, in per mille.
static CALIBRATION_SPREAD: AtomicU64 = AtomicU64::new(0);

fn read(reg: u32) -> u32 {
    if X2APIC.load(Ordering::Relaxed) {
        // SAFETY: x2APIC register MSRs exist once x2APIC mode is enabled.
        unsafe { Msr::new(0x800 + (reg >> 4)).read() as u32 }
    } else {
        // SAFETY: uncached mapping of the xAPIC register page.
        unsafe { ((XAPIC_BASE.load(Ordering::Relaxed) + reg as u64) as *const u32).read_volatile() }
    }
}

fn write(reg: u32, v: u32) {
    if X2APIC.load(Ordering::Relaxed) {
        // SAFETY: see read.
        unsafe { Msr::new(0x800 + (reg >> 4)).write(v as u64) }
    } else {
        // SAFETY: see read.
        unsafe { ((XAPIC_BASE.load(Ordering::Relaxed) + reg as u64) as *mut u32).write_volatile(v) }
    }
}

pub fn eoi() {
    write(REG_EOI, 0);
}

pub fn x2apic() -> bool {
    X2APIC.load(Ordering::Relaxed)
}

/// APIC ID of the running CPU.
pub fn id() -> u32 {
    let v = read(REG_ID);
    if x2apic() { v } else { v >> 24 }
}

/// APIC timer ticks taken on the current CPU.
pub fn timer_ticks() -> u64 {
    crate::percpu::current().ticks.load(Ordering::Relaxed)
}

fn icr_write(dest_apic: u32, low: u32) {
    if x2apic() {
        // SAFETY: x2APIC ICR is a single 64-bit MSR (0x830).
        unsafe { Msr::new(0x830).write((dest_apic as u64) << 32 | low as u64) }
    } else {
        write(REG_ICR_HIGH, dest_apic << 24);
        write(REG_ICR_LOW, low);
        // Wait for "send pending" (delivery status, bit 12) to clear.
        while read(REG_ICR_LOW) & (1 << 12) != 0 {
            core::hint::spin_loop();
        }
    }
}

/// Fixed-delivery IPI with `vector` to the CPU with `apic_id`.
pub fn send_ipi(apic_id: u32, vector: u8) {
    crate::memory::critical(|| icr_write(apic_id, vector as u32));
}

/// NMI to every CPU except this one (shorthand 11, delivery mode NMI).
pub fn nmi_all_but_self() {
    icr_write(0, (0b11 << 18) | (0b100 << 8));
}

/// Send interrupt `vector` to this CPU (tests the local delivery path).
pub fn self_ipi(vector: u8) {
    if x2apic() {
        // SAFETY: x2APIC SELF IPI register.
        unsafe { Msr::new(X2APIC_SELF_IPI).write(vector as u64) }
    } else {
        write(REG_ICR_HIGH, 0);
        // Destination shorthand 01 = self, fixed delivery, edge.
        write(REG_ICR_LOW, (1 << 18) | vector as u32);
    }
}

// ---------------------------------------------------------------- legacy PIC

fn io_wait() {
    // SAFETY: port 0x80 (POST code) is the conventional I/O delay.
    unsafe { outb(0x80, 0) }
}

fn pic_remap_and_mask() {
    // SAFETY: standard 8259 initialisation sequence (ICW1-4), then mask all.
    unsafe {
        let (m, s) = (0x20u16, 0xA0u16);
        outb(m, 0x11);
        io_wait();
        outb(s, 0x11);
        io_wait();
        outb(m + 1, vectors::PIC_BASE);
        io_wait();
        outb(s + 1, vectors::PIC_BASE + 8);
        io_wait();
        outb(m + 1, 4); // slave on IRQ2
        io_wait();
        outb(s + 1, 2);
        io_wait();
        outb(m + 1, 1); // 8086 mode
        io_wait();
        outb(s + 1, 1);
        io_wait();
        outb(m + 1, 0xFF);
        outb(s + 1, 0xFF);
    }
}

/// Mask bits of both PICs (for tests): (master, slave).
pub fn pic_masks() -> (u8, u8) {
    // SAFETY: reading the OCW1 mask registers.
    unsafe { (inb(0x21), inb(0xA1)) }
}

// ---------------------------------------------------------------- I/O APIC

struct IoApicDev {
    regs: u64,
    gsi_base: u32,
    entries: u32,
}

impl IoApicDev {
    fn read(&self, reg: u32) -> u32 {
        // SAFETY: uncached mapping of IOREGSEL (+0) / IOWIN (+0x10).
        unsafe {
            (self.regs as *mut u32).write_volatile(reg);
            ((self.regs + 0x10) as *const u32).read_volatile()
        }
    }
    fn write(&self, reg: u32, v: u32) {
        // SAFETY: see read.
        unsafe {
            (self.regs as *mut u32).write_volatile(reg);
            ((self.regs + 0x10) as *mut u32).write_volatile(v);
        }
    }
    fn set_entry(&self, input: u32, low: u32, high: u32) {
        // Write high first, then low (which may unmask).
        self.write(0x10 + input * 2 + 1, high);
        self.write(0x10 + input * 2, low);
    }
    pub fn entry(&self, input: u32) -> u64 {
        self.read(0x10 + input * 2) as u64 | (self.read(0x10 + input * 2 + 1) as u64) << 32
    }
}

static IOAPICS: Once<Vec<IoApicDev>> = Once::new();
static ROUTE_LOCK: Mutex<()> = Mutex::new(());

/// Route a global system interrupt to `vector` on this CPU and unmask it.
pub fn route_gsi(gsi: u32, vector: u8, active_low: bool, level: bool) -> Result<(), &'static str> {
    let io = IOAPICS
        .get()
        .and_then(|v| v.iter().find(|i| gsi >= i.gsi_base && gsi < i.gsi_base + i.entries))
        .ok_or("no I/O APIC serves this GSI")?;
    let mut low = vector as u32; // fixed delivery, physical destination
    if active_low {
        low |= 1 << 13;
    }
    if level {
        low |= 1 << 15;
    }
    let high = if x2apic() { id() } else { id() << 24 };
    crate::memory::critical(|| {
        let _g = ROUTE_LOCK.lock();
        io.set_entry(gsi - io.gsi_base, low, high);
    });
    Ok(())
}

pub fn mask_gsi(gsi: u32) {
    if let Some(io) = IOAPICS.get().and_then(|v| v.iter().find(|i| gsi >= i.gsi_base && gsi < i.gsi_base + i.entries)) {
        crate::memory::critical(|| {
            let _g = ROUTE_LOCK.lock();
            io.set_entry(gsi - io.gsi_base, 1 << 16, 0);
        });
    }
}

/// ISA IRQ → (GSI, active_low, level) using the MADT overrides (ISA default: GSI = IRQ, high, edge).
pub fn isa_to_gsi(irq: u8) -> (u32, bool, bool) {
    acpi::info()
        .and_then(|a| a.irq_overrides.iter().find(|o| o.isa_irq == irq))
        .map(|o| (o.gsi, o.active_low, o.level))
        .unwrap_or((irq as u32, false, false))
}

pub fn route_isa_irq(irq: u8, vector: u8) -> Result<u32, &'static str> {
    let (gsi, low, level) = isa_to_gsi(irq);
    route_gsi(gsi, vector, low, level)?;
    Ok(gsi)
}

/// Raw redirection entry for `gsi` (for tests).
pub fn redirection_entry(gsi: u32) -> Option<u64> {
    let io = IOAPICS.get()?.iter().find(|i| gsi >= i.gsi_base && gsi < i.gsi_base + i.entries)?;
    Some(io.entry(gsi - io.gsi_base))
}

// ---------------------------------------------------------------- init

fn timer_tick(_v: u8) {
    if let Some(p) = crate::percpu::try_current() {
        let t = p.ticks.fetch_add(1, Ordering::Relaxed);
        // Boot CPU, once per second: keep narrow clock counters extended (time::tick).
        if p.index == 0 {
            if t % TIMER_HZ == 0 {
                time::tick();
            }
            // The cheap clock for user programs (time::fast_now_ns).
            time::fast_tick(t, 1_000_000_000 / TIMER_HZ);
            // USB events (HID reports etc.): 1 ms latency is plenty for input.
            crate::usb::poll();
            // Log output queued for the UART.
            crate::serial::pump();
            // Audio: track the DMA position, keep silence ahead of it.
            crate::audio::poll();
            // ADR 0027: display state after VICE's first frame.
            crate::igpu::poll();
        }
        // Network: move packets, run DHCP and TCP timers, on the I/O CPU
        // (review M1: CPU 2, or 1, or 0; `net::io_cpu`).
        crate::net::tick(p.index);
        // Boot watchdog: on CPU 1, so it fires while CPU 0 hangs with
        // interrupts off (the only CPU on single-core machines).
        if p.index == if crate::percpu::count() > 1 { 1 } else { 0 } {
            crate::watchdog::tick();
        }
    }
}

fn error_interrupt(_v: u8) {
    write(REG_ESR, 0);
    kprintln!("apic: error interrupt, ESR={:#x}", read(REG_ESR));
}

/// Stage 1 (boot CPU, before the APs start): decide the local APIC access mode
/// so every CPU can acknowledge interrupts, and silence the legacy PICs. Needs
/// no ACPI: the local APIC base comes from IA32_APIC_BASE.
pub fn init_mode() {
    // Keep what Limine set up. It enables x2APIC on *all* CPUs when possible (MP
    // request flag); switching modes ourselves on one CPU only would leave the CPUs
    // inconsistent. Without an MP response (single CPU), we enable x2APIC ourselves
    // if the CPU has it.
    let mut base = Msr::new(0x1B);
    // SAFETY: IA32_APIC_BASE exists on every x86-64 CPU.
    let base_val = unsafe { base.read() };
    let have_mp = !crate::boot::info().cpus.is_empty();
    let cpu_x2 = __cpuid(1).ecx & (1 << 21) != 0;
    if base_val & (1 << 10) != 0 {
        X2APIC.store(true, Ordering::Relaxed);
    } else if !have_mp && cpu_x2 {
        // SAFETY: enable bit 11 + x2APIC bit 10 (supported per CPUID).
        unsafe { base.write(base_val | (1 << 11) | (1 << 10)) };
        X2APIC.store(true, Ordering::Relaxed);
    } else {
        let phys = base_val & 0x000F_FFFF_FFFF_F000;
        XAPIC_BASE.store(map_mmio(phys, 4096), Ordering::Relaxed);
    }
    pic_remap_and_mask();
}

/// Stage 2 (boot CPU, after `time::init`): I/O APICs, local APIC setup, timer
/// calibration, interrupts on. The APs follow with `init_ap` (smp::start_timers).
pub fn init() -> Result<(), &'static str> {
    let a = acpi::info().ok_or("no ACPI: can't find the APICs")?;
    if !x2apic() && XAPIC_BASE.load(Ordering::Relaxed) == 0 {
        return Err("apic::init_mode not called");
    }

    // I/O APICs: map and mask every input.
    let ios: Vec<IoApicDev> = a
        .io_apics
        .iter()
        .map(|io| {
            let dev = IoApicDev { regs: map_mmio(io.address, 0x20), gsi_base: io.gsi_base, entries: 0 };
            let entries = ((dev.read(1) >> 16) & 0xFF) + 1;
            let dev = IoApicDev { entries, ..dev };
            for i in 0..entries {
                dev.set_entry(i, 1 << 16, 0);
            }
            dev
        })
        .collect();
    IOAPICS.call_once(|| ios);

    local_setup();
    interrupts::register(vectors::APIC_ERROR, error_interrupt);

    // Timer: calibrate counts per ms (divide 16, one-shot, masked), then periodic.
    // Median of 3 x 20 ms: a single short window was 20 % off once in VirtualBox
    // (vCPU descheduled under Hyper-V).
    write(REG_TIMER_DIVIDE, 0x3);
    write(REG_LVT_TIMER, LVT_MASKED | vectors::APIC_TIMER as u32);
    let mut m = [0u64; 3];
    for v in m.iter_mut() {
        write(REG_TIMER_INIT, u32::MAX);
        let t0 = time::now_ns();
        time::busy_wait_us(20_000);
        let counted = (u32::MAX - read(REG_TIMER_CURRENT)) as u64;
        *v = counted * 1_000_000 / (time::now_ns() - t0);
    }
    m.sort_unstable();
    let per_ms = m[1];
    if per_ms == 0 {
        return Err("APIC timer does not count");
    }
    CALIBRATION_SPREAD.store((m[2] - m[0]) * 1000 / per_ms, Ordering::Relaxed);
    TIMER_PER_MS.store(per_ms, Ordering::Relaxed);
    interrupts::register(vectors::APIC_TIMER, timer_tick);
    write(REG_LVT_TIMER, LVT_PERIODIC | vectors::APIC_TIMER as u32);
    write(REG_TIMER_INIT, (per_ms * 1000 / TIMER_HZ) as u32);

    x86_64::instructions::interrupts::enable();
    Ok(())
}

/// Per-CPU local APIC setup: accept everything, spurious vector + software enable, error LVT.
fn local_setup() {
    write(REG_TPR, 0);
    write(REG_SVR, vectors::SPURIOUS as u32 | (1 << 8));
    write(REG_ESR, 0);
    write(REG_LVT_ERROR, vectors::APIC_ERROR as u32);
}

/// Application processor: same mode as the boot CPU, local setup, periodic
/// timer with the boot CPU's calibration (all local APIC timers share the bus clock).
pub fn init_ap() -> Result<(), &'static str> {
    // SAFETY: IA32_APIC_BASE exists on every x86-64 CPU.
    let base_val = unsafe { Msr::new(0x1B).read() };
    if (base_val & (1 << 10) != 0) != x2apic() {
        return Err("local APIC mode differs from the boot CPU");
    }
    local_setup();
    let per_ms = TIMER_PER_MS.load(Ordering::Relaxed);
    if per_ms == 0 {
        return Err("APIC timer not calibrated");
    }
    write(REG_TIMER_DIVIDE, 0x3);
    write(REG_LVT_TIMER, LVT_PERIODIC | vectors::APIC_TIMER as u32);
    write(REG_TIMER_INIT, (per_ms * 1000 / TIMER_HZ) as u32);
    Ok(())
}

pub fn report() {
    if XAPIC_BASE.load(Ordering::Relaxed) == 0 && !x2apic() {
        kprintln!("apic: not initialised");
        return;
    }
    let ios = IOAPICS.get().map(|v| v.iter().map(|i| i.entries).sum::<u32>()).unwrap_or(0);
    kprintln!(
        "apic: mode={} id={} version={:#x}, ioapic inputs={}, timer {} kHz (/16, calibration spread {} permille), {} Hz tick",
        if x2apic() { "x2apic" } else { "xapic" },
        id(),
        read(REG_VERSION) & 0xFF,
        ios,
        TIMER_PER_MS.load(Ordering::Relaxed),
        CALIBRATION_SPREAD.load(Ordering::Relaxed),
        TIMER_HZ
    );
}
