extern crate std;

use super::*;
use alloc::vec;

const OUT_AMP_CAPS: u32 = 0x8000_0000 | (0x05 << 16) | (0x57 << 8) | 0x57; // mute, step, 87 steps, 0 dB at 87
const IN_AMP_CAPS: u32 = 0x8000_0000 | (0x05 << 16) | (0x1F << 8) | 0x17;

fn w(nid: u16, kind: u32, caps: u32, conns: &[u16]) -> Widget {
    Widget { nid, caps: kind << 20 | caps | if conns.is_empty() { 0 } else { WCAP_CONN_LIST }, pin_caps: 0, config: 0, conns: conns.to_vec(), amp_in: IN_AMP_CAPS, amp_out: OUT_AMP_CAPS }
}

fn pin(nid: u16, config: u32, pin_caps: u32, conns: &[u16]) -> Widget {
    Widget { pin_caps, config, ..w(nid, 4, WCAP_STEREO | WCAP_OUT_AMP, conns) }
}

/// QEMU's `hda-output`: one DAC, one line-out jack.
fn qemu_output() -> Codec {
    Codec {
        addr: 0,
        vendor: 0x1af4_0012,
        afg: 1,
        widgets: vec![w(2, 0, WCAP_STEREO | WCAP_OUT_AMP, &[]), pin(3, 0x0101_0010, PINCAP_OUTPUT, &[2])],
    }
}

/// Shaped like a Realtek ALC897 desktop codec (the desktop-orion's): two DACs
/// feeding mixers, line out and headphone jacks selecting a mixer, an unused
/// pin, a mic input and an S/PDIF output.
fn alc_like() -> Codec {
    Codec {
        addr: 0,
        vendor: 0x10ec_0897,
        afg: 1,
        widgets: vec![
            w(0x02, 0, WCAP_STEREO | WCAP_OUT_AMP, &[]),
            w(0x03, 0, WCAP_STEREO | WCAP_OUT_AMP, &[]),
            w(0x06, 0, WCAP_STEREO | WCAP_DIGITAL, &[]),
            w(0x0b, 2, WCAP_STEREO | WCAP_IN_AMP, &[0x18, 0x19]),
            w(0x0c, 2, WCAP_STEREO | WCAP_IN_AMP | WCAP_OUT_AMP, &[0x02, 0x0b]),
            w(0x0d, 2, WCAP_STEREO | WCAP_IN_AMP | WCAP_OUT_AMP, &[0x03, 0x0b]),
            pin(0x14, 0x0101_4010, PINCAP_OUTPUT | PINCAP_EAPD, &[0x0c, 0x0d]),
            pin(0x15, 0x4111_11f0, PINCAP_OUTPUT, &[0x0d]),
            pin(0x18, 0x01a1_9030, 0x20, &[]),
            pin(0x1b, 0x0221_4020, PINCAP_OUTPUT | PINCAP_HP_DRIVE | PINCAP_EAPD, &[0x0c, 0x0d]),
            Widget { caps: 4 << 20 | WCAP_DIGITAL | WCAP_CONN_LIST, ..pin(0x1e, 0x0145_6130, PINCAP_OUTPUT, &[0x06]) },
        ],
    }
}

#[test]
fn verb_encoding() {
    assert_eq!(verb(0, 1, GET_PARAMETER, PARAM_NODE_COUNT), 0x001F_0004);
    assert_eq!(verb(2, 0x1b, SET_PIN_CONTROL, PINCTL_OUT | PINCTL_HP), 0x21B7_07C0);
    assert_eq!(verb4(0, 0x02, SET_FORMAT, 0x0011), 0x0022_0011);
    assert_eq!(verb4(0, 0x0c, SET_AMP, 0xB057), 0x00C3_B057);
}

#[test]
fn stream_formats() {
    assert_eq!(format(48000, 2), Some(0x0011));
    assert_eq!(format(44100, 2), Some(0x4011));
    assert_eq!(format(96000, 2), Some(0x0811));
    assert_eq!(format(44100, 1), Some(0x4010));
    assert_eq!(format(12345, 2), None);
}

#[test]
fn connection_lists_with_ranges() {
    let mut v = Vec::new();
    // Short form: 0x02, 0x0b, then 0x0c..=0x0f as a range (range bit on 0x0f), 0x14.
    // List length 5 entries: 4 in the first response, 1 in the second.
    push_conn_entries(0x8F_0C_0B_02, false, 4, &mut v);
    push_conn_entries(0x00_00_00_14, false, 1, &mut v);
    assert_eq!(v, [0x02, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x14]);
    // The list length cuts off padding entries.
    let mut v = Vec::new();
    push_conn_entries(0x00_00_03_02, false, 2, &mut v);
    assert_eq!(v, [2, 3]);
    // Long form.
    let mut v = Vec::new();
    push_conn_entries(0x0120_0110, true, 2, &mut v);
    assert_eq!(v, [0x110, 0x120]);
}

#[test]
fn qemu_codec_plan() {
    let c = qemu_output();
    let p = plan_outputs(&c);
    assert_eq!(p.paths, [Path { pin: 3, device: Device::LineOut, hops: vec![(3, 0), (2, 0)] }]);
    assert_eq!(p.dacs(), [2]);
    let v = setup_verbs(&c, &p, 1, format(48000, 2).unwrap());
    assert_eq!(
        v,
        [
            verb(0, 1, SET_POWER_STATE, 0),
            verb4(0, 3, SET_AMP, 0xB057),
            verb(0, 2, SET_STREAM_CHANNEL, 0x10),
            verb4(0, 2, SET_FORMAT, 0x0011),
            verb4(0, 2, SET_AMP, 0xB057),
            verb(0, 3, SET_PIN_CONTROL, PINCTL_OUT),
        ]
    );
}

#[test]
fn desktop_codec_plan() {
    let c = alc_like();
    let p = plan_outputs(&c);
    // Line out first, then headphones; both through mixer 0x0c to DAC 0x02.
    assert_eq!(
        p.paths,
        [
            Path { pin: 0x14, device: Device::LineOut, hops: vec![(0x14, 0), (0x0c, 0), (0x02, 0)] },
            Path { pin: 0x1b, device: Device::HeadphoneOut, hops: vec![(0x1b, 0), (0x0c, 0), (0x02, 0)] },
        ]
    );
    let mut skipped = p.skipped.clone();
    skipped.sort();
    assert_eq!(skipped, [(0x15, "nothing attached (configuration default)"), (0x1e, "digital (HDMI/S/PDIF) output")]);
    let v = setup_verbs(&c, &p, 3, format(44100, 2).unwrap());
    for want in [
        verb(0, 0x14, SET_CONN_SELECT, 0),
        verb4(0, 0x0c, SET_AMP, 0x7017),                  // mixer input 0 unmuted at 0 dB
        verb(0, 0x02, SET_STREAM_CHANNEL, 0x30),          // stream 3, channel 0
        verb4(0, 0x02, SET_FORMAT, 0x4011),
        verb(0, 0x14, SET_PIN_CONTROL, PINCTL_OUT),
        verb(0, 0x14, SET_EAPD_BTL, 0x02),
        verb(0, 0x1b, SET_PIN_CONTROL, PINCTL_OUT | PINCTL_HP),
        verb(0, 0x1b, SET_EAPD_BTL, 0x02),
    ] {
        assert!(v.contains(&want), "missing {want:#010x} in {v:08x?}");
    }
    // Shared widgets are set up once.
    assert_eq!(v.iter().filter(|&&x| x == verb(0, 0x02, SET_STREAM_CHANNEL, 0x30)).count(), 1);
    // Nothing for the unused pin.
    assert!(!v.iter().any(|&x| (x >> 20) & 0xFF == 0x15));
}

#[test]
fn loops_and_selector_conflicts() {
    // Mixers that feed each other, and no DAC: must end, with no path.
    let c = Codec {
        addr: 0,
        vendor: 0,
        afg: 1,
        widgets: vec![w(0x10, 2, 0, &[0x11]), w(0x11, 2, 0, &[0x10]), pin(0x20, 0x0101_0010, PINCAP_OUTPUT, &[0x10])],
    };
    let p = plan_outputs(&c);
    assert!(p.paths.is_empty());
    assert_eq!(p.skipped, [(0x20, "no path to an analog DAC")]);
    // Two pins behind one selector that would need different inputs: only the first gets it.
    let c = Codec {
        addr: 0,
        vendor: 0,
        afg: 1,
        widgets: vec![
            w(0x02, 0, 0, &[]),
            w(0x03, 0, 0, &[]),
            w(0x0a, 3, 0, &[0x02, 0x03]),
            pin(0x20, 0x0101_0010, PINCAP_OUTPUT, &[0x0a]),
            w(0x0b, 3, 0, &[0x0a]), // a second selector reaching the first one
            pin(0x21, 0x0121_0020, PINCAP_OUTPUT | PINCAP_HP_DRIVE, &[0x0b]),
        ],
    };
    let p = plan_outputs(&c);
    assert_eq!(p.paths.len(), 2, "{p:?}"); // both use selector 0x0a input 0: no conflict
    assert_eq!(p.paths[1].hops, [(0x21, 0), (0x0b, 0), (0x0a, 0), (0x02, 0)]);
}

#[test]
fn tone_frequency_and_amplitude() {
    let mut s = tone::Sine::new(1000, 48000, 16384);
    let v: Vec<i16> = (0..48000).map(|_| s.next_sample()).collect();
    let crossings = v.windows(2).filter(|p| (p[0] < 0) != (p[1] < 0)).count();
    assert!((1999..=2001).contains(&crossings), "{crossings}");
    let peak = v.iter().map(|x| x.unsigned_abs()).max().unwrap();
    assert!((16380..=16384).contains(&peak), "{peak}");
    // A full cycle sums to ~0 (no DC offset).
    let sum: i64 = v[..48].iter().map(|&x| x as i64).sum();
    assert!(sum.abs() < 100, "{sum}");
    let mut st = [0i16; 8];
    tone::Sine::new(440, 44100, 1000).fill_stereo(&mut st);
    assert!(st.chunks(2).all(|f| f[0] == f[1]));
}

#[test]
fn path_descriptions() {
    let c = alc_like();
    let p = plan_outputs(&c);
    assert_eq!(p.paths[0].describe(&c), "DAC 0x02 -> Mixer 0x0c -> Pin 0x14 (Line Out)");
    assert_eq!(p.paths[1].describe(&c), "DAC 0x02 -> Mixer 0x0c -> Pin 0x1b (Headphone)");
    let q = qemu_output();
    assert_eq!(plan_outputs(&q).paths[0].describe(&q), "DAC 0x02 -> Pin 0x03 (Line Out)");
}

#[test]
fn volume_gain_steps() {
    // 1.5 dB steps, 0 dB at step 87: 48 dB = 32 steps.
    assert_eq!(volume_gain(OUT_AMP_CAPS, 100), 87);
    assert_eq!(volume_gain(OUT_AMP_CAPS, 50), 71);
    assert_eq!(volume_gain(OUT_AMP_CAPS, 1), 55);
    // QEMU's DAC amp: 1 dB steps, 74 steps, 0 dB at 74: 48 dB = 48 steps.
    let qemu = AMPCAP_MUTE | (3 << 16) | (74 << 8) | 74;
    assert_eq!(volume_gain(qemu, 100), 74);
    assert_eq!(volume_gain(qemu, 50), 50);
    // A range smaller than 48 dB: 1 % is the bottom step.
    let small = (0x1F << 16) | (3 << 8) | 3; // 8 dB steps, 0 dB at 3
    assert_eq!(volume_gain(small, 1), 0);
    assert_eq!(volume_gain(small, 100), 3);
}

#[test]
fn volume_amp_is_the_first_with_steps() {
    let c = alc_like();
    let p = plan_outputs(&c);
    let amps = p.paths[0].amps(&c);
    let order: Vec<(u16, bool)> = amps.iter().map(|a| (a.nid, a.output)).collect();
    assert_eq!(order, [(0x02, true), (0x0c, false), (0x0c, true), (0x14, true)]);
    assert_eq!(p.paths[0].volume_amp(&c).unwrap().nid, 0x02);
    // A DAC without gain steps: the mixer's input amp takes over.
    let mut c2 = alc_like();
    c2.widgets[0].amp_out = AMPCAP_MUTE;
    assert_eq!(plan_outputs(&c2).paths[0].volume_amp(&c2), Some(Amp { nid: 0x0c, output: false, index: 0, caps: IN_AMP_CAPS }));
}

#[test]
fn output_settings_verbs() {
    let c = alc_like();
    let p = plan_outputs(&c);
    // Defaults: everything at 0 dB, both pins on.
    let v = output_verbs(&c, &p, &OutputSettings::default());
    for want in [
        verb4(0, 0x02, SET_AMP, 0xB057),
        verb4(0, 0x0c, SET_AMP, 0x7017),
        verb(0, 0x14, SET_PIN_CONTROL, PINCTL_OUT),
        verb(0, 0x1b, SET_PIN_CONTROL, PINCTL_OUT | PINCTL_HP),
    ] {
        assert!(v.contains(&want), "missing {want:#010x} in {v:08x?}");
    }
    // Each amp/pin once.
    let mut keys: Vec<u32> = v.iter().map(|x| x & 0xFFFF_FF00).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), v.len(), "{v:08x?}");
    // Volume 50 %: only the DAC amp changes.
    let v = output_verbs(&c, &p, &OutputSettings { volume: 50, ..Default::default() });
    assert!(v.contains(&verb4(0, 0x02, SET_AMP, 0xB000 | 71)));
    assert!(v.contains(&verb4(0, 0x0c, SET_AMP, 0x7017)));
    // Mute: the DAC amp's mute bit, pins stay on.
    let v = output_verbs(&c, &p, &OutputSettings { mute: true, ..Default::default() });
    assert!(v.contains(&verb4(0, 0x02, SET_AMP, 0xB000 | AMP_MUTE | 0x57)));
    assert!(v.contains(&verb(0, 0x14, SET_PIN_CONTROL, PINCTL_OUT)));
    // Volume 0 is mute too.
    let v0 = output_verbs(&c, &p, &OutputSettings { volume: 0, ..Default::default() });
    assert!(v0.iter().any(|&x| x & 0xFFFF_FF00 == verb4(0, 0x02, SET_AMP, 0xB000) && x as u16 & AMP_MUTE != 0), "{v0:08x?}");
    // Only the headphones.
    let v = output_verbs(&c, &p, &OutputSettings { only: Some((0, 0x1b)), ..Default::default() });
    assert!(v.contains(&verb(0, 0x14, SET_PIN_CONTROL, 0)));
    assert!(v.contains(&verb(0, 0x1b, SET_PIN_CONTROL, PINCTL_OUT | PINCTL_HP)));
}

#[test]
fn mute_without_mute_capable_amps() {
    // No amp can mute: the pin's output is switched off instead.
    let mut c = qemu_output();
    for w in &mut c.widgets {
        w.amp_out &= !AMPCAP_MUTE;
    }
    let p = plan_outputs(&c);
    let v = output_verbs(&c, &p, &OutputSettings { mute: true, ..Default::default() });
    assert!(v.contains(&verb(0, 3, SET_PIN_CONTROL, 0)), "{v:08x?}");
    // The volume amp can't mute, but the pin's amp can: that one mutes.
    let mut c = qemu_output();
    c.widgets[0].amp_out &= !AMPCAP_MUTE;
    let v = output_verbs(&c, &p, &OutputSettings { mute: true, ..Default::default() });
    assert!(v.contains(&verb4(0, 3, SET_AMP, 0xB000 | AMP_MUTE | 0x57)), "{v:08x?}");
    assert!(v.contains(&verb(0, 3, SET_PIN_CONTROL, PINCTL_OUT)));
}

#[test]
fn saved_output_choice_from_another_pc() {
    let c = alc_like();
    let p = plan_outputs(&c);
    assert_eq!(resolve_only(Some((0, 0x1b)), [(&c, &p)].into_iter()), Some((0, 0x1b)));
    assert_eq!(resolve_only(Some((0, 0x15)), [(&c, &p)].into_iter()), None); // not a planned output
    assert_eq!(resolve_only(Some((2, 0x1b)), [(&c, &p)].into_iter()), None); // no such codec
    assert_eq!(resolve_only(None, [(&c, &p)].into_iter()), None);
}
