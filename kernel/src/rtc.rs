//! CMOS real-time clock (MC146818-compatible, ports 0x70/0x71). Phase 2c only
//! reads the seconds register, as an independent timing reference for tests;
//! wall-clock date/time support comes later.

use crate::port::{inb, outb};

const INDEX: u16 = 0x70;
const DATA: u16 = 0x71;
const REG_SECONDS: u8 = 0x00;
const REG_STATUS_A: u8 = 0x0A;
const REG_STATUS_B: u8 = 0x0B;

fn read(reg: u8) -> u8 {
    crate::memory::critical(|| {
        // SAFETY: standard CMOS index/data ports. Bit 7 of the index (NMI disable) is kept clear.
        unsafe {
            outb(INDEX, reg & 0x7F);
            inb(DATA)
        }
    })
}

/// Current RTC seconds (0–59), read outside an update cycle.
pub fn seconds() -> u8 {
    loop {
        // Update-in-progress: the registers may be inconsistent; read twice and compare.
        while read(REG_STATUS_A) & 0x80 != 0 {
            core::hint::spin_loop();
        }
        let a = read(REG_SECONDS);
        let b = read(REG_SECONDS);
        if a == b {
            let binary = read(REG_STATUS_B) & 0x04 != 0;
            return if binary { a } else { (a >> 4) * 10 + (a & 0x0F) };
        }
    }
}

/// Spin until the seconds value changes; returns the new value.
pub fn wait_for_tick() -> u8 {
    let s = seconds();
    loop {
        let n = seconds();
        if n != s {
            return n;
        }
    }
}
