//! Free RAM as exclusive blocks, and a bump allocator in them.

use core::cell::Cell;
use core::mem::{align_of, size_of};

use crate::{Area, RAM_UNDER_KERNAL, Region, current, program_end};

/// Bytes [`claim`] keeps free below $D000 for the soft stack (local
/// variables and arguments that don't fit the registers). Formatting
/// (`write!`) and panics need a few hundred bytes of it.
pub const STACK_RESERVE: u16 = 1024;

/// The first address of low RAM not claimed yet; 0 = nothing claimed.
static mut LOW_AT: u16 = 0;
static mut KERNAL_RAM_TAKEN: bool = false;

/// A block of RAM that belongs to whoever holds it: not `Copy`, so it can be
/// turned into an [`Arena`], a [`Heap`](crate::Heap) or a slice only once.
#[derive(PartialEq, Eq, Debug)]
pub struct Block(Region);

impl Block {
    /// A block at an address of your choice.
    ///
    /// # Safety
    /// The region must be RAM the CPU sees in the program's configuration as
    /// long as the block is used, inside the 64 KB, not at address 0, and used
    /// by nothing else (program, stacks, screen, other blocks).
    ///
    /// ```ignore
    /// let tape_buffer = unsafe { Block::from_region(Region { start: 0x033C, len: 192 }) };
    /// ```
    pub const unsafe fn from_region(r: Region) -> Block {
        Block(r)
    }

    /// Where the block is.
    ///
    /// ```ignore
    /// let start = block.region().start;
    /// ```
    pub const fn region(&self) -> Region {
        self.0
    }

    /// The block as bytes, filled with `fill`.
    ///
    /// ```ignore
    /// let table: &'static mut [u8] = c64_mem::claim(256).unwrap().into_slice(0);
    /// ```
    pub fn into_slice(self, fill: u8) -> &'static mut [u8] {
        let p = self.0.start as *mut u8;
        // SAFETY: the block is exclusive RAM; filled before the slice exists.
        unsafe {
            p.write_bytes(fill, self.0.len as usize);
            core::slice::from_raw_parts_mut(p, self.0.len as usize)
        }
    }
}

/// Bytes [`claim`] can still hand out: from the end of the program (and
/// earlier claims) to $D000, less [`STACK_RESERVE`].
///
/// ```ignore
/// let everything = c64_mem::claim(c64_mem::free_low()).unwrap();
/// ```
pub fn free_low() -> u16 {
    // SAFETY: single-threaded (claims are for the main program, not handlers).
    let at = unsafe { LOW_AT }.max(program_end());
    (0xD000 - STACK_RESERVE).saturating_sub(at)
}

/// What [`paint_stack`] fills the free RAM with.
const PAINT: u8 = 0xA5;

unsafe extern "C" {
    /// The compiler's soft stack pointer, in the zero page.
    static __rc0: u16;
}

/// Fills the RAM between the program (and its claims) and the soft stack
/// with a pattern, so that [`stack_used`] can tell later how far down the
/// stack came. Nothing on the C64 stops a stack from growing into the
/// program's data. Call it after the program's claims; with BASIC ROM
/// switched in it must not be used.
///
/// ```ignore
/// c64_mem::paint_stack();
/// play();
/// c64_test::log!("{} bytes of stack\n", c64_mem::stack_used());
/// ```
#[inline(never)]
pub fn paint_stack() {
    // SAFETY: single-threaded; nothing uses the RAM up to the stack pointer.
    // 64 bytes of distance for this function's own calls.
    unsafe {
        let at = LOW_AT.max(program_end());
        let top = core::ptr::read_volatile(core::ptr::addr_of!(__rc0)) - 64;
        if top > at {
            (at as *mut u8).write_bytes(PAINT, (top - at) as usize);
        }
    }
}

/// The most bytes of soft stack in use at any time since [`paint_stack`],
/// counted down from $D000. Without painting first, or if the stack has
/// already reached the program, the result is all the RAM there is. The 64
/// bytes below the stack pointer that [`paint_stack`] can't paint count as
/// used.
///
/// ```ignore
/// assert!(c64_mem::stack_used() < c64_mem::STACK_RESERVE);
/// ```
pub fn stack_used() -> u16 {
    // SAFETY: single-threaded; reads RAM below $D000.
    unsafe {
        let mut at = LOW_AT.max(program_end());
        while at < 0xD000 && core::ptr::read_volatile(at as *const u8) == PAINT {
            at += 1;
        }
        0xD000 - at
    }
}

/// Claims `len` bytes of the RAM after the program, or None if there isn't
/// enough. With BASIC ROM switched in ($A000–$BFFF hidden) it always
/// returns None. Claimed RAM is never given back. Not for interrupt handlers.
///
/// ```ignore
/// let level = c64_mem::claim(2048).unwrap().into_slice(0);
/// ```
pub fn claim(len: u16) -> Option<Block> {
    if len == 0 || len > free_low() || current().a000() != Area::Ram {
        return None;
    }
    // SAFETY: single-threaded.
    unsafe {
        let start = LOW_AT.max(program_end());
        LOW_AT = start + len;
        Some(Block(Region { start, len }))
    }
}

/// Claims the 8186 bytes of RAM under the KERNAL ($E000–$FFF9): once, and
/// only while the KERNAL is out (see [`prepare!`](crate::prepare)); None
/// otherwise. While something switches the KERNAL in again, reads see the ROM.
///
/// ```ignore
/// c64_mem::prepare!(c64_mem::Config::Io);
/// // in main:
/// let arena = Arena::new(c64_mem::claim_under_kernal().unwrap());
/// ```
pub fn claim_under_kernal() -> Option<Block> {
    // SAFETY: single-threaded.
    unsafe {
        if KERNAL_RAM_TAKEN || current().e000() != Area::Ram {
            return None;
        }
        KERNAL_RAM_TAKEN = true;
    }
    Some(Block(RAM_UNDER_KERNAL))
}

/// A bump allocator: allocating moves a pointer up, and everything is freed
/// at once with [`reset`](Arena::reset). No bookkeeping per allocation.
/// Values in it are not dropped.
///
/// ```ignore
/// let mut arena = Arena::new(c64_mem::claim(4096).unwrap());
/// let enemies: &mut [Enemy] = arena.alloc_slice(16, Enemy::NONE).unwrap();
/// // next level (the borrow checker makes sure `enemies` is gone):
/// arena.reset();
/// ```
pub struct Arena {
    start: u16,
    end: u16,
    at: Cell<u16>,
}

impl Arena {
    /// An empty arena in `block`.
    ///
    /// ```ignore
    /// let arena = Arena::new(c64_mem::claim(1024).unwrap());
    /// ```
    pub const fn new(block: Block) -> Arena {
        let r = block.0;
        assert!(r.end() <= 0xFFFF);
        Arena { start: r.start, end: r.end() as u16, at: Cell::new(r.start) }
    }

    /// Moves the pointer up by `len` bytes at a multiple of `align`.
    fn take(&self, len: usize, align: u16) -> Option<u16> {
        let at = self.at.get().checked_add(align - 1)? & !(align - 1);
        let end = at.checked_add(u16::try_from(len).ok()?)?;
        if end > self.end {
            return None;
        }
        self.at.set(end);
        Some(at)
    }

    /// Puts `v` into the arena; None if it is full.
    ///
    /// ```ignore
    /// let score: &mut u16 = arena.alloc(0u16).unwrap();
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn alloc<T>(&self, v: T) -> Option<&mut T> {
        let p = self.take(size_of::<T>(), align_of::<T>() as u16)? as *mut T;
        // SAFETY: fresh, aligned, exclusive RAM of the arena's block, borrowed
        // from the arena: reset needs `&mut self`.
        unsafe {
            p.write(v);
            Some(&mut *p)
        }
    }

    /// A slice of `n` copies of `v`; None if the arena is full.
    ///
    /// ```ignore
    /// let row: &mut [u8] = arena.alloc_slice(40, b' ').unwrap();
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn alloc_slice<T: Copy>(&self, n: usize, v: T) -> Option<&mut [T]> {
        let p = self.take(size_of::<T>().checked_mul(n)?, align_of::<T>() as u16)? as *mut T;
        // SAFETY: as alloc; every element is written before the slice exists.
        unsafe {
            for i in 0..n {
                p.add(i).write(v);
            }
            Some(core::slice::from_raw_parts_mut(p, n))
        }
    }

    /// `len` zeroed bytes at a multiple of `align` (a power of two): what the
    /// VIC needs for sprites (64), screens ($400), character sets ($800) and
    /// bitmaps ($2000). The bytes skipped for alignment are lost until reset.
    ///
    /// ```ignore
    /// let charset = arena.alloc_aligned(2048, 2048).unwrap();
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn alloc_aligned(&self, len: u16, align: u16) -> Option<&mut [u8]> {
        assert!(align.is_power_of_two(), "alignment must be a power of two");
        let p = self.take(len as usize, align)? as *mut u8;
        // SAFETY: as alloc_slice.
        unsafe {
            p.write_bytes(0, len as usize);
            Some(core::slice::from_raw_parts_mut(p, len as usize))
        }
    }

    /// Bytes used so far, with those skipped for alignment.
    ///
    /// ```ignore
    /// assert_eq!(arena.used(), 0);
    /// ```
    pub fn used(&self) -> u16 {
        self.at.get() - self.start
    }

    /// Bytes left.
    ///
    /// ```ignore
    /// let left = arena.remaining();
    /// ```
    pub fn remaining(&self) -> u16 {
        self.end - self.at.get()
    }

    /// Frees everything. Needs `&mut`: nothing allocated can still be in use.
    ///
    /// ```ignore
    /// arena.reset();
    /// ```
    pub fn reset(&mut self) {
        self.at.set(self.start);
    }
}
