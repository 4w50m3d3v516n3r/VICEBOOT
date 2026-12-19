//! A small heap for the `alloc` crate (`Box`, `Vec`, `String`), opt-in.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::Cell;

use crate::Block;

/// Every allocation is a multiple of this: a hole must hold its own
/// bookkeeping (length and next hole, 2 bytes each).
const UNIT: u16 = 4;

/// Memory for Rust's `Vec`, `Box` and `String`.
///
/// Name it as the program's allocator and give it memory at the start:
///
/// ```ignore
/// #![no_std]
/// #![no_main]
/// extern crate alloc;
///
/// use alloc::vec::Vec;
/// use c64::prelude::*;
///
/// #[global_allocator]
/// static HEAP: mem::Heap = mem::Heap::new();
///
/// c64::main!(start);
///
/// fn start() {
///     HEAP.init(mem::claim(4096)); // before the first Vec
///     let mut squares = Vec::new();
///     for n in 1..=10u16 {
///         squares.push(n * n);
///     }
///     println!("{:?}", squares);
/// }
/// ```
///
/// Do you need it? On a C64, arrays of a fixed size or an [`Arena`](crate::Arena) are
/// usually better: a heap of a few KB easily ends up with many small holes and no
/// big one, and it is slower. If there is no room, the program stops with Rust's
/// message "memory allocation of ... bytes failed".
///
/// For experts: first fit, a list of holes sorted by address; neighbouring holes are
/// merged when memory is freed. No header per allocation; sizes are rounded up to 4
/// bytes. Not for interrupt handlers.
pub struct Heap {
    /// The first hole's address; 0 = none.
    first: Cell<u16>,
    size: Cell<u16>,
}

// SAFETY: one CPU, and not used in interrupt handlers (documented).
unsafe impl Sync for Heap {}

/// The hole at `a`: (length, next hole or 0).
///
/// # Safety
/// `a` must be a hole of the heap's list.
unsafe fn hole(a: u16) -> (u16, u16) {
    let p = a as *const u16;
    // SAFETY: the caller's promise.
    unsafe { (p.read(), p.add(1).read()) }
}

/// # Safety
/// `a..a + len` must be free RAM of the heap, `len` a multiple of UNIT, not 0.
unsafe fn set_hole(a: u16, len: u16, next: u16) {
    let p = a as *mut u16;
    // SAFETY: the caller's promise.
    unsafe {
        p.write(len);
        p.add(1).write(next);
    }
}

/// `n` rounded up to a multiple of UNIT (at least one); None past 64 KB.
fn units(n: usize) -> Option<u16> {
    u16::try_from(n.max(1)).ok()?.checked_add(UNIT - 1).map(|n| n & !(UNIT - 1))
}

impl Heap {
    /// A heap without memory: every allocation fails until [`init`](Heap::init). A
    /// `const fn`, for the `static` that `#[global_allocator]` needs; the heap itself is 4
    /// bytes.
    ///
    /// ```ignore
    /// static HEAP: mem::Heap = mem::Heap::new(); // with #[global_allocator] above it
    /// ```
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Heap {
        Heap { first: Cell::new(0), size: Cell::new(0) }
    }

    /// Gives the heap its memory: once, before the first `Vec` or `Box`. The block becomes
    /// one big hole; a few bytes at its ends can be left out, because the heap works in
    /// steps of 4 bytes from an address that is a multiple of 4.
    ///
    /// Panics if it has some already, or if the block is too small: it needs 4 bytes below
    /// `$FFFC` that begin at a multiple of 4 (8 bytes below `$FFF8` are always enough).
    ///
    /// ```ignore
    /// static HEAP: mem::Heap = mem::Heap::new();
    /// HEAP.init(mem::claim(4096));
    /// ```
    pub fn init(&self, block: Block) {
        assert!(self.size.get() == 0, "Heap::init: call it only once");
        let r = block.region();
        // In u32: a block from $FFFD on would pass $FFFF while rounding up.
        let start = (r.start as u32 + (UNIT as u32 - 1)) & !(UNIT as u32 - 1);
        let len = (r.end().min(0xFFFC).saturating_sub(start) as u16) & !(UNIT - 1);
        assert!(len > 0, "Heap::init: the block is too small: it needs 4 bytes from a multiple of 4, below $FFFC");
        let start = start as u16; // below $FFFC, as len > 0
        // SAFETY: exclusive RAM of the block.
        unsafe { set_hole(start, len, 0) };
        self.first.set(start);
        self.size.set(len);
    }

    /// Calls `f` with every hole's length.
    fn holes(&self, mut f: impl FnMut(u16)) {
        let mut a = self.first.get();
        while a != 0 {
            // SAFETY: the list holds only holes.
            let (len, next) = unsafe { hole(a) };
            f(len);
            a = next;
        }
    }

    /// Free bytes, in all holes together. A piece that big may still not fit:
    /// [`largest`](Heap::largest) tells the biggest one. It walks through the list of holes.
    ///
    /// ```ignore
    /// static HEAP: mem::Heap = mem::Heap::new();
    /// println!("{} bytes free", HEAP.free());
    /// ```
    pub fn free(&self) -> u16 {
        let mut n = 0;
        self.holes(|l| n += l);
        n
    }

    /// Allocated bytes: the size of everything in use, each rounded up to a multiple of 4.
    /// Back to 0 once every `Vec` and `Box` is gone. With [`free`](Heap::free) it adds up to
    /// the size the heap got in [`init`](Heap::init).
    ///
    /// ```ignore
    /// static HEAP: mem::Heap = mem::Heap::new();
    /// assert_eq!(HEAP.allocated(), 0);
    /// ```
    pub fn allocated(&self) -> u16 {
        self.size.get() - self.free()
    }

    /// The biggest piece you could get now, in bytes (with an alignment of more than 4, a
    /// little less). If it is much smaller than [`free`](Heap::free), the heap has become
    /// many small holes.
    ///
    /// ```ignore
    /// static HEAP: mem::Heap = mem::Heap::new();
    /// println!("{} bytes in one piece", HEAP.largest());
    /// ```
    pub fn largest(&self) -> u16 {
        let mut n = 0;
        self.holes(|l| n = n.max(l));
        n
    }

    /// Makes the hole `prev` (0 = the list's start) point to `to`.
    ///
    /// # Safety
    /// `prev` must be 0 or a hole of the list, `to` 0 or a hole.
    unsafe fn link(&self, prev: u16, to: u16) {
        if prev == 0 {
            self.first.set(to);
        } else {
            // SAFETY: the caller's promise.
            unsafe { set_hole(prev, hole(prev).0, to) };
        }
    }
}

// SAFETY: alloc hands out disjoint parts of the heap's block, at least
// `layout.size()` long and aligned, until dealloc gives them back.
unsafe impl GlobalAlloc for Heap {
    // Never inlined: every Vec or Box operation calls them, and inlined
    // copies make a program several KB bigger.
    #[inline(never)]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let none = core::ptr::null_mut();
        let (Some(need), Ok(align)) = (units(layout.size()), u16::try_from(layout.align().max(UNIT as usize))) else { return none };
        let (mut prev, mut a) = (0, self.first.get());
        while a != 0 {
            // SAFETY: a is a hole; everything written below is inside it.
            unsafe {
                let (len, next) = hole(a);
                // Bytes to skip for the alignment: a multiple of UNIT, so
                // they stay a valid hole.
                let skip = a.wrapping_neg() & (align - 1);
                if len >= need && len - need >= skip {
                    let at = a + skip;
                    let rest = len - skip - need;
                    let mut to = next;
                    if rest > 0 {
                        set_hole(at + need, rest, next);
                        to = at + need;
                    }
                    if skip > 0 {
                        set_hole(a, skip, to);
                    } else {
                        self.link(prev, to);
                    }
                    return at as *mut u8;
                }
                prev = a;
                a = next;
            }
        }
        none
    }

    #[inline(never)]
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // The size alloc used, so it fits.
        let Some(mut len) = units(layout.size()) else { return };
        let at = p as usize as u16;
        let (mut prev, mut next) = (0, self.first.get());
        // SAFETY: the list holds only holes; at..at + len was allocated.
        unsafe {
            while next != 0 && next < at {
                prev = next;
                next = hole(next).1;
            }
            // Merge with the hole right after, then with the one right before.
            if next != 0 && at + len == next {
                let (l, n) = hole(next);
                len += l;
                next = n;
            }
            if prev != 0 && prev + hole(prev).0 == at {
                set_hole(prev, hole(prev).0 + len, next);
            } else {
                set_hole(at, len, next);
                self.link(prev, at);
            }
        }
    }
}
