//! ACPI RSDP validation (ACPI 6.5 §5.2.5.3). Full table parsing comes in Phase 2.

pub struct Rsdp {
    pub revision: u8,
    pub oem_id: [u8; 6],
    pub rsdt: u32,
    /// Only for revision >= 2.
    pub xsdt: Option<u64>,
}

fn sum(p: *const u8, len: usize) -> u8 {
    // SAFETY: the caller guarantees `len` readable bytes at `p`.
    (0..len).fold(0u8, |acc, i| acc.wrapping_add(unsafe { p.add(i).read_volatile() }))
}

fn read_u32(p: *const u8) -> u32 {
    // SAFETY: caller-checked bounds; unaligned read is fine on x86.
    unsafe { (p as *const u32).read_unaligned() }
}

/// # Safety
/// `p` must point to at least 20 readable bytes (36 if it turns out to be ACPI 2.0+).
/// Limine base revision >= 4 guarantees the RSDP is mapped in the HHDM.
pub unsafe fn parse(p: *const u8) -> Result<Rsdp, &'static str> {
    let mut sig = [0u8; 8];
    for (i, b) in sig.iter_mut().enumerate() {
        *b = unsafe { p.add(i).read_volatile() };
    }
    if &sig != b"RSD PTR " {
        return Err("RSDP signature mismatch");
    }
    if sum(p, 20) != 0 {
        return Err("RSDP checksum (first 20 bytes) is wrong");
    }
    let revision = unsafe { p.add(15).read_volatile() };
    let mut oem_id = [0u8; 6];
    for (i, b) in oem_id.iter_mut().enumerate() {
        *b = unsafe { p.add(9 + i).read_volatile() };
    }
    let rsdt = read_u32(unsafe { p.add(16) });
    let xsdt = if revision >= 2 {
        let len = read_u32(unsafe { p.add(20) }) as usize;
        if !(36..=4096).contains(&len) {
            return Err("RSDP length field out of range");
        }
        if sum(p, len) != 0 {
            return Err("RSDP extended checksum is wrong");
        }
        Some(unsafe { (p.add(24) as *const u64).read_unaligned() })
    } else {
        None
    };
    Ok(Rsdp { revision, oem_id, rsdt, xsdt })
}
