//! `/config/network.conf`: the network settings the settings menu writes
//! (Network → Address from / Static address / Gateway / DNS servers → Save),
//! read once at the network step of the boot. A `net=static:` word on the
//! kernel command line wins over the file (tests, owner overrides).
//!
//! ```text
//! # VICEBOOT network settings (settings menu: Network). Read at start.
//! mode=static
//! address=192.168.1.50/24
//! gateway=192.168.1.1
//! dns=192.168.1.1 1.1.1.1
//! ```
//!
//! `mode=dhcp` (the default without a file) ignores the other keys, so the
//! menu keeps the static values when switching back. Keys are case-
//! insensitive, `#` starts a comment, DNS servers are separated by spaces or
//! commas, unknown keys are reported and ignored (newer files on an older
//! kernel). A file that can't be used is reported, and DHCP runs instead.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use smoltcp::wire::{Ipv4Address, Ipv4Cidr};

pub const PATH: &str = "/config/network.conf";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Dhcp,
    Static { address: Ipv4Cidr, gateway: Option<Ipv4Address>, dns: Vec<Ipv4Address> },
}

/// The parsed file and the keys it had that this kernel doesn't know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub setting: Setting,
    pub unknown: Vec<String>,
}

pub fn parse(text: &str) -> Result<Parsed, String> {
    let mut mode = None;
    let (mut address, mut gateway, mut dns) = (None, None, Vec::new());
    let mut unknown = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: no key=value: {line:?}", n + 1));
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        match key.as_str() {
            "mode" => {
                mode = Some(match value.to_ascii_lowercase().as_str() {
                    "dhcp" => false,
                    "static" => true,
                    _ => return Err(format!("line {}: mode must be dhcp or static, not {value:?}", n + 1)),
                })
            }
            "address" => address = Some(value),
            "gateway" => gateway = if value.is_empty() { None } else { Some(value) },
            "dns" => dns = value.split([' ', ',', '\t']).filter(|d| !d.is_empty()).collect(),
            _ => unknown.push(key),
        }
    }
    let setting = match mode {
        None => return Err("no mode= line".into()),
        Some(false) => Setting::Dhcp,
        Some(true) => {
            let a = address.filter(|a| !a.is_empty()).ok_or("mode=static without an address= line")?;
            let (ip, prefix) = a.split_once('/').ok_or_else(|| format!("address {a:?} lacks /prefix (e.g. 192.168.1.50/24)"))?;
            let ip: Ipv4Address = ip.trim().parse().map_err(|_| format!("address {a:?} is not an IPv4 address"))?;
            let prefix: u8 = prefix.trim().parse().ok().filter(|&p| (1..=32).contains(&p)).ok_or_else(|| format!("prefix in {a:?} must be 1-32"))?;
            let gateway = match gateway {
                Some(g) => Some(g.parse().map_err(|_| format!("gateway {g:?} is not an IPv4 address"))?),
                None => None,
            };
            let dns = dns.iter().map(|d| d.parse().map_err(|_| format!("DNS server {d:?} is not an IPv4 address"))).collect::<Result<Vec<_>, String>>()?;
            Setting::Static { address: Ipv4Cidr::new(ip, prefix), gateway, dns }
        }
    };
    Ok(Parsed { setting, unknown })
}

/// The file's setting, if there is a usable one; logs what it found.
pub fn load() -> Option<Setting> {
    let data = crate::fs::read(PATH).ok()?;
    let text = String::from_utf8_lossy(&data);
    match parse(&text) {
        Ok(p) => {
            if !p.unknown.is_empty() {
                crate::kprintln!("net.conf: {PATH}: unknown keys ignored: {}", p.unknown.join(" "));
            }
            Some(p.setting)
        }
        Err(e) => {
            crate::kprintln!("net.conf: {PATH} not used ({e}): DHCP");
            None
        }
    }
}
