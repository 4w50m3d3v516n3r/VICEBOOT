//! HID report descriptor parser (HID 1.11, chapter 6.2.2). Pure parsing, no
//! hardware: turns a report descriptor into the list of input fields (where each
//! value sits in a report and what it means).

use alloc::vec::Vec;

pub const PAGE_GENERIC_DESKTOP: u16 = 0x01;
pub const PAGE_KEYBOARD: u16 = 0x07;
pub const PAGE_BUTTON: u16 = 0x09;

pub const GD_POINTER: u16 = 0x01;
pub const GD_MOUSE: u16 = 0x02;
pub const GD_JOYSTICK: u16 = 0x04;
pub const GD_GAMEPAD: u16 = 0x05;
pub const GD_KEYBOARD: u16 = 0x06;
pub const GD_MULTI_AXIS: u16 = 0x08;
pub const GD_X: u16 = 0x30;
pub const GD_Y: u16 = 0x31;
pub const GD_Z: u16 = 0x32;
pub const GD_RX: u16 = 0x33;
pub const GD_RY: u16 = 0x34;
pub const GD_RZ: u16 = 0x35;
pub const GD_SLIDER: u16 = 0x36;
pub const GD_DIAL: u16 = 0x37;
pub const GD_WHEEL: u16 = 0x38;
pub const GD_HAT: u16 = 0x39;

/// One Input main item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub report_id: u8,
    /// Bit offset of the first value within the report (after the report ID byte, if any).
    pub bit_offset: u32,
    pub bit_size: u32,
    pub count: u32,
    pub usage_page: u16,
    /// Variable field: one usage per value. Array field: the usage range values index into.
    pub usages: Vec<u16>,
    pub usage_min: u16,
    pub usage_max: u16,
    pub logical_min: i32,
    pub logical_max: i32,
    /// Main item flags: bit0 constant, bit1 variable (else array), bit2 relative.
    pub flags: u32,
}

impl Field {
    pub fn is_constant(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn is_variable(&self) -> bool {
        self.flags & 2 != 0
    }
    pub fn is_relative(&self) -> bool {
        self.flags & 4 != 0
    }
    /// Usage of value `i` of a variable field (the last usage repeats, as in the spec).
    pub fn usage(&self, i: usize) -> u16 {
        if !self.usages.is_empty() {
            self.usages[i.min(self.usages.len() - 1)]
        } else {
            self.usage_min.saturating_add(i as u16)
        }
    }
}

/// Top-level application collection (usage page, usage) and the fields inside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    pub usage_page: u16,
    pub usage: u16,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportDescriptor {
    pub applications: Vec<Application>,
    /// Whether reports carry a leading report ID byte.
    pub uses_report_ids: bool,
}

#[derive(Clone, Copy, Default)]
struct Globals {
    usage_page: u16,
    logical_min: i32,
    logical_max: i32,
    report_size: u32,
    report_count: u32,
    report_id: u8,
}

/// Errors are structural (truncated items, unbalanced collections, too deep).
pub fn parse(d: &[u8]) -> Result<ReportDescriptor, &'static str> {
    let mut out = ReportDescriptor::default();
    let mut g = Globals::default();
    let mut stack: Vec<Globals> = Vec::new();
    let mut usages: Vec<u16> = Vec::new();
    let (mut umin, mut umax) = (None::<u16>, None::<u16>);
    let mut depth = 0u32;
    // Bit position per report ID (each report ID has its own layout).
    let mut bitpos: Vec<(u8, u32)> = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let prefix = d[i];
        if prefix == 0xFE {
            // Long item: skip (none are defined for input reports).
            if i + 2 >= d.len() {
                return Err("truncated long item");
            }
            i += 3 + d[i + 1] as usize;
            continue;
        }
        let size = [0usize, 1, 2, 4][(prefix & 3) as usize];
        if i + 1 + size > d.len() {
            return Err("truncated item");
        }
        let bytes = &d[i + 1..i + 1 + size];
        let uval = bytes.iter().rev().fold(0u32, |a, &b| a << 8 | b as u32);
        let sval = match size {
            1 => bytes[0] as i8 as i32,
            2 => i16::from_le_bytes([bytes[0], bytes[1]]) as i32,
            4 => uval as i32,
            _ => 0,
        };
        let (kind, tag) = ((prefix >> 2) & 3, prefix >> 4);
        match (kind, tag) {
            // ---- main items
            (0, 8) => {
                // Input
                let pos = bitpos.iter_mut().find(|(id, _)| *id == g.report_id);
                let start = match pos {
                    Some((_, p)) => *p,
                    None => {
                        bitpos.push((g.report_id, 0));
                        0
                    }
                };
                let f = Field {
                    report_id: g.report_id,
                    bit_offset: start,
                    bit_size: g.report_size,
                    count: g.report_count,
                    usage_page: g.usage_page,
                    usages: core::mem::take(&mut usages),
                    usage_min: umin.unwrap_or(0),
                    usage_max: umax.unwrap_or(0),
                    logical_min: g.logical_min,
                    logical_max: g.logical_max,
                    flags: uval,
                };
                if let Some(p) = bitpos.iter_mut().find(|(id, _)| *id == g.report_id) {
                    p.1 += g.report_size * g.report_count;
                }
                match out.applications.last_mut() {
                    Some(app) if depth > 0 => app.fields.push(f),
                    _ => return Err("input item outside any collection"),
                }
                (umin, umax) = (None, None);
            }
            (0, 9) | (0, 11) => {
                // Output / Feature: not needed for input; clear locals.
                usages.clear();
                (umin, umax) = (None, None);
            }
            (0, 10) => {
                // Collection; type 1 = application.
                if depth == 0 {
                    out.applications.push(Application { usage_page: g.usage_page, usage: usages.first().copied().unwrap_or(0), fields: Vec::new() });
                }
                depth += 1;
                if depth > 32 {
                    return Err("collections nested too deep");
                }
                usages.clear();
                (umin, umax) = (None, None);
            }
            (0, 12) => {
                if depth == 0 {
                    return Err("end collection without collection");
                }
                depth -= 1;
            }
            // ---- global items
            (1, 0) => g.usage_page = uval as u16,
            (1, 1) => g.logical_min = sval,
            (1, 2) => {
                // Logical maximum is unsigned when the minimum is non-negative.
                g.logical_max = if g.logical_min >= 0 { uval as i32 } else { sval };
            }
            (1, 7) => g.report_size = uval,
            (1, 8) => {
                g.report_id = uval as u8;
                out.uses_report_ids = true;
            }
            (1, 9) => g.report_count = uval,
            (1, 10) => stack.push(g),
            (1, 11) => g = stack.pop().ok_or("pop without push")?,
            (1, _) => {} // physical min/max, units: not needed
            // ---- local items
            (2, 0) => {
                // A 4-byte usage carries its own page in the high half: keep the low half.
                usages.push(uval as u16);
            }
            (2, 1) => umin = Some(uval as u16),
            (2, 2) => umax = Some(uval as u16),
            (2, _) => {}
            _ => {}
        }
        i += 1 + size;
    }
    if depth != 0 {
        return Err("unbalanced collections");
    }
    Ok(out)
}

/// Read field value `index` from a report (report ID byte already removed).
/// Signed if the logical minimum is negative.
pub fn extract(report: &[u8], f: &Field, index: u32) -> Option<i32> {
    let start = f.bit_offset + index * f.bit_size;
    if f.bit_size == 0 || f.bit_size > 32 || (start + f.bit_size).div_ceil(8) as usize > report.len() {
        return None;
    }
    let mut v: u64 = 0;
    for b in 0..f.bit_size {
        let bit = start + b;
        if report[(bit / 8) as usize] & (1 << (bit % 8)) != 0 {
            v |= 1 << b;
        }
    }
    Some(if f.logical_min < 0 && f.bit_size < 32 && v & (1 << (f.bit_size - 1)) != 0 {
        (v as i64 - (1i64 << f.bit_size)) as i32
    } else {
        v as u32 as i32
    })
}
