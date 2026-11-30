//! ACPI tables (Phase 2c), via the `acpi` crate (no AML interpreter yet; needed
//! later for PCI interrupt routing `_PRT` and power-off `_S5`).
//!
//! Collects what the kernel needs from the static tables into `AcpiInfo`:
//! MADT (CPUs, local APIC, I/O APICs, ISA overrides), HPET, MCFG, FADT (PM
//! timer, SCI).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ptr::NonNull;

use acpi::platform::interrupt::{InterruptModel, Polarity, TriggerMode};
use acpi::platform::{PciConfigRegions, PmTimer};
use acpi::sdt::fadt::Fadt;
use acpi::{AcpiTables, Handler, HpetInfo, PciAddress, PhysicalMapping};
use acpi::address::AddressSpace;
use spin::{Mutex, Once};

use crate::memory::paging::{map_mmio, translate};
use crate::memory::{PAGE, hhdm};
use crate::port::{inb, inl, inw, outb, outl, outw};
use crate::{kprintln, pci, time};

#[derive(Clone, Copy, Debug)]
pub struct IoApic {
    pub id: u8,
    pub address: u64,
    pub gsi_base: u32,
}

/// ISA IRQ → GSI override (MADT type 2).
#[derive(Clone, Copy, Debug)]
pub struct IrqOverride {
    pub isa_irq: u8,
    pub gsi: u32,
    pub active_low: bool,
    pub level: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Cpu {
    pub apic_id: u32,
    pub bsp: bool,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Hpet {
    pub base: u64,
    pub comparators: u8,
    pub legacy_capable: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct EcamRegion {
    pub base: u64,
    pub segment: u16,
    pub bus_start: u8,
    pub bus_end: u8,
}

pub struct AcpiInfo {
    pub rsdp_revision: u8,
    /// (signature, physical address, length) of every table in the RSDT/XSDT.
    pub tables: Vec<([u8; 4], u64, u32)>,
    pub lapic_address: u64,
    pub cpus: Vec<Cpu>,
    pub io_apics: Vec<IoApic>,
    pub irq_overrides: Vec<IrqOverride>,
    pub legacy_pics: bool,
    pub hpet: Option<Hpet>,
    pub ecam: Vec<EcamRegion>,
    /// (I/O port, counter bits) of the ACPI PM timer.
    pub pm_timer: Option<(u16, u32)>,
    pub sci_irq: u16,
    /// FADT IAPC_BOOT_ARCH "8042" flag (None for ACPI 1.0 FADTs without the field).
    pub has_8042: Option<bool>,
}

static INFO: Once<AcpiInfo> = Once::new();

pub fn info() -> Option<&'static AcpiInfo> {
    INFO.get()
}

// ---------------------------------------------------------------- handler

/// Physical → virtual for ACPI accesses: the HHDM where it covers the range
/// (ACPI tables always are, for base revision >= 4), else a cached uncached MMIO mapping.
fn phys_to_virt(phys: u64, len: u64) -> u64 {
    let first = phys & !(PAGE - 1);
    let last = (phys + len.max(1) - 1) & !(PAGE - 1);
    let in_hhdm = (first..=last).step_by(PAGE as usize).all(|p| translate(hhdm() + p).is_some_and(|(pa, _)| pa == p));
    if in_hhdm {
        return hhdm() + phys;
    }
    static MMIO: Mutex<BTreeMap<(u64, u64), u64>> = Mutex::new(BTreeMap::new());
    let key = (first, last);
    let base = crate::memory::critical(|| *MMIO.lock().entry(key).or_insert_with(|| map_mmio(first, last + PAGE - first)));
    base + (phys - first)
}

#[derive(Clone, Copy)]
pub struct KernelAcpiHandler;

impl Handler for KernelAcpiHandler {
    unsafe fn map_physical_region<T>(&self, physical_address: usize, size: usize) -> PhysicalMapping<Self, T> {
        let v = phys_to_virt(physical_address as u64, size as u64);
        PhysicalMapping {
            physical_start: physical_address,
            virtual_start: NonNull::new(v as *mut T).expect("null ACPI mapping"),
            region_length: size,
            mapped_length: size,
            handler: *self,
        }
    }

    /// HHDM and cached MMIO mappings stay; nothing to undo.
    fn unmap_physical_region<T>(_region: &PhysicalMapping<Self, T>) {}

    fn read_u8(&self, a: usize) -> u8 {
        // SAFETY: phys_to_virt maps the address.
        unsafe { (phys_to_virt(a as u64, 1) as *const u8).read_volatile() }
    }
    fn read_u16(&self, a: usize) -> u16 {
        // SAFETY: see read_u8.
        unsafe { (phys_to_virt(a as u64, 2) as *const u16).read_volatile() }
    }
    fn read_u32(&self, a: usize) -> u32 {
        // SAFETY: see read_u8.
        unsafe { (phys_to_virt(a as u64, 4) as *const u32).read_volatile() }
    }
    fn read_u64(&self, a: usize) -> u64 {
        // SAFETY: see read_u8.
        unsafe { (phys_to_virt(a as u64, 8) as *const u64).read_volatile() }
    }
    fn write_u8(&self, a: usize, v: u8) {
        // SAFETY: see read_u8.
        unsafe { (phys_to_virt(a as u64, 1) as *mut u8).write_volatile(v) }
    }
    fn write_u16(&self, a: usize, v: u16) {
        // SAFETY: see read_u8.
        unsafe { (phys_to_virt(a as u64, 2) as *mut u16).write_volatile(v) }
    }
    fn write_u32(&self, a: usize, v: u32) {
        // SAFETY: see read_u8.
        unsafe { (phys_to_virt(a as u64, 4) as *mut u32).write_volatile(v) }
    }
    fn write_u64(&self, a: usize, v: u64) {
        // SAFETY: see read_u8.
        unsafe { (phys_to_virt(a as u64, 8) as *mut u64).write_volatile(v) }
    }

    fn read_io_u8(&self, port: u16) -> u8 {
        // SAFETY: port described by ACPI.
        unsafe { inb(port) }
    }
    fn read_io_u16(&self, port: u16) -> u16 {
        // SAFETY: port described by ACPI.
        unsafe { inw(port) }
    }
    fn read_io_u32(&self, port: u16) -> u32 {
        // SAFETY: port described by ACPI.
        unsafe { inl(port) }
    }
    fn write_io_u8(&self, port: u16, v: u8) {
        // SAFETY: port described by ACPI.
        unsafe { outb(port, v) }
    }
    fn write_io_u16(&self, port: u16, v: u16) {
        // SAFETY: port described by ACPI.
        unsafe { outw(port, v) }
    }
    fn write_io_u32(&self, port: u16, v: u32) {
        // SAFETY: port described by ACPI.
        unsafe { outl(port, v) }
    }

    // PCI config space through the legacy mechanism, which only reaches segment 0.
    fn read_pci_u8(&self, a: PciAddress, off: u16) -> u8 {
        pci_read(a, off, 1) as u8
    }
    fn read_pci_u16(&self, a: PciAddress, off: u16) -> u16 {
        pci_read(a, off, 2) as u16
    }
    fn read_pci_u32(&self, a: PciAddress, off: u16) -> u32 {
        pci_read(a, off, 4)
    }
    fn write_pci_u8(&self, a: PciAddress, off: u16, v: u8) {
        pci_write(a, off, 1, v as u32)
    }
    fn write_pci_u16(&self, a: PciAddress, off: u16, v: u16) {
        pci_write(a, off, 2, v as u32)
    }
    fn write_pci_u32(&self, a: PciAddress, off: u16, v: u32) {
        pci_write(a, off, 4, v)
    }

    fn nanos_since_boot(&self) -> u64 {
        time::now_ns()
    }
    fn stall(&self, us: u64) {
        time::busy_wait_us(us)
    }
    /// No scheduler yet: busy-wait.
    fn sleep(&self, ms: u64) {
        time::busy_wait_us(ms * 1000)
    }

    // AML mutexes. The kernel has exactly one thread of execution today, and AML
    // mutexes are reentrant for their owner, so every acquire succeeds and only the
    // recursion depth is tracked (release of an unheld mutex is a bug and panics).
    // Owner tracking is needed once kernel threads exist (Phase 8).
    fn create_mutex(&self) -> acpi::Handle {
        crate::memory::critical(|| {
            let mut m = AML_MUTEXES.lock();
            m.push(0);
            acpi::Handle(m.len() as u32 - 1)
        })
    }
    fn acquire(&self, mutex: acpi::Handle, _timeout: u16) -> Result<(), acpi::aml::AmlError> {
        crate::memory::critical(|| {
            let mut m = AML_MUTEXES.lock();
            let depth = m.get_mut(mutex.0 as usize).expect("unknown AML mutex handle");
            *depth += 1;
            Ok(())
        })
    }
    fn release(&self, mutex: acpi::Handle) {
        crate::memory::critical(|| {
            let mut m = AML_MUTEXES.lock();
            let depth = m.get_mut(mutex.0 as usize).expect("unknown AML mutex handle");
            assert!(*depth > 0, "release of an AML mutex that is not held");
            *depth -= 1;
        })
    }
}

/// Recursion depth per AML mutex handle.
static AML_MUTEXES: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn pci_read(a: PciAddress, off: u16, width: u8) -> u32 {
    if a.segment() != 0 || off >= 256 {
        log::warn!("acpi: PCI access {a:?}+{off:#x} not reachable via the legacy mechanism");
        return u32::MAX;
    }
    pci::read(a.bus(), a.device(), a.function(), off, width)
}

fn pci_write(a: PciAddress, off: u16, width: u8, v: u32) {
    if a.segment() != 0 || off >= 256 {
        log::warn!("acpi: PCI write {a:?}+{off:#x} not reachable via the legacy mechanism; dropped");
        return;
    }
    pci::write(a.bus(), a.device(), a.function(), off, width, v)
}

// ---------------------------------------------------------------- discovery

pub fn init() -> Result<(), &'static str> {
    let rsdp_virt = crate::boot::info().rsdp.ok_or("no RSDP from Limine (no ACPI)")?;
    let rsdp_phys = rsdp_virt - hhdm();
    // SAFETY: Limine validated the RSDP location; we validated its checksums (rsdp.rs).
    let tables = unsafe { AcpiTables::from_rsdp(KernelAcpiHandler, rsdp_phys as usize) }.map_err(|e| {
        kprintln!("acpi: {e:?}");
        "ACPI tables could not be read"
    })?;

    let list = tables
        .table_headers()
        .map(|(phys, h)| {
            let mut sig = [0u8; 4];
            sig.copy_from_slice(h.signature.as_str().as_bytes());
            (sig, phys as u64, h.length)
        })
        .collect();

    let (model, procs) = InterruptModel::new(&tables).map_err(|e| {
        kprintln!("acpi: MADT: {e:?}");
        "MADT missing or invalid"
    })?;
    let InterruptModel::Apic(apic) = model else { return Err("MADT describes no APIC (unsupported interrupt model)") };
    let mut cpus = Vec::new();
    if let Some(p) = procs {
        for (c, bsp) in core::iter::once((&p.boot_processor, true)).chain(p.application_processors.iter().map(|c| (c, false))) {
            use acpi::platform::ProcessorState;
            cpus.push(Cpu { apic_id: c.local_apic_id, bsp, enabled: !matches!(c.state, ProcessorState::Disabled) });
        }
    }
    let io_apics = apic.io_apics.iter().map(|i| IoApic { id: i.id, address: i.address as u64, gsi_base: i.global_system_interrupt_base }).collect();
    let irq_overrides = apic
        .interrupt_source_overrides
        .iter()
        .map(|o| IrqOverride {
            isa_irq: o.isa_source,
            gsi: o.global_system_interrupt,
            active_low: matches!(o.polarity, Polarity::ActiveLow),
            level: matches!(o.trigger_mode, TriggerMode::Level),
        })
        .collect();

    let hpet = HpetInfo::new(&tables)
        .ok()
        // The ACPI field (like HPET NUM_TIM_CAP) is the index of the *last* comparator.
        .map(|h| Hpet { base: h.base_address as u64, comparators: h.num_comparators + 1, legacy_capable: h.legacy_irq_capable });

    let ecam = PciConfigRegions::new(&tables)
        .map(|r| {
            r.regions
                .iter()
                .map(|e| EcamRegion { base: e.base_address, segment: e.pci_segment_group, bus_start: e.bus_number_start, bus_end: e.bus_number_end })
                .collect()
        })
        .unwrap_or_default();

    let fadt = tables.find_table::<Fadt>().ok_or("no FADT")?;
    let sci_irq = { fadt.sci_interrupt };
    let boot_arch = { fadt.iapc_boot_arch };
    let has_8042 = (fadt.header.revision >= 2).then(|| boot_arch.motherboard_implements_8042());
    let pm_timer = match PmTimer::new(&fadt) {
        Ok(Some(t)) if matches!(t.base.address_space, AddressSpace::SystemIo) => {
            Some((t.base.address as u16, if t.supports_32bit { 32 } else { 24 }))
        }
        Ok(Some(_)) => {
            log::warn!("acpi: PM timer is not in I/O space; not used");
            None
        }
        _ => None,
    };

    INFO.call_once(|| AcpiInfo {
        rsdp_revision: tables.rsdp_revision,
        tables: list,
        lapic_address: apic.local_apic_address,
        cpus,
        io_apics,
        irq_overrides,
        legacy_pics: apic.also_has_legacy_pics,
        hpet,
        ecam,
        pm_timer,
        sci_irq,
        has_8042,
    });
    Ok(())
}

pub fn report() {
    let Some(a) = info() else {
        kprintln!("acpi: none");
        return;
    };
    let mut sigs = alloc::string::String::new();
    for (s, _, _) in &a.tables {
        sigs.push_str(core::str::from_utf8(s).unwrap_or("????"));
        sigs.push(' ');
    }
    kprintln!("acpi.tables: {}", sigs.trim_end());
    kprintln!("acpi.cpus: {} (bsp apic id {:?})", a.cpus.len(), a.cpus.iter().find(|c| c.bsp).map(|c| c.apic_id));
    kprintln!("acpi.lapic: {:#x}, legacy PICs: {}", a.lapic_address, a.legacy_pics);
    for io in &a.io_apics {
        kprintln!("acpi.ioapic: id {} at {:#x}, gsi base {}", io.id, io.address, io.gsi_base);
    }
    kprintln!("acpi.irq_overrides: {}", a.irq_overrides.len());
    match &a.hpet {
        Some(h) => kprintln!("acpi.hpet: {:#x}, {} comparators", h.base, h.comparators),
        None => kprintln!("acpi.hpet: none"),
    }
    for e in &a.ecam {
        kprintln!("acpi.mcfg: segment {} buses {}-{} at {:#x}", e.segment, e.bus_start, e.bus_end, e.base);
    }
    match a.pm_timer {
        Some((port, bits)) => kprintln!("acpi.pm_timer: port {port:#x}, {bits} bit"),
        None => kprintln!("acpi.pm_timer: none"),
    }
}
