//! Kernel stacks with guard pages: each stack sits right above an unmapped page,
//! so an overflow page-faults. That fault can't push its frame onto the dead stack,
//! so the CPU raises a double fault, which runs on its own IST stack (gdt.rs)
//! and shows the panic screen instead of silently corrupting memory.

use core::sync::atomic::{AtomicU64, Ordering};

use super::PAGE;
use super::paging::{FLAGS_RAM, STACK_AREA, STACK_BASE, map_new};

/// Default kernel stack: 64 KiB.
pub const DEFAULT_PAGES: u64 = 16;

static NEXT: AtomicU64 = AtomicU64::new(STACK_BASE);
/// (bottom, top) of every stack handed out.
static STACKS: spin::Mutex<alloc::vec::Vec<(u64, u64)>> = spin::Mutex::new(alloc::vec::Vec::new());

/// Allocate a stack of `pages` pages below a guard page. Returns its top (16-byte aligned).
pub fn alloc(pages: u64) -> u64 {
    let slot = (pages + 1) * PAGE; // +1: the guard page, left unmapped
    let base = NEXT.fetch_add(slot, Ordering::SeqCst);
    assert!(base + slot <= STACK_BASE + STACK_AREA, "kernel stack area exhausted");
    map_new(base + PAGE, pages, FLAGS_RAM);
    let (bottom, top) = (base + PAGE, base + slot);
    super::critical(|| STACKS.lock().push((bottom, top)));
    top
}

/// (bottom, top) of the kernel stack containing `addr`, if any.
pub fn containing(addr: u64) -> Option<(u64, u64)> {
    super::critical(|| STACKS.lock().iter().copied().find(|&(b, t)| addr >= b && addr < t))
}

/// Lowest mapped address of the stack whose top is `top`, and its guard page.
pub fn bounds(top: u64, pages: u64) -> (u64, u64) {
    let bottom = top - pages * PAGE;
    (bottom, bottom - PAGE)
}

/// Switch to a fresh guarded stack and continue in `f`. Never returns.
pub fn run_on_new_stack(f: extern "C" fn() -> !) -> ! {
    let top = alloc(DEFAULT_PAGES);
    // SAFETY: `top` is the 16-byte-aligned top of a mapped stack; `f` never returns,
    // so nothing on the old stack is needed again.
    unsafe {
        core::arch::asm!(
            "mov rsp, {top}",
            "xor ebp, ebp",
            "call {f}",
            "ud2",
            top = in(reg) top,
            f = in(reg) f,
            options(noreturn)
        )
    }
}
