//! ACPI table tests (Phase 2c). Every value read from the tables is cross-checked
//! against the hardware it describes, where possible.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

use core::arch::x86_64::__cpuid;

use kernel::memory::hhdm;
use kernel::memory::paging::map_mmio;
use kernel::{acpi, pci};

kernel::test_entry!(test_main);

fn info() -> &'static acpi::AcpiInfo {
    acpi::info().expect("ACPI not initialised")
}

#[test_case]
fn required_tables_present_with_valid_checksums() {
    let t = &info().tables;
    for sig in [b"FACP", b"APIC"] {
        assert!(t.iter().any(|(s, _, _)| s == sig), "missing {}", core::str::from_utf8(sig).unwrap());
    }
    for (sig, phys, len) in t {
        // ACPI tables are in the HHDM for Limine base revision >= 4.
        let p = (phys + hhdm()) as *const u8;
        // SAFETY: table of `len` bytes, HHDM-mapped.
        let sum = (0..*len as usize).fold(0u8, |a, i| a.wrapping_add(unsafe { p.add(i).read_volatile() }));
        assert_eq!(sum, 0, "bad checksum in {}", core::str::from_utf8(sig).unwrap_or("?"));
    }
}

#[test_case]
fn bsp_in_madt_is_the_cpu_we_run_on() {
    let bsp = info().cpus.iter().find(|c| c.bsp).expect("MADT lists no boot processor");
    let apic_id = __cpuid(1).ebx >> 24; // initial APIC ID
    assert_eq!(bsp.apic_id, apic_id);
    assert!(bsp.enabled);
}

#[test_case]
fn ioapic_answers_at_the_madt_address() {
    let io = info().io_apics.first().expect("no I/O APIC in MADT");
    let regs = map_mmio(io.address, 0x20);
    // IOREGSEL at +0x00, IOWIN at +0x10. Register 1 = version.
    // SAFETY: uncached mapping of the I/O APIC register window.
    let ver = unsafe {
        (regs as *mut u32).write_volatile(1);
        ((regs + 0x10) as *const u32).read_volatile()
    };
    let version = ver & 0xFF;
    let max_redir = (ver >> 16) & 0xFF;
    assert!((0x11..=0x20).contains(&version), "I/O APIC version {version:#x}");
    assert!(max_redir >= 23, "only {} redirection entries", max_redir + 1);
}

#[test_case]
fn hpet_comparator_count_matches_hardware() {
    let Some(h) = info().hpet else { return }; // optional (VirtualBox without --hpet)
    let regs = map_mmio(h.base, 1024);
    // SAFETY: uncached mapping of the HPET register block.
    let cap = unsafe { (regs as *const u64).read_volatile() };
    let num_tim = ((cap >> 8) & 0x1F) as u8 + 1;
    assert_eq!(h.comparators, num_tim);
    assert!(num_tim >= 3, "HPET must have at least 3 comparators, has {num_tim}");
}

#[test_case]
fn ecam_and_legacy_config_access_agree() {
    let Some(e) = info().ecam.first() else { return }; // optional (PIIX-style chipsets have no MCFG)
    assert_eq!(e.segment, 0);
    // Device 00:00.0 (host bridge): vendor/device dword through both mechanisms.
    let ecam = map_mmio(e.base, 4096);
    // SAFETY: uncached mapping of bus 0, device 0, function 0 config space.
    let via_ecam = unsafe { (ecam as *const u32).read_volatile() };
    let via_ports = pci::read32(0, 0, 0, 0);
    assert_eq!(via_ecam, via_ports);
    assert_ne!(via_ports & 0xFFFF, 0xFFFF, "no host bridge at 00:00.0");
}

#[test_case]
fn pm_timer_counts() {
    let (port, bits) = info().pm_timer.expect("FADT describes no PM timer");
    assert!(bits == 24 || bits == 32);
    // Rate against the time that actually passed (a host preemption inside the
    // window then cancels out). 20 ms keeps a 24-bit counter far from wrapping.
    let t0 = kernel::time::now_ns();
    // SAFETY: PM_TMR port from the FADT; read-only.
    let a = unsafe { kernel::port::inl(port) };
    kernel::time::busy_wait_us(20_000);
    let b = unsafe { kernel::port::inl(port) };
    let elapsed_ns = kernel::time::now_ns() - t0;
    let mask = if bits == 32 { u32::MAX } else { 0xFF_FFFF };
    let d = (b.wrapping_sub(a) & mask) as u64;
    let hz = d * 1_000_000_000 / elapsed_ns;
    if kernel::cpu::timers_are_coarse() {
        // Rate is asserted over 3 RTC seconds in tests/time.rs; short windows are meaningless there.
        kernel::kprintln!("REPORT-ONLY on {}: PM timer rate {hz} Hz over 20 ms", kernel::cpu::hypervisor_name());
        return;
    }
    assert!((3_400_000..3_760_000).contains(&hz), "PM timer runs at {hz} Hz, want 3579545 Hz +-5 %");
}
