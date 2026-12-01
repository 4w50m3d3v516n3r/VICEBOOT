//! GDT + TSS. Two stages:
//!
//! 1. `init_early` (boot CPU, before memory management): a static GDT/TSS with
//!    static IST stacks, so exceptions during early boot are handled.
//! 2. `init_cpu` (every CPU, once memory management works): a per-CPU GDT and
//!    TSS whose IST stacks are guarded kernel stacks (`memory::stack`).
//!
//! All GDTs have the same layout, so the segment selectors are global:
//! kernel code/data, user data/code (SYSRET order; for the ring-3 VICE
//! process, Phase 8), TSS.

use alloc::boxed::Box;

use spin::Once;
use x86_64::VirtAddr;
use x86_64::instructions::segmentation::{CS, DS, ES, SS, Segment};
use x86_64::instructions::tables::load_tss;
use x86_64::structures::gdt::{Descriptor, GlobalDescriptorTable, SegmentSelector};
use x86_64::structures::tss::TaskStateSegment;

/// IST slots (1-based in hardware, 0-based here).
pub const IST_DOUBLE_FAULT: u16 = 0;
pub const IST_NMI: u16 = 1;
pub const IST_MACHINE_CHECK: u16 = 2;
const IST_SLOTS: [u16; 3] = [IST_DOUBLE_FAULT, IST_NMI, IST_MACHINE_CHECK];

/// Pages per IST stack of the per-CPU TSS (guard page below each).
const IST_PAGES: u64 = 4;

pub struct Selectors {
    pub kernel_code: SegmentSelector,
    pub kernel_data: SegmentSelector,
    pub user_data: SegmentSelector,
    pub user_code: SegmentSelector,
    pub tss: SegmentSelector,
}

static SELECTORS: Once<Selectors> = Once::new();

fn build(tss: &'static TaskStateSegment) -> GlobalDescriptorTable {
    let mut gdt = GlobalDescriptorTable::new();
    let kernel_code = gdt.append(Descriptor::kernel_code_segment());
    let kernel_data = gdt.append(Descriptor::kernel_data_segment());
    // SYSRET expects user data directly before user code.
    let user_data = gdt.append(Descriptor::user_data_segment());
    let user_code = gdt.append(Descriptor::user_code_segment());
    let tss = gdt.append(Descriptor::tss_segment(tss));
    SELECTORS.call_once(|| Selectors { kernel_code, kernel_data, user_data, user_code, tss });
    gdt
}

fn load(gdt: &'static GlobalDescriptorTable) {
    gdt.load();
    let sel = selectors();
    // SAFETY: the selectors point into the GDT that was just loaded.
    unsafe {
        CS::set_reg(sel.kernel_code);
        SS::set_reg(sel.kernel_data);
        DS::set_reg(sel.kernel_data);
        ES::set_reg(sel.kernel_data);
        load_tss(sel.tss);
    }
}

// ---------------------------------------------------------------- stage 1

const EARLY_IST_SIZE: usize = 16 * 1024;

#[repr(align(16))]
#[allow(dead_code)] // only its address is used
struct Stack([u8; EARLY_IST_SIZE]);

static mut EARLY_IST: [Stack; 3] = [Stack([0; EARLY_IST_SIZE]), Stack([0; EARLY_IST_SIZE]), Stack([0; EARLY_IST_SIZE])];
static EARLY_TSS: Once<TaskStateSegment> = Once::new();
static EARLY_GDT: Once<GlobalDescriptorTable> = Once::new();

/// Boot CPU, before memory management.
pub fn init_early() {
    let tss = EARLY_TSS.call_once(|| {
        let mut tss = TaskStateSegment::new();
        for (i, slot) in IST_SLOTS.iter().enumerate() {
            // SAFETY: each early IST stack is used by exactly one slot; only its address is taken.
            let base = unsafe { &raw const EARLY_IST[i] } as u64;
            tss.interrupt_stack_table[*slot as usize] = VirtAddr::new(base + EARLY_IST_SIZE as u64);
        }
        tss
    });
    load(EARLY_GDT.call_once(|| build(tss)));
}

// ---------------------------------------------------------------- stage 2

/// Kernel stack for code that runs on behalf of a user process (64 KiB).
const RSP0_PAGES: u64 = 16;

/// A CPU's own GDT and TSS (leaked: CPUs live forever).
pub struct CpuTables {
    pub gdt: &'static GlobalDescriptorTable,
    pub tss: &'static TaskStateSegment,
}

/// Allocate a GDT + TSS with guarded IST stacks for one CPU (any CPU may call this).
pub fn new_cpu_tables() -> CpuTables {
    let mut tss = TaskStateSegment::new();
    for slot in IST_SLOTS {
        tss.interrupt_stack_table[slot as usize] = VirtAddr::new(crate::memory::stack::alloc(IST_PAGES));
    }
    // RSP0: the kernel stack for interrupts and system calls from ring 3 (Phase 8).
    tss.privilege_stack_table[0] = VirtAddr::new(crate::memory::stack::alloc(RSP0_PAGES));
    let tss: &'static TaskStateSegment = Box::leak(Box::new(tss));
    let gdt: &'static GlobalDescriptorTable = Box::leak(Box::new(build(tss)));
    CpuTables { gdt, tss }
}

/// Load a CPU's tables on the CPU that runs this.
pub fn load_cpu_tables(t: &CpuTables) {
    load(t.gdt);
}

pub fn selectors() -> &'static Selectors {
    SELECTORS.get().expect("gdt not initialised")
}

/// Top of the IST stack used by `slot` on the current CPU (for tests).
pub fn ist_top(slot: u16) -> u64 {
    crate::percpu::current().tables.tss.interrupt_stack_table[slot as usize].as_u64()
}
