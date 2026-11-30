//! Kernel heap: `linked_list_allocator::Heap` in the heap window, behind our own
//! interrupt-safe lock, growing on demand (mapping more pages) up to `HEAP_MAX`.

use core::alloc::{GlobalAlloc, Layout};
use core::ptr::{NonNull, null_mut};

use linked_list_allocator::Heap;
use spin::Mutex;

use super::paging::{FLAGS_RAM, HEAP_BASE, HEAP_MAX, map_new};
use super::{PAGE, critical};

const INITIAL: u64 = 4 << 20;
/// Minimum growth step (fewer, larger mappings).
const GROW_MIN: u64 = 4 << 20;

pub struct KernelHeap {
    heap: Mutex<Heap>,
}

#[global_allocator]
static ALLOCATOR: KernelHeap = KernelHeap { heap: Mutex::new(Heap::empty()) };

pub fn init() {
    map_new(HEAP_BASE, INITIAL / PAGE, FLAGS_RAM);
    // SAFETY: [HEAP_BASE, +INITIAL) was just mapped and is used by nothing else.
    critical(|| unsafe { ALLOCATOR.heap.lock().init(HEAP_BASE as *mut u8, INITIAL as usize) });
}

/// (bytes mapped for the heap, bytes in use).
pub fn stats() -> (usize, usize) {
    critical(|| {
        let h = ALLOCATOR.heap.lock();
        (h.size(), h.used())
    })
}

fn grow(h: &mut Heap, layout: Layout) -> bool {
    let need = (layout.size() + layout.align()) as u64;
    let by = need.max(GROW_MIN).div_ceil(PAGE) * PAGE;
    let top = h.top() as u64;
    if top + by > HEAP_BASE + HEAP_MAX {
        return false;
    }
    map_new(top, by / PAGE, FLAGS_RAM);
    // SAFETY: [top, top+by) directly follows the heap and was just mapped.
    unsafe { h.extend(by as usize) };
    true
}

// SAFETY: allocations come from the locked linked-list heap; growing maps fresh pages first.
unsafe impl GlobalAlloc for KernelHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        critical(|| {
            let mut h = self.heap.lock();
            loop {
                if let Ok(p) = h.allocate_first_fit(layout) {
                    return p.as_ptr();
                }
                if !grow(&mut h, layout) {
                    return null_mut();
                }
            }
        })
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: GlobalAlloc contract: `ptr` came from `alloc` with this layout.
        critical(|| unsafe { self.heap.lock().deallocate(NonNull::new_unchecked(ptr), layout) })
    }
}
