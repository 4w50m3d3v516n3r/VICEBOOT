//! PCI configuration space access. Phase 2c: legacy mechanism #1 (ports
//! 0xCF8/0xCFC; every PC chipset supports it, segment 0, 256-byte config space).
//! ECAM via MCFG and bus enumeration follow in Phase 2e.

use spin::Mutex;

use crate::port::{inl, outl};

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;

/// The address/data port pair is a two-step protocol: serialise it.
static LOCK: Mutex<()> = Mutex::new(());

fn address(bus: u8, dev: u8, func: u8, offset: u16) -> u32 {
    assert!(dev < 32 && func < 8 && offset < 256, "PCI address out of range");
    0x8000_0000 | (bus as u32) << 16 | (dev as u32) << 11 | (func as u32) << 8 | (offset as u32 & 0xFC)
}

/// Read the aligned dword containing `offset`.
pub fn read32(bus: u8, dev: u8, func: u8, offset: u16) -> u32 {
    crate::memory::critical(|| {
        let _g = LOCK.lock();
        // SAFETY: standard PCI configuration mechanism #1.
        unsafe {
            outl(CONFIG_ADDRESS, address(bus, dev, func, offset));
            inl(CONFIG_DATA)
        }
    })
}

pub fn write32(bus: u8, dev: u8, func: u8, offset: u16, value: u32) {
    crate::memory::critical(|| {
        let _g = LOCK.lock();
        // SAFETY: standard PCI configuration mechanism #1.
        unsafe {
            outl(CONFIG_ADDRESS, address(bus, dev, func, offset));
            outl(CONFIG_DATA, value);
        }
    })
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
