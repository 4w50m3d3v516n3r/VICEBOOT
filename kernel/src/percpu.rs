//! Per-CPU data, reached through the GS base (`gs:[0]` holds a pointer to the
//! CPU's own `PerCpu`). Index 0 is the boot CPU; APs follow in Limine's order.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use spin::{Mutex, RwLock};
use x86_64::registers::model_specific::Msr;

use crate::gdt::{self, CpuTables};

const IA32_GS_BASE: u32 = 0xC000_0101;

/// Work sent to a CPU with `smp::run_on`.
pub type Job = Box<dyn FnOnce() + Send>;

#[repr(C)]
pub struct PerCpu {
    /// Must stay first: `current()` reads it via `gs:[0]`.
    self_ptr: *const PerCpu,
    pub index: usize,
    pub apic_id: u32,
    pub tables: CpuTables,
    /// APIC timer interrupts taken on this CPU.
    pub ticks: AtomicU64,
    /// Running on a kernel stack (not a Limine boot stack).
    pub on_kernel_stack: AtomicBool,
    pub online: AtomicBool,
    pub mailbox: Mutex<VecDeque<Job>>,
    /// Jobs pushed into the mailbox / jobs finished *and dropped*. A caller that
    /// took ticket `t` (jobs_queued before its push) is done when jobs_done > t,
    /// so no memory of its job is still in use when it continues.
    pub jobs_queued: AtomicU64,
    /// Jobs taken out of the mailbox (started).
    pub jobs_started: AtomicU64,
    pub jobs_done: AtomicU64,
}

// SAFETY: `self_ptr` only ever points to the (immutable, leaked) PerCpu itself.
unsafe impl Sync for PerCpu {}
unsafe impl Send for PerCpu {}

static CPUS: RwLock<Vec<&'static PerCpu>> = RwLock::new(Vec::new());

/// Create the PerCpu for a CPU (any CPU may call this; usually the boot CPU for all).
pub fn create(index: usize, apic_id: u32) -> &'static PerCpu {
    let p: &'static mut PerCpu = Box::leak(Box::new(PerCpu {
        self_ptr: core::ptr::null(),
        index,
        apic_id,
        tables: gdt::new_cpu_tables(),
        ticks: AtomicU64::new(0),
        on_kernel_stack: AtomicBool::new(false),
        online: AtomicBool::new(false),
        mailbox: Mutex::new(VecDeque::new()),
        jobs_queued: AtomicU64::new(0),
        jobs_started: AtomicU64::new(0),
        jobs_done: AtomicU64::new(0),
    }));
    p.self_ptr = p as *const PerCpu;
    let p: &'static PerCpu = p;
    let mut cpus = CPUS.write();
    assert_eq!(cpus.len(), index, "PerCpu created out of order");
    cpus.push(p);
    p
}

/// Make `p` the current CPU's data: load its GDT/TSS and point GS at it.
pub fn install(p: &'static PerCpu) {
    gdt::load_cpu_tables(&p.tables);
    // SAFETY: IA32_GS_BASE exists on every x86-64 CPU; `p` lives forever.
    unsafe { Msr::new(IA32_GS_BASE).write(p as *const PerCpu as u64) };
}

/// The current CPU's data. Panics before `install` on this CPU.
pub fn current() -> &'static PerCpu {
    let p: u64;
    // SAFETY: GS base is 0 (checked below) or points to a PerCpu (install).
    unsafe {
        if Msr::new(IA32_GS_BASE).read() == 0 {
            panic!("per-CPU data used before percpu::install on this CPU");
        }
        core::arch::asm!("mov {}, gs:[0]", out(reg) p, options(nostack, readonly, preserves_flags));
        &*(p as *const PerCpu)
    }
}

/// The current CPU's data, or None during early boot / before install.
pub fn try_current() -> Option<&'static PerCpu> {
    // SAFETY: as in `current`.
    unsafe {
        if Msr::new(IA32_GS_BASE).read() == 0 {
            return None;
        }
        let p: u64;
        core::arch::asm!("mov {}, gs:[0]", out(reg) p, options(nostack, readonly, preserves_flags));
        Some(&*(p as *const PerCpu))
    }
}

pub fn cpu(index: usize) -> Option<&'static PerCpu> {
    CPUS.read().get(index).copied()
}

pub fn count() -> usize {
    CPUS.read().len()
}

pub fn online_count() -> usize {
    CPUS.read().iter().filter(|c| c.online.load(Ordering::SeqCst)).count()
}
