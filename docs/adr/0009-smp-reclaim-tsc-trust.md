# ADR 0009: All CPUs from boot, bootloader memory reclaimed, TSC only when proven

Status: accepted, 2026-11-30 (after Phase 2; owner request). Supersedes SPEC §5's default "start
single-core" and ADR 0008's rule "invariant TSC drives the clock".

## 1. SMP: every CPU is started at boot

**Decision (owner):** always use all available CPU cores.

- Limine starts the APs (MP request, x2APIC requested so firmware-enabled x2APIC is kept). The kernel
  releases them early in `init`, right after memory management. The AP enters a naked trampoline that
  loads our CR3 and a fresh guarded kernel stack before any Rust code runs. Limine's stack and page
  tables live in bootloader-reclaimable memory.
- Per-CPU data behind the GS base (`percpu.rs`): own GDT and TSS with guard-paged IST stacks,
  APIC ID, timer tick counter, mailbox.
- One shared IDT. The local APIC mode is the one Limine left (identical on all CPUs). Each AP sets up
  its local APIC timer as a job, after the boot CPU has calibrated the clocks.
- Without a scheduler (Phase 8) the APs idle in `sti; hlt` and run jobs: `smp::run_on(cpu, f)`
  and `smp::parallel(f)`. A job counts as done only after it has run **and been dropped**
  (queued/started/done counters), so callers can rely on exact heap accounting.
- Wake-up IPIs are re-sent every 50 ms for jobs still *queued*; re-sends are counted and must be 0
  outside VirtualBox.
- Panic on any CPU: NMI to all others (they halt), the log lock is taken over, panic screen.
- The kernel log is locked, so lines from different CPUs don't interleave.

## 2. Bootloader memory is reclaimed

- Right after the heap exists, `boot::capture()` copies everything from Limine's responses into
  kernel-owned `BootInfo` (memory map, framebuffers, modules (paths, strings, data slices: module data
  is in never-reclaimed "executable and modules" memory), kernel ELF segments, CPU list, ...).
- The Limine request statics are private. The only raw accessors (`limine_memmap`, ...) panic after
  reclaim. `panic_limine_after_reclaim` tests exactly that.
- `memory::reclaim_bootloader_memory()` runs on the boot CPU's kernel stack after every CPU has left
  Limine's stacks (checked: `smp::all_cpus_on_kernel_stacks`). The frame bitmap covers
  bootloader-reclaimable memory from the start (marked in use), and reclaim frees it.
- Result: 44.5 MiB returned in QEMU, 29 MiB in VirtualBox. `ktest-reclaim` then allocates **every**
  free frame, overwrites it, and checks that BootInfo, every CPU, the selftest module and the
  framebuffer are unaffected.

## 3. The TSC drives the clock only when proven

Found on VirtualBox 7.2.22 on Hyper-V: with more than one vCPU, the TSC claims to be invariant
(CPUID), but calibrating it against the PM timer gave 1294 MHz (2 vCPUs) and 27 MHz (4 vCPUs) for a
2.5 GHz CPU. The PM timer and RTC agree with each other there. Starting the APs before calibration
(so they sleep instead of spinning in Limine's park loop) did *not* change this.

**Decision:** `now_ns` uses the TSC only if it is invariant, repeated calibrations (3 × 20 ms + 100 ms)
agree within 0.5 %, and the result matches an independent claim: CPUID 0x15 (exact, ±1 %), else
CPUID 0x16 nominal frequency (±10 %), else Limine's measurement (±2 %). Otherwise the reference counter
(HPET / ACPI PM timer) drives `now_ns`. The boot report prints the verdict (`time.tsc_verdict`).

Observed: QEMU with `-cpu host,+invtsc` → TSC trusted ("matches Limine's measurement"); QEMU default →
not invariant; VirtualBox (1/2/4 vCPUs) → rejected as unstable, PM timer used, 3 RTC s = 2999–3000 ms.

## Bugs found on the way

- **Narrow-counter extension race (real SMP bug):** `ref_ticks` read the 24/32-bit PM timer *before*
  taking the lock. Two CPUs could apply their deltas out of order, and the wrapped delta was a
  20-minute forward jump (4-vCPU VirtualBox). Fixed: read inside the lock. Regression tests:
  concurrent monotonic/jump-free clock reads on all CPUs (`ktest-smp`, plus a QEMU PM-timer variant).
- **Missed wraps:** a 24-bit PM timer wraps every 4.7 s. The boot CPU's timer tick now refreshes the
  extension once per second (test: 6 idle RTC seconds = 6000 ms). 32-bit HPETs (COUNT_SIZE_CAP clear)
  get the same extension.
- **Timing tests vs. host preemption:** rates are now measured against the time that actually passed,
  and the smoothness test excludes windows in which the vCPU was descheduled (counted, reported).

## Consequences

- On VirtualBox the clock costs a port read (VM exit) per `now_ns`. Fine for now; revisit for VICE
  frame pacing (Phase 9) if it shows up in profiles.
- Real hardware: expected to trust the TSC via CPUID 0x15/0x16. To be confirmed on the owner's PC
  (debug boot shows `time.tsc_verdict`).
