//! Our own 4-level page tables, replacing Limine's (which live in
//! bootloader-reclaimable memory).
//!
//! Caching uses Limine's PAT layout (protocol "Caching", x86-64):
//! PAT0 = WB, PAT3 = UC, PAT5 = WC. RAM is WB, the framebuffer WC (index 5 =
//! PAT bit + PWT), MMIO UC (index 3 = PCD + PWT).

use core::sync::atomic::{AtomicU64, Ordering};

use limine::memmap::*;
use spin::Mutex;
use x86_64::registers::control::{Cr3, Cr3Flags};
use x86_64::structures::paging::mapper::{MapToError, TranslateResult};
use x86_64::structures::paging::{
    FrameAllocator, Mapper, OffsetPageTable, Page, PageTable, PageTableFlags as F, PhysFrame, Size2MiB, Size4KiB, Translate,
};
use x86_64::{PhysAddr, VirtAddr};

use super::{PAGE, critical, phys};

pub const MMIO_BASE: u64 = 0xffff_c000_0000_0000;
pub const MMIO_SIZE: u64 = 512 << 30;
pub const HEAP_BASE: u64 = 0xffff_d000_0000_0000;
pub const HEAP_MAX: u64 = 1 << 30;
pub const STACK_BASE: u64 = 0xffff_e000_0000_0000;
pub const STACK_AREA: u64 = 512 << 30;

const HUGE: u64 = 2 << 20;

/// Bit 7 in a 4 KiB PTE selects the upper half of the PAT.
const PAT_4K: F = F::from_bits_retain(1 << 7);
pub const FLAGS_RAM: F = F::PRESENT.union(F::WRITABLE).union(F::NO_EXECUTE);
pub const FLAGS_WC: F = F::PRESENT.union(F::WRITABLE).union(F::NO_EXECUTE).union(F::WRITE_THROUGH).union(PAT_4K);
pub const FLAGS_UC: F = F::PRESENT.union(F::WRITABLE).union(F::NO_EXECUTE).union(F::WRITE_THROUGH).union(F::NO_CACHE);

static HHDM: AtomicU64 = AtomicU64::new(0);
static PML4: AtomicU64 = AtomicU64::new(0);
static MAPPER: Mutex<Option<OffsetPageTable<'static>>> = Mutex::new(None);
static MMIO_NEXT: AtomicU64 = AtomicU64::new(MMIO_BASE);

/// One loadable segment of the kernel ELF (what Limine actually loaded).
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub vaddr: u64,
    pub memsz: u64,
    pub writable: bool,
    pub executable: bool,
}

/// PT_LOAD segments of the kernel file Limine handed over. Mapping the image from
/// these (instead of linker-script symbols) can't miss an orphan section.
pub fn kernel_segments() -> impl Iterator<Item = Segment> {
    let file = crate::boot::EXEC_FILE.response().expect("no executable-file response").executable_file();
    let elf = file.data();
    let u16_at = |o: usize| u16::from_le_bytes([elf[o], elf[o + 1]]) as usize;
    let u32_at = |o: usize| u32::from_le_bytes(elf[o..o + 4].try_into().unwrap());
    let u64_at = |o: usize| u64::from_le_bytes(elf[o..o + 8].try_into().unwrap());
    assert!(elf.len() >= 64 && elf[..4] == [0x7f, b'E', b'L', b'F'] && elf[4] == 2, "kernel file is not ELF64");
    let (phoff, phentsize, phnum) = (u64_at(0x20) as usize, u16_at(0x36), u16_at(0x38));
    (0..phnum).filter_map(move |i| {
        let ph = phoff + i * phentsize;
        const PT_LOAD: u32 = 1;
        (u32_at(ph) == PT_LOAD).then(|| {
            let flags = u32_at(ph + 4);
            Segment { vaddr: u64_at(ph + 16), memsz: u64_at(ph + 40), writable: flags & 2 != 0, executable: flags & 1 != 0 }
        })
    })
}

struct Frames;

// SAFETY: hands out frames that nobody else owns (from the bitmap allocator).
unsafe impl FrameAllocator<Size4KiB> for Frames {
    fn allocate_frame(&mut self) -> Option<PhysFrame<Size4KiB>> {
        phys::alloc().map(|a| PhysFrame::containing_address(PhysAddr::new(a)))
    }
}

pub fn hhdm() -> u64 {
    HHDM.load(Ordering::Relaxed)
}

pub fn pml4_phys() -> u64 {
    PML4.load(Ordering::Relaxed)
}

fn try_map_4k(m: &mut OffsetPageTable, virt: u64, phys: u64, flags: F) -> Result<(), MapToError<Size4KiB>> {
    let page = Page::<Size4KiB>::containing_address(VirtAddr::new(virt));
    let frame = PhysFrame::containing_address(PhysAddr::new(phys));
    // The x86_64 crate rejects bit 7 in `map_to` (it means HUGE_PAGE in upper levels),
    // but in a 4 KiB PTE it is the PAT bit. Map without it, then set the full flags.
    let pat = flags.contains(PAT_4K);
    // SAFETY: callers map distinct, valid physical ranges.
    unsafe { m.map_to(page, frame, flags - PAT_4K, &mut Frames) }.map(|flush| flush.flush())?;
    if pat {
        // SAFETY: the page was mapped just above; only its caching attribute changes.
        unsafe { m.update_flags(page, flags) }.expect("update_flags on a page mapped just now").flush();
    }
    Ok(())
}

/// Map one page; mapping an already-mapped page is a bug here.
fn map_4k(m: &mut OffsetPageTable, virt: u64, phys: u64, flags: F) {
    if let Err(e) = try_map_4k(m, virt, phys, flags) {
        panic!("mapping {virt:#x} -> {phys:#x} failed: {e:?}");
    }
}

/// Map [phys, phys+len) at hhdm+phys. 2 MiB pages where the whole 2 MiB chunk is
/// inside the range (never over-map neighbouring MMIO as WB), 4 KiB pages elsewhere.
fn map_direct(m: &mut OffsetPageTable, hhdm: u64, phys: u64, len: u64, flags: F, allow_huge: bool) {
    let mut p = phys & !(PAGE - 1);
    let end = (phys + len).div_ceil(PAGE) * PAGE;
    while p < end {
        if allow_huge && p % HUGE == 0 && p + HUGE <= end {
            let page = Page::<Size2MiB>::containing_address(VirtAddr::new(hhdm + p));
            let frame = PhysFrame::<Size2MiB>::containing_address(PhysAddr::new(p));
            // SAFETY: see map_4k.
            // (map_to for Size2MiB sets HUGE_PAGE itself.)
            match unsafe { m.map_to(page, frame, flags, &mut Frames) } {
                Ok(flush) => {
                    flush.flush();
                    p += HUGE;
                    continue;
                }
                Err(MapToError::FrameAllocationFailed) => panic!("out of memory while mapping the HHDM"),
                // Part of this chunk is already mapped with 4 KiB pages: fall through to 4 KiB.
                Err(_) => {}
            }
        }
        match try_map_4k(m, hhdm + p, p, flags) {
            // Overlapping memory-map entries (allowed for non-usable types): first mapping wins.
            Ok(()) | Err(MapToError::PageAlreadyMapped(_)) | Err(MapToError::ParentEntryHugePage) => {}
            Err(MapToError::FrameAllocationFailed) => panic!("out of memory while mapping the HHDM"),
        }
        p += PAGE;
    }
}

pub fn init(entries: &[&Entry], hhdm: u64) {
    HHDM.store(hhdm, Ordering::Relaxed);
    let pml4_phys = phys::alloc().expect("no frame for the PML4");
    let pml4 = (pml4_phys + hhdm) as *mut PageTable;
    // SAFETY: fresh frame, HHDM-mapped; zeroed before use.
    let mut m = unsafe {
        (*pml4).zero();
        OffsetPageTable::new(&mut *pml4, VirtAddr::new(hhdm))
    };

    let max_phys = entries.iter().map(|e| e.base + e.length).max().unwrap_or(0);
    assert!(hhdm.checked_add(max_phys).is_some_and(|e| e <= MMIO_BASE), "HHDM {hhdm:#x} + {max_phys:#x} overlaps the MMIO window");

    // Framebuffers first (WC, 4 KiB pages: the PAT bit position differs for large pages).
    for e in entries.iter().filter(|e| e.type_ == MEMMAP_FRAMEBUFFER) {
        map_direct(&mut m, hhdm, e.base, e.length, FLAGS_WC, false);
    }
    // Everything Limine maps in its HHDM for base revision >= 5.
    for e in entries.iter() {
        let mapped = matches!(
            e.type_,
            MEMMAP_USABLE
                | MEMMAP_BOOTLOADER_RECLAIMABLE
                | MEMMAP_EXECUTABLE_AND_MODULES
                | MEMMAP_ACPI_RECLAIMABLE
                | MEMMAP_ACPI_NVS
                | MEMMAP_MAPPED_RESERVED
        );
        if mapped {
            map_direct(&mut m, hhdm, e.base, e.length, FLAGS_RAM, true);
        }
    }

    // Kernel image, per ELF segment, with the segment's permissions.
    let exe = crate::boot::EXEC_ADDR.response().expect("no executable-address response");
    let (vbase, pbase) = (exe.virtual_base, exe.physical_base);
    for seg in kernel_segments() {
        let mut flags = F::PRESENT | F::GLOBAL;
        if seg.writable {
            flags |= F::WRITABLE;
        }
        if !seg.executable {
            flags |= F::NO_EXECUTE;
        }
        let mut v = seg.vaddr & !(PAGE - 1);
        while v < seg.vaddr + seg.memsz {
            map_4k(&mut m, v, v - vbase + pbase, flags);
            v += PAGE;
        }
    }

    // Switch. Everything in use right now (kernel image, Limine's stack and
    // responses in bootloader-reclaimable memory, the framebuffer) is mapped above.
    // SAFETY: the new tables map all memory the kernel touches.
    unsafe { Cr3::write(PhysFrame::containing_address(PhysAddr::new(pml4_phys)), Cr3Flags::empty()) };
    PML4.store(pml4_phys, Ordering::Relaxed);
    critical(|| *MAPPER.lock() = Some(m));
}

/// Map fresh, zeroed frames at [virt, virt + pages*4K) with `flags`.
pub fn map_new(virt: u64, pages: u64, flags: F) {
    critical(|| {
        let mut g = MAPPER.lock();
        let m = g.as_mut().expect("paging not initialised");
        for i in 0..pages {
            let frame = phys::alloc().expect("out of physical memory");
            // SAFETY: fresh frame, HHDM-mapped.
            unsafe { core::ptr::write_bytes((frame + hhdm()) as *mut u8, 0, PAGE as usize) };
            map_4k(m, virt + i * PAGE, frame, flags);
        }
    })
}

/// Map a device's registers [phys, phys+len) uncached into the MMIO window.
/// Returns the virtual address corresponding to `phys`.
pub fn map_mmio(phys: u64, len: u64) -> u64 {
    // Physical address width (CPUID 0x80000008 EAX[7:0]); bits above it are
    // reserved in page-table entries and would make the CPU fault with "malformed table".
    let maxphy = core::arch::x86_64::__cpuid(0x8000_0008).eax & 0xFF;
    assert!(len > 0 && (phys + len - 1) >> maxphy == 0, "map_mmio: {phys:#x}+{len:#x} exceeds the {maxphy}-bit physical address space");
    let base = phys & !(PAGE - 1);
    let pages = (phys + len - base).div_ceil(PAGE);
    let virt = MMIO_NEXT.fetch_add(pages * PAGE, Ordering::SeqCst);
    assert!(virt + pages * PAGE <= MMIO_BASE + MMIO_SIZE, "MMIO window exhausted");
    critical(|| {
        let mut g = MAPPER.lock();
        let m = g.as_mut().expect("paging not initialised");
        for i in 0..pages {
            map_4k(m, virt + i * PAGE, base + i * PAGE, FLAGS_UC);
        }
    });
    virt + (phys - base)
}

/// (physical address, flags) for a mapped virtual address.
pub fn translate(virt: u64) -> Option<(u64, F)> {
    critical(|| {
        let g = MAPPER.lock();
        match g.as_ref()?.translate(VirtAddr::new(virt)) {
            TranslateResult::Mapped { frame, offset, flags } => Some((frame.start_address().as_u64() + offset, flags)),
            _ => None,
        }
    })
}

