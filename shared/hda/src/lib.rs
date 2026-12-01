//! Intel High Definition Audio, the codec side (Phase 6, ADR 0015): verb
//! encoding, the widget graph of a codec, choosing output paths from the jacks
//! to a DAC, the verbs that switch those paths on, stream formats, and a test
//! tone generator. Pure logic: the kernel's HDA driver reads the graph from
//! real codecs and sends the verbs; the host tests use modelled codecs.
//!
//! References: Intel "High Definition Audio Specification" rev. 1.0a (2010):
//! §7.3 verbs and parameters, §7.3.3.31 configuration default, §3.7.1 stream
//! format.

#![no_std]

extern crate alloc;

pub mod tone;

use alloc::vec::Vec;

// ------------------------------------------------------------------ verbs

/// A 12-bit verb with an 8-bit payload (most Get/Set verbs).
pub fn verb(cad: u8, nid: u16, verb12: u16, payload: u8) -> u32 {
    (cad as u32 & 0xF) << 28 | (nid as u32 & 0xFF) << 20 | (verb12 as u32 & 0xFFF) << 8 | payload as u32
}

/// A 4-bit verb with a 16-bit payload (converter format, amplifier gain/mute).
pub fn verb4(cad: u8, nid: u16, verb4: u8, payload: u16) -> u32 {
    (cad as u32 & 0xF) << 28 | (nid as u32 & 0xFF) << 20 | (verb4 as u32 & 0xF) << 16 | payload as u32
}

pub const GET_PARAMETER: u16 = 0xF00;
pub const GET_CONN_SELECT: u16 = 0xF01;
pub const GET_CONN_LIST: u16 = 0xF02;
pub const GET_PIN_SENSE: u16 = 0xF09;
pub const GET_CONFIG_DEFAULT: u16 = 0xF1C;
pub const SET_CONN_SELECT: u16 = 0x701;
pub const SET_POWER_STATE: u16 = 0x705;
pub const SET_STREAM_CHANNEL: u16 = 0x706;
pub const SET_PIN_CONTROL: u16 = 0x707;
pub const SET_EAPD_BTL: u16 = 0x70C;
pub const SET_AFG_RESET: u16 = 0x7FF;
/// 4-bit verbs.
pub const SET_FORMAT: u8 = 0x2;
pub const SET_AMP: u8 = 0x3;

pub const PARAM_VENDOR_ID: u8 = 0x00;
pub const PARAM_REVISION: u8 = 0x02;
pub const PARAM_NODE_COUNT: u8 = 0x04;
pub const PARAM_FG_TYPE: u8 = 0x05;
pub const PARAM_WIDGET_CAPS: u8 = 0x09;
pub const PARAM_PCM: u8 = 0x0A;
pub const PARAM_PIN_CAPS: u8 = 0x0C;
pub const PARAM_AMP_IN: u8 = 0x0D;
pub const PARAM_CONN_LEN: u8 = 0x0E;
pub const PARAM_AMP_OUT: u8 = 0x12;

// ------------------------------------------------------------------ widgets

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Output,
    Input,
    Mixer,
    Selector,
    Pin,
    Power,
    VolumeKnob,
    Beep,
    Other(u8),
}

impl Kind {
    pub fn from_caps(caps: u32) -> Kind {
        match (caps >> 20) & 0xF {
            0 => Kind::Output,
            1 => Kind::Input,
            2 => Kind::Mixer,
            3 => Kind::Selector,
            4 => Kind::Pin,
            5 => Kind::Power,
            6 => Kind::VolumeKnob,
            7 => Kind::Beep,
            t => Kind::Other(t as u8),
        }
    }
}

// Audio widget capabilities (parameter 0x09).
pub const WCAP_STEREO: u32 = 1 << 0;
pub const WCAP_IN_AMP: u32 = 1 << 1;
pub const WCAP_OUT_AMP: u32 = 1 << 2;
pub const WCAP_AMP_OVERRIDE: u32 = 1 << 3;
pub const WCAP_CONN_LIST: u32 = 1 << 8;
pub const WCAP_DIGITAL: u32 = 1 << 9;
pub const WCAP_POWER: u32 = 1 << 10;
// Pin capabilities (parameter 0x0C).
pub const PINCAP_HP_DRIVE: u32 = 1 << 3;
pub const PINCAP_OUTPUT: u32 = 1 << 4;
pub const PINCAP_EAPD: u32 = 1 << 16;
// Pin widget control (verb 0x707).
pub const PINCTL_OUT: u8 = 1 << 6;
pub const PINCTL_HP: u8 = 1 << 7;

/// Default device (configuration default bits 23:20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    LineOut,
    Speaker,
    HeadphoneOut,
    Cd,
    SpdifOut,
    DigitalOtherOut,
    ModemLine,
    ModemHandset,
    LineIn,
    Aux,
    MicIn,
    Telephony,
    SpdifIn,
    DigitalOtherIn,
    Reserved,
    Other,
}

/// A widget as read from the codec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Widget {
    pub nid: u16,
    /// Audio widget capabilities (parameter 0x09).
    pub caps: u32,
    /// Pin capabilities (pins only).
    pub pin_caps: u32,
    /// Configuration default (pins only, verb 0xF1C).
    pub config: u32,
    /// Connection list (inputs), expanded.
    pub conns: Vec<u16>,
    /// Amplifier capabilities: the widget's own if it overrides, else the AFG's.
    pub amp_in: u32,
    pub amp_out: u32,
}

impl Widget {
    pub fn kind(&self) -> Kind {
        Kind::from_caps(self.caps)
    }
    pub fn digital(&self) -> bool {
        self.caps & WCAP_DIGITAL != 0
    }
    /// 0 jack, 1 nothing attached, 2 fixed (built-in), 3 both.
    pub fn connectivity(&self) -> u8 {
        (self.config >> 30) as u8
    }
    pub fn device(&self) -> Device {
        use Device::*;
        [
            LineOut,
            Speaker,
            HeadphoneOut,
            Cd,
            SpdifOut,
            DigitalOtherOut,
            ModemLine,
            ModemHandset,
            LineIn,
            Aux,
            MicIn,
            Telephony,
            SpdifIn,
            DigitalOtherIn,
            Reserved,
            Other,
        ][((self.config >> 20) & 0xF) as usize]
    }
}

/// Entries per Get Connection List Entry response: 4 short (8-bit) or 2 long.
pub fn conn_entries_per_response(long: bool) -> usize {
    if long { 2 } else { 4 }
}

/// Decodes the first `entries` entries of one Get Connection List Entry
/// response into `out`, expanding ranges. `long`: 16-bit entries. (The
/// connection list length counts entries; a range is one entry.)
pub fn push_conn_entries(resp: u32, long: bool, entries: usize, out: &mut Vec<u16>) {
    let (n, bits) = if long { (2, 16) } else { (4, 8) };
    let range_bit = 1u32 << (bits - 1);
    let mask = range_bit - 1;
    for i in 0..n.min(entries) {
        let e = (resp >> (i * bits)) & ((1 << bits) - 1);
        let nid = (e & mask) as u16;
        if e & range_bit != 0
            && let Some(&prev) = out.last()
        {
            // A range: every NID after the previous entry up to this one.
            for x in prev + 1..=nid.min(prev + 256) {
                out.push(x);
            }
            continue;
        }
        out.push(nid);
    }
}

/// An audio function group with its widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Codec {
    pub addr: u8,
    pub vendor: u32,
    pub afg: u16,
    pub widgets: Vec<Widget>,
}

impl Codec {
    pub fn widget(&self, nid: u16) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.nid == nid)
    }
}

// ------------------------------------------------------------------ output paths

/// One output: a pin, the chain of widgets to a DAC, and which input each
/// widget uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub pin: u16,
    pub device: Device,
    /// From the pin to the DAC: (nid, index of the connection taken). The DAC
    /// is last, with index 0.
    pub hops: Vec<(u16, usize)>,
}

impl Path {
    pub fn dac(&self) -> u16 {
        self.hops.last().unwrap().0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Plan {
    /// Line out first, then speaker, then headphones.
    pub paths: Vec<Path>,
    /// Pins that could output but were left out, with the reason.
    pub skipped: Vec<(u16, &'static str)>,
}

impl Plan {
    /// The DACs used (each once).
    pub fn dacs(&self) -> Vec<u16> {
        let mut v: Vec<u16> = self.paths.iter().map(|p| p.dac()).collect();
        v.sort();
        v.dedup();
        v
    }
}

fn priority(d: Device) -> Option<u8> {
    match d {
        Device::LineOut => Some(0),
        Device::Speaker => Some(1),
        Device::HeadphoneOut => Some(2),
        _ => None,
    }
}

/// Depth-first search from `nid` to an analog DAC. Widgets in `avoid`
/// (already on another path as a selector set differently) aren't reused.
fn find_dac(c: &Codec, nid: u16, depth: usize, seen: &mut Vec<u16>) -> Option<Vec<(u16, usize)>> {
    if depth > 8 || seen.contains(&nid) {
        return None;
    }
    let w = c.widget(nid)?;
    seen.push(nid);
    let r = match w.kind() {
        Kind::Output if !w.digital() => Some(alloc::vec![(nid, 0)]),
        Kind::Output => None,
        Kind::Pin | Kind::Mixer | Kind::Selector => {
            // Prefer a direct DAC connection, then anything else.
            let mut order: Vec<usize> = (0..w.conns.len()).collect();
            order.sort_by_key(|&i| c.widget(w.conns[i]).map_or(9, |x| if x.kind() == Kind::Output { 0 } else { 1 }));
            order.into_iter().find_map(|i| {
                let mut rest = find_dac(c, w.conns[i], depth + 1, seen)?;
                rest.insert(0, (nid, i));
                Some(rest)
            })
        }
        _ => None,
    };
    seen.pop();
    r
}

/// Chooses the outputs to play on: every analog pin that can output and is
/// marked line out, speaker or headphones (and not "nothing attached"), each
/// with a path to an analog DAC. All of them play the same stream, so there
/// is sound without jack detection, wherever the user plugged in.
pub fn plan_outputs(c: &Codec) -> Plan {
    let mut plan = Plan::default();
    let mut pins: Vec<&Widget> = c.widgets.iter().filter(|w| w.kind() == Kind::Pin && w.pin_caps & PINCAP_OUTPUT != 0).collect();
    pins.sort_by_key(|w| (priority(w.device()).unwrap_or(9), w.nid));
    for p in pins {
        if p.digital() {
            plan.skipped.push((p.nid, "digital (HDMI/S/PDIF) output"));
            continue;
        }
        if p.connectivity() == 1 {
            plan.skipped.push((p.nid, "nothing attached (configuration default)"));
            continue;
        }
        if priority(p.device()).is_none() {
            plan.skipped.push((p.nid, "not a line/speaker/headphone output"));
            continue;
        }
        let mut seen = Vec::new();
        match find_dac(c, p.nid, 0, &mut seen) {
            // A selector set differently for an earlier path would cut that
            // path: don't share selectors (mixers can be shared).
            Some(hops)
                if !plan.paths.iter().any(|q| {
                    q.hops.iter().any(|&(n, i)| {
                        hops.iter().any(|&(m, j)| m == n && i != j && c.widget(n).is_some_and(|w| w.kind() == Kind::Selector))
                    })
                }) =>
            {
                plan.paths.push(Path { pin: p.nid, device: p.device(), hops })
            }
            Some(_) => plan.skipped.push((p.nid, "path conflicts with an earlier output")),
            None => plan.skipped.push((p.nid, "no path to an analog DAC")),
        }
    }
    plan
}

/// Gain step that is 0 dB (the "offset" field), and whether there is a mute.
fn amp_0db(caps: u32) -> u16 {
    (caps & 0x7F) as u16
}

/// The verbs that switch the plan's outputs on for stream `tag` in `format`:
/// power, converter stream + format, connection selects, amplifiers unmuted at
/// 0 dB along every path, pin output (+ headphone drive), external amplifier
/// (EAPD). Returned as (nid, verb) in sending order.
pub fn setup_verbs(c: &Codec, plan: &Plan, tag: u8, format: u16) -> Vec<u32> {
    let a = c.addr;
    let mut v = Vec::new();
    let mut done: Vec<(u16, u32)> = Vec::new();
    let mut push = |x: u32, v: &mut Vec<u32>| {
        let key = ((x >> 20) as u16 & 0xFF, x & 0xFFFFF);
        if !done.contains(&key) {
            done.push(key);
            v.push(x);
        }
    };
    push(verb(a, c.afg, SET_POWER_STATE, 0), &mut v);
    for p in &plan.paths {
        for &(nid, idx) in &p.hops {
            let Some(w) = c.widget(nid) else { continue };
            if w.caps & WCAP_POWER != 0 {
                push(verb(a, nid, SET_POWER_STATE, 0), &mut v);
            }
            match w.kind() {
                Kind::Output => {
                    push(verb(a, nid, SET_STREAM_CHANNEL, tag << 4), &mut v);
                    push(verb4(a, nid, SET_FORMAT, format), &mut v);
                }
                Kind::Pin | Kind::Selector if w.conns.len() > 1 => push(verb(a, nid, SET_CONN_SELECT, idx as u8), &mut v),
                Kind::Mixer if w.caps & WCAP_IN_AMP != 0 => {
                    // Input amp of the connection used: unmute at 0 dB (both channels).
                    push(verb4(a, nid, SET_AMP, 0x7000 | (idx as u16) << 8 | amp_0db(w.amp_in)), &mut v)
                }
                _ => {}
            }
            if w.caps & WCAP_OUT_AMP != 0 {
                push(verb4(a, nid, SET_AMP, 0xB000 | amp_0db(w.amp_out)), &mut v);
            }
        }
        let pin = c.widget(p.pin).unwrap();
        let hp = p.device == Device::HeadphoneOut && pin.pin_caps & PINCAP_HP_DRIVE != 0;
        push(verb(a, p.pin, SET_PIN_CONTROL, PINCTL_OUT | if hp { PINCTL_HP } else { 0 }), &mut v);
        if pin.pin_caps & PINCAP_EAPD != 0 {
            push(verb(a, p.pin, SET_EAPD_BTL, 0x02), &mut v);
        }
    }
    v
}

// ------------------------------------------------------------------ formats

/// Stream format (HDA §3.7.1) for 16-bit PCM: Some for the rates derived from
/// 48 kHz and 44.1 kHz base rates that VICE uses.
pub fn format(rate: u32, channels: u8) -> Option<u16> {
    let (base, mult, div) = match rate {
        48000 => (0, 0, 0),
        44100 => (1, 0, 0),
        96000 => (0, 1, 0),
        88200 => (1, 1, 0),
        32000 => (0, 1, 2), // 48k * 2 / 3
        24000 => (0, 0, 1),
        22050 => (1, 0, 1),
        _ => return None,
    };
    if !(1..=16).contains(&channels) {
        return None;
    }
    Some(base << 14 | mult << 11 | div << 8 | 1 << 4 | (channels as u16 - 1))
}

#[cfg(test)]
mod tests;
