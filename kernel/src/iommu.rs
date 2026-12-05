//! Intel VT-d (ACPI DMAR) state at hand-over (ADR 0025 addendum 3).
//!
//! VICEBOOT uses no IOMMU: devices see physical addresses. Firmware with
//! "pre-boot DMA protection" can leave DMA remapping or the protected memory
//! regions switched on; a device's writes to memory outside what the
//! firmware mapped are then dropped. Linux, when it does not use the IOMMU,
//! switches both off (`intel_iommu_init`: `iommu_disable_translation`,
//! `iommu_disable_protect_mem_regions`); so does this module. Interrupt
//! remapping is left as found. Each unit's state goes into the log.
//!
//! Register offsets: Intel VT-d specification, chapter 11 (VER 0x00, CAP 0x08,
//! GCMD 0x18, GSTS 0x1C, FSTS 0x34, PMEN 0x64).

use crate::kprintln;
use crate::memory::paging::map_mmio;

const GCMD: u64 = 0x18;
const GSTS: u64 = 0x1C;
const FSTS: u64 = 0x34;
const PMEN: u64 = 0x64;
const CAP: u64 = 0x08;
/// GSTS/GCMD: translation enable.
const TE: u32 = 1 << 31;
/// GSTS bits that are one-shot commands in GCMD, never written back
/// (SRTP, SFL, WBF, SIRTP): Linux masks with 0x96ffffff.
const ONE_SHOT: u32 = !0x96FF_FFFF;
const PMEN_EPM: u32 = 1 << 31;
const PMEN_PRS: u32 = 1;

fn r32(base: u64, off: u64) -> u32 {
    // SAFETY: inside the mapped register page.
    unsafe { ((base + off) as *const u32).read_volatile() }
}

fn w32(base: u64, off: u64, v: u32) {
    // SAFETY: as above.
    unsafe { ((base + off) as *mut u32).write_volatile(v) }
}

fn spin_until(cond: impl Fn() -> bool) -> bool {
    for _ in 0..1000 {
        if cond() {
            return true;
        }
        crate::time::busy_wait_us(10);
    }
    false
}

/// Logs every remapping unit and switches DMA remapping and protected memory
/// regions off. Call before the drivers start DMA.
pub fn init() {
    let Some(a) = crate::acpi::info() else { return };
    let Some(&(_, phys, len)) = a.tables.iter().find(|(s, _, _)| s == b"DMAR") else {
        return;
    };
    if len < 48 {
        return;
    }
    let t = map_mmio(phys, len as u64);
    // SAFETY: the table is mapped for `len` bytes.
    let b = |o: u32| unsafe { ((t + o as u64) as *const u8).read_volatile() };
    let u16_at = |o: u32| b(o) as u16 | (b(o + 1) as u16) << 8;
    let u64_at = |o: u32| (0..8).fold(0u64, |v, i| v | (b(o + i) as u64) << (8 * i));
    kprintln!("iommu: DMAR host address width {}, flags {:#04x}", b(36) as u32 + 1, b(37));
    let mut o = 48u32;
    while o + 4 <= len {
        let (ty, l) = (u16_at(o), u16_at(o + 2) as u32);
        if l < 4 || o + l > len {
            break;
        }
        if ty == 0 && l >= 16 {
            let base = u64_at(o + 8);
            // Device scopes from offset 16: type, length, reserved u16,
            // enumeration ID, start bus, then (device, function) pairs.
            let mut scopes = alloc::vec::Vec::new();
            let mut s = o + 16;
            while s + 6 <= o + l {
                let sl = b(s + 1) as u32;
                if sl < 6 || s + sl > o + l {
                    break;
                }
                let path: alloc::vec::Vec<(u8, u8)> = (0..(sl - 6) / 2).map(|i| (b(s + 6 + 2 * i), b(s + 7 + 2 * i))).collect();
                scopes.push((b(s), b(s + 5), path));
                s += sl;
            }
            // Only the integrated graphics (PCI endpoint 00:02.0).
            let igpu_only = scopes.len() == 1 && scopes[0].0 == 1 && scopes[0].1 == 0 && scopes[0].2 == [(2, 0)];
            unit(base, b(o + 4) & 1 != 0, igpu_only);
        }
        o += l;
    }
}

fn unit(phys: u64, all_devices: bool, igpu_only: bool) {
    let r = map_mmio(phys, 0x1000);
    let gsts = r32(r, GSTS);
    let cap = r32(r, CAP) as u64 | (r32(r, CAP + 4) as u64) << 32;
    let pmr_cap = cap & (3 << 5) != 0;
    let pmen = if pmr_cap { r32(r, PMEN) } else { 0 };
    let fsts = r32(r, FSTS);
    let mut did = alloc::vec::Vec::<&str>::new();
    // ADR 0026/0027: the unit that serves only the iGPU keeps its
    // translation: switching it off while the GOP display scans out is a
    // candidate for the black screens on LAPTOP-VEGA. (Its firmware tables must
    // then stay intact.)
    if gsts & TE != 0 && igpu_only {
        did.push("translation left on (unit serves only the iGPU 00:02.0)");
    } else if gsts & TE != 0 {
        let cmd = gsts & !ONE_SHOT & !TE;
        w32(r, GCMD, cmd);
        did.push(if spin_until(|| r32(r, GSTS) & TE == 0) { "translation switched off" } else { "translation did not switch off" });
    }
    if pmen & PMEN_EPM != 0 {
        w32(r, PMEN, pmen & !PMEN_EPM);
        did.push(if spin_until(|| r32(r, PMEN) & PMEN_PRS == 0) { "protected memory switched off" } else { "protected memory did not switch off" });
    }
    kprintln!(
        "iommu: unit {phys:#x}{}: version {:#x}, status {gsts:#010x} (translation {}, interrupt remapping {}), protected memory {}, fault status {fsts:#x}{}{}",
        if all_devices { " (all devices)" } else if igpu_only { " (iGPU 00:02.0 only)" } else { "" },
        r32(r, 0),
        if gsts & TE != 0 { "on" } else { "off" },
        if gsts & (1 << 25) != 0 { "on" } else { "off" },
        if !pmr_cap { "not supported" } else if pmen & PMEN_EPM != 0 { "on" } else { "off" },
        if did.is_empty() { "" } else { ": " },
        did.join(", ")
    );
}
