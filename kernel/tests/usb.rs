//! xHCI + USB enumeration tests (Phase 3b). QEMU attaches (xtask
//! `qemu_devices_for("usb")`): usb-kbd on port 1, usb-mouse on 2, usb-tablet
//! on 3, usb-hub on 4 with a usb-kbd behind hub port 1.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use kernel::kprintln;
use kernel::usb::desc::{CLASS_HID, CLASS_HUB, ConfigDesc, DeviceDesc, parse_string};
use kernel::usb::{self, xhci};

kernel::test_entry!(test_main);

fn find(product: &str, behind_hub: bool) -> xhci::UsbDevice {
    usb::devices()
        .into_iter()
        .map(|(_, d)| d)
        .find(|d| d.product.as_deref() == Some(product) && (d.path.is_empty() != behind_hub))
        .unwrap_or_else(|| panic!("no \"{product}\" ({}) found", if behind_hub { "behind the hub" } else { "on a root port" }))
}

#[test_case]
fn controller_started() {
    let c = usb::controllers();
    assert_eq!(c.len(), 1, "expected exactly QEMU's qemu-xhci");
    let x = c[0];
    assert!(x.version >= 0x100, "version {:#x}", x.version);
    assert!(x.max_ports >= 4 && x.max_slots >= 8);
    kprintln!("usb: {} ports, {} slots, handoff: {}", x.max_ports, x.max_slots, x.handoff);
}

#[test_case]
fn all_qemu_devices_enumerated() {
    let all = usb::devices();
    for (_, d) in &all {
        kprintln!("usb: port {} path {:?} {:04x}:{:04x} {:?}", d.root_port, d.path, d.desc.vendor, d.desc.product, d.product);
    }
    assert_eq!(all.len(), 5, "keyboard, mouse, tablet, hub, keyboard behind the hub");
    let kbd = find("QEMU USB Keyboard", false);
    let mouse = find("QEMU USB Mouse", false);
    let tablet = find("QEMU USB Tablet", false);
    let behind = find("QEMU USB Keyboard", true);
    assert_eq!((kbd.desc.vendor, mouse.desc.vendor, tablet.desc.vendor), (0x0627, 0x0627, 0x0627));
    assert_eq!(behind.path.len(), 1, "keyboard should hang one hub level deep");
    // QEMU's HID devices attach to xHCI as USB 2 devices (high speed on root ports).
    for d in [&kbd, &mouse, &tablet] {
        assert!(matches!(d.speed, xhci::SPEED_LOW | xhci::SPEED_FULL | xhci::SPEED_HIGH), "{:?} speed {}", d.product, d.speed);
    }
    // Behind QEMU's full-speed hub a device can't be faster than full speed.
    assert!(matches!(behind.speed, xhci::SPEED_LOW | xhci::SPEED_FULL), "speed {} behind a full-speed hub", behind.speed);
}

#[test_case]
fn hub_was_configured_and_its_device_routed() {
    let hub = usb::devices().into_iter().map(|(_, d)| d).find(|d| d.desc.class == CLASS_HUB).expect("no hub");
    let ports = hub.hub_ports.expect("hub not configured");
    assert!(ports >= 1, "hub reports {ports} ports");
    let behind = find("QEMU USB Keyboard", true);
    assert_eq!(behind.root_port, hub.root_port, "device behind the hub must share the hub's root port");
    assert_eq!(behind.route & 0xF, behind.path[0] as u32, "route string nibble = hub port");
    assert_ne!(behind.slot, hub.slot);
}

#[test_case]
fn hid_interfaces_have_interrupt_in_endpoints_and_report_descriptors() {
    for name in ["QEMU USB Keyboard", "QEMU USB Mouse", "QEMU USB Tablet"] {
        let d = find(name, false);
        let itf = d.config.interfaces.iter().find(|i| i.class == CLASS_HID).unwrap_or_else(|| panic!("{name}: no HID interface"));
        let ep = itf.endpoints.iter().find(|e| e.kind == 3 && e.is_in()).unwrap_or_else(|| panic!("{name}: no interrupt IN endpoint"));
        assert!(ep.max_packet > 0 && ep.interval > 0);
        assert!(itf.hid_report_len.unwrap_or(0) > 0, "{name}: no report descriptor length");
    }
}

#[test_case]
fn control_transfers_work_after_enumeration() {
    let c = usb::controllers()[0];
    let kbd = find("QEMU USB Keyboard", false);
    // GET_STATUS (device): 2 bytes.
    let mut st = [0xFFu8; 2];
    c.control(kbd.slot, 0x80, 0, 0, 0, Some(&mut st), false).expect("GET_STATUS");
    assert_eq!(st[1], 0, "reserved bits of the device status must be 0");
    // GET_CONFIGURATION: the value we set.
    let mut cfg = [0u8; 1];
    c.control(kbd.slot, 0x80, 8, 0, 0, Some(&mut cfg), false).expect("GET_CONFIGURATION");
    assert_eq!(cfg[0], kbd.config.value);
}

// Descriptor parsing (no hardware).

#[test_case]
fn parses_a_boot_keyboard_configuration() {
    #[rustfmt::skip]
    let cfg = [
        9, 2, 34, 0, 1, 1, 0, 0xA0, 50,           // config: total 34, 1 interface, value 1, 100 mA
        9, 4, 0, 0, 1, 3, 1, 1, 0,                // interface 0: HID, boot, keyboard
        9, 0x21, 0x11, 0x01, 0, 1, 0x22, 63, 0,   // HID: one report descriptor, 63 bytes
        7, 5, 0x81, 3, 8, 0, 10,                  // endpoint 1 IN, interrupt, 8 bytes, 10 ms
    ];
    let c = ConfigDesc::parse(&cfg).unwrap();
    assert_eq!((c.value, c.max_power_ma, c.interfaces.len()), (1, 100, 1));
    let i = &c.interfaces[0];
    assert_eq!((i.class, i.subclass, i.protocol, i.hid_report_len), (3, 1, 1, Some(63)));
    assert_eq!(i.endpoints[0].address, 0x81);
    assert_eq!((i.endpoints[0].kind, i.endpoints[0].max_packet, i.endpoints[0].interval), (3, 8, 10));
}

#[test_case]
fn malformed_descriptors_are_rejected_safely() {
    assert!(DeviceDesc::parse(&[18, 1, 0]).is_none());
    // A zero-length descriptor inside a config set must stop the walk, not loop or overrun.
    let bad = [9, 2, 20, 0, 1, 1, 0, 0x80, 50, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let c = ConfigDesc::parse(&bad).unwrap();
    assert!(c.interfaces.is_empty());
    assert_eq!(parse_string(&[8, 3, b'Q', 0, b'E', 0, b'M', 0]).as_deref(), Some("QEM"));
}
