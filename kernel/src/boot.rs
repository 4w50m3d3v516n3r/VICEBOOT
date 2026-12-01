//! Limine boot protocol: requests, the `BootInfo` snapshot, and the boot report.
//!
//! Everything Limine hands over lives in bootloader-reclaimable memory. Right
//! after the heap exists, `capture()` copies all of it into kernel-owned
//! `BootInfo`; from then on the kernel only uses `info()`. When the bootloader
//! memory is reclaimed (`memory::reclaim_bootloader_memory`), the raw Limine
//! accessors start panicking, so a stale pointer into reclaimed memory is a
//! loud bug, not silent corruption.
//!
//! The report is a stable, machine-readable block on serial (`key: value`
//! lines) that the test harness checks.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use limine::firmware::{FIRMWARE_TYPE_EFI32, FIRMWARE_TYPE_EFI64, FIRMWARE_TYPE_X86BIOS};
use limine::memmap::*;
use limine::mp::{MP_FLAG_X2APIC, MpInfo};
use limine::request::{
    BootloaderInfoRequest, ExecutableAddressRequest, ExecutableCmdlineRequest, ExecutableFileRequest, FirmwareTypeRequest,
    FramebufferRequest, HhdmRequest, MemmapRequest, ModulesRequest, MpRequest, RsdpRequest, TscFrequencyRequest,
};
use limine::{BaseRevision, RequestsEndMarker, RequestsStartMarker};
use spin::Once;

use crate::kprintln;

// ---------------------------------------------------------------- requests (private)

#[used]
#[unsafe(link_section = ".requests_start")]
static REQUESTS_START: RequestsStartMarker = RequestsStartMarker::new();
#[used]
#[unsafe(link_section = ".requests")]
static BASE_REVISION: BaseRevision = BaseRevision::new();
#[used]
#[unsafe(link_section = ".requests")]
static BOOTLOADER: BootloaderInfoRequest = BootloaderInfoRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
static FIRMWARE: FirmwareTypeRequest = FirmwareTypeRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
static CMDLINE: ExecutableCmdlineRequest = ExecutableCmdlineRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
static HHDM: HhdmRequest = HhdmRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
static MEMMAP: MemmapRequest = MemmapRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
// Revision 1: the response also lists the other video modes (Phase 5).
// SAFETY: the framebuffer request's ID (limine.h LIMINE_FRAMEBUFFER_REQUEST_ID), revision 1.
static FRAMEBUFFER: FramebufferRequest = unsafe { FramebufferRequest::new_raw([0x9d5827dcd881dd75, 0xa3148604f6fab11b], 1, ()) };
#[used]
#[unsafe(link_section = ".requests")]
static RSDP: RsdpRequest = RsdpRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
static MODULES: ModulesRequest = ModulesRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
static EXEC_ADDR: ExecutableAddressRequest = ExecutableAddressRequest::new();
#[used]
#[unsafe(link_section = ".requests")]
static EXEC_FILE: ExecutableFileRequest = ExecutableFileRequest::new();
/// Limine's own TSC frequency measurement (cross-check for time.rs).
#[used]
#[unsafe(link_section = ".requests")]
static TSC_FREQ: TscFrequencyRequest = TscFrequencyRequest::new();
/// Start the application processors; x2APIC if possible (if firmware already
/// enabled x2APIC and we didn't ask, Limine would have to disable it).
#[used]
#[unsafe(link_section = ".requests")]
static MP: MpRequest = MpRequest::new(MP_FLAG_X2APIC);
#[used]
#[unsafe(link_section = ".requests_end")]
static REQUESTS_END: RequestsEndMarker = RequestsEndMarker::new();

static RECLAIMED: AtomicBool = AtomicBool::new(false);

fn alive() {
    assert!(!RECLAIMED.load(Ordering::SeqCst), "Limine response used after bootloader memory was reclaimed");
}

/// Raw Limine memory map. Only valid before reclaim (panics afterwards).
pub fn limine_memmap() -> &'static [&'static Entry] {
    alive();
    MEMMAP.response().expect("no memory map from Limine").entries()
}

pub(crate) fn limine_hhdm() -> u64 {
    alive();
    HHDM.response().expect("no HHDM response from Limine").offset
}

pub(crate) fn limine_mp_cpus() -> (&'static [&'static MpInfo], u32, bool) {
    alive();
    match MP.response() {
        Some(r) => (r.cpus(), r.bsp_lapic_id, r.flags & 1 != 0),
        None => (&[], 0, false),
    }
}

pub(crate) fn mark_reclaimed() {
    RECLAIMED.store(true, Ordering::SeqCst);
}

pub fn reclaimed() -> bool {
    RECLAIMED.load(Ordering::SeqCst)
}

// ---------------------------------------------------------------- kernel ELF

/// One loadable segment of the kernel ELF (what Limine actually loaded).
#[derive(Clone, Copy, Debug, Default)]
pub struct Segment {
    pub vaddr: u64,
    pub memsz: u64,
    pub writable: bool,
    pub executable: bool,
}

pub const MAX_SEGMENTS: usize = 16;

/// PT_LOAD segments of the kernel file, plus (virtual base, physical base).
/// Fixed-size: paging needs this before the heap exists.
pub(crate) fn limine_kernel_layout() -> ([Segment; MAX_SEGMENTS], usize, u64, u64) {
    alive();
    let exe = EXEC_ADDR.response().expect("no executable-address response");
    let elf = EXEC_FILE.response().expect("no executable-file response").executable_file().data();
    let u16_at = |o: usize| u16::from_le_bytes([elf[o], elf[o + 1]]) as usize;
    let u32_at = |o: usize| u32::from_le_bytes(elf[o..o + 4].try_into().unwrap());
    let u64_at = |o: usize| u64::from_le_bytes(elf[o..o + 8].try_into().unwrap());
    assert!(elf.len() >= 64 && elf[..4] == [0x7f, b'E', b'L', b'F'] && elf[4] == 2, "kernel file is not ELF64");
    let (phoff, phentsize, phnum) = (u64_at(0x20) as usize, u16_at(0x36), u16_at(0x38));
    let mut segs = [Segment::default(); MAX_SEGMENTS];
    let mut n = 0;
    for i in 0..phnum {
        let ph = phoff + i * phentsize;
        const PT_LOAD: u32 = 1;
        if u32_at(ph) == PT_LOAD {
            assert!(n < MAX_SEGMENTS, "kernel has more than {MAX_SEGMENTS} PT_LOAD segments");
            let flags = u32_at(ph + 4);
            segs[n] = Segment { vaddr: u64_at(ph + 16), memsz: u64_at(ph + 40), writable: flags & 2 != 0, executable: flags & 1 != 0 };
            n += 1;
        }
    }
    (segs, n, exe.virtual_base, exe.physical_base)
}

// ---------------------------------------------------------------- BootInfo

#[derive(Clone, Copy, Debug)]
pub struct MemEntry {
    pub base: u64,
    pub length: u64,
    pub kind: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct FbInfo {
    /// Virtual address (HHDM).
    pub address: u64,
    pub width: u64,
    pub height: u64,
    pub pitch: u64,
    pub bpp: u16,
    pub memory_model: u8,
    pub red: (u8, u8),
    pub green: (u8, u8),
    pub blue: (u8, u8),
}

/// The EDID of a Limine framebuffer. Read by the offsets of `struct
/// limine_framebuffer` (edid_size @48, edid @56) instead of the crate's
/// `edid()`, which makes a slice from the pointer even when it is null.
fn limine_edid(f: &limine::framebuffer::Framebuffer) -> Vec<u8> {
    let base = f as *const _ as *const u8;
    // SAFETY: the struct is at least 64 bytes (revision 0 layout, limine.h).
    let (size, ptr) = unsafe { ((base.add(48) as *const u64).read_unaligned(), (base.add(56) as *const u64).read_unaligned()) };
    if ptr == 0 || size == 0 || size > 32768 {
        return Vec::new();
    }
    // SAFETY: Limine's EDID copy lives in bootloader-reclaimable memory, still mapped
    // at capture time (before reclaim); we copy it out.
    unsafe { core::slice::from_raw_parts(ptr as *const u8, size as usize) }.to_vec()
}

/// Where Limine loaded the kernel from (its executable-file response), used to
/// find the boot partition again (Phase 4b, ADR 0013).
#[derive(Clone, Copy, Debug, Default)]
pub struct BootMedia {
    /// 0 generic (disk), 1 optical, 2 TFTP.
    pub media_type: u32,
    /// 1-based partition number, 0 = whole device.
    pub partition_index: u32,
    pub mbr_disk_id: u32,
    /// GPT disk and partition GUID, on-disk byte order; zero if not GPT.
    pub gpt_disk: [u8; 16],
    pub gpt_part: [u8; 16],
}

pub struct Module {
    pub path: String,
    pub string: String,
    /// Module contents. Modules live in "executable and modules" memory, which is
    /// never reclaimed, so this stays valid.
    pub data: &'static [u8],
}

#[derive(Clone, Copy, Debug)]
pub struct CpuEntry {
    pub processor_id: u32,
    pub lapic_id: u32,
}

pub struct BootInfo {
    pub base_revision_supported: bool,
    pub base_revision_actual: Option<u64>,
    pub loader: Option<(String, String)>,
    pub firmware: &'static str,
    pub cmdline: String,
    pub hhdm: u64,
    pub memmap: Vec<MemEntry>,
    pub framebuffers: Vec<FbInfo>,
    /// Video modes the firmware offers for framebuffer 0 (width, height, bpp);
    /// empty if Limine answered with revision 0.
    pub fb_modes: Vec<(u32, u32, u16)>,
    /// The monitor's EDID block for framebuffer 0, if the firmware had one.
    pub edid: Vec<u8>,
    /// RSDP virtual address (HHDM; in ACPI memory, never reclaimed).
    pub rsdp: Option<u64>,
    pub modules: Vec<Module>,
    pub boot_media: BootMedia,
    pub kernel_virt_base: u64,
    pub kernel_phys_base: u64,
    pub kernel_segments: Vec<Segment>,
    pub tsc_freq: Option<u64>,
    pub cpus: Vec<CpuEntry>,
    pub bsp_lapic_id: u32,
    pub mp_x2apic: bool,
}

static INFO: Once<BootInfo> = Once::new();

/// Copy everything from Limine's responses into kernel memory. Needs the heap.
pub fn capture() {
    alive();
    let (segs, nsegs, vbase, pbase) = limine_kernel_layout();
    let (mp_cpus, bsp_lapic_id, mp_x2apic) = limine_mp_cpus();
    INFO.call_once(|| BootInfo {
        base_revision_supported: BASE_REVISION.is_supported(),
        base_revision_actual: BASE_REVISION.actual_revision(),
        loader: BOOTLOADER.response().map(|r| (r.name().to_string(), r.version().to_string())),
        firmware: match FIRMWARE.response().map(|r| r.firmware_type) {
            Some(FIRMWARE_TYPE_X86BIOS) => "bios",
            Some(FIRMWARE_TYPE_EFI64) => "uefi",
            Some(FIRMWARE_TYPE_EFI32) => "uefi32",
            Some(_) => "other",
            None => "unknown",
        },
        cmdline: CMDLINE.response().map(|r| r.cmdline().to_string()).unwrap_or_default(),
        hhdm: limine_hhdm(),
        memmap: limine_memmap().iter().map(|e| MemEntry { base: e.base, length: e.length, kind: e.type_ }).collect(),
        framebuffers: FRAMEBUFFER
            .response()
            .map(|r| {
                r.framebuffers()
                    .iter()
                    .map(|f| FbInfo {
                        address: f.address() as u64,
                        width: f.width,
                        height: f.height,
                        pitch: f.pitch,
                        bpp: f.bpp,
                        memory_model: f.memory_model,
                        red: (f.red_mask_size, f.red_mask_shift),
                        green: (f.green_mask_size, f.green_mask_shift),
                        blue: (f.blue_mask_size, f.blue_mask_shift),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        fb_modes: FRAMEBUFFER
            .response()
            .and_then(|r| r.framebuffers_rev1())
            .and_then(|f| f.first().map(|f| f.modes().iter().map(|m| (m.width as u32, m.height as u32, m.bpp)).collect()))
            .unwrap_or_default(),
        edid: FRAMEBUFFER.response().and_then(|r| r.framebuffers().first().map(|f| limine_edid(f))).unwrap_or_default(),
        rsdp: RSDP.response().map(|r| r.address as u64),
        modules: MODULES
            .response()
            .map(|r| {
                r.modules()
                    .iter()
                    .map(|m| {
                        let d = m.data();
                        // SAFETY: module data is in executable-and-modules memory (never reclaimed), HHDM-mapped.
                        let data = unsafe { core::slice::from_raw_parts(d.as_ptr(), d.len()) };
                        Module { path: m.path().to_string(), string: m.cmdline().to_string(), data }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        boot_media: EXEC_FILE
            .response()
            .map(|r| {
                // The `limine` crate 0.6.5 lacks the `unused` u32 after `media_type`
                // that limine.h has, so its later fields are misplaced. Read the
                // struct by the protocol's offsets (limine-protocol include/limine.h):
                // media_type @40, unused @44, tftp_ipv4 @48, tftp_port @52,
                // partition_index @56, mbr_disk_id @60, gpt_disk_uuid @64, gpt_part_uuid @80.
                let base = r.executable_file() as *const limine::file::File as *const u8;
                // SAFETY: Limine's file struct is at least 112 bytes (revision 0 layout).
                let raw = unsafe { core::slice::from_raw_parts(base, 112) };
                let u32_at = |o: usize| u32::from_le_bytes(raw[o..o + 4].try_into().unwrap());
                BootMedia {
                    media_type: u32_at(40),
                    partition_index: u32_at(56),
                    mbr_disk_id: u32_at(60),
                    gpt_disk: raw[64..80].try_into().unwrap(),
                    gpt_part: raw[80..96].try_into().unwrap(),
                }
            })
            .unwrap_or_default(),
        kernel_virt_base: vbase,
        kernel_phys_base: pbase,
        kernel_segments: segs[..nsegs].to_vec(),
        tsc_freq: TSC_FREQ.response().map(|r| r.frequency),
        cpus: mp_cpus.iter().map(|c| CpuEntry { processor_id: c.processor_id, lapic_id: c.lapic_id }).collect(),
        bsp_lapic_id,
        mp_x2apic,
    });
}

/// The boot information (kernel-owned copy).
pub fn info() -> &'static BootInfo {
    INFO.get().expect("boot::capture not called yet")
}

pub fn firmware_name() -> &'static str {
    info().firmware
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
    info().cmdline.split_whitespace().any(|w| w == word)
}

/// Bytes of the memory map of the given kind.
pub fn bytes_of(kind: u64) -> u64 {
    info().memmap.iter().filter(|e| e.kind == kind).map(|e| e.length).sum()
}

pub fn usable_bytes() -> u64 {
    bytes_of(MEMMAP_USABLE)
}

/// The selftest module, if Limine loaded it.
pub fn selftest_module() -> Option<&'static Module> {
    info().modules.iter().find(|m| m.path.ends_with(testpattern::SELFTEST_MODULE_PATH))
}

/// Number of bytes in the selftest module that differ from the expected content
/// (or `None` if the length is wrong).
pub fn selftest_module_mismatches(m: &Module) -> Option<usize> {
    if m.data.len() != testpattern::SELFTEST_MODULE_LEN {
        return None;
    }
    Some(m.data.iter().enumerate().filter(|&(i, &b)| b != testpattern::selftest_byte(i)).count())
}

/// Print the boot report. Errors only if the boot contract itself is broken;
/// missing optional things (framebuffer, ACPI, modules) are reported, not fatal,
/// because a real PC without them must still boot (SPEC §2.3).
pub fn report() -> Result<(), &'static str> {
    let i = info();
    kprintln!("boot.base_revision_supported: {}", i.base_revision_supported);
    kprintln!("boot.base_revision_actual: {:?}", i.base_revision_actual);
    match &i.loader {
        Some((name, version)) => kprintln!("boot.loader: {name} {version}"),
        None => kprintln!("boot.loader: (no response)"),
    }
    kprintln!("boot.firmware: {}", i.firmware);
    kprintln!("boot.cmdline: {}", i.cmdline);
    kprintln!("boot.hhdm: {:#x}", i.hhdm);
    for e in &i.memmap {
        kprintln!("boot.memmap.entry: {:#014x} {:#014x} {}", e.base, e.length, memmap_type_name(e.kind));
    }
    kprintln!("boot.memmap: {} entries, usable {} KiB", i.memmap.len(), usable_bytes() / 1024);
    if i.framebuffers.is_empty() {
        kprintln!("boot.fb: none");
    }
    for (n, f) in i.framebuffers.iter().enumerate() {
        kprintln!(
            "boot.fb{}: {}x{} pitch={} bpp={} rgb={}:{}/{}:{}/{}:{}",
            n,
            f.width,
            f.height,
            f.pitch,
            f.bpp,
            f.red.0,
            f.red.1,
            f.green.0,
            f.green.1,
            f.blue.0,
            f.blue.1
        );
    }
    match i.rsdp {
        // SAFETY: base revision >= 4 guarantees the RSDP is HHDM-mapped (Limine protocol).
        Some(a) => match unsafe { crate::rsdp::parse(a as *const u8) } {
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
    if i.modules.is_empty() {
        kprintln!("boot.module: none");
    }
    for m in &i.modules {
        kprintln!("boot.module: {} size={} string={}", m.path, m.data.len(), m.string);
    }
    let b = &i.boot_media;
    kprintln!(
        "boot.media: type={} partition={} gpt-disk={} gpt-part={}",
        match b.media_type {
            0 => "disk",
            1 => "optical",
            2 => "tftp",
            _ => "other",
        },
        b.partition_index,
        gpt::Guid(b.gpt_disk),
        gpt::Guid(b.gpt_part)
    );
    let (total, free) = crate::memory::phys::stats();
    kprintln!("mem.frames: {} KiB managed, {} KiB free", total * 4, free * 4);
    kprintln!(
        "mem.reclaimed: {} ({} KiB of bootloader memory returned)",
        reclaimed(),
        crate::memory::phys::reclaimed_frames() * 4
    );
    let (heap_size, heap_used) = crate::memory::heap::stats();
    kprintln!("mem.heap: {} KiB mapped, {} KiB used", heap_size / 1024, heap_used / 1024);
    kprintln!("mem.pml4: {:#x}", crate::memory::paging::pml4_phys());

    kprintln!("cpu: vendor={} hypervisor={}", crate::cpu::vendor(), crate::cpu::hypervisor_name());
    crate::smp::report();
    crate::acpi::report();
    crate::apic::report();
    crate::pci::report();
    crate::ps2::report();
    crate::usb::report();
    crate::block::report();
    crate::fs::report();
    crate::gfx::report();
    crate::audio::report();
    crate::net::report();
    kprintln!(
        "time: ref={} ({} Hz), tsc={} kHz, invariant={}, clock={}, now={} us",
        crate::time::ref_name(),
        crate::time::ref_hz(),
        crate::time::tsc_hz() / 1000,
        crate::time::tsc_invariant(),
        if crate::time::tsc_trusted() { "tsc" } else { "reference" },
        crate::time::now_ns() / 1000
    );
    kprintln!("time.tsc_verdict: {}", crate::time::tsc_verdict());

    if let Some(m) = selftest_module() {
        match selftest_module_mismatches(m) {
            Some(0) => kprintln!("boot.selftest_module: ok"),
            Some(n) => kprintln!("boot.selftest_module: {n} bytes differ"),
            None => kprintln!("boot.selftest_module: wrong length {}", m.data.len()),
        }
    }

    crate::boot_steps_report();

    // Short summary last: on a real PC the on-screen log wraps (no scrollback), so
    // the key facts must be on the final screen.
    kprintln!("---- summary ----");
    kprintln!("firmware {}, Limine {}", i.firmware, i.loader.as_ref().map_or("?", |l| l.1.as_str()));
    kprintln!("cpus: {} online of {}, hypervisor: {}", crate::percpu::online_count(), i.cpus.len().max(1), crate::cpu::hypervisor_name());
    kprintln!("memory: {} MiB usable, {} MiB reclaimed from the bootloader", usable_bytes() >> 20, crate::memory::phys::reclaimed_frames() / 256);
    kprintln!(
        "clock: {} (tsc {} MHz: {})",
        if crate::time::tsc_trusted() { "tsc" } else { crate::time::ref_name() },
        crate::time::tsc_hz() / 1_000_000,
        crate::time::tsc_verdict()
    );
    if let Some(f) = i.framebuffers.first() {
        kprintln!("screen: {}x{} {} bpp", f.width, f.height, f.bpp);
    }
    kprintln!("pci: {} functions", crate::pci::devices().len());
    let rd = crate::fs::ramdisk_info();
    match rd.problem {
        None => kprintln!("ramdisk: {} files, {} KiB", rd.files, rd.bytes / 1024),
        Some(p) => kprintln!("ramdisk: none ({p})"),
    }

    if !i.base_revision_supported {
        return Err("Limine does not support base revision 6");
    }
    if i.firmware == "unknown" {
        return Err("no firmware-type response from Limine");
    }
    Ok(())
}
