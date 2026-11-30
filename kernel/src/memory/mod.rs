//! Memory management (Phase 2b): physical frames, our own page tables, MMIO
//! mappings, guarded kernel stacks and the kernel heap.
//!
//! Virtual layout (4-level paging, kernel half only):
//!
//! | range | what |
//! |---|---|
//! | Limine's HHDM offset .. +max phys | direct map of RAM, ACPI, framebuffer (WC); same offset as Limine, so Limine's pointers stay valid |
//! | `0xffff_c000_0000_0000` + 512 GiB | MMIO window (uncached), bump-allocated (`map_mmio`) |
//! | `0xffff_d000_0000_0000` + 1 GiB | kernel heap, grows on demand |
//! | `0xffff_e000_0000_0000` + 512 GiB | kernel stacks, each below an unmapped guard page |
//! | `0xffff_ffff_8000_0000` | kernel image (text RX, rodata R, data/bss RW; NX where not code) |

pub mod heap;
pub mod paging;
pub mod phys;
pub mod stack;

pub const PAGE: u64 = 4096;

/// Bring up memory management. Reads Limine's responses directly (the heap,
/// and with it `boot::capture`, only exists afterwards).
pub fn init() {
    let hhdm = crate::boot::limine_hhdm();
    let entries = crate::boot::limine_memmap();
    phys::init(entries, hhdm);
    paging::init(entries, hhdm);
    heap::init();
}

/// Give the bootloader-reclaimable memory (Limine's page tables, GDT, boot
/// stacks, responses) to the frame allocator.
///
/// Preconditions, checked where possible:
/// - `boot::capture` has copied everything the kernel needs,
/// - every CPU runs on our page tables and its own kernel stack (`smp::start`),
/// - nothing holds a pointer into a Limine response.
///
/// Afterwards the raw Limine accessors in `boot` panic.
pub fn reclaim_bootloader_memory() {
    assert!(!crate::boot::reclaimed(), "bootloader memory reclaimed twice");
    let _ = crate::boot::info(); // capture must have happened
    assert!(crate::smp::all_cpus_on_kernel_stacks(), "an AP may still run on a Limine stack");
    let regions: alloc::vec::Vec<(u64, u64)> = crate::boot::info()
        .memmap
        .iter()
        .filter(|e| e.kind == limine::memmap::MEMMAP_BOOTLOADER_RECLAIMABLE)
        .map(|e| (e.base, e.length))
        .collect();
    crate::boot::mark_reclaimed();
    phys::reclaim(&regions);
}

/// HHDM offset (physical address + offset = virtual address).
pub fn hhdm() -> u64 {
    paging::hhdm()
}

/// Run interrupt-sensitive code with interrupts off (locks shared with handlers).
#[inline]
pub(crate) fn critical<R>(f: impl FnOnce() -> R) -> R {
    x86_64::instructions::interrupts::without_interrupts(f)
}
