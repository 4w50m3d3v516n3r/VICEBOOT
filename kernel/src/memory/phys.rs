//! Physical frame allocator: one bit per 4 KiB frame up to the highest usable
//! address (1 = in use). The bitmap lives in the first usable region big
//! enough for it and is accessed through the HHDM.
//!
//! - The first 1 MiB is never handed out (real-mode area; kept free for the
//!   SMP AP trampoline later).
//! - `usable` memory is free from the start. Bootloader-reclaimable memory is
//!   covered by the bitmap but marked in use until `reclaim` (see
//!   `memory::reclaim_bootloader_memory`).
//! - Freeing a frame that is already free panics (double free).

use limine::memmap::{Entry, MEMMAP_BOOTLOADER_RECLAIMABLE, MEMMAP_USABLE};
use spin::Mutex;

use super::{PAGE, critical};

const LOW_RESERVED: u64 = 1 << 20;

struct Bitmap {
    words: &'static mut [u64],
    frames: usize,
    total_usable: usize,
    free: usize,
    hint: usize,
    reclaimed: usize,
}

impl Bitmap {
    fn is_used(&self, f: usize) -> bool {
        self.words[f / 64] & (1 << (f % 64)) != 0
    }
    fn set(&mut self, f: usize, used: bool) {
        if used {
            self.words[f / 64] |= 1 << (f % 64);
        } else {
            self.words[f / 64] &= !(1 << (f % 64));
        }
    }
}

static FRAMES: Mutex<Option<Bitmap>> = Mutex::new(None);

pub fn init(entries: &[&Entry], hhdm: u64) {
    let usable = || entries.iter().filter(|e| e.type_ == MEMMAP_USABLE);
    // The bitmap also covers bootloader-reclaimable memory (handed over later).
    let top = entries
        .iter()
        .filter(|e| e.type_ == MEMMAP_USABLE || e.type_ == MEMMAP_BOOTLOADER_RECLAIMABLE)
        .map(|e| e.base + e.length)
        .max()
        .expect("no usable memory");
    let frames = (top / PAGE) as usize;
    let words = frames.div_ceil(64);
    let bytes = (words * 8) as u64;
    let bitmap_size = bytes.div_ceil(PAGE) * PAGE;

    let home = usable()
        .find(|e| e.base >= LOW_RESERVED && e.length >= bitmap_size)
        .expect("no usable region large enough for the frame bitmap");
    // SAFETY: `home` is usable RAM (nothing else lives there), HHDM-mapped by Limine.
    let words_slice = unsafe { core::slice::from_raw_parts_mut((home.base + hhdm) as *mut u64, words) };
    words_slice.fill(u64::MAX);

    let mut bm = Bitmap { words: words_slice, frames, total_usable: 0, free: 0, hint: 0, reclaimed: 0 };
    for e in usable() {
        let start = e.base.max(LOW_RESERVED).div_ceil(PAGE);
        let end = (e.base + e.length) / PAGE;
        for f in start..end {
            bm.set(f as usize, false);
            bm.free += 1;
        }
    }
    // The bitmap's own frames.
    for f in (home.base / PAGE)..((home.base + bitmap_size) / PAGE) {
        bm.set(f as usize, true);
        bm.free -= 1;
    }
    bm.total_usable = bm.free;
    critical(|| *FRAMES.lock() = Some(bm));
}

/// Allocate one 4 KiB frame (contents undefined). Returns its physical address.
pub fn alloc() -> Option<u64> {
    critical(|| {
        let mut g = FRAMES.lock();
        let bm = g.as_mut()?;
        let words = bm.words.len();
        for i in 0..words {
            let w = (bm.hint + i) % words;
            if bm.words[w] != u64::MAX {
                let bit = (!bm.words[w]).trailing_zeros() as usize;
                let f = w * 64 + bit;
                if f >= bm.frames {
                    continue;
                }
                bm.set(f, true);
                bm.free -= 1;
                bm.hint = w;
                return Some(f as u64 * PAGE);
            }
        }
        None
    })
}

/// Allocate `count` physically contiguous frames whose first frame is aligned to
/// `align` bytes and which end at or below `limit` (for DMA: e.g. 4 GiB for 32-bit devices).
pub fn alloc_contiguous(count: usize, align: u64, limit: u64) -> Option<u64> {
    alloc_contiguous_in(count, align, LOW_RESERVED, limit)
}

/// As `alloc_contiguous`, at or above physical address `min`.
pub fn alloc_contiguous_in(count: usize, align: u64, min: u64, limit: u64) -> Option<u64> {
    assert!(count > 0 && align.is_power_of_two() && align >= PAGE);
    critical(|| {
        let mut g = FRAMES.lock();
        let bm = g.as_mut()?;
        let step = (align / PAGE) as usize;
        let max_frame = (limit / PAGE) as usize;
        let mut f = (min.max(LOW_RESERVED) / PAGE) as usize;
        f = f.div_ceil(step) * step;
        while f + count <= bm.frames.min(max_frame) {
            match (f..f + count).find(|&x| bm.is_used(x)) {
                None => {
                    for x in f..f + count {
                        bm.set(x, true);
                    }
                    bm.free -= count;
                    return Some(f as u64 * PAGE);
                }
                Some(used) => f = (used + 1).div_ceil(step) * step,
            }
        }
        None
    })
}

/// Return a frame. Panics on double free or on an address the allocator doesn't manage.
pub fn free(addr: u64) {
    assert!(addr % PAGE == 0, "free of unaligned frame {addr:#x}");
    critical(|| {
        let mut g = FRAMES.lock();
        let bm = g.as_mut().expect("frame allocator not initialised");
        let f = (addr / PAGE) as usize;
        assert!(f < bm.frames && addr >= LOW_RESERVED, "free of unmanaged frame {addr:#x}");
        assert!(bm.is_used(f), "double free of frame {addr:#x}");
        bm.set(f, false);
        bm.free += 1;
    })
}

pub fn free_contiguous(addr: u64, count: usize) {
    for i in 0..count as u64 {
        free(addr + i * PAGE);
    }
}

/// Hand regions over to the allocator (bootloader-reclaimable memory). Frames
/// below 1 MiB stay reserved.
pub fn reclaim(regions: &[(u64, u64)]) {
    critical(|| {
        let mut g = FRAMES.lock();
        let bm = g.as_mut().expect("frame allocator not initialised");
        for &(base, len) in regions {
            let start = base.max(LOW_RESERVED).div_ceil(PAGE);
            let end = (base + len) / PAGE;
            for f in start..end {
                let f = f as usize;
                assert!(bm.is_used(f), "reclaimed frame {:#x} was already free", f as u64 * PAGE);
                bm.set(f, false);
                bm.free += 1;
                bm.total_usable += 1;
                bm.reclaimed += 1;
            }
        }
    })
}

/// Frames gained by `reclaim`.
pub fn reclaimed_frames() -> usize {
    critical(|| FRAMES.lock().as_ref().map_or(0, |b| b.reclaimed))
}

/// (usable frames managed, frames currently free).
pub fn stats() -> (usize, usize) {
    critical(|| FRAMES.lock().as_ref().map_or((0, 0), |b| (b.total_usable, b.free)))
}
