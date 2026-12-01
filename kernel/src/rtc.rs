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

/// Wall-clock date and time from the RTC (assumed UTC/local as the firmware set
/// it; years 2000-2099). Used for FAT timestamps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

pub fn datetime() -> DateTime {
    let regs = || {
        while read(REG_STATUS_A) & 0x80 != 0 {
            core::hint::spin_loop();
        }
        [read(0x00), read(0x02), read(0x04), read(0x07), read(0x08), read(0x09)]
    };
    // Read until two reads agree (an update may happen in between).
    let mut r = regs();
    for _ in 0..10 {
        let again = regs();
        if again == r {
            break;
        }
        r = again;
    }
    let b = read(REG_STATUS_B);
    let bin = |v: u8| if b & 0x04 != 0 { v } else { (v >> 4) * 10 + (v & 0x0F) };
    let pm = b & 0x02 == 0 && r[2] & 0x80 != 0;
    let mut hour = bin(r[2] & 0x7F);
    if b & 0x02 == 0 {
        // 12-hour mode: 12 AM is 0, 12 PM is 12.
        hour = (hour % 12) + if pm { 12 } else { 0 };
    }
    DateTime { year: 2000 + bin(r[5]) as u16, month: bin(r[4]), day: bin(r[3]), hour, minute: bin(r[1]), second: bin(r[0]) }
}
