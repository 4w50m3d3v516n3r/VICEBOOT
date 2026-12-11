//! VICEBOOT kernel library. The kernel binary (`src/main.rs`) and every test
//! binary (`tests/*.rs`) link this and call `init()`.

#![no_std]
#![feature(abi_x86_interrupt)]
// A misspelled constant in a `match` silently becomes a catch-all binding; make
// that a hard error (it happened once with MEMMAP_MAPPED_RESERVED).
#![deny(unreachable_patterns, non_snake_case)]

extern crate alloc;

pub mod acpi;
pub mod apic;
pub mod audio;
pub mod block;
pub mod boot;
pub mod console;
pub mod cpu;
pub mod dma;
pub mod exit;
pub mod fb;
pub mod fs;
pub mod gdt;
pub mod input;
pub mod interrupts;
pub mod klog;
pub mod igpu;
pub mod iommu;
pub mod logsave;
pub mod memory;
pub mod net;
pub mod panic_screen;
pub mod percpu;
pub mod pci;
pub mod port;
pub mod ps2;
pub mod romset;
pub mod rsdp;
pub mod random;
pub mod rtc;
pub mod serial;
pub mod smp;
pub mod sync;
pub mod testing;
pub mod time;
pub mod usb;
pub mod user;
pub mod vicerun;
pub mod watchdog;
// Phase 5: picture pipeline (`gfx`, so it does not shadow the `video` crate).
pub mod gfx;

use core::fmt::Write;
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, Ordering};

/// Bring up the CPU basics. Order matters: serial first (so everything after it
/// can log), GDT/TSS before the IDT (the IDT references the IST stacks), the IDT
/// before paging (a mistake in the new page tables then ends on the panic screen
/// instead of a triple fault), framebuffer last (its mapping comes from paging).
///
/// Still runs on Limine's boot stack; callers switch to a guarded kernel stack
/// afterwards with `memory::stack::run_on_new_stack`.
/// Boot-time breakdown (Phase 9): the TSC at the end of each `init` step;
/// converted to milliseconds in `boot_steps_report` once the TSC is calibrated.
const STEPS: usize = 16;
static STEP_TSC: [core::sync::atomic::AtomicU64; STEPS] = [const { core::sync::atomic::AtomicU64::new(0) }; STEPS];
static STEP_NAME: spin::Mutex<[&str; STEPS]> = spin::Mutex::new([""; STEPS]);
static STEP_N: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
static START_TSC: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn step(name: &'static str) {
    let i = STEP_N.fetch_add(1, Ordering::Relaxed);
    if i < STEPS {
        STEP_TSC[i].store(time::rdtsc(), Ordering::Relaxed);
        STEP_NAME.lock()[i] = name;
    }
}

/// TSC at the kernel start (boot watchdog).
pub fn start_tsc() -> u64 {
    START_TSC.load(Ordering::Relaxed)
}

/// `boot.steps: smp 412 ms, acpi 3 ms, ...`: how long each init step took
/// (TSC-based; only meaningful where the TSC runs at a constant rate).
pub fn boot_steps_report() {
    let hz = time::tsc_hz();
    if hz == 0 {
        return;
    }
    let names = STEP_NAME.lock();
    let mut last = START_TSC.load(Ordering::Relaxed);
    let mut s = alloc::string::String::new();
    for i in 0..STEP_N.load(Ordering::Relaxed).min(STEPS) {
        let t = STEP_TSC[i].load(Ordering::Relaxed);
        let _ = write!(s, "{}{} {} ms", if i > 0 { ", " } else { "" }, names[i], t.saturating_sub(last) * 1000 / hz);
        last = t;
    }
    kprintln!("boot.steps: {s}{}", if time::tsc_trusted() { "" } else { " (TSC not trusted: rough)" });
}

pub fn init() {
    START_TSC.store(time::rdtsc(), Ordering::Relaxed);
    serial::init();
    gdt::init_early();
    interrupts::init();
    memory::init();
    // Heap exists now: copy everything out of Limine's responses.
    boot::capture();
    // Boot CPU's own per-CPU data, GDT and TSS (guarded IST stacks).
    percpu::install(percpu::create(0, boot::info().bsp_lapic_id));
    step("early");
    // All CPUs up before anything is calibrated (see smp::start).
    watchdog::enter("smp");
    apic::init_mode();
    smp::start();
    step("smp");
    watchdog::enter("fb+acpi");
    let have_fb = fb::init();
    if have_fb && boot::cmdline_has("debug") {
        console::enable();
    }
    klog::init();
    // ACPI needs the heap; the clock needs ACPI (HPET / PM timer).
    if let Err(e) = acpi::init() {
        kprintln!("acpi: init failed: {e}");
    }
    step("fb+acpi");
    watchdog::enter("clock");
    if let Err(e) = time::init() {
        // No clock means no emulation timing; nothing sensible can run.
        panic!("no usable clock: {e}");
    }
    watchdog::clock_ready();
    step("clock");
    // Enables interrupts.
    watchdog::enter("apic");
    if let Err(e) = apic::init() {
        panic!("interrupt controller setup failed: {e}");
    }
    smp::start_timers();
    step("apic");
    watchdog::enter("pci");
    pci::init();
    // ADR 0025: firmware DMA protection off before any driver starts DMA.
    pci::quiesce_network();
    // ADR 0027: the Intel display engine state; PSR / FBC off.
    watchdog::enter("igpu");
    igpu::init();
    watchdog::enter("iommu");
    iommu::init();
    // ADR 0027 addendum 2: the display state right after the VT-d change.
    igpu::dump_now("after-iommu");
    // Ramdisk (Phase 4a): ROMs, config defaults, VICE data.
    watchdog::enter("ramdisk");
    fs::init();
    step("pci+ramdisk");
    watchdog::enter("ps2");
    ps2::init();
    step("ps2");
    watchdog::enter("usb");
    usb::init();
    step("usb");
    // Phase 4b: drives, then the boot partition (/config, /disks, /logs).
    watchdog::enter("storage");
    block::init();
    fs::init_storage();
    step("storage");
    // Phase 6: sound (silent until something plays).
    watchdog::enter("audio");
    audio::init();
    step("audio");
    // Phase 7: network (DHCP runs in the background).
    watchdog::enter("net");
    net::init();
    step("net");
}

/// Second boot stage, on a guarded kernel stack (after `run_on_new_stack`):
/// reclaim the bootloader memory (every CPU has left Limine's stacks and page
/// tables by then).
pub fn late_init() {
    smp::bsp_on_kernel_stack();
    memory::reclaim_bootloader_memory();
}

/// Defines `_start` for a test binary: init, run the tests, report.
#[macro_export]
macro_rules! test_entry {
    ($test_main:path) => {
        #[unsafe(no_mangle)]
        extern "C" fn _start() -> ! {
            $crate::init();
            $crate::memory::stack::run_on_new_stack(__test_body)
        }

        extern "C" fn __test_body() -> ! {
            $crate::late_init();
            $crate::kprintln!("test binary: {}", env!("CARGO_CRATE_NAME"));
            // The harness checks the boot report (loader version, firmware type) for every run.
            if let Err(e) = $crate::boot::report() {
                $crate::exit::fail(format_args!("{e}"));
            }
            $test_main();
            $crate::exit::pass_and_exit()
        }
    };
}

static PANICKING: AtomicBool = AtomicBool::new(false);

/// Set once any CPU panics (the NMI handler then halts the other CPUs).
pub fn panicking() -> bool {
    PANICKING.load(Ordering::SeqCst)
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    x86_64::instructions::interrupts::disable();
    if PANICKING.swap(true, Ordering::SeqCst) {
        // A second panic: on this CPU (nested) or on another CPU at the same time.
        // Stop here; the first panic reports.
        exit::halt_forever();
    }
    // Stop all other CPUs, then take over the log even if a stopped CPU held its lock.
    smp::halt_others();
    time_spin(5);
    // SAFETY: the other CPUs are halted (or never started).
    unsafe { serial::force_unlock() };
    kprintln!();
    kprintln!("KERNEL PANIC: {}", info);
    panic_screen::show(info);

    let mut msg = testing::FmtBuf::<1024>::new();
    let _ = write!(msg, "{}", info.message());
    match testing::panic_was_expected(msg.as_str()) {
        Some(true) if panic_screen::verify_drawn() => {
            kprintln!("expected panic: ok, panic screen drawn");
            // Hold (like a normal boot), so the harness can capture the panic screen.
            exit::pass_and_hold()
        }
        Some(true) => exit::fail(format_args!("expected panic happened, but the panic screen is not on the framebuffer")),
        Some(false) => exit::fail(format_args!("panic did not match the expected one: {}", info.message())),
        None => exit::fail(format_args!("panic: {}", info.message())),
    }
}

/// Busy-wait ~`ms` milliseconds without any lock or clock dependency (panic path).
fn time_spin(ms: u64) {
    let hz = time::tsc_hz().max(1_000_000_000);
    let end = time::rdtsc() + hz / 1000 * ms;
    while time::rdtsc() < end {
        core::hint::spin_loop();
    }
}
