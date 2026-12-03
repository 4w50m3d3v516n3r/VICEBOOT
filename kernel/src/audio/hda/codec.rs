//! Reading a codec's audio function group into the shared model (`hda::Codec`):
//! root node, function group type, every widget's capabilities, pin
//! capabilities and configuration default, connection lists (short and long
//! form, ranges), amplifier capabilities. The output paths are then planned by
//! `hda::plan_outputs` (host-tested, ADR 0015).
//!
//! TODO(HDMI): digital pins (HDMI/DisplayPort/S/PDIF) are skipped by the plan.
//! HDMI output would need ELD reading (verb 0xF2F), the audio infoframe
//! (DIP verbs 0x730–0x731/0xF2D) and the converter channel count (0x72D).
//! Analog codecs are preferred today because only they get output paths.

use alloc::string::String;
use alloc::vec::Vec;

use super::Controller;
use crate::time;

/// Function group type of an audio function group (parameter 0x05, bits 7:0).
const FG_TYPE_AUDIO: u32 = 0x01;
/// Time a function group needs after its reset verb (spec: none given; 1 ms is safe).
const AFG_RESET_US: u64 = 1000;

/// Starting node and count from a Subordinate Node Count response.
fn node_range(resp: u32) -> core::ops::Range<u16> {
    let start = (resp >> 16) as u16 & 0xFF;
    start..start + (resp as u16 & 0xFF)
}

impl Controller {
    pub(super) fn param(&self, cad: u8, nid: u16, p: u8) -> Result<u32, String> {
        self.cmd(hda::verb(cad, nid, hda::GET_PARAMETER, p))
    }

    /// Reads a codec's audio function group (`None`: a modem-only codec).
    pub(super) fn read_codec(&self, cad: u8) -> Result<Option<hda::Codec>, String> {
        let vendor = self.param(cad, 0, hda::PARAM_VENDOR_ID)?;
        let nodes = self.param(cad, 0, hda::PARAM_NODE_COUNT)?;
        let Some(afg) = node_range(nodes).find(|&n| self.param(cad, n, hda::PARAM_FG_TYPE).is_ok_and(|t| t & 0xFF == FG_TYPE_AUDIO)) else {
            return Ok(None);
        };
        // Reset the function group to a known state, then power it up (D0).
        self.cmd(hda::verb(cad, afg, hda::SET_AFG_RESET, 0))?;
        time::busy_wait_us(AFG_RESET_US);
        self.cmd(hda::verb(cad, afg, hda::SET_POWER_STATE, 0))?;
        let (afg_in, afg_out) = (self.param(cad, afg, hda::PARAM_AMP_IN)?, self.param(cad, afg, hda::PARAM_AMP_OUT)?);
        let widget_nodes = self.param(cad, afg, hda::PARAM_NODE_COUNT)?;
        let mut widgets = Vec::new();
        for nid in node_range(widget_nodes) {
            let caps = self.param(cad, nid, hda::PARAM_WIDGET_CAPS)?;
            let kind = hda::Kind::from_caps(caps);
            let (mut pin_caps, mut config) = (0, 0);
            if kind == hda::Kind::Pin {
                pin_caps = self.param(cad, nid, hda::PARAM_PIN_CAPS)?;
                config = self.cmd(hda::verb(cad, nid, hda::GET_CONFIG_DEFAULT, 0))?;
            }
            let mut conns = Vec::new();
            if caps & hda::WCAP_CONN_LIST != 0 {
                let len = self.param(cad, nid, hda::PARAM_CONN_LEN)?;
                let long = len & hda::CONN_LEN_LONG != 0;
                let n = (len & hda::CONN_LEN_MASK) as usize;
                let per = hda::conn_entries_per_response(long);
                let mut i = 0;
                while i < n {
                    let r = self.cmd(hda::verb(cad, nid, hda::GET_CONN_LIST, i as u8))?;
                    hda::push_conn_entries(r, long, (n - i).min(per), &mut conns);
                    i += per;
                }
            }
            let over = caps & hda::WCAP_AMP_OVERRIDE != 0;
            let amp_in = if over && caps & hda::WCAP_IN_AMP != 0 { self.param(cad, nid, hda::PARAM_AMP_IN)? } else { afg_in };
            let amp_out = if over && caps & hda::WCAP_OUT_AMP != 0 { self.param(cad, nid, hda::PARAM_AMP_OUT)? } else { afg_out };
            widgets.push(hda::Widget { nid, caps, pin_caps, config, conns, amp_in, amp_out });
        }
        Ok(Some(hda::Codec { addr: cad, vendor, afg, widgets }))
    }
}
