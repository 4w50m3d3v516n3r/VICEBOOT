//! CPU identification helpers.

use core::arch::x86_64::__cpuid;

/// CPU vendor string (CPUID 0): "GenuineIntel", "AuthenticAMD", ...
pub fn vendor() -> &'static str {
    let r = __cpuid(0);
    let mut v = [0u8; 12];
    v[0..4].copy_from_slice(&r.ebx.to_le_bytes());
    v[4..8].copy_from_slice(&r.edx.to_le_bytes());
    v[8..12].copy_from_slice(&r.ecx.to_le_bytes());
    match &v {
        b"GenuineIntel" => "GenuineIntel",
        b"AuthenticAMD" => "AuthenticAMD",
        b"HygonGenuine" => "HygonGenuine",
        _ => "other",
    }
}

/// Hypervisor vendor signature (CPUID 0x4000_0000), if running under one.
/// E.g. "KVMKVMKVM\0\0\0", "VBoxVBoxVBox", "Microsoft Hv", "TCGTCGTCGTCG".
pub fn hypervisor() -> Option<[u8; 12]> {
    // CPUID.1:ECX[31] = hypervisor present.
    if __cpuid(1).ecx & (1 << 31) == 0 {
        return None;
    }
    let r = __cpuid(0x4000_0000);
    let mut v = [0u8; 12];
    v[0..4].copy_from_slice(&r.ebx.to_le_bytes());
    v[4..8].copy_from_slice(&r.ecx.to_le_bytes());
    v[8..12].copy_from_slice(&r.edx.to_le_bytes());
    Some(v)
}

/// ACPI OEM ID from the RSDP (e.g. "BOCHS ", "VBOX  ").
fn acpi_oem() -> Option<[u8; 6]> {
    let r = crate::boot::info().rsdp?;
    // SAFETY: base revision >= 4: the RSDP is HHDM-mapped.
    unsafe { crate::rsdp::parse(r as *const u8) }.ok().map(|p| p.oem_id)
}

pub fn hypervisor_name() -> &'static str {
    match hypervisor() {
        // VirtualBox on Hyper-V (NEM) does not set the CPUID hypervisor bit (observed
        // with 7.2.22); its ACPI tables still carry OEM ID "VBOX".
        None if acpi_oem().is_some_and(|o| o.starts_with(b"VBOX")) => "virtualbox",
        None => "none",
        Some(v) if &v == b"VBoxVBoxVBox" => "virtualbox",
        Some(v) if v.starts_with(b"KVMKVMKVM") => "kvm",
        Some(v) if &v == b"TCGTCGTCGTCG" => "qemu-tcg",
        Some(v) if &v == b"Microsoft Hv" => "hyper-v",
        Some(v) if &v == b"VMwareVMware" => "vmware",
        Some(_) => "other",
    }
}

/// VirtualBox advances its emulated timers (PM timer, APIC timer) in steps of up
/// to ~125 ms while the guest busy-waits (measured in Phase 2, ADR 0008); long-term
/// rates are correct. Tests use this to switch short-window precision checks to
/// report-only there.
pub fn timers_are_coarse() -> bool {
    hypervisor_name() == "virtualbox"
}

/// Halt until the next interrupt (interrupts must be enabled).
pub fn idle() {
    x86_64::instructions::interrupts::enable_and_hlt();
}
