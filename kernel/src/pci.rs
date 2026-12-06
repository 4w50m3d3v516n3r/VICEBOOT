//! PCI / PCIe (Phase 2e): configuration space access and enumeration.
//!
//! Access: ECAM (memory-mapped, from the ACPI MCFG table) where it covers the
//! bus, otherwise legacy mechanism #1 (ports 0xCF8/0xCFC, segment 0, 256-byte
//! config space). ECAM is mapped one bus (1 MiB) at a time, on first use.
//!
//! Enumeration: recursive from bus 0 through PCI-to-PCI bridges (a
//! multi-function host bridge at 00:00 means one root bus per function).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::fmt;

use spin::{Mutex, Once};

use crate::memory::paging::map_mmio;
use crate::port::{inl, outl};
use crate::{acpi, kprintln};

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;

/// The address/data port pair is a two-step protocol: serialise it.
static LEGACY_LOCK: Mutex<()> = Mutex::new(());
/// bus → virtual address of its 1 MiB ECAM window (segment 0).
static ECAM_BUSES: Mutex<BTreeMap<u8, u64>> = Mutex::new(BTreeMap::new());

fn legacy_address(bus: u8, dev: u8, func: u8, offset: u16) -> u32 {
    assert!(dev < 32 && func < 8 && offset < 256, "PCI address out of range");
    0x8000_0000 | (bus as u32) << 16 | (dev as u32) << 11 | (func as u32) << 8 | (offset as u32 & 0xFC)
}

/// ECAM virtual address of (bus, dev, func, offset), if MCFG covers the bus.
fn ecam_address(bus: u8, dev: u8, func: u8, offset: u16) -> Option<u64> {
    let region = acpi::info()?.ecam.iter().find(|e| e.segment == 0 && (e.bus_start..=e.bus_end).contains(&bus))?;
    let base = crate::memory::critical(|| {
        *ECAM_BUSES.lock().entry(bus).or_insert_with(|| map_mmio(region.base + (((bus - region.bus_start) as u64) << 20), 1 << 20))
    });
    Some(base + ((dev as u64) << 15 | (func as u64) << 12 | (offset as u64 & 0xFFC)))
}

/// Which mechanism reaches the config space of `bus`.
pub fn access_kind(bus: u8) -> &'static str {
    if acpi::info().is_some_and(|a| a.ecam.iter().any(|e| e.segment == 0 && (e.bus_start..=e.bus_end).contains(&bus))) {
        "ecam"
    } else {
        "legacy"
    }
}

/// Read the aligned dword containing `offset` via the legacy ports (always available).
pub fn read32_legacy(bus: u8, dev: u8, func: u8, offset: u16) -> u32 {
    crate::memory::critical(|| {
        let _g = LEGACY_LOCK.lock();
        // SAFETY: standard PCI configuration mechanism #1.
        unsafe {
            outl(CONFIG_ADDRESS, legacy_address(bus, dev, func, offset));
            inl(CONFIG_DATA)
        }
    })
}

/// Read the aligned dword containing `offset` (ECAM if available, else legacy).
pub fn read32(bus: u8, dev: u8, func: u8, offset: u16) -> u32 {
    match ecam_address(bus, dev, func, offset) {
        // SAFETY: uncached ECAM mapping of this function's 4 KiB config space.
        Some(a) => unsafe { (a as *const u32).read_volatile() },
        None => read32_legacy(bus, dev, func, offset),
    }
}

pub fn write32(bus: u8, dev: u8, func: u8, offset: u16, value: u32) {
    match ecam_address(bus, dev, func, offset) {
        // SAFETY: see read32.
        Some(a) => unsafe { (a as *mut u32).write_volatile(value) },
        None => crate::memory::critical(|| {
            let _g = LEGACY_LOCK.lock();
            // SAFETY: standard PCI configuration mechanism #1.
            unsafe {
                outl(CONFIG_ADDRESS, legacy_address(bus, dev, func, offset));
                outl(CONFIG_DATA, value);
            }
        }),
    }
}

/// Read 1, 2 or 4 bytes at `offset` (naturally aligned).
pub fn read(bus: u8, dev: u8, func: u8, offset: u16, width: u8) -> u32 {
    let shift = (offset as u32 & 3) * 8;
    let v = read32(bus, dev, func, offset) >> shift;
    match width {
        1 => v & 0xFF,
        2 => v & 0xFFFF,
        _ => v,
    }
}

/// Write 1, 2 or 4 bytes at `offset` (read-modify-write of the containing dword).
pub fn write(bus: u8, dev: u8, func: u8, offset: u16, width: u8, value: u32) {
    if width == 4 {
        return write32(bus, dev, func, offset, value);
    }
    let shift = (offset as u32 & 3) * 8;
    let mask = if width == 1 { 0xFF } else { 0xFFFF } << shift;
    let old = read32(bus, dev, func, offset);
    write32(bus, dev, func, offset, (old & !mask) | ((value << shift) & mask));
}

// ---------------------------------------------------------------- devices

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    None,
    Memory { addr: u64, size: u64, is64: bool, prefetchable: bool },
    Io { port: u32, size: u32 },
}

#[derive(Clone, Debug)]
pub struct Device {
    pub bus: u8,
    pub dev: u8,
    pub func: u8,
    pub vendor: u16,
    pub device: u16,
    pub class: u8,
    pub subclass: u8,
    pub prog_if: u8,
    pub revision: u8,
    pub header_type: u8,
    pub irq_line: u8,
    /// 0 = none, 1-4 = INTA#-INTD#.
    pub irq_pin: u8,
    pub bars: [Bar; 6],
    /// Capability IDs in list order (0x05 MSI, 0x10 PCIe, 0x11 MSI-X, ...).
    pub capabilities: Vec<u8>,
}

impl Device {
    pub fn read32(&self, off: u16) -> u32 {
        read32(self.bus, self.dev, self.func, off)
    }
    pub fn write32(&self, off: u16, v: u32) {
        write32(self.bus, self.dev, self.func, off, v)
    }
    /// The PCI command register (bit 1 memory space, bit 2 bus master).
    pub fn command(&self) -> u16 {
        self.read32(0x04) as u16
    }
    /// Sets and clears command bits. Only the command half is written back:
    /// the status half (upper 16 bits) is write-1-to-clear (review C3).
    pub fn set_command(&self, set: u16, clear: u16) -> u16 {
        let v = (self.command() | set) & !clear;
        self.write32(0x04, v as u32);
        v
    }
    pub fn class_name(&self) -> &'static str {
        class_name(self.class, self.subclass, self.prog_if)
    }

    /// Offset of the PCI Express capability (ID 0x10).
    pub fn pcie_cap(&self) -> Option<u16> {
        self.capability_offsets().iter().find(|(id, _)| *id == 0x10).map(|&(_, o)| o)
    }

    /// Offset of PCIe extended capability `id` (config space 0x100 on; needs
    /// ECAM, else the list reads as absent).
    pub fn ext_capability(&self, id: u16) -> Option<u16> {
        let mut off = 0x100u16;
        for _ in 0..64 {
            let hdr = self.read32(off);
            if hdr == 0 || hdr == u32::MAX {
                return None;
            }
            if hdr as u16 == id {
                return Some(off);
            }
            off = (hdr >> 20) as u16 & 0xFFC;
            if off < 0x100 {
                return None;
            }
        }
        None
    }

    /// The bridge (PCIe port) whose secondary bus this device is on.
    pub fn upstream(&self) -> Option<&'static Device> {
        devices().iter().find(|b| b.class == 0x06 && b.subclass == 0x04 && (b.read32(0x18) >> 8) as u8 == self.bus && self.bus != 0)
    }

    /// (capability ID, config-space offset) of every capability in list order.
    pub fn capability_offsets(&self) -> Vec<(u8, u16)> {
        let mut v = Vec::new();
        if (self.read32(0x04) >> 16) & (1 << 4) == 0 {
            return v;
        }
        let mut ptr = (self.read32(0x34) & 0xFC) as u16;
        while ptr >= 0x40 && v.len() < 48 {
            let hdr = self.read32(ptr);
            v.push((hdr as u8, ptr));
            ptr = ((hdr >> 8) & 0xFC) as u16;
        }
        v
    }

    /// Byte at `off` in the config space.
    pub fn read8(&self, off: u16) -> u8 {
        read(self.bus, self.dev, self.func, off, 1) as u8
    }
}

impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{:02x}:{:02x}.{} {:04x}:{:04x} class {:02x}.{:02x}.{:02x} ({})",
            self.bus,
            self.dev,
            self.func,
            self.vendor,
            self.device,
            self.class,
            self.subclass,
            self.prog_if,
            self.class_name()
        )
    }
}

pub fn class_name(class: u8, sub: u8, prog_if: u8) -> &'static str {
    match (class, sub, prog_if) {
        (0x01, 0x01, _) => "IDE",
        (0x01, 0x06, 0x01) => "SATA AHCI",
        (0x01, 0x06, _) => "SATA",
        (0x01, 0x08, 0x02) => "NVMe",
        (0x01, _, _) => "storage",
        (0x02, 0x00, _) => "Ethernet",
        (0x02, _, _) => "network",
        (0x03, 0x00, _) => "VGA",
        (0x03, _, _) => "display",
        (0x04, 0x01, _) => "audio",
        (0x04, 0x03, _) => "HD audio",
        (0x04, _, _) => "multimedia",
        (0x06, 0x00, _) => "host bridge",
        (0x06, 0x01, _) => "ISA bridge",
        (0x06, 0x04, _) => "PCI bridge",
        (0x06, _, _) => "bridge",
        (0x0C, 0x03, 0x00) => "USB UHCI",
        (0x0C, 0x03, 0x10) => "USB OHCI",
        (0x0C, 0x03, 0x20) => "USB EHCI",
        (0x0C, 0x03, 0x30) => "USB xHCI",
        (0x0C, 0x03, _) => "USB",
        (0x0C, 0x05, _) => "SMBus",
        (0x0C, _, _) => "serial bus",
        _ => "other",
    }
}

const CMD_IO: u32 = 1 << 0;
const CMD_MEM: u32 = 1 << 1;

/// Decode and size the BARs of a type-0 (6 BARs) or type-1 (2 BARs) header.
/// Decoding is switched off while sizing, so the probe value never claims addresses.
fn read_bars(bus: u8, dev: u8, func: u8, count: usize) -> [Bar; 6] {
    let mut bars = [Bar::None; 6];
    let cmd = read32(bus, dev, func, 0x04);
    write32(bus, dev, func, 0x04, cmd & !(CMD_IO | CMD_MEM));
    let mut i = 0;
    while i < count {
        let off = 0x10 + i as u16 * 4;
        let orig = read32(bus, dev, func, off);
        write32(bus, dev, func, off, u32::MAX);
        let probe = read32(bus, dev, func, off);
        write32(bus, dev, func, off, orig);
        if orig & 1 == 1 {
            let mask = probe & !0x3;
            if mask != 0 {
                bars[i] = Bar::Io { port: orig & !0x3, size: (!mask).wrapping_add(1) & 0xFFFF };
            }
            i += 1;
            continue;
        }
        let is64 = (orig >> 1) & 3 == 2;
        let prefetchable = orig & 8 != 0;
        let (mut addr, mut mask) = ((orig & !0xF) as u64, (probe & !0xF) as u64);
        if is64 && i + 1 < count {
            let off_hi = off + 4;
            let orig_hi = read32(bus, dev, func, off_hi);
            write32(bus, dev, func, off_hi, u32::MAX);
            let probe_hi = read32(bus, dev, func, off_hi);
            write32(bus, dev, func, off_hi, orig_hi);
            addr |= (orig_hi as u64) << 32;
            mask |= (probe_hi as u64) << 32;
        } else if mask != 0 {
            mask |= 0xFFFF_FFFF_0000_0000;
        }
        if mask != 0 {
            bars[i] = Bar::Memory { addr, size: (!mask).wrapping_add(1), is64, prefetchable };
        }
        i += if is64 { 2 } else { 1 };
    }
    write32(bus, dev, func, 0x04, cmd);
    bars
}

fn read_capabilities(bus: u8, dev: u8, func: u8) -> Vec<u8> {
    let mut caps = Vec::new();
    let status = read32(bus, dev, func, 0x04) >> 16;
    if status & (1 << 4) == 0 {
        return caps;
    }
    let mut ptr = (read32(bus, dev, func, 0x34) & 0xFC) as u16;
    // A loop guard: a broken list must not hang the boot.
    while ptr >= 0x40 && caps.len() < 48 {
        let hdr = read32(bus, dev, func, ptr);
        caps.push(hdr as u8);
        ptr = ((hdr >> 8) & 0xFC) as u16;
    }
    caps
}

fn probe(bus: u8, dev: u8, func: u8, out: &mut Vec<Device>, visited: &mut [bool; 256]) -> bool {
    let id = read32(bus, dev, func, 0x00);
    let vendor = id as u16;
    if vendor == 0xFFFF {
        return false;
    }
    let class_reg = read32(bus, dev, func, 0x08);
    let hdr = read32(bus, dev, func, 0x0C);
    let header_type = (hdr >> 16) as u8;
    let irq = read32(bus, dev, func, 0x3C);
    let layout = header_type & 0x7F;
    let bars = read_bars(bus, dev, func, if layout == 0 { 6 } else if layout == 1 { 2 } else { 0 });
    let d = Device {
        bus,
        dev,
        func,
        vendor,
        device: (id >> 16) as u16,
        class: (class_reg >> 24) as u8,
        subclass: (class_reg >> 16) as u8,
        prog_if: (class_reg >> 8) as u8,
        revision: class_reg as u8,
        header_type,
        irq_line: irq as u8,
        irq_pin: (irq >> 8) as u8,
        bars,
        capabilities: read_capabilities(bus, dev, func),
    };
    let bridge_to = (d.class == 0x06 && d.subclass == 0x04 && layout == 1).then(|| (read32(bus, dev, func, 0x18) >> 8) as u8);
    out.push(d);
    if let Some(secondary) = bridge_to {
        scan_bus(secondary, out, visited);
    }
    true
}

fn scan_bus(bus: u8, out: &mut Vec<Device>, visited: &mut [bool; 256]) {
    if core::mem::replace(&mut visited[bus as usize], true) {
        return; // misconfigured bridges must not loop
    }
    for dev in 0..32 {
        if !probe(bus, dev, 0, out, visited) {
            continue;
        }
        let multi = (read32(bus, dev, 0, 0x0C) >> 16) & 0x80 != 0;
        if multi {
            for func in 1..8 {
                probe(bus, dev, func, out, visited);
            }
        }
    }
}

static DEVICES: Once<Vec<Device>> = Once::new();

pub fn init() {
    DEVICES.call_once(|| {
        let mut out = Vec::new();
        let mut visited = [false; 256];
        // Multi-function host bridge: function N is the host controller for bus N.
        let multi_host = (read32(0, 0, 0, 0x0C) >> 16) & 0x80 != 0;
        if multi_host {
            for f in 0..8u8 {
                if read32(0, 0, f, 0) as u16 != 0xFFFF {
                    scan_bus(f, &mut out, &mut visited);
                }
            }
        } else {
            scan_bus(0, &mut out, &mut visited);
        }
        out
    });
}

pub fn devices() -> &'static [Device] {
    DEVICES.get().map_or(&[], |v| v.as_slice())
}

pub fn find(vendor: u16, device: u16) -> impl Iterator<Item = &'static Device> {
    devices().iter().filter(move |d| d.vendor == vendor && d.device == device)
}

pub fn find_class(class: u8, subclass: u8) -> impl Iterator<Item = &'static Device> {
    devices().iter().filter(move |d| d.class == class && d.subclass == subclass)
}

pub fn report() {
    kprintln!("pci: config access {}, {} functions", access_kind(0), devices().len());
    for d in devices() {
        kprintln!("pci.dev: {}", d);
    }
}

/// Before firmware DMA protection goes off (`iommu::init`): bus mastering off
/// on every network controller, so DMA a network boot left running stops
/// (the network drivers switch it on again once their rings are set up;
/// docs/issues/black-screen-laptop-vega.md, ADR 0026).
pub fn quiesce_network() {
    for d in devices().iter().filter(|d| d.class == 0x02) {
        let cmd = d.read32(0x04) & 0xFFFF;
        if cmd & 0x4 != 0 {
            d.write32(0x04, cmd & !0x4);
        }
        crate::kprintln!(
            "pci.quiesce: {:02x}:{:02x}.{} {:04x}:{:04x} network controller: command {cmd:#06x} -> {:#06x} (bus master off)",
            d.bus,
            d.dev,
            d.func,
            d.vendor,
            d.device,
            d.read32(0x04) & 0xFFFF
        );
    }
}
