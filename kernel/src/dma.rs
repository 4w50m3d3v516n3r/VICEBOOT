//! DMA buffers: physically contiguous, zeroed, page-aligned memory that devices
//! can read and write by physical address, and the kernel through the HHDM.
//! x86 DMA is cache-coherent, so no flushing is needed.

use crate::memory::{PAGE, hhdm, phys};

pub struct DmaBuf {
    phys: u64,
    pages: usize,
    len: usize,
}

impl DmaBuf {
    /// `len` bytes (rounded up to whole pages), aligned to `align` (>= 4 KiB),
    /// below 4 GiB if `below_4g` (devices without 64-bit addressing).
    pub fn new(len: usize, align: u64, below_4g: bool) -> Option<DmaBuf> {
        let pages = len.max(1).div_ceil(PAGE as usize);
        let limit = if below_4g { 1 << 32 } else { u64::MAX };
        let phys = phys::alloc_contiguous(pages, align.max(PAGE), limit)?;
        // SAFETY: fresh frames, HHDM-mapped.
        unsafe { core::ptr::write_bytes((phys + hhdm()) as *mut u8, 0, pages * PAGE as usize) };
        Some(DmaBuf { phys, pages, len })
    }

    /// As `new`, placed at or above physical address `min` (diagnostics:
    /// rules out a conflict over low memory, ADR 0025).
    pub fn new_above(len: usize, align: u64, min: u64) -> Option<DmaBuf> {
        let pages = len.max(1).div_ceil(PAGE as usize);
        let phys = phys::alloc_contiguous_in(pages, align.max(PAGE), min, u64::MAX)?;
        // SAFETY: fresh frames, HHDM-mapped.
        unsafe { core::ptr::write_bytes((phys + hhdm()) as *mut u8, 0, pages * PAGE as usize) };
        Some(DmaBuf { phys, pages, len })
    }

    pub fn phys(&self) -> u64 {
        self.phys
    }

    pub fn virt(&self) -> *mut u8 {
        (self.phys + hhdm()) as *mut u8
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn as_slice(&self) -> &[u8] {
        // SAFETY: the buffer is mapped and `len` bytes long; devices may write it
        // concurrently, so callers read it only after the transfer completed.
        unsafe { core::slice::from_raw_parts(self.virt(), self.len) }
    }

    pub fn read_u32(&self, off: usize) -> u32 {
        assert!(off + 4 <= self.pages * PAGE as usize);
        // SAFETY: inside the buffer; volatile because the device writes it.
        unsafe { (self.virt().add(off) as *const u32).read_volatile() }
    }

    pub fn write_u32(&self, off: usize, v: u32) {
        assert!(off + 4 <= self.pages * PAGE as usize);
        // SAFETY: inside the buffer.
        unsafe { (self.virt().add(off) as *mut u32).write_volatile(v) }
    }

    pub fn write_u64(&self, off: usize, v: u64) {
        assert!(off + 8 <= self.pages * PAGE as usize);
        // SAFETY: inside the buffer.
        unsafe { (self.virt().add(off) as *mut u64).write_volatile(v) }
    }

    pub fn read_u64(&self, off: usize) -> u64 {
        assert!(off + 8 <= self.pages * PAGE as usize);
        // SAFETY: inside the buffer.
        unsafe { (self.virt().add(off) as *const u64).read_volatile() }
    }
}

impl Drop for DmaBuf {
    fn drop(&mut self) {
        phys::free_contiguous(self.phys, self.pages);
    }
}

// SAFETY: a DmaBuf owns its frames; sharing it between CPUs is the caller's
// synchronisation problem like any other memory.
unsafe impl Send for DmaBuf {}
unsafe impl Sync for DmaBuf {}
