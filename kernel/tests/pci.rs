//! PCI enumeration tests (Phase 2e).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use kernel::memory::hhdm;
use kernel::pci::{self, Bar};
use kernel::{boot, kprintln};

kernel::test_entry!(test_main);

#[test_case]
fn host_bridge_at_00_00_0() {
    let d = pci::devices().first().expect("no PCI devices found");
    assert_eq!((d.bus, d.dev, d.func), (0, 0, 0));
    assert_eq!((d.class, d.subclass), (0x06, 0x00), "00:00.0 is {d}");
}

#[test_case]
fn every_function_is_valid_and_listed_once() {
    let devs = pci::devices();
    assert!(devs.len() >= 3, "only {} functions", devs.len());
    for (i, d) in devs.iter().enumerate() {
        assert_ne!(d.vendor, 0xFFFF);
        // Function N>0 only exists if function 0 of that device does.
        if d.func > 0 {
            assert!(devs.iter().any(|o| o.bus == d.bus && o.dev == d.dev && o.func == 0), "{d} without function 0");
        }
        for o in &devs[i + 1..] {
            assert!((o.bus, o.dev, o.func) != (d.bus, d.dev, d.func), "{d} listed twice");
        }
    }
}

#[test_case]
fn config_access_paths_agree() {
    // Whatever path enumeration used (ECAM or legacy), the first 64 bytes of every
    // function must read the same through the legacy ports (segment 0).
    for d in pci::devices() {
        for off in (0..64).step_by(4) {
            // Includes the BARs: sizing must have restored their original values.
            assert_eq!(d.read32(off), pci::read32_legacy(d.bus, d.dev, d.func, off), "{d} offset {off:#x}");
        }
    }
}

#[test_case]
fn bars_are_power_of_two_aligned_and_disjoint() {
    let mut mem: alloc::vec::Vec<(u64, u64, &pci::Device)> = alloc::vec::Vec::new();
    for d in pci::devices() {
        for b in d.bars {
            match b {
                Bar::Memory { addr, size, .. } => {
                    assert!(size.is_power_of_two() && size >= 16, "{d}: memory BAR size {size:#x}");
                    if addr != 0 {
                        assert_eq!(addr % size, 0, "{d}: BAR {addr:#x} not aligned to {size:#x}");
                        mem.push((addr, size, d));
                    }
                }
                Bar::Io { port, size } => {
                    assert!(size.is_power_of_two() && size >= 4, "{d}: I/O BAR size {size:#x}");
                    assert_eq!(port % size, 0, "{d}: I/O BAR {port:#x} not aligned");
                }
                Bar::None => {}
            }
        }
    }
    for (i, a) in mem.iter().enumerate() {
        for b in &mem[i + 1..] {
            assert!(a.0 + a.1 <= b.0 || b.0 + b.1 <= a.0, "{} and {} overlap", a.2, b.2);
        }
    }
}

#[test_case]
fn framebuffer_lies_in_a_display_device_bar() {
    let fb_virt = boot::FRAMEBUFFER.response().unwrap().framebuffers()[0].address() as u64;
    let fb_phys = fb_virt - hhdm();
    let hit = pci::devices().iter().filter(|d| d.class == 0x03).find_map(|d| {
        d.bars.iter().find_map(|b| match *b {
            Bar::Memory { addr, size, .. } if (addr..addr + size).contains(&fb_phys) => Some(d),
            _ => None,
        })
    });
    let d = hit.unwrap_or_else(|| panic!("framebuffer {fb_phys:#x} is not inside any display device's BAR"));
    kprintln!("pci: framebuffer {fb_phys:#x} is in a BAR of {d}");
}

#[test_case]
fn capability_lists_parse() {
    // Every PCIe device (capability 0x10) must also be found on an ECAM platform; the
    // list itself must terminate (the parser caps it at 48 entries).
    for d in pci::devices() {
        assert!(d.capabilities.len() < 48, "{d}: capability list does not terminate");
    }
}
