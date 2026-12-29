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

/// `/real` reads its disks on another CPU (`fs/realfs.rs`) while VICE's CPU uses USB as well (input in the timer
/// tick, the log's stick): control transfers to two devices from two CPUs at the same time, and each gets its own
/// answers.
#[test_case]
fn control_transfers_from_two_cpus_at_once() {
    use core::sync::atomic::{AtomicU32, Ordering};
    const EACH: u32 = 400;
    static DONE: AtomicU32 = AtomicU32::new(0);
    static WRONG: AtomicU32 = AtomicU32::new(0);
    let c = usb::controllers()[0];
    let kbd = find("QEMU USB Keyboard", false);
    let mouse = find("QEMU USB Mouse", false);
    let other = (1..kernel::percpu::count()).rev().find(|&i| kernel::percpu::cpu(i).is_some_and(|c| c.online.load(Ordering::Relaxed))).expect("a second CPU");
    let (slot, value) = (mouse.slot, mouse.config.value);
    kernel::smp::spawn_on(other, move || {
        for _ in 0..EACH {
            let mut cfg = [0u8; 1];
            if c.control(slot, 0x80, 8, 0, 0, Some(&mut cfg), false) != Ok(1) || cfg[0] != value {
                WRONG.fetch_add(1, Ordering::Relaxed);
            }
            DONE.fetch_add(1, Ordering::Relaxed);
        }
    });
    let mut together = 0;
    for _ in 0..EACH {
        let mut cfg = [0u8; 1];
        c.control(kbd.slot, 0x80, 8, 0, 0, Some(&mut cfg), false).expect("GET_CONFIGURATION on the boot CPU");
        assert_eq!(cfg[0], kbd.config.value);
        together += (DONE.load(Ordering::Relaxed) < EACH) as u32;
    }
    let t0 = kernel::time::now_ns();
    while DONE.load(Ordering::Relaxed) < EACH {
        assert!(kernel::time::now_ns() - t0 < 10_000_000_000, "the other CPU did {} of {EACH} transfers", DONE.load(Ordering::Relaxed));
        core::hint::spin_loop();
    }
    assert_eq!(WRONG.load(Ordering::Relaxed), 0, "transfers on CPU {other} that failed or got another device's answer");
    kernel::kprintln!("usb: {EACH} control transfers on each of two CPUs; {together} of the boot CPU's ran while CPU {other} was at it");
    assert!(together > 0, "the two CPUs were never at it together: this test shows nothing");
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

/// The storage test hang of 2026-12-06: `xhci::wait` held the completion
/// table on the boot CPU when the 1 kHz timer's `usb::poll` wanted it, and
/// the CPU waited for itself. The table is now an `IrqMutex`: interrupts are
/// off while it is held, and the timer catches up after.
#[test_case]
fn timer_polling_while_the_completion_table_is_held() {
    assert_eq!(kernel::percpu::current().index, 0, "must run on the CPU whose timer polls USB");
    assert!(x86_64::instructions::interrupts::are_enabled(), "the test needs the timer running");
    let x = usb::controllers()[0];
    let (code, on) = x.noop_while_completions_held(20).expect("No-Op command");
    assert_eq!(code, xhci::CC_SUCCESS);
    assert!(!on, "interrupts were on while the completion table was held");
    assert!(x86_64::instructions::interrupts::are_enabled(), "interrupts not back on after the lock");
    kprintln!("usb: No-Op completed after holding the completion table for 20 ms with interrupts off");
}

#[test_case]
fn irq_mutex_turns_interrupts_off_and_back_on() {
    use kernel::sync::IrqMutex;
    use x86_64::instructions::interrupts;
    static M: IrqMutex<u32> = IrqMutex::new(0);
    assert!(interrupts::are_enabled());
    {
        let mut g = M.lock();
        *g += 1;
        assert!(!interrupts::are_enabled());
        assert!(M.try_lock().is_none());
        assert!(!interrupts::are_enabled(), "a failed try_lock turned interrupts on");
    }
    assert!(interrupts::are_enabled());
    // Taken where interrupts are already off: stays off after.
    interrupts::without_interrupts(|| {
        drop(M.lock());
        assert!(!interrupts::are_enabled());
    });
    assert!(interrupts::are_enabled());
    assert_eq!(*M.lock(), 1);
}
