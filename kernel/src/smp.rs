//! Symmetric multiprocessing: all CPUs are started at boot (owner decision,
//! ADR 0009).
//!
//! Limine parks every application processor (AP) and hands us a `MpInfo` per
//! CPU. Starting an AP = writing our entry point to its `goto_address`. The AP
//! then runs on Limine's page tables and Limine's stack (bootloader-reclaimable
//! memory), so the naked trampoline switches to our page tables and a fresh
//! guarded kernel stack before any Rust code runs.
//!
//! Without a scheduler yet (Phase 8), APs idle in `hlt` and execute work sent
//! with `run_on`. A panic on any CPU stops all others with an NMI.

use alloc::boxed::Box;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use limine::mp::MpInfo;
use spin::Mutex;

use crate::interrupts::{self, vectors};
use crate::memory::stack;
use crate::percpu::{self, PerCpu};
use crate::{apic, kprintln, time};

pub const MAX_CPUS: usize = 256;

/// What the trampoline needs before it may touch any kernel memory. Lives in
/// the kernel image (mapped by both Limine's and our page tables).
#[repr(C)]
struct ApBoot {
    cr3: AtomicU64,
    stack_top: AtomicU64,
    percpu: AtomicU64,
}

static AP_BOOT: [ApBoot; MAX_CPUS] = [const { ApBoot { cr3: AtomicU64::new(0), stack_top: AtomicU64::new(0), percpu: AtomicU64::new(0) } }; MAX_CPUS];
static STARTED: AtomicBool = AtomicBool::new(false);
static AP_FAILED: AtomicUsize = AtomicUsize::new(0);

/// Entry from Limine: RDI = &MpInfo (extra_argument at offset 24 = &ApBoot).
#[unsafe(naked)]
unsafe extern "C" fn ap_trampoline(_info: &MpInfo) -> ! {
    core::arch::naked_asm!(
        "mov rax, [rdi + 24]", // extra_argument: &AP_BOOT[i]
        "mov rcx, [rax]",      // our PML4
        "mov cr3, rcx",
        "mov rsp, [rax + 8]",  // our guarded kernel stack
        "xor ebp, ebp",
        "mov rdi, [rax + 16]", // &PerCpu
        "call {main}",
        "ud2",
        main = sym ap_main,
    )
}

extern "C" fn ap_main(p: &'static PerCpu) -> ! {
    percpu::install(p);
    interrupts::load();
    p.on_kernel_stack.store(true, Ordering::SeqCst);
    // Online = takes jobs. Its local APIC timer is set up later, as a job
    // (`start_timers`), once the boot CPU has calibrated the clocks.
    p.online.store(true, Ordering::SeqCst);
    idle_loop(p)
}

/// Run queued jobs; sleep in `hlt` when there are none. `sti; hlt` is atomic with
/// respect to interrupts, so a wake-up IPI between the check and the `hlt` is not lost.
fn idle_loop(p: &'static PerCpu) -> ! {
    loop {
        x86_64::instructions::interrupts::disable();
        let job = p.mailbox.lock().pop_front();
        match job {
            Some(j) => {
                p.jobs_started.fetch_add(1, Ordering::SeqCst);
                x86_64::instructions::interrupts::enable();
                j(); // consumes (and frees) the job
                p.jobs_done.fetch_add(1, Ordering::SeqCst);
            }
            None => x86_64::instructions::interrupts::enable_and_hlt(),
        }
    }
}

fn wake(_v: u8) {}

/// Boot CPU: start every AP and wait until all are online (idle in `hlt`).
///
/// Runs early, before the clocks are calibrated, so the APs sleep in `hlt`
/// instead of spinning in Limine's park loop for the rest of the boot (less host
/// CPU in VMs, quieter calibration). Note: this did *not* fix the wrong TSC in
/// multi-vCPU VirtualBox; that is handled by the TSC trust check in time.rs.
/// Needs paging, the heap, the IDT and `apic::init_mode`. No calibrated clock
/// yet, so the start timeout counts TSC cycles.
pub fn start() {
    assert!(!STARTED.swap(true, Ordering::SeqCst), "smp::start called twice");
    let bsp = percpu::current();
    bsp.online.store(true, Ordering::SeqCst);
    interrupts::register(vectors::SMP_WAKE, wake);

    let (cpus, bsp_lapic, _) = crate::boot::limine_mp_cpus();
    let cr3 = crate::memory::paging::pml4_phys();
    let mut index = 1;
    for info in cpus.iter().filter(|c| c.lapic_id != bsp_lapic) {
        assert!(index < MAX_CPUS, "more than {MAX_CPUS} CPUs");
        let p = percpu::create(index, info.lapic_id);
        let b = &AP_BOOT[index];
        b.cr3.store(cr3, Ordering::SeqCst);
        b.stack_top.store(stack::alloc(stack::DEFAULT_PAGES), Ordering::SeqCst);
        b.percpu.store(p as *const PerCpu as u64, Ordering::SeqCst);
        // Release store of goto_address (inside bootstrap) publishes everything above.
        info.bootstrap(ap_trampoline, b as *const ApBoot as u64);
        index += 1;
    }
    let want = index;
    // 10^10 cycles: 2 s at 5 GHz, 10 s at 1 GHz.
    let deadline = time::rdtsc() + 10_000_000_000;
    while percpu::online_count() + AP_FAILED.load(Ordering::SeqCst) < want {
        assert!(time::rdtsc() < deadline, "only {} of {want} CPUs came online", percpu::online_count());
        core::hint::spin_loop();
    }
    assert_eq!(AP_FAILED.load(Ordering::SeqCst), 0, "an AP failed to initialise (see log)");
}

/// After the boot CPU's APIC timer is calibrated: set up every AP's local APIC
/// and timer, on that AP.
pub fn start_timers() {
    for i in 1..percpu::count() {
        if let Err(e) = run_on(i, apic::init_ap) {
            panic!("CPU {i}: local APIC setup failed: {e}");
        }
    }
}

/// Boot CPU has switched to its kernel stack (late boot).
pub fn bsp_on_kernel_stack() {
    percpu::cpu(0).expect("no boot CPU").on_kernel_stack.store(true, Ordering::SeqCst);
}

/// True once every CPU runs on a kernel stack (none on a Limine boot stack).
pub fn all_cpus_on_kernel_stacks() -> bool {
    STARTED.load(Ordering::SeqCst) && (0..percpu::count()).all(|i| percpu::cpu(i).is_some_and(|c| c.on_kernel_stack.load(Ordering::SeqCst)))
}

/// Run `f` on CPU `index` and return its result. On the current CPU it runs
/// directly. Panics if the CPU doesn't answer within 5 s.
pub fn run_on<R: Send + 'static>(index: usize, f: impl FnOnce() -> R + Send + 'static) -> R {
    let me = percpu::current();
    if index == me.index {
        return f();
    }
    let target = percpu::cpu(index).unwrap_or_else(|| panic!("no CPU {index}"));
    assert!(target.online.load(Ordering::SeqCst), "CPU {index} is not online");
    let slot: Arc<Mutex<Option<R>>> = Arc::new(Mutex::new(None));
    let ticket = submit(target, {
        let s2 = slot.clone();
        Box::new(move || *s2.lock() = Some(f()))
    });
    wait(target, ticket, 5);
    let r = slot.lock().take().expect("job finished without a result");
    r
}

/// Start `f` on CPU `index` (not the current one) and return at once. For
/// tests that need something to happen while this CPU is busy (e.g. input
/// events while VICE runs); `f` must end by itself.
pub fn spawn_on(index: usize, f: impl FnOnce() + Send + 'static) {
    assert_ne!(index, percpu::current().index, "spawn_on: the current CPU would deadlock");
    let target = percpu::cpu(index).unwrap_or_else(|| panic!("no CPU {index}"));
    assert!(target.online.load(Ordering::SeqCst), "CPU {index} is not online");
    submit(target, Box::new(f));
}

/// From a job on an application processor: queue `f` on this same CPU, behind the jobs that
/// wait there already. A long piece of work is done as a chain of short jobs this way, and
/// `run_on` from elsewhere gets its turn in between.
pub fn requeue(f: impl FnOnce() + Send + 'static) {
    let me = percpu::current();
    assert_ne!(me.index, 0, "requeue: the boot CPU runs no jobs");
    submit(me, Box::new(f));
}

/// Run `f(cpu_index)` on every online CPU at the same time (the boot CPU too) and
/// return the results in CPU order. Panics if a CPU doesn't finish within 30 s.
pub fn parallel<R: Send + 'static>(f: impl Fn(usize) -> R + Send + Sync + 'static) -> alloc::vec::Vec<R> {
    let f = Arc::new(f);
    let me = percpu::current().index;
    let n = percpu::count();
    let slots: alloc::vec::Vec<Arc<Mutex<Option<R>>>> = (0..n).map(|_| Arc::new(Mutex::new(None))).collect();
    let mut tickets = alloc::vec::Vec::new();
    for i in (0..n).filter(|&i| i != me) {
        let target = percpu::cpu(i).unwrap();
        if !target.online.load(Ordering::SeqCst) {
            continue;
        }
        let (f2, s2) = (f.clone(), slots[i].clone());
        tickets.push((i, submit(target, Box::new(move || *s2.lock() = Some(f2(i))))));
    }
    *slots[me].lock() = Some(f(me));
    for (i, t) in tickets {
        wait(percpu::cpu(i).unwrap(), t, 30);
    }
    slots.iter().filter_map(|s| s.lock().take()).collect()
}

/// Queue a job on `target` and wake it. Returns the job's ticket.
fn submit(target: &'static PerCpu, job: crate::percpu::Job) -> u64 {
    let ticket = crate::memory::critical(|| {
        let mut q = target.mailbox.lock();
        q.push_back(job);
        target.jobs_queued.fetch_add(1, Ordering::SeqCst)
    });
    apic::send_ipi(target.apic_id, vectors::SMP_WAKE);
    ticket
}

/// Wake-up IPIs sent again because a job was still *queued* (not picked up) 50 ms
/// after its IPI. A long-running job doesn't count: only a missed wake-up does.
pub static IPI_RESENDS: AtomicU64 = AtomicU64::new(0);

/// Wait until job `ticket` on `target` has run and been dropped. Re-sends the
/// wake-up IPI every 50 ms (the handler is idempotent), counted in IPI_RESENDS.
fn wait(target: &'static PerCpu, ticket: u64, timeout_s: u64) {
    let start = time::now_ns();
    let deadline = start + timeout_s * 1_000_000_000;
    let mut next_resend = start + 50_000_000;
    while target.jobs_done.load(Ordering::SeqCst) <= ticket {
        let now = time::now_ns();
        if now >= next_resend && target.jobs_started.load(Ordering::SeqCst) <= ticket {
            IPI_RESENDS.fetch_add(1, Ordering::Relaxed);
            apic::send_ipi(target.apic_id, vectors::SMP_WAKE);
            next_resend = now + 50_000_000;
        }
        assert!(
            now < deadline,
            "CPU {} (APIC {}) did not finish job {ticket} within {timeout_s} s: online={} queued={} started={} done={} ticks={} resends={} tsc={} kHz",
            target.index,
            target.apic_id,
            target.online.load(Ordering::SeqCst),
            target.jobs_queued.load(Ordering::SeqCst),
            target.jobs_started.load(Ordering::SeqCst),
            target.jobs_done.load(Ordering::SeqCst),
            target.ticks.load(Ordering::SeqCst),
            IPI_RESENDS.load(Ordering::Relaxed),
            time::tsc_hz() / 1000
        );
        core::hint::spin_loop();
    }
}

/// Stop every other CPU (panic path). They take an NMI and halt.
pub fn halt_others() {
    if STARTED.load(Ordering::SeqCst) {
        apic::nmi_all_but_self();
    }
}

pub fn report() {
    let n = percpu::count();
    if n == 0 {
        kprintln!("smp: not started");
        return;
    }
    let mut ids = alloc::string::String::new();
    for i in 0..n {
        if let Some(c) = percpu::cpu(i) {
            if !ids.is_empty() {
                ids.push(' ');
            }
            ids.push_str(&alloc::format!("{}", c.apic_id));
        }
    }
    kprintln!("smp: {} CPUs online of {} (APIC IDs {ids})", percpu::online_count(), crate::boot::info().cpus.len().max(1));
    kprintln!("smp.ipi_resends: {}", IPI_RESENDS.load(Ordering::Relaxed));
}
