//! USB standard descriptors (USB 2.0 spec chapter 9) and the configuration
//! descriptor walk. Pure parsing: no hardware, unit-testable.

use alloc::vec::Vec;

pub const DESC_DEVICE: u8 = 1;
pub const DESC_CONFIG: u8 = 2;
pub const DESC_STRING: u8 = 3;
pub const DESC_INTERFACE: u8 = 4;
pub const DESC_ENDPOINT: u8 = 5;
pub const DESC_HID: u8 = 0x21;
pub const DESC_HID_REPORT: u8 = 0x22;
pub const DESC_HUB: u8 = 0x29;
pub const DESC_SS_HUB: u8 = 0x2A;

pub const CLASS_HID: u8 = 3;
pub const CLASS_MASS_STORAGE: u8 = 8;
pub const CLASS_HUB: u8 = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceDesc {
    pub usb_version: u16,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub max_packet0: u8,
    pub vendor: u16,
    pub product: u16,
    pub device_version: u16,
    pub manufacturer_str: u8,
    pub product_str: u8,
    pub serial_str: u8,
    pub num_configs: u8,
}

impl DeviceDesc {
    pub fn parse(b: &[u8]) -> Option<DeviceDesc> {
        if b.len() < 18 || b[1] != DESC_DEVICE || b[0] < 18 {
            return None;
        }
        let w = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        Some(DeviceDesc {
            usb_version: w(2),
            class: b[4],
            subclass: b[5],
            protocol: b[6],
            max_packet0: b[7],
            vendor: w(8),
            product: w(10),
            device_version: w(12),
            manufacturer_str: b[14],
            product_str: b[15],
            serial_str: b[16],
            num_configs: b[17],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndpointDesc {
    /// Bit 7 = IN.
    pub address: u8,
    /// 0 control, 1 isochronous, 2 bulk, 3 interrupt.
    pub kind: u8,
    pub max_packet: u16,
    pub interval: u8,
}

impl EndpointDesc {
    pub fn number(&self) -> u8 {
        self.address & 0x0F
    }
    pub fn is_in(&self) -> bool {
        self.address & 0x80 != 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfaceDesc {
    pub number: u8,
    pub alternate: u8,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub endpoints: Vec<EndpointDesc>,
    /// HID: length of the report descriptor (from the HID class descriptor).
    pub hid_report_len: Option<u16>,
    /// CDC Ethernet Networking functional descriptor: string index of the MAC
    /// address (12 hex digits), Phase 7d.
    pub cdc_mac_string: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigDesc {
    pub value: u8,
    pub attributes: u8,
    pub max_power_ma: u16,
    pub interfaces: Vec<InterfaceDesc>,
}

impl ConfigDesc {
    /// Parse a full configuration descriptor set (config + interfaces + endpoints + class descriptors).
    pub fn parse(b: &[u8]) -> Option<ConfigDesc> {
        if b.len() < 9 || b[1] != DESC_CONFIG {
            return None;
        }
        let total = (u16::from_le_bytes([b[2], b[3]]) as usize).min(b.len());
        let mut cfg = ConfigDesc { value: b[5], attributes: b[7], max_power_ma: b[8] as u16 * 2, interfaces: Vec::new() };
        let mut i = b[0] as usize;
        while i + 2 <= total {
            let (len, kind) = (b[i] as usize, b[i + 1]);
            if len < 2 || i + len > total {
                break; // malformed: stop instead of reading past the end
            }
            let d = &b[i..i + len];
            match kind {
                DESC_INTERFACE if len >= 9 => cfg.interfaces.push(InterfaceDesc {
                    number: d[2],
                    alternate: d[3],
                    class: d[5],
                    subclass: d[6],
                    protocol: d[7],
                    endpoints: Vec::new(),
                    hid_report_len: None,
                    cdc_mac_string: None,
                }),
                // CS_INTERFACE, subtype 0x0F: Ethernet Networking (CDC ECM 1.2 §5.4; NCM uses it too).
                0x24 if len >= 13 && d[2] == 0x0F => {
                    if let Some(itf) = cfg.interfaces.last_mut() {
                        itf.cdc_mac_string = Some(d[3]);
                    }
                }
                DESC_ENDPOINT if len >= 7 => {
                    if let Some(itf) = cfg.interfaces.last_mut() {
                        itf.endpoints.push(EndpointDesc {
                            address: d[2],
                            kind: d[3] & 3,
                            max_packet: u16::from_le_bytes([d[4], d[5]]),
                            interval: d[6],
                        });
                    }
                }
                DESC_HID if len >= 9 => {
                    // Class descriptors follow at offset 6 as (type, length) pairs.
                    if let Some(itf) = cfg.interfaces.last_mut() {
                        let n = d[5] as usize;
                        for k in 0..n {
                            let o = 6 + k * 3;
                            if o + 3 <= len && d[o] == DESC_HID_REPORT {
                                itf.hid_report_len = Some(u16::from_le_bytes([d[o + 1], d[o + 2]]));
                            }
                        }
                    }
                }
                _ => {}
            }
            i += len;
        }
        Some(cfg)
    }
}

/// UTF-16LE string descriptor → String (non-ASCII replaced by '?').
pub fn parse_string(b: &[u8]) -> Option<alloc::string::String> {
    if b.len() < 2 || b[1] != DESC_STRING {
        return None;
    }
    let len = (b[0] as usize).min(b.len());
    Some(
        b[2..len]
            .chunks_exact(2)
            .map(|c| {
                let u = u16::from_le_bytes([c[0], c[1]]);
                if (0x20..0x7F).contains(&u) { u as u8 as char } else { '?' }
            })
            .collect(),
    )
}
