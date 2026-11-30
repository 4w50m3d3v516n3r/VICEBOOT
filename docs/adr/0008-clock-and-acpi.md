# ADR 0008: Clock sources and ACPI handling

Status: accepted, 2026-11-30 (Phase 2c)

## Decision

**ACPI:** the `acpi` crate 6.1.1 reads the static tables (MADT, HPET, MCFG, FADT) into
`kernel::acpi::AcpiInfo`. Features `alloc` + `aml`. `alloc` alone doesn't compile (the crate's
`AcpiError::Aml` variant is gated on `alloc` but refers to the `aml` module, which is gated on
`aml`). The AML interpreter is compiled in but not used yet. It becomes necessary for PCI interrupt
routing (`_PRT`) and power-off (`_S5`).

The crate's `Handler` is fully implemented, no stubs:
- physical memory through the HHDM (ACPI tables are always there for Limine base revision ≥ 4),
  device memory through cached uncached MMIO mappings
- port I/O
- PCI config space through the legacy 0xCF8 mechanism (segment 0; other segments log a warning)
- time from `time.rs`; `sleep` busy-waits until there is a scheduler
- AML mutexes as reentrant depth counters. That is correct while the kernel has one thread; owner
  tracking is needed with kernel threads (Phase 8).

**Clock (`time.rs`):**
1. Reference counter: HPET main counter if the HPET table exists, else the ACPI PM timer
   (3.579545 MHz; 24- or 32-bit, extended to 64 bits in software).
2. TSC calibrated against the reference (median of 3 × 20 ms).
3. `now_ns()` uses the TSC if CPUID reports it invariant, else the reference counter.

## Verification (automated)

`ktest-time` checks that 3 RTC seconds equal 3.000 s ± 50 ms on our clock. All three paths are
exercised in QEMU (measured: 2999 ms each):

| case | reference | now_ns source |
|---|---|---|
| `ktest-time-{bios,uefi}` | HPET | HPET (QEMU's default CPU has no invariant TSC) |
| `ktest-time-pmtimer-uefi` | ACPI PM timer (`-machine hpet=off`) | PM timer |
| `ktest-time-invtsc-uefi` | HPET | invariant TSC (`-cpu host,+invtsc`, needs KVM) |

Our TSC calibration agrees with Limine's own measurement within 0.1 %. VirtualBox (main kernel boot)
runs the PM timer + invariant TSC combination: no HPET by default, 32-bit PM timer.

## Alternatives

- PIT as reference: universally present on PCs, but slow to read and only 16 bits. It stays the
  fallback for machines with neither HPET nor PM timer, which none of the targets are. If one
  shows up, the kernel currently panics with a clear message ("no usable clock").
- Trusting a hypervisor-reported TSC frequency (CPUID 0x40000010): only in VMs, so not on the real target.
