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

/// Bring up memory management. Requires the Limine HHDM + memory map responses.
pub fn init() {
    let hhdm = crate::boot::HHDM.response().expect("no HHDM response from Limine").offset;
    let entries = crate::boot::MEMMAP.response().expect("no memory map from Limine").entries();
    phys::init(entries, hhdm);
    paging::init(entries, hhdm);
    heap::init();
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
