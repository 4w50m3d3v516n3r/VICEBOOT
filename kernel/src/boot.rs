//! Limine boot protocol requests and the boot report.
//!
//! The report is a stable, machine-readable block on serial (`key: value` lines).
//! The harness checks it: `boot.firmware` must match the firmware the VM was
//! started with, `boot.fb0` must match the screenshot size, and so on.

use limine::firmware::{FIRMWARE_TYPE_EFI32, FIRMWARE_TYPE_EFI64, FIRMWARE_TYPE_X86BIOS};
use limine::memmap::*;
use limine::request::{
    BootloaderInfoRequest, ExecutableAddressRequest, ExecutableCmdlineRequest, ExecutableFileRequest, FirmwareTypeRequest, FramebufferRequest, HhdmRequest, MemmapRequest,
    ModulesRequest, RsdpRequest, TscFrequencyRequest,
};
use limine::{BaseRevision, RequestsEndMarker, RequestsStartMarker};

use crate::kprintln;

#[used]
#[unsafe(link_section = ".requests_start")]
static REQUESTS_START: RequestsStartMarker = RequestsStartMarker::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static BASE_REVISION: BaseRevision = BaseRevision::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static BOOTLOADER: BootloaderInfoRequest = BootloaderInfoRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static FIRMWARE: FirmwareTypeRequest = FirmwareTypeRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static CMDLINE: ExecutableCmdlineRequest = ExecutableCmdlineRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static HHDM: HhdmRequest = HhdmRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static MEMMAP: MemmapRequest = MemmapRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static FRAMEBUFFER: FramebufferRequest = FramebufferRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static RSDP: RsdpRequest = RsdpRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static MODULES: ModulesRequest = ModulesRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static EXEC_ADDR: ExecutableAddressRequest = ExecutableAddressRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
pub static EXEC_FILE: ExecutableFileRequest = ExecutableFileRequest::new();

/// Limine's own TSC frequency measurement (cross-check for time.rs).
#[used]
#[unsafe(link_section = ".requests")]
pub static TSC_FREQ: TscFrequencyRequest = TscFrequencyRequest::new();

#[used]
#[unsafe(link_section = ".requests_end")]
static REQUESTS_END: RequestsEndMarker = RequestsEndMarker::new();

pub fn firmware_name() -> &'static str {
    match FIRMWARE.response().map(|r| r.firmware_type) {
        Some(FIRMWARE_TYPE_X86BIOS) => "bios",
        Some(FIRMWARE_TYPE_EFI64) => "uefi",
        Some(FIRMWARE_TYPE_EFI32) => "uefi32",
        Some(_) => "other",
        None => "unknown",
    }
}

pub fn memmap_type_name(t: u64) -> &'static str {
    match t {
        MEMMAP_USABLE => "usable",
        MEMMAP_RESERVED => "reserved",
        MEMMAP_ACPI_RECLAIMABLE => "acpi-reclaimable",
        MEMMAP_ACPI_NVS => "acpi-nvs",
        MEMMAP_BAD_MEMORY => "bad",
        MEMMAP_BOOTLOADER_RECLAIMABLE => "bootloader-reclaimable",
        MEMMAP_EXECUTABLE_AND_MODULES => "executable-and-modules",
        MEMMAP_FRAMEBUFFER => "framebuffer",
        // The crate calls the protocol's LIMINE_MEMMAP_RESERVED_MAPPED `MEMMAP_MAPPED_RESERVED`.
        MEMMAP_MAPPED_RESERVED => "reserved-mapped",
        _ => "unknown",
    }
}

/// Whether the kernel command line (limine.conf `cmdline:`) contains `word`
/// as a whitespace-separated token.
pub fn cmdline_has(word: &str) -> bool {
    CMDLINE.response().is_some_and(|r| r.cmdline().split_whitespace().any(|w| w == word))
}

/// Bytes of usable RAM in the memory map.
pub fn usable_bytes() -> u64 {
    MEMMAP.response().map_or(0, |r| r.entries().iter().filter(|e| e.type_ == MEMMAP_USABLE).map(|e| e.length).sum())
}

/// The selftest module, if Limine loaded it.
pub fn selftest_module() -> Option<&'static limine::file::File> {
    MODULES.response()?.modules().iter().copied().find(|m| m.path().ends_with(testpattern::SELFTEST_MODULE_PATH))
}

/// Number of bytes in the selftest module that differ from the expected content
/// (or `None` if the length is wrong).
pub fn selftest_module_mismatches(m: &limine::file::File) -> Option<usize> {
    let d = m.data();
    if d.len() != testpattern::SELFTEST_MODULE_LEN {
        return None;
    }
    Some(d.iter().enumerate().filter(|&(i, &b)| b != testpattern::selftest_byte(i)).count())
}

/// Print the boot report. Errors only if the boot contract itself is broken;
/// missing optional things (framebuffer, ACPI, modules) are reported, not fatal,
/// because a real PC without them must still boot (SPEC §2.3).
pub fn report() -> Result<(), &'static str> {
    kprintln!("boot.base_revision_supported: {}", BASE_REVISION.is_supported());
    kprintln!("boot.base_revision_actual: {:?}", BASE_REVISION.actual_revision());
    match BOOTLOADER.response() {
        Some(r) => kprintln!("boot.loader: {} {}", r.name(), r.version()),
        None => kprintln!("boot.loader: (no response)"),
    }
    kprintln!("boot.firmware: {}", firmware_name());
    if let Some(r) = CMDLINE.response() {
        kprintln!("boot.cmdline: {}", r.cmdline());
    }
    match HHDM.response() {
        Some(r) => kprintln!("boot.hhdm: {:#x}", r.offset),
        None => kprintln!("boot.hhdm: none"),
    }

    match MEMMAP.response() {
        Some(r) => {
            for e in r.entries() {
                kprintln!("boot.memmap.entry: {:#014x} {:#014x} {}", e.base, e.length, memmap_type_name(e.type_));
            }
            kprintln!("boot.memmap: {} entries, usable {} KiB", r.entries().len(), usable_bytes() / 1024);
        }
        None => kprintln!("boot.memmap: none"),
    }

    match FRAMEBUFFER.response() {
        Some(r) => {
            for (i, f) in r.framebuffers().iter().enumerate() {
                kprintln!(
                    "boot.fb{}: {}x{} pitch={} bpp={} rgb={}:{}/{}:{}/{}:{}",
                    i,
                    f.width,
                    f.height,
                    f.pitch,
                    f.bpp,
                    f.red_mask_size,
                    f.red_mask_shift,
                    f.green_mask_size,
                    f.green_mask_shift,
                    f.blue_mask_size,
                    f.blue_mask_shift
                );
            }
        }
        None => kprintln!("boot.fb: none"),
    }

    match RSDP.response() {
        // SAFETY: base revision >= 4 guarantees the RSDP is HHDM-mapped (Limine protocol).
        Some(r) => match unsafe { crate::rsdp::parse(r.address as *const u8) } {
            Ok(p) => kprintln!(
                "boot.rsdp: ok revision={} oem={} rsdt={:#x} xsdt={:#x}",
                p.revision,
                core::str::from_utf8(&p.oem_id).unwrap_or("?").trim_end(),
                p.rsdt,
                p.xsdt.unwrap_or(0)
            ),
            Err(e) => kprintln!("boot.rsdp: invalid ({e})"),
        },
        None => kprintln!("boot.rsdp: none"),
    }

    match MODULES.response() {
        Some(r) => {
            for m in r.modules() {
                kprintln!("boot.module: {} size={} string={}", m.path(), m.data().len(), m.cmdline());
            }
        }
        None => kprintln!("boot.module: none"),
    }
    let (total, free) = crate::memory::phys::stats();
    kprintln!("mem.frames: {} KiB managed, {} KiB free", total * 4, free * 4);
    let (heap_size, heap_used) = crate::memory::heap::stats();
    kprintln!("mem.heap: {} KiB mapped, {} KiB used", heap_size / 1024, heap_used / 1024);
    kprintln!("mem.pml4: {:#x}", crate::memory::paging::pml4_phys());

    kprintln!("cpu: hypervisor={}", crate::cpu::hypervisor_name());
    crate::acpi::report();
    crate::apic::report();
    crate::pci::report();
    kprintln!(
        "time: ref={} ({} Hz), tsc={} kHz, invariant={}, now={} us",
        crate::time::ref_name(),
        crate::time::ref_hz(),
        crate::time::tsc_hz() / 1000,
        crate::time::tsc_invariant(),
        crate::time::now_ns() / 1000
    );

    if let Some(m) = selftest_module() {
        match selftest_module_mismatches(m) {
            Some(0) => kprintln!("boot.selftest_module: ok"),
            Some(n) => kprintln!("boot.selftest_module: {n} bytes differ"),
            None => kprintln!("boot.selftest_module: wrong length {}", m.data().len()),
        }
    }

    if !BASE_REVISION.is_supported() {
        return Err("Limine does not support base revision 6");
    }
    if FIRMWARE.response().is_none() {
        return Err("no firmware-type response from Limine");
    }
    Ok(())
}
