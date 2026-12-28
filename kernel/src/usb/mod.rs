//! USB (Phase 3): xHCI host controllers, device enumeration, hubs. HID drivers
//! (keyboard, mouse, gamepads) build on this in Phase 3c.

pub mod cdc_net;
pub mod desc;
pub mod hid;
pub mod hidparse;
pub mod iec;
pub mod msc;
pub mod xhci;

use alloc::vec::Vec;

use spin::Once;

use crate::{kprintln, pci};

static CONTROLLERS: Once<Vec<&'static xhci::Controller>> = Once::new();

/// Find and start every xHCI controller (PCI class 0C/03, prog-if 30) and
/// enumerate what's attached. A controller that fails is reported and skipped.
pub fn init() {
    CONTROLLERS.call_once(|| {
        let mut v = Vec::new();
        for d in pci::devices().iter().filter(|d| d.class == 0x0C && d.subclass == 0x03 && d.prog_if == 0x30) {
            match xhci::init_controller(d) {
                Ok(c) => v.push(c),
                Err(e) => kprintln!("usb: xhci {d}: {e}"),
            }
        }
        v
    });
    hid::attach_all();
    iec::attach_all();
}

pub fn controllers() -> &'static [&'static xhci::Controller] {
    CONTROLLERS.get().map_or(&[], |v| v.as_slice())
}

/// Process controller events (called from the boot CPU's 1 kHz timer tick).
pub fn poll() {
    for c in controllers() {
        c.process_events();
    }
}

/// All enumerated devices: (controller index, device).
pub fn devices() -> Vec<(usize, xhci::UsbDevice)> {
    let mut v = Vec::new();
    for (i, c) in controllers().iter().enumerate() {
        for d in c.devices.lock().iter() {
            v.push((i, d.clone()));
        }
    }
    v
}

pub fn report() {
    if controllers().is_empty() {
        kprintln!("usb: no xHCI controller");
    }
    for (i, c) in controllers().iter().enumerate() {
        kprintln!(
            "usb.xhci{i}: {} version {:x}.{:02x}, {} ports, {} slots, BIOS handoff: {}",
            c.pci,
            c.version >> 8,
            c.version & 0xFF,
            c.max_ports,
            c.max_slots,
            c.handoff
        );
    }
    hid::report();
    for (i, d) in devices() {
        let mut path = alloc::format!("{}", d.root_port);
        for p in &d.path {
            path.push_str(&alloc::format!(".{p}"));
        }
        let classes: Vec<u8> = d.config.interfaces.iter().map(|f| f.class).collect();
        kprintln!(
            "usb.dev: xhci{i} port {path} slot {} {} speed {:04x}:{:04x} class {:02x} interfaces {classes:02x?}{} \"{}\"",
            d.slot,
            xhci::speed_name(d.speed),
            d.desc.vendor,
            d.desc.product,
            d.desc.class,
            d.hub_ports.map_or(alloc::string::String::new(), |n| alloc::format!(" hub {n} ports")),
            d.product.as_deref().unwrap_or("?")
        );
    }
}
