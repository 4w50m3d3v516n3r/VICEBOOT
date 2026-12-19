//! Free RAM as exclusive blocks, and a bump allocator in them.

use core::cell::Cell;
use core::mem::{align_of, size_of};

use c64_sys::vic::{self, Control1};

use crate::{Area, Region, VideoLayout, current, high, program_end};

/// Bytes that [`claim`] leaves for the stack, where the program keeps its local
/// variables, unless the program says otherwise ([`stack_reserve`]): 1,024. Printing
/// numbers needs a few hundred bytes of it.
///
/// It is a promise of [`claim`], not a wall: nothing stops a stack that grows deeper.
/// `cargo c64 build` adds up how deep it can get and warns; [`paint_stack`] and
/// [`stack_used`] measure it while the program runs.
///
/// ```ignore
/// // Nearly all memory there is: the stack keeps 2 KB, the 1 KB claim() leaves anyway and 1 KB more.
/// let bytes = mem::claim(mem::free_low() - mem::STACK_RESERVE).into_slice(0);
/// ```
pub const STACK_RESERVE: u16 = 1024;

/// What this program keeps for its stack: [`STACK_RESERVE`], or what it says with
/// `c64::main!(start, stack_reserve = ..)`. The program must end that far below the
/// stack's top ([`stack_top`](crate::stack_top)), and [`claim`] leaves it free.
///
/// A program that needs little stack says `stack_reserve = 768` or less and gets that
/// much more to claim; `cargo c64 build` shows how deep the stack can get.
///
/// ```ignore
/// println!("{} bytes for the stack", mem::stack_reserve());
/// ```
pub fn stack_reserve() -> u16 {
    // SAFETY: single-threaded; written only by `c64::main!` before the program begins.
    unsafe { RESERVE }
}

/// For `c64::main!(start, stack_reserve = ..)`, before the program begins.
#[doc(hidden)]
pub fn set_stack_reserve(bytes: u16) {
    // SAFETY: as above.
    unsafe { RESERVE = bytes };
}

static mut RESERVE: u16 = STACK_RESERVE;

/// The first address of low RAM not claimed yet; 0 = nothing claimed.
static mut LOW_AT: u16 = 0;
static mut KERNAL_RAM_TAKEN: bool = false;
/// What [`keep`] has below the chips: from the first address to the one behind the last. Both 0 = nothing.
static mut KEPT: (u16, u16) = (0, 0);
/// Whether [`keep`] has the RAM under the KERNAL.
static mut HIGH_KEPT: bool = false;
/// A canvas's two pictures, see [`set_pictures`].
static mut PICTURES: [Option<VideoLayout>; 2] = [None; 2];

/// Whether two areas have a byte in common. The second one reaches up to `to`, without it.
fn meets(start: u16, len: u16, from: u32, to: u32) -> bool {
    (start as u32) < to && from < start as u32 + len as u32
}

/// For `c64-sound`: things that must lie at a certain address, for as long as the program runs. From now on
/// [`claim`] gives nothing from there on, and `c64-gfx` draws nothing there. `false`: something else is there.
#[doc(hidden)]
pub fn keep(start: u16, len: u16) -> bool {
    let end = start as u32 + len as u32;
    let dots = if vic::CONTROL1.read().contains(Control1::BITMAP) { 8000 } else { 2048 };
    let seen = |p: VideoLayout, dots: u32| meets(start, len, p.screen() as u32, p.screen() as u32 + 1024) || meets(start, len, p.chars() as u32, p.chars() as u32 + dots);
    // SAFETY: single-threaded.
    unsafe {
        let pictures = PICTURES;
        if seen(VideoLayout::current(), dots) || pictures.into_iter().flatten().any(|p| seen(p, 8000)) {
            return false;
        }
        if start >= 0xE000 {
            if current().e000() != Area::Ram || start < high::rest().start || end > 0xFFFA || KERNAL_RAM_TAKEN && !HIGH_KEPT {
                return false;
            }
            (KERNAL_RAM_TAKEN, HIGH_KEPT) = (true, true);
        } else {
            if start < LOW_AT.max(program_end()) || end > (crate::stack_top() - stack_reserve()) as u32 {
                return false;
            }
            let (from, to) = KEPT;
            KEPT = (if to == 0 { start } else { from.min(start) }, to.max(end as u16));
        }
    }
    true
}

/// For `c64-ui`: whether [`claim_under_kernal`] has given the RAM under the KERNAL away (to the program, not to
/// [`keep`]).
#[doc(hidden)]
pub fn is_kernal_ram_claimed() -> bool {
    // SAFETY: single-threaded.
    unsafe { KERNAL_RAM_TAKEN && !HIGH_KEPT }
}

/// Whether [`keep`] has something in this area.
#[doc(hidden)]
pub fn is_kept(start: u16, len: u16) -> bool {
    // SAFETY: single-threaded.
    let ((from, to), high) = unsafe { (KEPT, HIGH_KEPT) };
    meets(start, len, from as u32, to as u32) || high && meets(start, len, 0xE000, 0x1_0000)
}

/// For `c64-gfx`: pictures that [`keep`] mustn't touch though the VIC doesn't show them now.
#[doc(hidden)]
pub fn set_pictures(pictures: [Option<VideoLayout>; 2]) {
    // SAFETY: single-threaded.
    unsafe { PICTURES = pictures }
}

/// Where the memory begins that only the stack uses.
fn stack_end() -> u16 {
    // SAFETY: single-threaded.
    unsafe { LOW_AT.max(program_end()).max(KEPT.1) }
}

/// A piece of memory that belongs to you alone, from [`claim`] or
/// [`claim_under_kernal`]. Turn it into bytes ([`into_slice`](Block::into_slice)), an
/// [`Arena`] or a [`Heap`](crate::Heap).
///
/// A block can't be copied or cloned: whoever has it owns the memory, and turning it into
/// one of those uses it up. Nothing gives a block back; it stays yours until the program
/// ends.
///
/// ```ignore
/// let level = mem::claim(1000).into_slice(0); // bytes
/// let things = mem::Arena::new(mem::claim(500)); // room for things of all kinds
/// let score = things.alloc(0u16);
/// *score += level.len() as u16;
/// ```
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
    /// // The tape buffer: 192 bytes nobody uses while there is no tape.
    /// let block = unsafe { mem::Block::from_region(mem::Region { start: 0x033C, len: 192 }) };
    /// ```
    pub const unsafe fn from_region(r: Region) -> Block {
        Block(r)
    }

    /// Where the block is.
    ///
    /// ```ignore
    /// let block = mem::claim(256);
    /// println!("at ${:04X}", block.region().start);
    /// ```
    pub const fn region(&self) -> Region {
        self.0
    }

    /// The block as bytes, all set to `fill` first (9 to 11 cycles per byte). The slice
    /// lives as long as the program, `'static`.
    ///
    /// ```ignore
    /// let table: &'static mut [u8] = mem::claim(256).into_slice(0);
    /// table[17] = 42;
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

/// How many bytes [`claim`] can still give you (what is left for the stack,
/// [`stack_reserve`], is subtracted already).
///
/// It counts from the end of the program, or of the last claim, up to the stack's top
/// ([`stack_top`](crate::stack_top)) minus the reserve. The 8 KB under the KERNAL aren't
/// in it: those come from [`claim_under_kernal`]. While BASIC is switched in, [`claim`]
/// gives nothing, whatever this says.
///
/// ```ignore
/// println!("{} bytes free", mem::free_low());
/// ```
pub fn free_low() -> u16 {
    // SAFETY: single-threaded (claims are for the main program, not handlers).
    let at = unsafe { LOW_AT }.max(program_end());
    // SAFETY: as above.
    let (kept, _) = unsafe { KEPT };
    (if kept == 0 { crate::stack_top() - stack_reserve() } else { kept }).saturating_sub(at)
}

/// What [`paint_stack`] fills the free RAM with.
const PAINT: u8 = 0xA5;

unsafe extern "C" {
    /// The compiler's soft stack pointer, in the zero page.
    static __rc0: u16;
}

/// The lowest address the stack uses now.
pub(crate) fn stack_pointer() -> u16 {
    // SAFETY: always valid to read.
    unsafe { core::ptr::read_volatile(core::ptr::addr_of!(__rc0)) }
}

#[cold]
#[inline(never)]
fn full() -> ! {
    panic!("Arena: no room left in it. Claim a bigger block for it, or use reset() to free everything")
}

/// Begins to measure how much stack the program needs; [`stack_used`] gives the
/// result.
///
/// The stack grows down from $D000 ([`stack_top`](crate::stack_top)) towards your program and what you claimed, and
/// nothing on the C64 stops it there: if a program behaves strangely, check this.
/// Call it after your claims, and not while BASIC is switched in.
///
/// ```ignore
/// mem::paint_stack();
/// println!("The answer is {}", 42);
/// println!("{} bytes of stack", mem::stack_used());
/// ```
///
/// (It fills the free memory with a pattern, and [`stack_used`] looks how much of it
/// is left. It writes every free byte up to the stack, 9 to 11 cycles each: with 30,000
/// bytes free that is about a third of a second.)
#[inline(never)]
pub fn paint_stack() {
    // SAFETY: single-threaded; nothing uses the RAM up to the stack pointer.
    // 64 bytes of distance for this function's own calls.
    unsafe {
        let at = stack_end();
        let top = stack_pointer() - 64;
        if top > at {
            (at as *mut u8).write_bytes(PAINT, (top - at) as usize);
        }
    }
}

/// The most stack the program has used at any moment since [`paint_stack`], in
/// bytes. If this is close to [`STACK_RESERVE`], claim less memory or move big local
/// arrays into claimed memory.
///
/// Without [`paint_stack`] first the result means nothing. It can be 64 bytes too
/// high: that much can't be measured.
///
/// It looks for the first byte that has lost the pattern, from the end of the program
/// and of the claimed memory upwards; from there to [`stack_top`](crate::stack_top) the
/// stack has been.
///
/// ```ignore
/// assert!(mem::stack_used() < mem::STACK_RESERVE);
/// ```
pub fn stack_used() -> u16 {
    let top = crate::stack_top();
    // SAFETY: single-threaded; reads RAM below the stack's top.
    unsafe {
        let mut at = stack_end();
        while at < top && core::ptr::read_volatile(at as *const u8) == PAINT {
            at += 1;
        }
        top - at
    }
}

/// Gives you `len` bytes of the free memory. They are yours until the program ends.
///
/// The first block begins right after the program ([`program_end`](crate::program_end)),
/// each further one after the one before. Nothing is written yet:
/// [`into_slice`](Block::into_slice) fills it, an [`Arena`] or a [`Heap`](crate::Heap)
/// takes it as it is.
///
/// Panics if there isn't enough, if `len` is 0, or while BASIC is switched in:
/// [`free_low`] tells how much there is, [`try_claim`] lets you decide what to do. Not
/// for interrupt handlers.
///
/// ```ignore
/// let level = mem::claim(2048).into_slice(0);
/// ```
pub fn claim(len: u16) -> Block {
    let Some(b) = try_claim(len) else {
        panic!(
            "mem::claim: not enough free memory (mem::free_low() tells how much there is). Ask for less, make the program smaller, or use the 8 KB under the KERNAL: mem::prepare!(mem::Config::Io)"
        )
    };
    b
}

/// Like [`claim`], but returns `None` if there isn't enough memory (or if `len` is 0,
/// or BASIC is switched in and hides a part of it). Then nothing is claimed.
///
/// ```ignore
/// if let Some(block) = mem::try_claim(8000) {
///     let picture = block.into_slice(0);
///     println!("{} bytes for a picture", picture.len());
/// } else {
///     println!("No room for a picture.");
/// }
/// ```
pub fn try_claim(len: u16) -> Option<Block> {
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

/// Whether [`claim`] has given away something in this area, or [`keep`] has something there.
#[doc(hidden)]
pub fn is_claimed(start: u16, len: u16) -> bool {
    // SAFETY: single-threaded.
    let end = unsafe { LOW_AT };
    start < end && start.saturating_add(len - 1) >= program_end() || is_kept(start, len)
}

/// Gives you the 8,186 bytes under the KERNAL, `$E000`–`$FFF9`, or what
/// [`under_kernal!`](macro@crate::under_kernal) left of them. Only in programs that
/// switched the KERNAL off, and only once.
///
/// Panics if the KERNAL is still there, if this memory was claimed before, or if
/// `under_kernal!` left nothing; [`try_claim_under_kernal`] returns `None` instead. The
/// last 6 bytes, `$FFFA`–`$FFFF`, aren't in it: the processor finds its interrupt vectors
/// there.
///
/// ```ignore
/// mem::prepare!(mem::Config::Io); // outside of any function
///
/// fn start() {
///     let arena = mem::Arena::new(mem::claim_under_kernal());
/// }
/// ```
pub fn claim_under_kernal() -> Block {
    let Some(b) = try_claim_under_kernal() else {
        panic!(
            "mem::claim_under_kernal: already claimed or full, or the KERNAL is still there. Write mem::prepare!(mem::Config::Io) outside of any function, and claim it only once"
        )
    };
    b
}

/// Like [`claim_under_kernal`], but returns `None` if the KERNAL is there, the
/// memory is claimed already, or [`under_kernal!`](macro@crate::under_kernal) left
/// nothing of it.
///
/// ```ignore
/// let more = mem::try_claim_under_kernal();
/// println!("{}", if more.is_some() { "8 KB more" } else { "The KERNAL is there" });
/// ```
pub fn try_claim_under_kernal() -> Option<Block> {
    // SAFETY: single-threaded.
    unsafe {
        if KERNAL_RAM_TAKEN || high::rest().len == 0 || current().e000() != Area::Ram {
            return None;
        }
        KERNAL_RAM_TAKEN = true;
    }
    Some(Block(high::rest()))
}

/// Memory for many things that are all thrown away together, for example everything
/// that belongs to one level of a game.
///
/// ```ignore
/// #[derive(Clone, Copy)]
/// struct Enemy { x: u16, y: u8 }
///
/// let mut arena = mem::Arena::new(mem::claim(1000));
/// for level in 1..=3 {
///     let enemies = arena.alloc_slice(level * 4, Enemy { x: 0, y: 100 });
///     enemies[0].x = 160;
///     // ... play the level ...
///     arena.reset(); // everything is free again
/// }
/// ```
///
/// Rust makes sure that nothing from before the [`reset`](Arena::reset) is used
/// afterwards. It is the fastest way there is: getting memory only moves a pointer up
/// (a "bump allocator"), nothing is remembered about each piece. Values in it are not
/// dropped.
///
/// The arena itself is 6 bytes (where it begins, ends, and how far it is used); its
/// memory is the [`Block`] you give it. For `Vec`, `Box` and `String`, which give single
/// pieces back, take a [`Heap`](crate::Heap).
pub struct Arena {
    start: u16,
    end: u16,
    at: Cell<u16>,
}

impl Arena {
    /// An empty arena in `block`: all of the block is free.
    ///
    /// Panics if the block reaches the last address, `$FFFF`. Blocks of [`claim`] and
    /// [`claim_under_kernal`] never do; only one of [`Block::from_region`] can.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(1024));
    /// ```
    pub const fn new(block: Block) -> Arena {
        let r = block.0;
        assert!(r.end() <= 0xFFFF, "Arena::new: the block must end below $FFFF");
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

    /// Puts a value into the arena and gives it back to you to use: `size_of::<T>()`
    /// bytes of the arena, at the next place that suits `T`'s alignment. It stays until
    /// [`reset`](Arena::reset).
    ///
    /// Panics if the arena is full; [`try_alloc`](Arena::try_alloc) returns `None` instead.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(100));
    /// let score: &mut u16 = arena.alloc(0);
    /// *score += 10;
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn alloc<T>(&self, v: T) -> &mut T {
        self.try_alloc(v).unwrap_or_else(|| full())
    }

    /// Like [`alloc`](Arena::alloc), but returns `None` if the arena is full; then the
    /// arena is as before.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(3)); // room for one u16, and a byte
    /// assert!(arena.try_alloc(1u16).is_some());
    /// assert!(arena.try_alloc(2u16).is_none());
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn try_alloc<T>(&self, v: T) -> Option<&mut T> {
        let p = self.take(size_of::<T>(), align_of::<T>() as u16)? as *mut T;
        // SAFETY: fresh, aligned, exclusive RAM of the arena's block, borrowed
        // from the arena: reset needs `&mut self`.
        unsafe {
            p.write(v);
            Some(&mut *p)
        }
    }

    /// An array of `n` values, all equal to `v` at first: `n * size_of::<T>()` bytes of
    /// the arena. Each value is written in a loop.
    ///
    /// Panics if the arena is full; [`try_alloc_slice`](Arena::try_alloc_slice) returns
    /// `None` instead.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(1000));
    /// let row: &mut [u8] = arena.alloc_slice(40, b' ');
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn alloc_slice<T: Copy>(&self, n: usize, v: T) -> &mut [T] {
        self.try_alloc_slice(n, v).unwrap_or_else(|| full())
    }

    /// Like [`alloc_slice`](Arena::alloc_slice), but returns `None` if the arena is
    /// full; then the arena is as before.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(1000));
    /// assert!(arena.try_alloc_slice(2000, 0u8).is_none());
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn try_alloc_slice<T: Copy>(&self, n: usize, v: T) -> Option<&mut [T]> {
        let p = self.take(size_of::<T>().checked_mul(n)?, align_of::<T>() as u16)? as *mut T;
        // SAFETY: as alloc; every element is written before the slice exists.
        unsafe {
            for i in 0..n {
                p.add(i).write(v);
            }
            Some(core::slice::from_raw_parts_mut(p, n))
        }
    }

    /// `len` bytes, all 0, at an address that is a multiple of `align`. The VIC needs
    /// that: sprites at a multiple of 64, screens 1024, character sets 2048, bitmaps
    /// 8192. (It also has to see that part of the memory:
    /// [`VideoLayout`](crate::VideoLayout).)
    ///
    /// The bytes skipped to get there are lost until the next reset: put the aligned
    /// things first. Filling with 0 takes 9 to 11 cycles per byte.
    ///
    /// Panics if the arena is full, or if `align` isn't 1, 2, 4, 8, ...
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(1000));
    /// let sprite = arena.alloc_aligned(63, 64);
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn alloc_aligned(&self, len: u16, align: u16) -> &mut [u8] {
        self.try_alloc_aligned(len, align).unwrap_or_else(|| full())
    }

    /// Like [`alloc_aligned`](Arena::alloc_aligned), but returns `None` if the arena is
    /// full; then the arena is as before.
    ///
    /// Panics if `align` isn't 1, 2, 4, 8, ...: that is a mistake in the program, not a
    /// lack of memory.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(1000));
    /// assert!(arena.try_alloc_aligned(2048, 2048).is_none());
    /// ```
    #[allow(clippy::mut_from_ref)]
    pub fn try_alloc_aligned(&self, len: u16, align: u16) -> Option<&mut [u8]> {
        assert!(align.is_power_of_two(), "Arena::alloc_aligned: align must be 1, 2, 4, 8, 16, ... (sprites 64, screens 1024, character sets 2048)");
        let p = self.take(len as usize, align)? as *mut u8;
        // SAFETY: as alloc_slice.
        unsafe {
            p.write_bytes(0, len as usize);
            Some(core::slice::from_raw_parts_mut(p, len as usize))
        }
    }

    /// Bytes used so far, with those skipped by [`alloc_aligned`](Arena::alloc_aligned).
    /// `used() + remaining()` is the size of the block.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(100));
    /// assert_eq!(arena.used(), 0);
    /// arena.alloc_slice(10, 0u8);
    /// assert_eq!(arena.used(), 10);
    /// ```
    pub fn used(&self) -> u16 {
        self.at.get() - self.start
    }

    /// Bytes left. A piece of this size fits if it needs no alignment; an
    /// [`alloc_aligned`](Arena::alloc_aligned) may have to skip some first.
    ///
    /// ```ignore
    /// let arena = mem::Arena::new(mem::claim(100));
    /// assert_eq!(arena.remaining(), 100);
    /// ```
    pub fn remaining(&self) -> u16 {
        self.end - self.at.get()
    }

    /// Frees everything at once: the next piece begins at the block's start again. The
    /// compiler refuses it while something from the arena is still in use later. Nothing
    /// is cleared or dropped, and it takes the same few cycles however much was in it.
    ///
    /// ```ignore
    /// let mut arena = mem::Arena::new(mem::claim(100));
    /// arena.alloc(42u8);
    /// arena.reset();
    /// assert_eq!(arena.remaining(), 100);
    /// ```
    pub fn reset(&mut self) {
        self.at.set(self.start);
    }
}
