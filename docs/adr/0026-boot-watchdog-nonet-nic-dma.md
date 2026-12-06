# ADR 0026: Boot watchdog, `nonet`, and NIC DMA containment

Status: accepted, 2026-12-05 (issue `docs/issues/black-screen-laptop-vega.md`)

## Context

LAPTOP-VEGA (Lenovo LOQ 17IRX10) boots the MBR stick into a black screen most of the time since the
r8169 rounds (ADR 0025). With `quiet: yes` and `timeout: 0` nothing is drawn until VICE's first
frame, and `/logs/kernel.log` is only written once VICE runs: a hang before that leaves no clue.
The prime suspect is the RTL8168H, which has written outside its ring and buffers (ADR 0025
addenda 6, 8, 9) while firmware DMA protection is off (`iommu::init`). Other candidates:
`iommu::init` itself, USB, audio.

Owner test 1 (later the same day) ruled the NIC out as the cause of the black screen: black with
and without the cable, and the log of a black boot shows VICE running for minutes. That points
at the display: ADR 0027. The decisions below stand on their own: a stall must be visible, and
the NIC must not be able to corrupt memory.

## Decisions

1. **Boot watchdog** (`kernel/src/watchdog.rs`). The normal kernel arms it at `_start`. If VICE
   has not presented a frame 8 s after the kernel started (plus the debug countdown in debug
   mode), it draws a stall screen: red title bar `VICEBOOT: boot stalled after step <last
   finished> (in <current>)`, then as many of the newest kernel log lines as fit. It also prints
   the title and `watchdog: stall screen drawn on WxH` on serial.
   - It runs in the timer interrupt of **CPU 1** (CPU 0 on single-core machines), so it fires
     while CPU 0 hangs with interrupts off.
   - It draws straight into the framebuffer without the heap. A lock held by the hung CPU (step
     names, log ring) is given up on after ~50 ms; the log ring is then read as it stands. That is
     display-only and changes nothing.
   - The boot stages are marked with `watchdog::enter`: smp, fb+acpi, clock, apic, pci, iommu,
     ramdisk, ps2, usb, storage, audio, net, late_init, boot report, vice.
   - Not covered: a hang before the CPUs' timers run (before the `apic` step) stays black.
     So does a panel that shows nothing while VICE runs, because frames exist (ADR 0027).
   - Not done (optional in the issue): saving `/logs/kernel.log` from the watchdog. The save needs
     the file system and USB polling, which runs on CPU 0's timer. With CPU 0 hung it cannot
     finish, and from CPU 1's interrupt it could block that CPU for good. The screen (photo) is the
     record.
   - Test hook: the command-line word `test.stall=<step>` stops CPU 0 with interrupts off as it
     enters that step. It is used only by the test image.
2. **`nonet`** on the command line skips `net::init` entirely: no driver, no stack, no DMA. The
   log says `net: off: nonet on the command line`, and `net.ip: - off (...)` is the newest
   `net.ip:` line, so System info and the Network menu's IP address show `off`. WiC64 programs
   find no IP address.
3. **NIC DMA containment.**
   - `pci::quiesce_network` switches bus mastering off on every network controller **before**
     `iommu::init` turns firmware DMA protection off. DMA that a network boot left running stops
     there. This touches PCI configuration only, also under `nonet`. The drivers switch bus
     mastering on again when they start.
   - r8169 start order, logged as one `r8169.order:` line for a photo:
     1. PCI command: memory on, bus master **off**;
     2. ChipCmd receive/transmit off;
     3. ASPM/L1SS off (NIC, then its port);
     4. firmware hand-over, reset, rings and descriptor addresses;
     5. bus master on;
     6. TE|RE.
   - Guard areas: a 0xA5 guard buffer before and after the receive buffers, a zero page behind
     the transmit ring, and the landing zone behind the receive ring (ADR 0025 addendum 8). A
     landing-zone status is checked on every receive; everything is swept once a second.
   - Any write found there: **outside** the variant matrix the chip is stopped for good: ChipCmd 0,
     bus master off, receive and send refused, `net: off: r8169-<n> stopped: ...`. Before, a
     landing-zone hit only switched receive off. **Inside** the matrix (only with
     `cmdline: r8169.matrix`) the chip is stopped (ChipCmd 0) and the variant ends at once. The
     next variant resets it. Before, the matrix let a chip that ran on write through the zone for
     the rest of the 4 s.
4. **(2026-12-05) VT-d and the iGPU:** `iommu::init` no longer switches translation off on a unit
   whose only device is the iGPU 00:02.0. It was a candidate for the black screens; the evidence
   and the trade-off are in ADR 0027 addendum 2.

## Alternatives

- **Keep VT-d on and map only the NIC's rings and buffers** (IOMMU translation for the NIC,
  identity or pass-through for the rest). That would turn a stray NIC write into a logged DMA
  fault instead of memory corruption. The cost is a real VT-d driver: root and context tables,
  second-level page tables, invalidation queues, and RMRR handling for the devices the firmware
  still uses (USB, graphics). Other drivers would need their DMA buffers mapped too, or
  pass-through domains. There are two VT-d units on LAPTOP-VEGA, and QEMU's `intel-iommu` is the
  only test platform. Not built now; it is the right next step if containment by guard areas
  proves insufficient.
- A watchdog on the boot CPU itself: useless for the case that matters (interrupts off).
- An NMI-based watchdog (local APIC NMI from another CPU, dump CPU 0's state): more information,
  but more risk; drawing the log first is enough to name the step.

## Addendum 1 (2026-12-06): the watchdog's clock without a trusted TSC

The VirtualBox acceptance run after Phase 10 (the first since the watchdog) had
the stall screen on 4 of 5 normal boots, although VICE came up. The watchdog
timed itself in TSC ticks by the calibrated frequency whenever that was at
least 1 kHz, also when the kernel had rejected the TSC as unstable. VirtualBox
on Hyper-V calibrates its TSC to anything from 6 MHz to 2.5 GHz from boot to
boot (6342 kHz in the failing BIOS run): one real second counted as minutes.
A real PC with a broken TSC would have shown the same.

Now, without a trusted TSC, the watchdog counts its own CPU's timer ticks
(1 kHz, calibrated against the reference timer), anchored once to the
reference clock at its first tick. Reading the PM timer on every tick would
cost a VM exit per millisecond (100 µs each on VirtualBox); the tick count
costs nothing, keeps running while CPU 0 hangs, and a lost tick only makes
the watchdog fire later. Steps before `clock` aren't counted, so it fires up
to that much (normally < 2 s) later. The step timeline uses the reference
clock; the 50 ms lock waits use a TSC or reference-clock deadline.

Test: `watchdog-bad-tsc-uefi` boots with `test.tsc.khz=6000` (a new test word
that replaces the measured frequency with a wrong, untrusted one) and must
reach READY with no stall screen for 10 s after it; `watchdog-stall-uefi`
(untrusted TSC in QEMU, so now tick-counted) must still fire at 8000 ms.
