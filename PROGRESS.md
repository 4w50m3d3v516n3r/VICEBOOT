# PROGRESS

Legend: `[x]` done and tested · `[~]` in progress · `[ ]` not started · `[!]` failing/blocked

**Sound on real hardware (2026-12-03): LAPTOP-VEGA plays through its Realtek ALC257 (Intel DSP device driven as HDA, ADR 0024).** **Phase 9 done (2026-12-02): VICEBOOT boots straight into VICE x64sc (READY 0.7–1.9 s after the kernel starts; screen pixel-identical to the same binary on Linux), real time on QEMU and VirtualBox, 66/66 VICE testprogs as on Linux, keyboard + binary monitor + disk + cartridge + joystick + SID tested end to end (ADR 0018). On a real PC (2026-12-02, owner): boots into VICE, keyboard and gamepad (port 2) work through VICE. Open in Step 1: Phase 6b (USB Audio Class), 7f (hardware-only network drivers). Phase 10 (C64-style settings menu, F12) in progress: see below.**

## Phase 0: Repo, toolchain, pipeline skeleton

- [x] Read `docs/SPEC.md` in full (2026-11-30)
- [x] Input check against SPEC §1 (results below)
- [x] Host hardware probe: `tools/hwprobe.ps1` → `docs/hardware/desktop-orion.md`
- [x] `SETUP.md` written for Windows 11 + WSL2 Ubuntu 24.04
- [x] `tools/check-setup.sh` toolchain checker. Run in WSL on 2026-11-30: `RESULT: all required tools present`. Bug fixed: a tool was reported OK if it printed anything, even with a non-zero exit (cargo with no toolchain showed as OK); now the exit status decides.
- [x] WSL2 works (owner chose Q1 option A: hypervisor on). It needed a second, clean restart so that VirtualMachinePlatform actually got installed.
- [x] Owner confirmed toolchain. Versions: Ubuntu 24.04.5, WSL kernel 6.18.58.1, rustup 1.29.3, clang/lld 18.1.3, meson 1.3.2, xa 2.4.0, cc65 2.19, nasm 2.16.01, xorriso 1.5.6, mtools 4.0.43, sgdisk 1.0.10, QEMU 8.2.2, OVMF 4M, gdb 15.1, Python 3.12.3, Pillow 10.2.0, VBoxManage 7.2.22r175245 (stale 7.0.10 extpack removed), KVM inside WSL working (nested, Hyper-V enlightened VMCS)
- [x] `/mnt/f` mounted with `metadata` (after `wsl --shutdown`, 2026-11-30)
- [x] Input folders renamed to the CLAUDE.md layout (Q2): `vice/`, `c64-rom-src/`, `1541-rom-src/`, `schematics/`; created `roms/`
- [x] `git init` (branch `main`), `.gitignore`, `.gitattributes`. Commits: project docs → VICE 3.10 pristine (3693 files, 0 `.bin`, verified; but 6 ROMs without an extension slipped in: C128 `kernalfi/fr/it/no`, PET `chargen.de`, SCPU64 `scpu64`, found 2026-12-07 and removed from the whole history, ADR 0033) → mist64 repos as submodules (c64rom @5af165d, dos1541 @d7622f3). Repo readable by both Windows git and WSL git.
- Not committed (git-ignored until Q4 is settled): `schematics/`, `docs/commodore-iec-disected.pdf`, `docs/1351_manual.txt`, `ui-inspiration/` (unclear license); all ROM `.bin` files
- [x] ADRs 0001 Limine + disk layout, 0002 clang cross toolchain, 0003 WSL2 build host, 0004 licensing, 0005 toolchain pin + test protocol
- [x] `docs/resources.md`: every SPEC URL checked (see "Link problems" below)
- [x] Cargo workspace (`xtask`) + separate kernel workspace, `rust-toolchain.toml` = nightly-2026-11-29
- [x] Kernel: Limine 12.11.3 / base revision 6, COM1 log (with "no UART" detection for real PCs), boot report, `isa-debug-exit`, `custom_test_frameworks`
- [x] `xtask build` → `out/viceboot.img` (128 MiB GPT: FAT32 ESP `VICEBOOT` + 1 MiB BIOS-boot partition, see ADR 0001 for why it isn't a single partition) + `out/viceboot.iso` (hybrid). Limine fetched, SHA-256-pinned, GPG-verified once.
- [x] `xtask test qemu`: 7/7 green: boot BIOS/UEFI × img/ISO, kernel tests BIOS/UEFI, harness self-check (failing kernel must show FAIL)
- [x] `xtask test vbox`: 4/4 green: BIOS/EFI × img/ISO on VirtualBox 7.2.22 (throw-away VMs, serial log + screenshot in `out/test/`, cleaned up afterwards)
- [x] KVM in WSL: owner added the `[boot]` command (2026-11-30). `/dev/kvm` is `root:kvm 660`, and `xtask test qemu` runs with `accel: kvm` (7/7 green, UEFI cases 2.0–2.2 s instead of 2.6–3.1 s). Note: the boot command runs asynchronously, so a command issued in the very first moment after WSL starts may still see no `/dev/kvm`; xtask then falls back to TCG and the tests still pass.

### Phase 0 test report (2026-11-30, `cargo xtask test all`)

| suite | case | result | time |
|---|---|---|---|
| qemu (tcg) | boot-bios-img | PASS | 6.0 s |
| qemu | boot-bios-iso | PASS | 0.4 s |
| qemu | boot-uefi-img | PASS | 2.9 s |
| qemu | boot-uefi-iso | PASS | 3.1 s |
| qemu | kernel-tests-0-bios (3 tests) | PASS | 0.4 s |
| qemu | kernel-tests-0-uefi (3 tests) | PASS | 2.7 s |
| qemu | harness-detects-failure | PASS | 2.7 s |
| vbox | boot-bios-img | PASS | 8.9 s |
| vbox | boot-bios-iso | PASS | 8.9 s |
| vbox | boot-efi-img | PASS | 7.6 s |
| vbox | boot-efi-iso | PASS | 8.7 s |

Not tested yet / caveats:
- VirtualBox screenshots are black: correct for Phase 0, since the kernel draws nothing and Limine is quiet. Screenshot comparison starts in Phase 1 (test pattern).
- VirtualBox times include VirtualBox firmware and run on Hyper-V (ADR 0003). They are not boot-time measurements.
- xHCI: the test VMs run with `--usb-xhci on` and start fine, **with** Extension Pack 7.2.22 installed. Whether xHCI works without the Extension Pack was not tested (that would mean uninstalling it).
- Real hardware: not tested yet (see Phase 1).

### Link problems found (details in docs/resources.md)
- `limine-rust-barebones` moved to `jasondyoungberg/limine-rust-template`.
- `codebase64.org` redirects to an unrelated domain and looks hijacked. Don't use it; find the community mirror before Step 2.
- cc1541 (Bitbucket) and `cadaver.github.io/rants/` return 404. Find the new locations before Step 2.

## Phase 1: Boot

- [x] Limine on GPT disk + ISO, BIOS + UEFI (from Phase 0), now with a boot module (`/boot/selftest.bin` via `module_path`/`module_string`)
- [x] Kernel receives and reports: HHDM offset, memory map (all entries + usable total), framebuffer(s) incl. pixel masks, RSDP (signature + both checksums validated; HHDM-mapped per base revision ≥4), modules
- [x] Framebuffer driver (`kernel/src/fb.rs`): any RGB mask layout, 16/24/32 bpp, volatile access; draws the test pattern and reads it back
- [x] Test pattern + selftest module defined once in `shared/testpattern` (host unit tests: probe points away from colour edges at 7 resolutions up to 4K)
- [x] In-kernel tests 3 → 9: memmap sorted / aligned / disjoint, usable RAM ≥ 64 MiB, HHDM in higher half, RSDP valid, selftest module byte-exact (65 537 bytes), framebuffer read-back
- [x] Screenshot tests (ADR 0006): QEMU via QMP `screendump`, VirtualBox via `screenshotpng`; checked against the pattern at the kernel-reported size. Harness self-check: an all-black screenshot must be rejected.
- [x] `docs/usb-stick.md`: Rufus / balenaEtcher / dd procedure + firmware settings (URLs verified)
- Fixed along the way: the crate names the protocol's RESERVED_MAPPED type `MEMMAP_MAPPED_RESERVED`. My misspelling compiled as a catch-all binding; `unreachable_patterns` is now a hard error in the kernel. QMP `quit` must wait for its reply, or QEMU drops it (boot cases had timed out).

### Phase 1 test report (2026-11-30, `cargo xtask test all`, QEMU with KVM)

| suite | case | result | detail |
|---|---|---|---|
| qemu | boot-bios-img | PASS | 3.4 s, pattern ok at 112 points, 1280x800 |
| qemu | boot-bios-iso | PASS | 1.0 s, pattern ok at 112 points, 1280x800 |
| qemu | boot-uefi-img | PASS | 2.8 s, pattern ok at 112 points, 1280x800 |
| qemu | boot-uefi-iso | PASS | 2.8 s, pattern ok at 112 points, 1280x800 |
| qemu | harness-rejects-wrong-screenshot | PASS | all-black screenshot rejected |
| qemu | kernel-tests-0-bios (9 tests) | PASS | 1.0 s |
| qemu | kernel-tests-0-uefi (9 tests) | PASS | 2.6 s |
| qemu | harness-detects-failure | PASS | 2.6 s |
| vbox | boot-bios-img | PASS | 9.4 s, pattern ok at 97 points, 1024x768 |
| vbox | boot-bios-iso | PASS | 9.5 s, pattern ok at 97 points, 1024x768 |
| vbox | boot-efi-img | PASS | 8.2 s, pattern ok at 97 points, 1024x768 |
| vbox | boot-efi-iso | PASS | 8.4 s, pattern ok at 97 points, 1024x768 |

Not tested / open:
- [x] **Real hardware (2026-11-30):** owner booted the Phase 1 image from USB on DESKTOP-ORION (B760M / i5-13400F / RTX 3060). The test pattern shows. Firmware mode (UEFI/CSM) was not recorded. See `docs/hardware-compat.md`.
- Only 32 bpp was exercised (QEMU and VirtualBox both give 32 bpp). The 16/24 bpp paths are untested.
- `xtask usb-image /dev/sdX` (SPEC §4, Linux) not implemented: it can't be tested from WSL2. The Windows procedure is documented instead.
- The selftest module is on the production image too. It gets replaced by real modules (ROMs, VICE data) in Phase 4a.
- On-screen log / log file for real hardware (SPEC §4): Phase 2 (panic screen needs a text renderer) and Phase 4 (FAT32 write).

## Phase 2: Kernel core

Built in five steps (2a–2e), each with its own tests and commit. Kernel = library + one test binary per subsystem (ADR 0007).

- [x] **2a** GDT (kernel+user segments in SYSRET order) + TSS with IST stacks for #DF/NMI/#MC; IDT with handlers for every CPU exception; readable panic screen (font8x8, C64 colours; drawn lock-free) + serial; expected-panic test mechanism that also verifies the panic screen on the framebuffer; `cmdline: debug` shows the kernel log on screen (real PCs have no serial port; `docs/usb-stick.md`)
- [x] **2b** Physical frame allocator (bitmap; contiguous DMA allocations with alignment + address limit; double-free detection); own 4-level page tables (HHDM at Limine's offset, 2 MiB pages only inside regions, framebuffer write-combining via PAT5, kernel image mapped from its ELF segments with their permissions, uncached MMIO window); kernel heap (grows on demand up to 1 GiB); kernel stacks with guard pages
- [x] **2c** ACPI tables via the `acpi` crate (complete `Handler`, no stubs; crate feature bug worked around, ADR 0008); clock: HPET or ACPI PM timer as reference, TSC calibrated, invariant TSC drives `now_ns`; RTC as independent reference
- [x] **2d** Local APIC (x2APIC or xAPIC), 8259 PICs remapped + masked, I/O APIC routing incl. MADT overrides, runtime IRQ handler table, APIC timer at 1 kHz (median calibration)
- [x] **2e** PCI/PCIe: ECAM via MCFG (mapped per bus on demand) with legacy fallback, recursive bus scan, BAR decode/sizing (decode off while sizing), capability lists
- [x] VirtualBox suite now also runs every kernel test binary (EFI)

Tests per component (QEMU BIOS+UEFI each, plus VirtualBox EFI): `boot` (10), `cpu` (6), `memory` (9), `acpi` (6), `time` (6), `apic` (6), `pci` (6), and expected-fault binaries `panic_page_fault`, `panic_invalid_opcode`, `panic_write_protect`, `panic_nx`, `panic_stack_overflow` (guard page → #DF on IST). Machine variants: `time` with HPET / PM timer (`hpet=off`) / invariant TSC (`-cpu host,+invtsc`); `apic` in xAPIC (`-x2apic`) and x2APIC (`-cpu host`); `pci` on i440FX (no MCFG → legacy config access).

Key measurements:
- 3 RTC seconds = 2999–3000 ms on our clock in all QEMU variants; TSC calibration within 0.1 % of Limine's.
- APIC timer 200 ticks / 200 ms; PIT IRQ0 → GSI 2 via the I/O APIC 100 / 100 ms (QEMU).
- Stack overflow double-faults with RSP inside the guard page (verified).

Bugs found and fixed along the way (all caught by tests): orphan `.got` section outside the kernel mapping (→ map from ELF segments); `x86_64` crate rejects the PAT bit in `map_to` (→ set via `update_flags`); `base + x << 20` precedence bug in ECAM addressing (→ `map_mmio` now rejects addresses above MAXPHYADDR); ACPI HPET comparator count is "last index" (off by one); 10 ms APIC calibration 20 % off once in VirtualBox (→ median of 3 × 20 ms); test-harness race between "PASS" and QEMU exit (→ `VICEBOOT-HOLD` marker).

Open / known limitations:
- **VirtualBox timers are bursty** (up to 125 ms stalls, sporadic; long-term correct). Short-window checks are report-only there (ADR 0008 addendum, QUESTIONS.md Q5). TSC calibration in VirtualBox ~0.5 % off. Revisit before Phase 6 (audio) / Phase 9 (frame pacing): calibrate against the RTC or over a longer window.
- Bootloader-reclaimable memory (≈ Limine responses + boot stack) is not reclaimed yet.
- No ACPI AML use yet (needed for PCI IRQ routing `_PRT` and power-off `_S5`); AML mutexes are single-thread depth counters (owner tracking with threads, Phase 8).
- SMP: only the boot CPU is used (SPEC allows single-core start).
- PCI segments > 0 (multiple MCFG segments) are not enumerated.
- MSI/MSI-X not set up yet (capabilities are parsed; drivers will use them).

## After Phase 2: owner requests (2026-11-30), ADR 0009

Owner: "always use all available CPU cores and reclaim the bootloader memory; stay clean with memory management". Also: the normal boot looked unchanged on the real PC. That is expected: Phase 2 changes no pixels unless something fails (panic screen) or `cmdline: debug` is set.

- [x] **BootInfo snapshot:** everything from Limine's responses is copied into kernel memory right after the heap exists; the Limine request statics are private, and raw accessors panic after reclaim (`panic_limine_after_reclaim`).
- [x] **SMP from boot:** APs released early (naked trampoline → our CR3 + guarded stack), per-CPU data via GS (own GDT/TSS with guard-paged IST stacks), shared IDT, per-CPU APIC timers, `run_on` / `parallel` cross-CPU calls with exact completion (run *and dropped*), locked kernel log, panic on any CPU halts the others via NMI. QEMU and VirtualBox test VMs now run with 4 CPUs; every boot must report `smp: 4 CPUs online of 4`.
- [x] **Bootloader memory reclaimed** after all CPUs left Limine's stacks: 44.5 MiB (QEMU) / 29 MiB (VirtualBox) back in the frame allocator. `ktest-reclaim` overwrites every free frame (244 MiB incl. the reclaimed memory) and checks BootInfo, all CPUs, the selftest module and the framebuffer.
- [x] **TSC trusted only when proven** (invariant + stable + matches CPUID 0x15/0x16 or Limine). VirtualBox with >1 vCPU presents a TSC that calibrates to 27 MHz–1.3 GHz on a 2.5 GHz CPU, so it's rejected there and the PM timer drives the clock (3 RTC s = 2999–3000 ms at 1/2/4 vCPUs).
- [x] Real SMP bug found and fixed: the PM-timer 64-bit extension read the counter outside its lock; two CPUs could produce a 20-minute forward jump. Plus: once-per-second refresh against missed 24-bit wraps; 32-bit HPET support. Regression tests: concurrent clock reads on all CPUs (also on a QEMU PM-timer variant), 6 idle RTC seconds = 6000 ms.
- [x] Test robustness: timing tests measure rates against the time that actually passed; the smoothness test excludes (and counts) host preemptions of the vCPU; failing cases' logs are kept in `out/test/failed/`; `cargo xtask test … --only <name>`.

New tests: `smp` (6), `reclaim` (2), `panic_on_ap`, `panic_limine_after_reclaim`; QEMU variant `ktest-smp-pmtimer-uefi`.

Open / known:
- **VirtualBox UEFI firmware sometimes hangs** in its own `CpuMpPei.efi` (multi-processor init) before Limine runs: 2 of ~40 multi-vCPU boots, empty serial log, VBox.log stops there. Not our code. The harness retries such a case once (only if there was no output at all) and lists it as `RETRIED` in the report, with the first attempt's logs kept.
- On VirtualBox every clock read is a PM-timer port read (VM exit). Revisit for VICE frame pacing if it shows up.
- [x] **Real hardware (2026-11-30, LAPTOP-VEGA = Lenovo laptop, i7-14700HX, `docs/hardware/laptop-vega.md`):** 28/28 CPUs online, TSC trusted via CPUID 0x15 (2304 MHz), 171 MiB reclaimed, 21 PCI functions, no panic. The Phase 1 real-hardware test was on this laptop too; DESKTOP-ORION has not booted VICEBOOT yet. Laptop audio goes through the Intel DSP (no HDA codec): see Phase 6 risk.

## Hardware support strategy (2026-11-30, owner decisions, ADR 0010)

Goal: run on every Intel/AMD PC. Graphics stays firmware-framebuffer only (no native GPU drivers).
Ethernet in Step 1: virtio, Intel e1000/e1000e/igb/igc, Realtek RTL8139/8111-8169/8125/8126, plus USB
Ethernet (CDC-ECM/NCM, RTL8152/8153, AX88179) as the universal fallback. USB Audio Class moves into
Step 1 (only sound path on DSP laptops like LAPTOP-VEGA). Wi-Fi and laptop audio DSPs: after Step 1.

- [x] AMD CPU model in QEMU (`-cpu EPYC-v4`, TCG): `boot`, `smp`, `apic`, `time` pass (vendor
  AuthenticAMD, 4 CPUs, clocks agree with the RTC). Under TCG the busy-wait smoothness limit is 20 ms
  (software emulation delivers interrupts late; 8 ms observed). Real AMD hardware: not tested yet.

## Phase 3: Input (ADR 0011)

- [x] **3a** Input event core (HID usage IDs for all keyboards, bounded queue), PS/2 i8042 driver (set-1 decoder incl. E0/Pause/PrintScreen, IntelliMouse wheel), debug-image input echo. Test: keys + mouse injected over QMP (QEMU) and `keyboardputscancode` (VirtualBox). Bug found by the test: 0xAA (left Shift release) was filtered as "self-test OK".
- [x] **3b** xHCI driver: BIOS handoff, reset, rings, USB2/USB3 root ports, enumeration, descriptors, USB 2 hubs (route string, TT), interrupt-IN endpoints; events polled from the 1 kHz tick. Test: QEMU keyboard/mouse/tablet/hub + device behind the hub; VirtualBox's own xHCI with its USB keyboard + tablet.
- [x] **3c** USB HID: report-descriptor parser, keyboards (incl. NKRO), mice, tablets, joysticks/gamepads (axes, hat, buttons), boot-protocol fallback, Xbox 360 XInput decoder. Test: USB keyboard/mouse/tablet reports injected over QMP and checked event by event; gamepad + XInput decoders on synthetic data.
- [x] **3d** C64 keymaps (`shared/c64keymap`): positional (default) + symbolic (US, German); matrix and all symbolic characters verified against the KERNAL decode tables; host tests now part of `xtask test` (`host-*` rows). `docs/keymap.md`.
- Also: clock extension made lock-free (CAS): the lock with interrupts off lost timer ticks with 4 CPUs on the PM timer.

Open / not yet verified:
- Real gamepad: **Logitech F310 (XInput mode) verified on LAPTOP-VEGA** (buttons, D-pad, full stick range; docs/hardware/laptop-vega.md). Generic HID pads (e.g. F310 in D mode) and Xbox One/Series still need hardware.
- Xbox One/Series pads (GIP protocol) unsupported; USB 3 hubs not configured as hubs (their USB 2 half works); xHCI uses polling, no MSI-X yet.
- High-speed hub + low/full-speed device (TT path) not testable in QEMU (only full-speed hub) → real hardware.
- Gamepad → C64 joystick port assignment and configuration: Phase 10 menu (default pad 0 → port 2).
- Real hardware: internal keyboard (PS/2), USB keyboard, mouse and gamepad **work on LAPTOP-VEGA**. **Touchpad does not work** (likely I2C-HID: needs Intel Serial IO I2C + ACPI device discovery; candidate for after Step 1, a USB mouse is the workaround). DESKTOP-ORION not tried.
- **Intermittent:** `ktest-audio-ich9-duplex-uefi`, the gap between the recorded tones.
  - Failed 2026-12-06 in a full run: 142.6 ms against the accepted 150-230 ms.
  - Also failed 2026-12-03 (`out/test/failed/1796308167-*`, at `2f6813e`, before the review work); the kernel side passed both times.
  - Three isolated reruns passed: 165, 170 and 158 ms. The guest queue stayed within its 40 ms limit (1920 frames) in passing and failing runs, so the guest did not queue more.
  - The gap sits near the floor: 200 ms of silence minus up to 40 ms queued plus the restart lead, measured on QEMU's recording timeline. Suspected: host load shifting QEMU's audio timer against the guest clock. Not proven, window not widened.
- **Intermittent:** `ktest-smp-pmtimer-uefi` (4 CPUs reading QEMU's PM timer concurrently) failed twice in full-suite runs, with different symptoms (84 ticks / 100 ms, later 198 ticks / 100 ms). 10/10 isolated runs and the following full run passed. The test now measures each window with three clocks (APIC ticks, now_ns, raw TSC), so the next occurrence shows which one is off. Suspected: host load on the nested KVM (QEMU serialises PM-timer reads in userspace), not yet proven.
  - 2026-12-05, third occurrence (full run after N4): CPU 0 got 84 ticks in 100 ms, CPUs 1-3 got 97-100, and all three clocks agree on 100 ms (now_ns 100.010 ms, TSC 100 ms). So the clocks are fine: CPU 0 missed timer interrupts. CPU 0's tick also polls the network, and a DHCP frame was being received and logged to serial at that moment. That points to review item M1 (network polling off CPU 0); not proven yet.
  - Not a regression from the review work: 6 isolated runs each, same command. Before N1-N4 (3cbd70f): 2 of 6 failed; CPU 0 got 104/84/86/105/96/84 ticks, CPUs 1-3 98-102. After N4: 1 of 6 failed; CPU 0 got 90/93/91/68/100/100. Only CPU 0 loses ticks, and it is the CPU whose tick polls USB, serial, audio, iGPU and the network. To be revisited with M1.
  - 2026-12-06, after M1: the lost ticks followed the network poll to CPU 2 and matched its longest poll in the window (PM-timer clock reads, a VM exit each). With the stack on `fast_now_ns` the longest poll is 15-29 µs, and 6 of 6 runs pass (table in ADR 0028, M1). CPU 0 still dips to 91-95 ticks sometimes (limit 85): its own tick does PM-timer and port I/O (clock resync, USB, serial) under the test's contention. Watch it.

## Phase 4: Storage (ADR 0012)

- [x] **4a** Ramdisk: one ustar archive (`/boot/ramdisk.tar`, Limine module) mounted read-only at `/` through a new VFS (mount table, longest prefix, path normalization, File/FileSystem traits). `shared/ustar` reader/writer (host tests incl. GNU tar cross-check and corrupt-archive rejection; found and fixed: a cut-off header was taken as the archive end). ROMs from `roms/` verified at build time (size + SHA-1 of the original revisions; wrong ROM = build error). Test: `tests/fs.rs` reads every fixture byte back, listings, errors, nested mounts (QEMU BIOS+UEFI); every boot test requires the mount. With the 5 VICE ROMs in `roms/`: all 5 visible under `/roms` in the kernel.
- Also: `vbox ktest-time-efi` failed once in the 4a full run: the APIC timer delivered 2943 of 3000 interrupts in 3 RTC seconds (VirtualBox on Hyper-V drops timer interrupts under load); `now_ns` and the PM timer were exact (2999 ms). The tick count isn't used as a clock, so on VirtualBox it now gets ±5 % instead of ±1.7 %; QEMU and real hardware stay strict.
- [x] **4b** (ADR 0013) Own `shared/gpt` (reader + writer) and `shared/fat32` (LFN, ordered write-back data → FAT → directory, atomic replace via rename, dirty flag), host-tested against sgdisk / mkfs.fat / mtools / fsck.fat, incl. a power cut after each of the 28 sector writes of a safe replace (a planted bug in the cleanup makes it fail). Kernel: block layer, AHCI, NVMe (512 B + 4 KiB blocks), USB mass storage (Bulk-Only + SCSI; xHCI got bulk endpoints + STALL recovery). Boot partition found by Limine's GPT partition GUID, mounted at `/vol/boot` + `/config`, `/disks`, `/logs`; `fs::write_atomic` for config. Tests: `ktest-storage` (six fixture disks: 2× AHCI, 2× NVMe, USB on root port and behind a hub, read byte for byte + written + raw blocks), `ktest-persist` (two boots of one image, mtools + fsck.fat after each), `boot-*-usb` (image as the only drive, a USB stick), boot tests require the mounts; VirtualBox EFI runs storage + persist on its SATA controller.
- Found: the `limine` crate 0.6.5 lays out `struct limine_file` without the `unused` u32 after `media_type`, so its partition GUID fields are wrong; `boot.rs` reads them at the offsets from `limine.h` (docs/resources.md).
- LAPTOP-VEGA (2026-12-01): NVMe and USB stick work, but the stick had an **MBR** table → no boot volume. Fixed: MBR reader (primary + logical), boot partition by Limine's MBR disk ID + partition number, `boot-*-usb-mbr` cases and an MBR fixture disk; FAT labels were decoded as 8.3 names (fixed). Re-test on the laptop pending. `docs/usb-stick.md` now says which way of writing the stick allows saving.
- Not tested yet: NVMe/SATA on the desktop-orion; UAS-only devices; FAT volumes not made by us (other sticks with disk images: Phase 10). A power cut in the last step of a replace can leak the old file's clusters (space only, ADR 0013).

## Phase 5: Graphics (ADR 0014)

- [x] `shared/video`: layout (integer scaling, optional PAL/NTSC pixel aspect from VICE's values, VICE border modes from `vicii-timing.h`, small-screen fallback), scaler, optional scanlines; host tests with hand-computed layouts for 640×480 … 3840×2160.
- [x] Kernel `gfx`: full-screen RAM back buffer, row copies of the picture rectangle into the write-combined framebuffer (per-pixel conversion for non-XRGB8888 formats), frame-time stats, 50.125 Hz pacing (sleep + spin, no catch-up rush, missed-frame count), EDID native mode + Limine mode list (framebuffer request revision 1) in the boot report.
- [x] Tests: `ktest-video` (QEMU BIOS + UEFI, VirtualBox EFI): 16 layouts read back exactly; 100-frame timing; pacing; EDID parser. The final screen is compared with the expected screen in **every pixel** at 1280×800 (BIOS, UEFI), 1920×1080 (BIOS, UEFI), 800×600, 640×480 (scales 2, 3, 2, 1); a host test shows the comparison catches one wrong pixel. Boot tests require the `video.mode`/`video.native` lines.
- Measured per frame: QEMU/KVM 1280×800 ≈ 0.2 ms, 1920×1080 ≈ 0.4 ms; VirtualBox 1024×768 ≈ 1.1 ms (max 3.2 ms). Pacing: 50 frames within 0.01 ms (QEMU) / 0.3 ms (VirtualBox) of 50 × 19.950 ms.
- Deviation (ADR 0014): native (EDID) mode instead of "highest GOP mode"; a wrong mode is fixed with `resolution:` in `limine.conf` (settings UI in Phase 10). No vsync on GOP: tearing possible, documented.
- `out/viceboot-video.img` (`cmdline: video-test`): the C64 test picture at 50 Hz with keys 1-4/A/S/N/M and a status line, for real screens (`docs/usb-stick.md`); QEMU `video-test-*` cases type keys and compare the screenshot.
- Not tested yet: real hardware (LAPTOP-VEGA 1920×1080 should give scale 3); non-XRGB8888 framebuffers only by the per-pixel path's code review, no test machine has one.

## Phase 6: Audio (ADR 0015)

- [ ] **6b USB Audio Class 1/2**, low priority (corrected 2026-12-06): ADR 0010 moved it into Step 1 as "the only sound path on laptops like LAPTOP-VEGA". That no longer holds: LAPTOP-VEGA has sound through HD Audio since ADR 0024 (its Intel audio DSP driven as plain HDA, ALC257 codec). USB Audio Class now only matters for PCs without an HDA codec (e.g. laptops whose codec sits behind SoundWire). Needs isochronous transfers in the xHCI driver. Not started.

- [x] `shared/hda`: verbs, connection lists (ranges; length counts entries), output path planning over the widget graph (all analog line-out/speaker/headphone pins, DFS through mixers/selectors, loop-safe, no selector conflicts), setup verbs (power, stream tag, format, selects, amps at 0 dB, pin out/HP, EAPD), stream formats, sine generator without libm. 7 host tests with modelled codecs.
- [x] Kernel HDA driver: reset, CORB/RIRB (polled; RIRBSTS cleared after each response, QEMU stops otherwise), codec/AFG/widget discovery, one 48 kHz 16-bit stereo output stream with a 32 KiB ring. Ring management: 40 ms latency limit, zero invariant (never stale audio after an underrun), underrun recovery past the FIFO, counters. 1 kHz tick tracks the position.
- [x] Tests: `ktest-audio` on QEMU (ICH6 + hda-output BIOS/UEFI, ICH9 + hda-duplex UEFI) with the WAV recording checked by xtask: 999.99 / 1999.96 Hz, 1500.0 / 1000.0 ms, peak 16384, silent gap, no clicks; underrun counts exact; latency ≤ 40 ms. VirtualBox (STAC9221): 4 outputs found, DMA rate within 0.2 %. Debug mode plays a chime (tested). Boot tests require `audio.out:`.
- Found and fixed while testing: RIRB flow control (QEMU stopped answering after one response); stale audio after underruns (20 ms silence-ahead was not enough when QEMU fetched in bursts → zero invariant). QEMU's `hda-*` codecs run with `use-timer=false`: with timer pacing QEMU itself dropped 2048-frame chunks (kernel saw all frames consumed, ADR 0015).
- [x] **HDA gaps closed against the owner's driver brief (2026-12-03, ADR 0023, branch `feature/hda-audio`)**. Step 0 found the driver already in place; the owner chose to keep it and fill the gaps. Done:
  - Driver split into `kernel/src/audio/hda/{regs,controller,codec,stream}.rs`: named register constants with widths; the PCI command write no longer clears status bits.
  - Immediate Command interface as a fallback for CORB/RIRB (`hda=immediate` forces it).
  - DMA position buffer, checked against LPIB at start and every 256 reads, falling back to LPIB (`hda=lpib` forces it).
  - Path log in the form `audio.path: codec 0: DAC 0x02 -> Pin 0x03 (Line Out)`, plus `audio.cmd:` and the position source in `audio.out:`.
  - Audio menu: *Sound card volume* (codec amp, dB curve), *Mute sound card*, *Output jack* (when there are 2+ outputs), saved as VICE resources. VICE's own volume is now labelled *Emulator volume*.
  - TODOs for IOC/MSI, HDMI, PCH TCSEL/snoop and jack sense; `docs/hda.md`.
  - Tests: 7 new host tests; `ktest-audio` gains volume/mute (checked in the recording: 50 % → peak 11052 of 16384, the muted tone absent) and the transport/position assertions; new cases `ktest-audio-immediate-uefi`, `ktest-audio-ich9-duplex-lpib-bios` and `vice-audio-menu-bios` (two codecs).
  - Results 2026-12-03: `cargo xtask test qemu` 128/128 (all five `ktest-audio-*` cases, `vice-audio-menu-bios`, the menu reference screens incl. `audio-sid`). VirtualBox `ktest-audio-efi` PASS: STAC9221 (`83847680`), 4 outputs, CORB/RIRB, position buffer, DMA 48110 Hz, volume/mute/output verbs answered (no recording in VirtualBox, so only verb acceptance there). In the first run `ktest-audio-uefi` failed with a 333 ms gap: the known QEMU audio-clock flake below (kernel saw exactly one underrun); it passed 4/4 reruns and in the full run. Full VirtualBox suite not rerun.
  - Not verified: anything audible. Nobody has listened to it yet: VirtualBox ran with the null backend. The owner should listen in VirtualBox (docs/hda.md) and on the desktop-orion. The runtime position-buffer fallback is untested (no emulator has a broken buffer).
- [x] **Intel audio DSP devices driven as plain HDA (2026-12-03, ADR 0024). Owner confirmed 2026-12-03: audio works on LAPTOP-VEGA (first real-hardware sound; headphone jack not tried yet).** Owner report: no sound on LAPTOP-VEGA. Windows' device list shows a **Realtek ALC257 HDA codec** (`INTELAUDIO\FUNC_01&VEN_10EC&DEV_0257`) on the HDA link of the Intel DSP `8086:7a50` (class 04.01). The earlier "no HDA codec" note was wrong: the probe script missed it, and it is fixed now. The driver now also takes Intel class 04.01 devices whose BAR 0 is HDA 1.0, and does the Intel steps from Linux:
  - D0, TCSEL;
  - with the multi-link capability: NOSNOOP cleared, CGCTL.MISCBDCGE off during reset, `intel_init_lctl`;
  - plus a last-resort link power-up if no codec answers.
  
  Logged as `audio.intel:`. Full QEMU suite 128/128 and VirtualBox `ktest-audio-efi` still pass (emulators have no DSP device and no multi-link capability, so that path is **untested**). Waiting for the owner: boot `viceboot-debug.img` on LAPTOP-VEGA, listen for the chime **with headphones and on the speakers** (gaming laptops often have I2C smart amplifiers we can't drive), photo of the `audio.*` lines.
- Earlier note, superseded by ADR 0024: "LAPTOP-VEGA's speakers are on Intel's audio DSP (`8086:7a50` class 04.01, not HDA) and its HDMI audio is digital: no sound there in Phase 6." The desktop-orion (Realtek ALC897) is the real-HDA test machine: boot `viceboot-debug.img`, listen for the chime, photo of the `audio.*` lines. **Deferred**: the owner works on it over RDP (2026-12-01), so it can't be booted from a stick for now.

## Phase 7: Network (ADR 0016)

- [x] **7a** Core: `NetDevice` trait, smoltcp 0.14 (0BSD) polled from the 1 kHz tick, DHCP or `net=static:` on the command line, kernel TCP and UDP sockets (non-blocking; what Phase 8's BSD calls wrap). virtio-net 1.0 driver.
- [x] **7b** Intel e1000 family in one driver: 8254x, 82574L/82583, 82575/82576/I210/I211 (igb: queue enables, advanced receive descriptors because QEMU's 82576 lacks legacy write-back, PHY power-up over MDIO).
- [x] **7c** RTL8139 (tested). RTL8169/8111/8168/810x/8125/8126 "r8169" driver written; no emulator. **RTL8168H on LAPTOP-VEGA works since 2026-12-06** (two starts at boot, ADR 0025 addendum 12, see the network review below); the other chips (DESKTOP-ORION RTL8125) are not tested.
- [x] **7d** USB Ethernet CDC ECM, with USB-layer support: CDC MAC descriptor, configuration choice preferring CDC over RNDIS, non-blocking bulk transfers.
- [x] Tests (`ktest-net`): link, DHCP (or static), guest→host TCP (nonce), UDP round trip (nonce), host→guest TCP echo of 64 KiB through a port forward. QEMU: virtio (BIOS, UEFI, static), e1000 (BIOS, UEFI), e1000e, igb, rtl8139 (BIOS, UEFI), usb-net (BIOS, UEFI). VirtualBox NAT: 82540EM, virtio (host side as a PowerShell script on Windows; `--nat-localhostreachable1 on`). Boot tests require `net.ip:`.
- Found on the way: QEMU's igb has no legacy receive write-back; VirtualBox 7 blocks 10.0.2.2 → host loopback by default; my first UDP host responder quit before the guest's UDP test ran (tests run in name order).
- [ ] **7f** (Step 1 per ADR 0010, needs real hardware to test): CDC NCM, RTL8152/8153 and AX88179 USB adapters, Intel igc (I225/I226) and I217–I219. Real-hardware check of the r8169 driver: RTL8168H done 2026-12-06, RTL8125 open.

## Phase 8: Userland (ADR 0017)

- [x] **8a** Ring 3: TSS RSP0 stacks, SYSCALL/SYSRET entry (interrupts on during calls), static ELF loader (ET_EXEC and static PIE), initial stack with auxv, user memory (brk, mmap incl. private file mappings, mprotect, munmap), SSE enabled for user code, ring-3 exceptions end the process with 128 + signal. Linux x86-64 syscall subset: files/dirs through the VFS (incl. getdents64, fstatat, rename, truncate), fds with dup/fcntl, clocks/sleep, uname, getrandom, arch_prctl (TLS), signals accepted not delivered; unknown calls → ENOSYS logged once.
- [x] musl 1.2.5 (GPG-verified, pinned) built by xtask with clang; test programs in `userland/tests/` are run **on Linux for the expected result** and must match byte for byte on VICEBOOT: hello (args/env/exit code), files (FAT32 /disks), malloc stress (64 MiB), float/libm, timing, a segfault (exit 139, kernel carries on, no frame leak).
- [x] **8b** Sockets + poll/ppoll/select/pselect6 as syscalls (TCP blocking and non-blocking, listen pool, accept, lingering close; UDP). `userland/nettests/sockets.c` matches its Linux run against the host side (`xtask/src/sockhost.rs`). Found by it: fcntl(F_GETFL) self-deadlock on sockets; lingering connections reset at process exit (fixed: up to 2 s to finish).
- [x] **8c** C++: libc++/libc++abi/libunwind 18.1.3 built against musl (GPG-verified LLVM source, pinned); `userland/tests/cxx.cc` (virtuals, RTTI, exceptions, containers, iostream, fstream, static ctors/dtors) matches Linux.
- Tests: `ktest-user` (QEMU BIOS + UEFI, VirtualBox EFI), `ktest-usernet` (QEMU BIOS + UEFI; VirtualBox skipped, its network is covered by `ktest-net`).
- Not yet (when VICE needs it, Phase 9): threads (`clone`, real futex waits), pipes, signal delivery, keyboard on stdin. Noted: QEMU's NAT gets no immediate reset when it connects to a guest port nobody listens on yet (it retries after 3 s); worth checking whether smoltcp should answer such a SYN with RST, as Linux does.

## Phase 9: VICE port (ADR 0018)

- [x] **9a** x64sc 3.10 built static for musl by xtask (`xtask/src/vice.rs`): pristine `vice/` mirrored into the cache, overlay `vice-port/` (headless UI's `video.c`, `vsyncarch.c`, `ui.c`, `archdep.h`), VICE's own configure with generated `vb-cc`/`vb-c++` wrappers, zlib 1.3.1 (GPG-verified, pinned), incremental (only changed libraries are rebuilt; a header change reaches every library). Stripped binary 3.7 MiB in the ramdisk with VICE's palettes and the ROMs from `roms/` under `/vice`.
- [x] Kernel devices `/dev/vbvideo` (frame → Phase 5 scaler), `/dev/vbaudio` (→ HDA queue; a 48 kHz null sink without audio hardware), `/dev/vbinput` (keyboard through `c64keymap` → C64 matrix + SHIFT handling, RESTORE, first pad → port 2), `/dev/null`, `/dev/zero`; `readlink("/proc/self/exe")`; per-syscall statistics.
- [x] `ktest-vice` (QEMU BIOS, UEFI, UEFI + invariant TSC): the frame after 3 C64 seconds is **byte-identical to the same binary on Linux**; real time 50.11–50.14 frames/s (PAL 50.125) from frame 50 on, with and without the sound device; clock monotonic; no VICE errors.
- [x] **9d** Accuracy: 66 VICE testprogs (CPU 64doc/Acid800/asap, CIA ciavarious/irqdelay, VIC-II sprite collisions; options from VICE's own testbench list, SVN r46462, SHA-256 pinned, test-only, no licence statement) give **exit 0 on Linux and the same on VICEBOOT: 66/66** (`ktest-testprogs-invtsc-uefi`, 114 s). The first version "passed" with VICE failing to start on both sides (program path not last); xtask now rejects a reference that isn't all 0, and the kernel test asserts it.
- [x] **9b** Boot straight into VICE: the normal kernel starts `/bin/x64sc` under a supervisor (`kernel/src/vicerun.rs`: restart on exit; after a crash an error screen with the log paths, `/logs/crash.txt`, restart; `ktest-vicerun` BIOS + UEFI). VICE's home is `/config/vice`, its log `/logs/vice.log`; a RAM filesystem provides `/tmp` and, after an ISO boot, `/config`, `/disks`, `/logs`. The overlay detects BASIC's READY in screen memory and reports it (`vice.ready:` with a breakdown). **Fast cold start**: warp from power-on until READY (at most 3 C64 seconds; untouched if warp is already on; `+vbfastboot` turns it off). The boot cases (QEMU BIOS/UEFI × img/ISO/USB/USB-MBR) compare the screenshot with VICE's start screen as the same binary renders it on Linux, pixel for pixel except the cursor cell: 8/8 identical. **Boot time in QEMU: READY 1.7–1.9 s after the kernel started** (VICE starts at 120–250 ms); **VirtualBox: 0.7–0.9 s (EFI), 1.3–1.7 s (BIOS)**, target < 3 s met (from CPU reset incl. VirtualBox's firmware: 6.6 s, measured with the TSC where it counts from reset). VirtualBox boot cases (BIOS/EFI × img/ISO): start screen pixel-identical to Linux. The Phase 1 test pattern stays available (`cmdline: test-pattern`, cases `test-pattern-*`).
- [x] **9c** `vice-keyboard-monitor-{bios,uefi}`: QEMU types `PRINT 42` + RETURN on the booted C64 (PS/2 → kernel → c64keymap → /dev/vbinput → VICE → BASIC); xtask reads the C64 screen memory over **VICE's binary monitor on TCP 6502** and finds ` 42` (found and fixed: keys pressed and released within one frame were lost; the overlay now changes each key at most once per frame). `ktest-vicemedia-{bios,uefi}`: **D64** autostart through the emulated 1541 (exit 42), **CRT** cartridge at power-on (exit 43), **gamepad** event → control port 2 (exit 17 = up + fire; injected into the kernel's input queue, QEMU has no USB gamepad), **SID tone** in QEMU's HD Audio recording: 440.0 Hz for ~4.9 s, steady. Test media are generated by `xtask/src/c64media.rs` (hand-assembled 6502, unit-tested).
- [x] Fast user clock (ADR 0018): without a usable TSC every clock read was a timer-device VM exit (100 µs on VirtualBox: VICE ran at 18–19 of 50 frames/s there). User clocks now read a value the 1 kHz tick keeps, re-anchored every 4 ms (≤ 3 ms from the precise clock on VirtualBox, monotonic; sleeps also wait for it). The per-syscall statistics count in TSC ticks (they had added two PM-timer reads to every call). **VirtualBox EFI now: 50.10–50.20 frames/s** in 3 consecutive runs (`ktest-vice-efi`); one earlier run of the same code gave 49.04 (no cause found; host load suspected; watching). `clock_gettime` there: 1.1 µs instead of 62–100 µs.
- Results 2026-12-02: QEMU suite 112/112; VirtualBox 40/41 in the full run (the failure: `ktest-vice-efi`, before the statistics fix), all affected cases rerun green; skipped on VirtualBox: `ktest-testprogs` (runs in QEMU), and the QEMU-device tests as before.
- Testprogs now run with `-seed 1`: with VICE's time-based seed, `CPU/Acid800/cpu_timing.prg` failed about 1 run in 4 on Linux as well (caught by the reference check).
- Found and fixed on the way: serial output blocked callers for the transmit time (now a ring fed by the timer tick); user stdout mirrored to the serial port cost VICE a second (now kept per process); **QEMU's serial log on /mnt/f cost ~230 µs per byte** (9P write per byte; the 6 KB boot report took 1.1 s), now written on the Linux filesystem and copied at the end: 7 µs per byte, every QEMU case got faster; VICE's `-default` resets `-directory`; warp mode drops frames by wall clock (no warp for frame comparisons); VICE 3.10 has no `WarpMode` resource and applies its start-up warp setting after the first frame; a stub `readlink`.

## Phase 10: C64-style settings UI (ADR 0019), in progress

- [x] **10a** Engine `libvbui.a` in the VICE overlay (`vice-port/vbui/`): a 40×25 screen of screen codes + colours drawn with the glyphs of the CHARGEN ROM VICE loaded (lower-case set) into VICE's draw buffer, so VICE's palette and render path apply; PETSCII frame with caption, reverse selection bar, title and help line. It implements the API of VICE's SDL UI (`uimenu.h`, dialogs, file requester, message boxes), and **VICE's own SDL menu definitions are compiled unchanged** from the pristine tree (`vice-port/vbui/sdl-files.txt`: drives, cartridges, datasette, user port, joyports, SID, sound, C64 model, reset, speed, JAM, snapshots + their actions). Opens with F12 (resource `VicebootMenuKey`, F1–F12 and a few others); emulation pauses (the menu runs in a CPU trap like the SDL UI), sound is suspended.
- [x] Input: the kernel has a **UI input mode** (ioctl): every key as a host key with modifiers and character, mouse motion/buttons/wheel; joystick also navigates. Keyboard mapping (symbolic/positional), layout (US/German) and pad swap are VICEBOOT resources passed to the kernel by ioctl.
- [x] Sections: Disk drives, Cartridges, Datasette, User port, Joysticks and gamepads, Keyboard, Video (aspect, scanlines, borders, picture, palette: 13 VICE palettes now in the image), Audio, Machine (model incl. PAL/NTSC, reset, speed/warp, JAM, fast boot), Network (IP, binary monitor on/off + address), Snapshots (slots in /config), File browser (from `/disks`, C64-style directory with blocks/"name"/type, image contents for autostart), System info (hardware lines from the kernel log, kernel log viewer, VICE log viewer), Default settings.
- Found and fixed: `access()` did not know the device paths (`/dev/vbvideo`), so the overlay's VICEBOOT check failed and the monitor stayed off once the forced flag was gone (caught by `vice-keyboard-monitor`).
- [x] Persistence: saved to `vicerc` in VICE's home (`/config/vice`) with temp file + rename when the menu closes after a change. The binary monitor is now a resource default on VICEBOOT instead of a forced command-line flag, so "off" survives a restart.
- [x] Tests: `ktest-vice` runs the menu by key script (`-vbuiscript`) and requires **13 screens (all top-level sections with machine-independent content + main menu + SID and model submenus) byte-identical to the same x64sc on Linux**; system info reads the kernel log; a changed setting is saved and shown after a VICE restart. `vice-settings-menu-{bios,uefi}`: QEMU presses F12 over QMP → screenshot equals the Linux main-menu frame pixel for pixel; Esc → VICE's start screen is back.
- [x] Network settings from the menu (2026-12-07): Network → Address from (DHCP/static), Static address (`a.b.c.d/prefix`), Gateway, DNS servers (up to 4), Save network settings. Entries are checked when typed (an invalid one is refused with a message); Save writes `/config/network.conf` (temp file + rename) and says it applies from the next start. The kernel reads the file at the network step (`kernel/src/net/netconf.rs`); a `net=static:` word in `limine.conf` still wins; a file it can't use is logged and DHCP runs. `mode=dhcp` keeps the static values in the file, so switching back restores them. Tests: `ktest-net-conf-static-uefi` (file with a static address: no DHCP, the static address used, echo test passes), `ktest-net-conf-dhcp-bios` (file with `mode=dhcp` and a different static address: DHCP lease, the address ignored), the parser on 3 good and 10 bad files in `ktest-net`, and `ktest-vice` `settings_menu_writes_the_network_settings` (menu by key script: static entries incl. a refused invalid gateway, saved file parsed by the kernel's parser; then back to DHCP: the static values are shown again and kept in the file). Full QEMU suite 2026-12-07: 142/143; the one failure was `vice-text-monitor-bios`, whose key path to "Telnet monitor" moved with the new rows (fixed, passes). Found on the way: `mmd` asked on the terminal when the folder existed and a test run hung there for hours (now `-D s`, stdin closed).
- Docs: docs/usb-stick.md "Network settings: DHCP or a fixed address".
- Mouse and joystick navigation in the menu: **dropped** (owner, 2026-12-11; ADR 0019 addendum 1). The untested code was removed; the menu reads and drops mouse and gamepad events.
- [x] PCs without a network card (owner request 2026-12-11, ADR 0034): the kernel's `listen` works without a network (as on Linux), so VICE's monitors start without errors and saved settings stay usable; VICE asks the kernel (`VB_IOC_NET_STATE`) and shows `No network card detected: / WiC64, RS232/TCP, monitors won't work.` in the bottom border for 10 s (only on screen, not in VICE's frame); Network → IP address says `no network card` and RETURN explains it. Tests: `ktest-user-nonic-uefi` (listen.c as on Linux without a NIC; fails with the old `listen`), `nonic-uefi` (notice on screen, then the Linux start screen exactly; saved vicerc used), `ktest-vice` `settings_menu_shows_the_network_card_state` (QEMU: address; VirtualBox: no network card). `test quick` 39/39; full `test qemu` 147/147 (+ host tests); `test vbox` 38/44 at first: the 4 boot cases failed on the notice (their VMs have no NIC; the check now accepts the Linux start screen with the notice, everything else exact, rerun 4/4 PASS), plus `ktest-vicemedia-efi` (known, below) and `ktest-net-virtio-net-efi` (new flake, below). VirtualBox `ktest-vice-efi` PASS. Docs: docs/usb-stick.md "A PC without a network card".
- [ ] "Real-device bridge" entries (drives, cartridges, user port): Phase 11.
- [ ] Optional 80-column mode: not built (ADR 0019).
- [x] Owner test on the real PC (2026-12-02): the menu works; feedback: no visible way to save the settings (they were only saved silently when the menu closed after a change). Added to the main menu: **Save settings** (confirmation with the file path; warns when /config is only in RAM), **Save settings on exit** (on by default), **Load saved settings**. Test: `ktest-vice` `settings_menu_save_item` (on-exit off → nothing saved; Save settings → saved and confirmed).
- Results 2026-12-02: QEMU suite 115/115 (new: `vice-settings-menu-{bios,uefi}`, three menu tests in `ktest-vice`); after the save items 114/115 (`ktest-audio-bios` flake, see Known failures; passes on rerun). VirtualBox not rerun for Phase 10 yet.

## Release v0.1.0 (owner request 2026-12-11, ADR 0035), in progress

- [x] ROMs from the stick: the kernel copies every VICE ROM it finds in the stick's `roms` folder (recognised by SHA-1, `shared/romset`) into `/romset`; VICE gets `-directory /vice:/romset`. Damaged copies are named; without the C64 ROMs a message screen explains the three steps (English + German) and the kernel log is saved to the stick. `fs.roms:` now counts built-in and stick ROMs.
- [x] `cargo xtask release <version>`: images without ROMs (normal + debug, MBR), README.txt/LIESMICH.txt/LICENSE.txt/THIRD-PARTY-NOTICES.txt/VERSION.txt and `roms\LIES-MICH_READ-ME.txt` on the stick, zips + SHA256SUMS in `out/release/<version>/`; every image searched for pieces of every ROM (guard with positive-control tests). `v0.1.0`: two zips of 5.7 MiB.
- [x] README.md (English) and README.de.md (German): what it is, status, writing the stick, **getting the ROMs from VICE for Windows** step by step, booting, keys, folders, troubleshooting, building, licence.
- [x] Tests: `release-noroms-uefi`, `release-damaged-uefi`, `release-vicewin-usb-uefi` (the `C64` + `DRIVES` folders as the README says, from a USB stick: 24 ROMs, screen as on Linux), `release-wholefolder-bios` (the whole VICE folder), host `romset` (4 tests incl. "whole VICE folder: no other machine's ROM taken") and the guard's tests in `host-xtask`. `test quick` 104/104.
- Full `test qemu` 2026-12-11: 151/152; `ktest-vice-uefi` failed once in the parallel phase: "the fast clock is 8334940 ns away from the precise one" (limit 5 ms; alone 6/6 PASS at ~1 ms). Cause: the test read the fast clock, then the precise one, so a host pause between the reads counted as clock error. Fixed in the test: each fast reading is bracketed by two precise ones, interrupted brackets (> 200 us) are skipped and counted; `--only ktest-vice` 9/9 with 2-4 skipped samples per run.
- `test vbox` 2026-12-11: 42/43 (10 skipped with reasons); `ktest-time-efi` failed once ("3 RTC seconds took 2152 ms by apic timer": VirtualBox dropping timer interrupts under load, the known VirtualBox-only issue above), rerun alone PASS. Not pursued (VirtualBox is not the main target).
- Release images rebuilt from `ed15b2c`: `out/release/v0.1.0/` (two zips of 5.7 MiB, no ROM inside).
- Pushed 2026-12-11 (`a38939d`, tag `v0.1.0`); **draft** GitHub release `v0.1.0` with both zips and SHA256SUMS (uploaded digests match).
- [x] Owner hardware test 2026-12-11 (draft release image): works without ROMs (the instruction screen) and with the ROMs from VICE for Windows (owner: "Works"; PC not stated).
- Screenshots from the test suite in `docs/images/`, shown in README.md, README.de.md and docs/usb-stick.md.
- [x] Release `v0.1.0` published 2026-12-11 (owner): https://github.com/4w50m3d3v516n3r/VICEBOOT/releases/tag/v0.1.0 (private repository: visible to people with access).

## VICE features (owner goal 2026-12-02: as many of VICE's original features as possible; WiC64 first)

Audit and work list: `docs/vice-features.md` (order agreed with the owner).
- [x] Drive ROMs for 1540/1570/1571/1581/2031/2040/3040/4040/1001/D9090 copied from `vice/data/DRIVES/` to `roms/` (owner approval; git-ignored). CMD drives: VICE ships no ROMs (owner's own copies needed). Not yet tested with D71/D81 images.
- [x] **F1 DNS**: generated `/etc/resolv.conf` + `/etc/hosts`, DNS servers in the static config, `sendmsg`/`recvmsg`. `ktest-usernet`: `getaddrinfo("www.wic64.net")` on VICEBOOT gives what Linux gives. Note: this test needs working DNS on the build host.
- [x] **F2/F3 libcurl 8.23.0 + Mbed TLS 3.6.8, WiC64** (ADR 0020): VICE `--with-libcurl`; WiC64 selectable under User port devices, VICE's WiC64 settings menu included. Kernel: `eventfd`/`eventfd2` (curl needed it; without it the WiC64 reported a random 192.168.x.x IP). curl built with `curl_disallow_alarm=yes` (no SIGALRM on VICEBOOT). `ktest-wic64-{bios,uefi}` pass: a C64 program on the emulated user port gets the version, IP 10.0.2.15, HTTP GET, HTTPS GET, TCP open/write/read/close (echo) and the local time from the host side. Not yet tried against the real internet (`x.wic64.net` portal) or on real hardware.
- [x] **The owner's own drives** (ADR 0021, owner report 2026-12-03: a FAT32 partition added to the stick with Windows was not visible). Every other FAT32 partition (not the boot partition, not EFI system partitions) is mounted read-only at `/disks/<label>`, so the file browser shows it as a folder; `fs.drive:` lines in System info. `ktest-drives-{bios,uefi}`: the boot image plus a "MYDISK" partition and a PC disk with an ESP; listing, contents, read-only errors, ESP hidden, VICE runs the PRG, and the menu path F12 → File browser → MYDISK → TEST.PRG starts it; the partition is byte for byte unchanged. Test scripts gained `RUN` (end without quitting). Not yet: hot-plug, writing, exFAT/NTFS. Waiting for the owner's check on the real stick.
- [x] **Menu features, batch 1** (2026-12-03): *Printers*, *RS232 (over TCP/IP)*, *Screenshots and recording* in the settings menu; VICE's working directory is the new `/output` folder on the stick (printer output). `ktest-vicedevices-{bios,uefi}`: BASIC printer output in `/output/print.dump`; RS232 both ways with a host TCP server; BMP screenshot and WAV recording (the tone program, not silent) through the menu. A BASIC tokenizer for test programs (`c64media::basic_prg`). Upstream VICE bug noted (no samples with `-sounddev dummy`). Menu reference screens for the new sections.
- [x] **MBR image delivered** (ADR 0022, owner choice 2026-12-03): `out/viceboot-mbr.img`, recommended for sticks, because Windows gives its partition a drive letter (`disks`, `output`, `config`, `logs` open in Explorer). Tests: `boot-{bios,uefi}-usb-mbr` (existing) and new `ktest-persist-{bios,uefi}-mbr` (saving, mtools read-back, fsck clean). Waiting for the owner's check on LAPTOP-VEGA.
- [x] **Menu features, batch 2** (2026-12-03): *Video* gains VICE's colour and CRT controls, VSP bug, audio leak and sprite collisions (VICE's `menu_video.c` unchanged, entries picked by label; brightness and CRT blur checked to change the frame, VICE's scanline shade does nothing at 1x1). *Machine* gains *RAM pattern at power-on*, *ROM files*, *Memory expansion hacks*. *Network* gains VICE's text monitor over telnet (TCP 6510, off by default). Tests: menu reference screens (`video-color`, `video-crt`, `machine-ram`, `machine-rom`, `machine-memhacks`), `vice-text-monitor-bios` (switched on with F12 over QMP, memory dump from the host). xtask: a failed VICE build no longer leaves a stale x64sc treated as current (`.build-pending`), and a changed overlay header forces a clean VICE build (stale objects crashed at start-up). Upstream VICE bug noted: if the log file can't be opened and stdout is not a terminal, VICE crashes in `log_helper` (NULL text). Full suite 2026-12-03: 123/124; the failure was `ktest-vice-bios` measuring 50.409 frames/s with `-sounddev dummy` (tolerance 0.25) under the suite's load; alone it passed (50.005). A known timing flake to watch.
- [x] **Fix: files copied to the MBR stick were invisible** (owner report 2026-12-03, LAPTOP-VEGA photos: `fs.boot-volume: none (... MBR disk 56494345, partition 1) is on a drive no driver can see`, `fs.mount: /disks memfs`, no `fs.drive` line for the stick). Cause: the stick had a GPT before; its backup GPT header survived at the end of the 116 GiB stick, and the kernel read the MBR only if neither GPT header existed. Now `gpt::read_table`: without a primary GPT a real MBR wins over a backup GPT. Tests: `host-gpt` (stale, damaged, unreadable backup; the old function shown to fail on the same disk), new QEMU case `boot-uefi-usb-mbr-stale-gpt` (1 GiB stick with the MBR image and a stale backup GPT: boot volume found, `/disks` fat32). System info shows `block.part:`/`block.gpt:` lines. Waiting for the owner's check on the real stick (rewrite with a new build). Full suite after the fix: 123/125; the two failures were timing checks under the suite's load, `ktest-vice-bios` (again: 50.479 frames/s with `-sounddev dummy`, the second full run in a row, so a real flake under load to fix: tolerance or measurement) and `ktest-audio-ich9-duplex-uefi` (gap 332 ms, want ~200); the audio case passed alone (164 ms).
- [x] **Network start-up and WiC64 (owner report 2026-12-03, ADR 0025)**: "mostly no DHCP IP; boot slower with a cable"; crash in VICE.
  Causes found: VICE's WiC64 did a blocking HTTP GET on every machine reset just to learn its IP (5 s DNS timeout before DHCP finished = `Sync is 4971 ms behind`); the WiC64 IP was frozen at the last reset (random 192.168.x.y if DHCP was later); a heap overflow writing that IP into a resource string (the crash: musl `a_crash` in `realloc`, `addr2line` on 0x6f18e9); smoltcp DISCOVER only every 10 s while r8169 dropped the link at boot; RTL8168G+ receive gate (`MISC` bit 19) never opened.
  Fixes: VICE patch `vice-port/patches/0001-wic64-local-ip.patch` (new patch mechanism in xtask); r8169 opens the receive gate, keeps a working link, RxConfig as Linux; DHCP every 2 s, restart on link-up, switch to a device with link; UDP bind/connect fail at once without an address; resolv.conf `timeout:2 attempts:2`; `getsockname` gives the UDP route address; `TCP_NODELAY`; state queries without double polls; crash.txt lists program addresses from the stack.
  Tests: qemu suite 127/128 (the one failure: the known `ktest-vice-bios` frame-rate flake under load, 50.412 frames/s; alone it passed), all 11 `ktest-net` NIC cases, nettests compare with Linux incl. UDP route address and TCP_NODELAY echo, `ktest-wic64` (IP 10.0.2.15). Lease in QEMU at 73 ms after the stack starts. **Not verified on LAPTOP-VEGA yet** (RTL8168: owner test pending). Seen, not fixed: QEMU slirp drops one packet per new flow now and then (1 s retransmit; also before these changes); USB CDC network 64 KiB echo 0.5 s vs ~5 ms on PCI NICs (separate item).
- [x] **Network round 8 (review, 2026-12-04)**: other drivers stopped DMA before freeing (AHCI ports left FRE on over freed pages: the +0x400 write in round 6), r8169 back to Linux order without the experiments, guard page, ASPM/L1SS off, receive acceptance test (`tools/rx_blaster.py`, `rxtest`, QEMU `ktest-rxtest-uefi`) (ADR 0025 addendum 7). Owner log 8 (2026-12-04): no crash, guard page clean, ASPM/L1SS were on and are now off, AHCI ports 4-7 DET 4 (no disk, stopped); still 162 of 173 received frames empty (no RDU/FIFO), DHCP offers arrive but no ACK, so no address.  Owner log 9 (2026-12-05, blaster run): no rxtest line in the saved log (last save at 120 s); 241 of 256 frames empty; **guard page DIRTY, 511 dwords from +0x0**, first seen when the ring wrapped (clean at 60 s, next 147). Audio clicked during the test.
- [x] **Network round 9 (2026-12-05)**: ground truth and variant matrix for the RTL8168H (ADR 0025 addendum 8): receive buffers filled with 0xA5 and every completion classified, non-intact ones dumped, chip-owned buffers with data logged; a landing zone of armed descriptors behind the ring; register dump in `ethtool -d` form; variants V0-V8 (RxConfig, 16 KiB buffers, minimal start, 1024 entries, memory above 256 MiB, Linux register values) run 4 s each when blaster frames are seen, the first passing one is kept, otherwise receive stays off; `rx_blaster.py --loop`, status line and log save every 5 s, VICE Network → Receive test. QEMU covers the blaster and `--loop` on virtio only (no RTL8168 model). Owner log 10 (2026-12-05): the same V0 settings fail at boot (data in other buffers) and pass after a re-start in the matrix (2008/2008, 7 laps); V3-V8 pass, V1 degrades, V2 reproduces the fault and runs past EOR into the landing zone. After the matrix: DHCP lease, 35,507/35,509 frames intact. At boot the chip was started before ASPM/L1SS were switched off (ADR 0025 addendum 9).
- [x] **Network round 10 (2026-12-05)**: r8169 switches ASPM/L1 substates off before the first chip start (was after; ADR 0025 addendum 10); variant matrix only with `cmdline: r8169.matrix`. Owner result (2026-12-05): **not fixed**, see the black-screen entry below.
- [~] **Network/WiC64 review (`docs/issues/network-wic64-review.md`, 2026-12-05)**, worked in the order of its section 1:
  - **W1 + C1 + C2 (RTL8168H, ADR 0025 addendum 11): verified on LAPTOP-VEGA 2026-12-06 (owner test results below the review list):**
    - restart until healthy: an untouched completion, a landing-zone hit or a dirty guard stops the chip and requests a full restart with new rings; at most 3 per boot, then `net: off`. Before, the first violation stopped the chip for good;
    - the stack restarts DHCP when the restart count changes;
    - old rings are quarantined (never freed);
    - `r8169.health` line once a start has proven itself;
    - boot start modes `r8169.boot=twice|link|linux`. `linux` adds Linux's FIFO-drain cleanup before the reset and the 8168H steps we skipped (ePHY table, ASPM entry latency, DLLPR/MISC_1/Config3 bits, EEE TX idle timer), checked against `r8169_main.c`.
    - No QEMU test possible: QEMU has no RTL8168 model. Rerun: 14 network cases, `ktest-rxtest-uefi`, both WiC64 cases and 13 boot cases, all pass. Owner test: one boot per mode; `r8169.restart` / `r8169.health` lines in `kernel.log`.
  - **N1 (ADR 0028)**, done:
    - frames the device refuses (`Busy`) wait in a transmit queue in the stack and go out in order;
    - smoltcp gets no transmit token while 64 frames wait;
    - `net.stack:` counts frames that waited and frames dropped.
    - Test: `ktest-usernet-txbusy-uefi` (`test.net.txbusy=4` refuses every 4th send): the socket programs still match Linux, with 27 frames waited and 0 dropped. Regression: `ktest-net` 11, usernet 3, rxtest, WiC64 2, `boot-uefi` 6, all pass.
  - **N2 (ADR 0028)**, done: `FIONREAD` (TCP receive queue, size of the next UDP datagram) and `FIONBIO` on sockets. Test: new sections in `userland/nettests/sockets.c`, output identical to Linux in `ktest-usernet-*` (3 of 3 pass).
  - **N3 (ADR 0028)**, done:
    - keep-alive 60 s and timeout 120 s on every TCP connection, 30 s while lingering;
    - `SO_ERROR`, the first `recv` and a blocking `connect` report the cause once: `ETIMEDOUT`, `ECONNRESET` or `ECONNREFUSED`.
    - Test (`tcp_dead_peer_times_out` in `ktest-usernet-txbusy-uefi`): an idle live connection stays open for 1.5 timeouts; a silent peer closes it 3000 ms after its last segment (timeout 3000 ms); a closed port is refused. A reset after the handshake is not tested.
  - **N4 (ADR 0028)**, done:
    - a device without link for 5 s (or stopped) loses its DHCP address, and the stack moves to another device with link (a static address moves with it);
    - shorter outages keep the address.
    - Test `net-failover-uefi` (virtio + e1000, QMP `set_link`): a 2 s flap keeps the lease; a lasting outage drops it after 5000 ms, and e1000-0 has a new lease 5.2 s after the link went down.
  - **N5 (ADR 0028)**, done:
    - `MSG_PEEK` (TCP and UDP) and `MSG_DONTWAIT` on `send`/`recv` and their `msg` forms;
    - a UDP datagram longer than the buffer is cut, as on Linux (it used to be dropped while `recv` kept waiting).
    - Test: `sockets.c` sections 2c/3d, output identical to Linux (usernet 3 of 3).
  - **N6 (ADR 0028)**, done:
    - `getrandom`, TCP sequence numbers and ephemeral ports come from a ChaCha20 generator with fast key erasure (`shared/chacha`, RFC 8439 vectors in `host-chacha`);
    - seeded from RDSEED, else RDRAND, else TSC jitter (logged as weak); re-seeded every 60 s and every 1 MiB.
    - Tests: `ktest-random-{bios,uefi}` (jitter, QEMU's default CPU) and `ktest-random-rdrand-uefi` (`-cpu max`: rdseed).
  - **N7 (ADR 0028)**, done:
    - poll bits as Linux's `tcp_poll` sets them: a peer half-close is `POLLIN | POLLRDHUP` (no `POLLHUP`), `POLLHUP` only when both sides are closed, `POLLERR` for an unreported error;
    - `select` follows the same mask.
    - Test: `sockets.c` 2d/5b, identical to Linux (refused `0x1d` -> `0x15` after `SO_ERROR`, half-close `0x2005`, both closed `0x2015`).
  - **M1 + C5 (ADR 0028)**, done:
    - the network is polled in CPU 2's tick (CPU 1 on two cores, CPU 0 on one), not on VICE's CPU 0;
    - CPU 0 takes over if the I/O CPU stops polling for 50 ticks;
    - the stack's clock is `fast_now_ns` (no PM-timer read per poll), and the longest poll fell from 0.9-4.7 ms to 15-29 µs;
    - found on the way: a same-CPU deadlock window on `TCP_SEEN` (N3), fixed.
    - Tests: `polled_on_the_io_cpu` in `ktest-net-*` (CPU 2, 201 polls in 200 ms); `ktest-net-iocpu-fallback-uefi` (CPU 0 takes over at full rate; its first run found a takeover bug).
  - **M4 (ADR 0028)**, done:
    - VICE patch `vice-port/patches/0002-wic64-curl-share.patch`: one curl share handle (DNS cache, TLS sessions, connections) and curl initialised once.
    - Test: the WiC64 C64 program fetches `/hello` twice, and the keep-alive host server must see both GETs on one connection (`2 GETs over one connection`). Without the patch the case fails (connections 1 and 2).
  - **V1 (ADR 0028)**, done:
    - VICE patch `vice-port/patches/0003-wic64-no-network-ip.patch`: without a route and without a curl connection the WiC64 reports `0.0.0.0`, not a random `192.168.x.y`.
    - Test: `ktest-wic64-offline-uefi` (`nonet`, `wic64-offline.prg`), passing in 933 ms. Without the patch it fails (exit 23, VICE logged `192.168.216.252`).
  - **T1 (ADR 0028)**, done:
    - The WiC64 test gains a host name (DNS cache: two GETs, one A query), a `!` URL, a 302 redirect, a 20000-byte reply (length and checksums on the C64) and 0x30 = 14 after the echo.
    - DNS reaches a host responder through the kernel test hook `test.net.dns=A:P`, because port 53 needs root.
    - Without patch 0002 the case fails: 2 A queries, 7 connections.
  - **C3 (ADR 0028)**, done:
    - e1000, virtio and rtl8139 switch bus mastering on only after reset and rings, with a log line that the net cases require. e1000 switches it off again on its error paths.
    - PCI command writes go through `set_command`, which writes only the command half, also in AHCI, NVMe and xHCI.
    - Found on the way: `ktest-ps2-bios` lost the mouse wheel 4 times in about 22 runs (wheel 0 after exactly 16 AUX bytes, then the 5 s timeout).
      - Cause: QEMU's PS/2 queue holds 16 bytes, which is 4 IntelliMouse packets. The test injected the wheel as the fifth event, so it found the queue full and stayed pending until an input event that never came.
      - Fix in the test: the wheel is injected only after the four packets are read (second handshake `VICEBOOT-INPUT-READY: wheel`, both wheel events in one QMP command). Result: 10 of 10 runs passed, 20 AUX bytes each.
      - It started showing up while C3 was in the tree. A link to C3 is not proven: the comparison runs without C3 most likely still had it built in.
  - **C4 (ADR 0028)**, done:
    - after the clock step, an armed boot logs `watchdog: active, ...` or `watchdog: inactive, no TSC frequency (N Hz)`;
    - the stall screen's timeline says 0 ms means "before the clock was calibrated", and the same line goes to the log.
    - Tests: every boot case requires `watchdog: active`; `ktest-time-*` checks the 1 kHz threshold; `watchdog-stall-uefi` requires the timeline line (`smp 0, fb+acpi 0, clock 0, apic 164, ...`). The inactive branch is untested, because QEMU always gives a TSC frequency.
  - **N8 (ADR 0029)**, done 2026-12-06: smoltcp's minimum TCP retransmission timeout is 200 ms (Linux's) instead of 1 s.
    - `kernel/vendor/smoltcp-0.14.0/` is the published crate, used through `[patch.crates-io]`; `diff -r` against `smoltcp-0.14.0.crate` shows only `RTTE_MIN_RTO` 1000 → 200 plus a comment (`kernel/vendor/README.md`). Initial RTO (1 s), doubling and the 60 s maximum unchanged.
    - Test `ktest-tcprto` (BIOS + UEFI, no NIC): client and server socket over an in-memory Ethernet loopback that drops chosen segments, simulated 1 ms clock. Resend gaps [200] for one loss, [200, 400] for two. Against the unchanged crate the same test measured [1000] and [1000, 2000] and failed.
    - Not verified: a real loss on LAPTOP-VEGA.
  - **M3 (ADR 0028)**, done 2026-12-06, built, **not verified on LAPTOP-VEGA yet**: full r8169 receive diagnostics (whole-buffer 0xA5 fill, `classify`, landing-zone and guard sweep, stray scan) only with `r8169.diag` (or `r8169.matrix`). By default a 16-byte 0xA5 head per buffer (`classify_head`) and zone descriptor 0 before every completion stay on: the automatic restart's two triggers. `r8169.order:` names the checks. QEMU network cases 12/12 unchanged (no RTL8168 model in QEMU); `ktest-net` checks `classify_head` against `classify`.
    - Owner check: one normal boot (expect `receive checks 16-byte head`, DHCP, `r8169.health`), one with `cmdline: r8169.diag` (expect `receive checks full (r8169.diag)`), both with 0 untouched.
  - **Not done:** M5 (threads, optional, large).
  - **Owner test W1 + W2 (LAPTOP-VEGA, build `0f5e991`, 2026-12-06), logs and photos kept by the owner, not in git:**
    - **W1, start modes** (cable in, one boot each unless noted):
      - plain (default then), 3 boots: the second received frame (ring slot 1, the router's DHCP reply) came back with a good status and an untouched buffer, 3 of 3, same descriptor value. One automatic restart each, lease about 100 ms later, before READY, no further fault. **These three logs are not kept** (the owner replaced them in the folder); the numbers are from the analysis that day.
      - `linux`: the same fault, one restart, lease at 984 ms. `link`: the same fault after 1 s of link, one restart, lease at 1993 ms (after READY).
      - `twice`, 6 boots (5 of them at least 2.5 min): **no fault, 0 restarts**, lease at 882-888 ms. With `rx_blaster.py --loop`: 79,575 of 79,575 stream frames intact, none missing, **312 ring laps**, no landing-zone hit, no descriptor-unavailable or FIFO-overflow event.
      - So the first start after the firmware is bad at the second frame, and any second start is clean. Cause unknown.
    - **W2:** with the cable, the WiC64 and the Network menu both show 192.168.178.122 from the DHCP server; one boot without the cable: the WiC64 shows `0.0.0.0` (V1). The owner reports the WiC64 software worked in all three start modes.
    - Seen, not acted on: interrupt status bit `0x4000` is set by the time of the first status read, before our first start (`link` boot), so it comes from the firmware's state; the old 64-frame health line came before a ring lap.
  - **Follow-up (ADR 0025 addendum 12)**, verified on LAPTOP-VEGA (build `7574ca3`, 2026-12-06):
    - `twice` is the default start on the 8168H family; other Realtek chips keep `plain` (untested). `r8169.boot=plain` restores the old start; `r8169.order:` names the mode and where it came from. Automatic restarts stay.
    - `r8169.health` only after the ring has wrapped (ring size + 1 intact completions, not 64).
    - `blaster-size` counter labelled with its sizes: it counts 3 of the blaster's 4 frame sizes (the 64-byte one is skipped), so 59,682 of 79,575 was correct.
    - Docs: `docs/usb-stick.md`, CLAUDE.md command words. No QEMU test can cover it (no RTL8168 model).
    - Owner check passed: one boot without a `cmdline:` word (`boot.cmdline:` empty), about 4.5 min, quiet LAN, cable in: `r8169.order: r8169-0 (start mode twice, default for this chip)`, DHCP lease at 883 ms, no `r8169.restart`, 258 frames received with 0 untouched / zeroed / partial / bad status and 0 landing-zone hits, `r8169.health: ... the ring of 256 wrapped, 257 intact completions ... (start mode twice, 0 restarts)` after about 4 min (saved at 255,986 ms). Interrupt status `0x4000` showed up again (`0x4085` from 60 s on), as noted above. Log kept by the owner, not in git.
- [x] **Black screen on LAPTOP-VEGA (issue `docs/issues/black-screen-laptop-vega.md`, 2026-12-05): closed, not reproduced since `8f29da8`, cause unknown**:
  - Owner test 1: black screen **with and without** the cable, so the network is not the cause.
  - The kernel log of a black boot (cable in) shows a healthy system: VICE's first frame at 822 ms, `READY` at 1347 ms, then VICE ran for 3 minutes behind a black panel. That is a display problem, not a boot stall.
  - **Made visible:**
    - boot watchdog: stall screen with the step and the log if VICE shows no frame within 8 s (ADR 0026);
    - Intel display engine state in the log at boot and 2/10/60 s after VICE's first frame: pipes, planes, PSR, FBC, panel power, backlight (ADR 0027).
  - **Attempted fix, NOT verified:** PSR1, PSR2 and FBC are switched off if the GOP left them on (ADR 0027; `igpu.keep` skips this).
  - **Owner test 2 (2026-12-05, build `8f29da8`):** booted to the C64 normally and with `igpu.keep`. The display state in the `igpu.keep` log is normal: PSR and FBC off, panel on, backlight 100%, and the plane scans out the GOP framebuffer. **The PSR/FBC hypothesis is wrong** (ADR 0027 addendum 1). The cause of the earlier black boots is unknown; two good boots do not prove a fix.
  - **Hardened:**
    - `nonet` (no network at all);
    - bus mastering off on every network controller before firmware DMA protection goes off;
    - r8169 starts its DMA only after the rings are set, with guard areas;
    - any write outside its memory stops the chip for good: ChipCmd 0, bus master off, `net: off`. Before, only receive was switched off (ADR 0026).
  - **Round 10 result** (same log): ASPM off before the start did **not** fix the RTL8168H. It still completes descriptors without data (240 of 255, frames in other chip-owned buffers), and wrote a status behind the ring at the end of the first lap (landing-zone hit at 180 s; containment held, no crash).
  - Tests:
    - QEMU `watchdog-stall-uefi` (stall screen screenshot) and `nonet-uefi`;
    - every boot case fails if the watchdog fires;
    - full qemu suite 131/132: the one failure was the known `ktest-storage-uefi` USB-fixture timeout, which passed when rerun alone (8.0 s). After a final stall-screen fix (log fitted to the rows left, step timeline added), `watchdog-stall-uefi` and the 13 boot cases were rerun: all pass;
    - the `igpu` code has no QEMU test: QEMU has no Intel display engine.
  - **Open:**
    - the cause of the black screen (not reproduced since `8f29da8`; if it comes back, the display state is in `kernel.log`, provided the machine runs for 70 s);
  - **Owner test 3 (2026-12-05, `8f29da8`):** 20 of 20 boots reached the C64 (10 with, 10 without the cable). Issue closed.
  - VT-d hypothesis (owner): the iGPU's unit had translation already off in the newest log and in the log of a confirmed black boot, so `iommu::init` did nothing there. Kept as a precaution: translation on an iGPU-only unit is no longer switched off, and the display state is dumped right after `iommu::init` (ADR 0027 addendum 2).
    - the RTL8168H receive fault: worked around 2026-12-06 (two starts at boot, ADR 0025 addendum 12), cause unknown.
- [x] **Network round 7 (LAPTOP-VEGA kernel.log 6, 2026-12-04)**: the RTL8168H ignores the end-of-ring bit of our 64-entry ring and writes statuses and frames past it (DMA to address 0, VICE crash). Rings now 256 entries = one page as Linux (ADR 0025 addendum 6). qemu 129/129. Owner test pending.
- [x] **Network round 6 (LAPTOP-VEGA kernel.log 5, 2026-12-04)**: chip keeps buffer addresses; data/status shifted between neighbouring frames; multicast reception off, trace fixed (completions only), past-ring-end check (ADR 0025 addendum 5). qemu 129/129. Owner test pending.
- [x] **Network round 5 (LAPTOP-VEGA kernel.log 4, 2026-12-04)**: not the caches (stale 0, late 0, never 58 of 64): the chip completes descriptors without writing their data. Raw trace of the first 80 completions (where the data goes), address rewritten on refill (ADR 0025 addendum 4). qemu 129/129 (no emulator has this chip). Owner test pending.
- [x] **Network round 4 (LAPTOP-VEGA kernel.log 3, 2026-12-04)**: received frames had the right lengths but zero contents, ring stalled after one pass: non-coherent DMA. Descriptor rings uncached, data buffers clflushed, PCIe Relaxed Ordering off, per-frame stale/late/zero counters, VT-d units logged and firmware DMA protection switched off (ADR 0025 addendum 3). qemu 129/129 (kernel-log case now with an emulated VT-d unit). Owner test pending.
- [x] **Network round 3 (LAPTOP-VEGA kernel.log, 2026-12-04)**: RTL8168H not out-of-band, gate open, frames both ways (rx 64 then stuck, tx 60), no lease. Linux 8168G/H start sequence incl. TxConfig auto FIFO and FIFO sizes, interrupt status acknowledged, opts2 cleared, PCIe no-snoop off; first frames logged with DHCP types (ADR 0025 addendum 2). qemu 129/129. Owner test pending.
- [x] **Network round 2 (owner 2026-12-04: still no DHCP on LAPTOP-VEGA)**: r8169 takes the chip from its firmware as Linux `rtl_hw_init_8168g` (clears out-of-band `MCU` bit 7, shared FIFO ready), packet filter reset; `net.diag`/`net.stack` counters; kernel log saved to `/logs/kernel.log` (ADR 0025 addendum, test `boot-kernel-log-uefi`). qemu 129/129. Owner test pending: if DHCP still fails, `kernel.log` shows whether frames are sent and received.
- [x] **F5 host mouse in C64 mode** (2026-12-03): kernel `VB_IOC_MOUSE` reports the mouse in C64 mode while VICE's `Mouse` resource is on (overlay `mousedrv.c`), `mouse_move`/buttons/wheel into VICE; menu Joysticks and gamepads → *PC mouse as C64 mouse*; `smp::spawn_on` for tests. `ktest-vicemedia`: 1351 on port 1 moved and clicked from CPU 1 while a C64 program waits (exit 51 after 2004 ms; negative control with `+mouse`: cycle limit, fails as it should). Not tested: NEOS/Amiga/ST/Micromys, paddles, real mice (PS/2 and USB feed the same queue). Open: light pen/gun.
- [ ] Next (agreed order, docs/vice-features.md §7): light pen (F5 rest); drive ROMs 1571/1581 with D71/D81 tests and the virtual file-system drive; Ethernet cartridges (F6, raw frames); F4 time zone/RTC, F7 sampler, FunMP3, MIDI, hardware SIDs. Small leftovers: Burst mode mod menu (`burstmod_menu`), PNG screenshots (libpng), long menu labels cut off.
- [ ] Owner checks pending: MBR stick on LAPTOP-VEGA with a new build (files in `disks` visible, settings saved).
- [x] Owner check, real WiC64 programs on LAPTOP-VEGA: done 2026-12-06. The owner reports that WiC64 programs ran in all three start modes tested (`linux`, `link`, `twice`), cable in (W1/W2 owner test above).

## Phase 11: Hardware bridges for real C64 peripherals over USB

### 11.1 Real drives through a ZoomFloppy / xum1541 or an XU1541 (ADR 0031, accepted 2026-12-28)

Started on a PC without the toolchain (QUESTIONS.md Q8), continued on the PC that has it (owner,
2026-12-28). Everything below now runs in the pipeline, except where it says otherwise.

- [x] **Built and run on the PC with the toolchain** (2026-12-28). Two fixes were needed:
  - the kernel didn't link: its build script's cached output still named a deleted worktree
    (`/home/hack/wt187`, from 2026-12-18), not a mistake of this phase; `kernel/build.rs` now watches
    its linker script by absolute path (docs/c64-notes.md);
  - VICE didn't build: `opencbm_vb.h` was not in the overlay (`xtask/src/vice.rs`), as `viceboot.h` is.

  Then `test quick --area usb` 29 of 29: `host-iecbridge` 31 tests, `ktest-iec-bios`/`-uefi` 4 of 4
  (no adapter; simulated xum1541 and XU1541 through the OpenCBM functions, output compared line by
  line with the transcript; a stuck drive). Negative control: one word of the program's output
  changed (`bytez`), `ktest-iec-bios` failed on exactly that line; restored. `test quick` 85 of 85.
  Full suite (`test qemu`): 578 of 579. The one failure is the known demo hang of `c64rs-acceptance-*`
  under load (below; the fifth time, again `-viceboot-bios`; C64 in TKSA $EDD6/$EDD9, drive idle,
  `$90` = $80); passed alone. No case of the USB start-up or the image changed its result.

- [x] Protocol facts checked against OpenCBM's sources (ADR 0031 addendum 1, `docs/resources.md`).
  ZoomFloppy = a board with the xum1541 firmware: one driver for both. The XU1541 is a second
  protocol (low speed, control transfers only).
- [x] **11.1a `shared/iecbridge`** (2026-12-28; host tests only, see above): trait `Usb` (what the kernel must give), trait
  `Bridge` (listen, talk, open, close, unlisten, untalk, write, read, eoi, reset), host side
  `Xum1541` and `Xu1541`, simulated `XumDevice`, `XuDevice`, `Bus`, `Drive`.
  - Tested: 30 host tests pass with Windows' cargo. The bytes on the wire against lists taken
    from OpenCBM's host code; LOAD (byte by byte and in blocks), directory, SAVE, commands,
    `M-R`/`M-W`, a missing file, a number without a drive, two drives, reset, a drive that
    never answers (timeout, bus reset, next command works), an adapter pulled out, firmware
    too old, tape mode, boot loader. Two mistakes put in on purpose made 2 and 7 tests fail.
  - Not tested: the case `host-iecbridge` itself (registered in `xtask/src/main.rs`, which does
    not compile on Windows), any real adapter, any real drive.
  - The simulated adapters were written by me from the firmware sources. They can share a
    misreading with the host code that the wire lists do not catch; only hardware settles that.
- [x] **11.1b kernel and C side** (2026-12-28). Written without the toolchain, run since on the PC
  with it (`ktest-iec-bios`/`-uefi` 4 of 4, "Built and run" above).
  - `xhci::control_timed`: its own time limit, the real length of a short answer (Interrupt on
    Short Packet on the data stage), an error in any stage ends the wait and EP0 is reset
    (`recover_ep0`). The old `control`, which enumeration uses, is unchanged on purpose: its
    errors still cost 1 s and leave EP0 halted; worth moving over once this one has run.
  - `usb/iec.rs`: `iecbridge::Usb` on xHCI, attach by `iecbridge::identify`, one adapter behind
    `/dev/iec0`, `iec:` lines in the log and in Hardware and drivers. A pulled adapter is told by
    the root port's connect bit (the kernel has no unplug events).
  - `/dev/iec0` (`user/dev.rs`): ioctls `0x5642_0040`..`4A`; `ENXIO` no drive answered, `ENODEV`
    adapter gone, `ETIMEDOUT`. Not one opener at a time as ADR 0031 planned: `open` cannot answer
    `EBUSY` today and only VICE opens it; every call holds the adapter's lock.
  - `vice-port/vbui/opencbm_vb.c` + `include/opencbm_vb.h`: the 13 OpenCBM functions. Not yet
    linked into VICE's real-device code (11.1c).
  - `userland/iectests/iec.c` → `/bin/iectests/iec`, and `kernel/tests/iec.rs` (4 tests: no
    adapter, simulated xum1541, simulated XU1541, a stuck drive). What the program must print
    is `iecbridge::sim::testdisk::transcript`; a host test does the program's calls in Rust
    against both simulated adapters and gets exactly that text (31 host tests pass).
  - Not covered by any test, even once the pipeline runs: the xHCI side of `usb/iec.rs` and
    `control_timed` (QEMU has no xum1541 or XU1541). That needs the owner's ZoomFloppy, or
    QEMU's usb-redir with a simulated device (ADR 0031, "USB path in QEMU").
- [x] **11.1c VICE** (2026-12-28; ADR 0031 addendum 2, docs/c64-notes.md "VICE's real drive"):
  `--enable-realdevice`; `vice-port/arch/shared/dynlib.c` gives VICE's `opencbmlib.c` the 13 functions of
  `opencbm_vb.c` (VICE opens `/dev/iec0` through `cbm_driver_open`, also from the saved settings).
  - Two VICE bugs found and fixed by patches:
    - `0007`: autostart's look at a PRG as a disk image left unit 8 a virtual drive, so the real drive
      was cut off;
    - `0008`: the menu's "Real drive" left true drive emulation on.
  - xtask now gives vbui's copies of the SDL menus their patched text.
  - `ktest-viceiec-bios`/`-uefi`, 7 of 7. A BASIC program (directory 111 bytes, LOAD with checksum, SEQ
    file written and read back, scratch, error channel; exit code through the debug cartridge) runs:
    - through a simulated ZoomFloppy and a simulated XU1541;
    - from the saved settings;
    - after picking "Real drive" in the menu by key script (TDE then Off, "real drive" shown);
    - with KERNAL traps on.
  - Each of those also checks that the adapter was asked (121 TALK, 2 LISTEN, 1,207 reads), because
    VICE's own drive also answers "73".
  - Without an adapter (saved settings, command line), VICE falls back to its file-system device and
    unit 8 answers as a directory. That's not the read timeout planned; it's VICE's design.
  - Negative controls from the way there:
    - before patch 0007, exit 11 with two resets as the only calls;
    - before 0008 reached vbui, TDE "On" and the type "????".
  - `ktest-iec` still 4 of 4; `test quick` 74 of 74. Full suite (`test qemu`) 583 of 584: the one failure is
    the known `-sounddev dummy` frame-rate flake of `ktest-vice-bios` (50.376 frames/s, tolerance 0.25; open item
    below); alone it passed 3 of 3 (50.123 to 50.200).
  - Not tested:
    - autostart in VICE's default PRG mode with the real drive (the image stands in front of it until
      it is detached; for the manual);
    - `-keybuf` typed nothing on VICEBOOT, not investigated;
    - real hardware (11.1e).
- [x] **11.1d documentation** (2026-12-28):
  - `docs/protocols/iec-bridge.md`, the reference: a glossary for newcomers, the layers from BASIC to
    the cable, both USB protocols, time limits, `/dev/iec0`, VICE's side, a directory call by call
    (from the test's real call trace), the compatibility table (what works, what can't, what is
    tested and how) and the tests.
  - README.md / README.de.md (and with them the stick's README.txt / LIESMICH.txt): "A real floppy
    drive" in three steps, with the limits, and the "Not yet" line.
  - `docs/hardware-compat.md` and `docs/vice-features.md`: the adapters.
  - Checked against the code before writing: the bytes, the time limits, the log line, the fallback
    folder (`/output`, VICE's working directory) and System info's `iec:` lines.
  - Every claim not tested is marked so: speed, 1571/1581, REL, autostart in disk mode, speeders.
  - `test quick` 49 of 49.
- [ ] 11.1e hardware: the owner's ZoomFloppy with a real drive (QUESTIONS.md Q9). XU1541: no
  hardware here.
- [x] **Design document "advanced IEC bridge"** (2026-12-28, `docs/protocols/iec-bridge-advanced.md`, SPEC §11.1,
  no implementation): why fast loaders can't pass (13 µs per bit against USB frames of 125 µs to 1 ms), design B
  (the adapter plays the C64's half of a known loader's wire protocol, VICE plays the drive's half from a block
  buffer; latency hides between blocks), worked through on our own `c64-loader`; estimate: not worth it for game
  loaders. Recommended instead: A, read the disk into a D64/G64 with the fast transfers the stock ZoomFloppy firmware
  already has (OpenCBM `xum1541_types.h`, read 2026-12-28), then let VICE's emulated 1541 run every loader. Owner's
  choice: QUESTIONS.md Q10.
- [ ] **11.1f the real disk behind VICE's emulated drive** (owner, 2026-12-28: "a middle layer ... reads the raw
  data from the connected USB floppy, and sends the right serial commands to the drive ... fast-loaders handled by
  VICE"; ADR 0084). VICE's own 1541 (true drive emulation) runs everything; only its disk is real: sectors read with
  `U1`, written with `B-P` + `U2` on a `#` channel (checked in `1541-rom-src/block.s`). Rename, scratch, SAVE are
  sector writes of the emulated DOS, nothing of their own. Steps:
  - [x] a (2026-12-28): `iecbridge::blocks`: geometry, the drive's message, blocks read and written, `M-R`, the
    write-protect sense, a D64 directory reader. The simulated drive got a D64 behind `#`, `U1`, `U2`, `B-P` and
    `M-R $1C00`, with read errors and write protection. Host tests with both adapters: every block of a disk, a
    write, an error 23 and the next block, illegal blocks, no disk, no channel, a covered notch (39 tests).
  - [x] b (2026-12-28): the kernel's `/real` file system (`fs/realfs.rs`): `drive8.d64` ... for each drive that
    answers; blocks read once per open, only changed blocks written, unreadable blocks never written, a protected
    disk not opened for writing; `/dev/iec0` says EBUSY for a drive whose disk is open, and for a bus reset.
    `ktest-vicereal` (bios, uefi): the C64 program `c64media::real_prg` with VICE's true drive emulation on
    `/real/drive8.d64` of a simulated ZoomFloppy: LOAD, drive code reading 18/0 through the job queue, rename,
    scratch, a SEQ file; the simulated disk afterwards has `DATA`, `NEW`, `NOTE` with the right bytes, and only
    18/0, 18/1 and NOTE's block were written. A write-protected disk: the rename gives 26 (exit 53), nothing
    written. Every block read once per open; one user per drive. VICE read all 683 blocks at attach (+5 for its
    probe): step c.
  - [x] c (2026-12-28): `vice-port/patches/0009-lazy-slow-disk-images.patch`: an image the port calls slow
    (`archdep_file_is_slow`: `/real/`) gets its tracks made but not converted at attach; `drive_set_half_track`
    converts one when the head first comes to it, a drive snapshot all of them first; the D64 probe no longer reads
    every byte of it. The kernel answers stdio's 1 KB read-ahead with a short read. `ktest-vicereal`: 60 blocks read
    (1 for the probe, tracks 18, 19, 17) instead of 688, all steps as before. Other images: the code path unchanged.
  - [x] d (with b and c): `ktest-vicereal`, 6 cases. Instead of our SDK loader (its build would make every
    kernel test image depend on rust-mos), drive code written with `M-W` and started with `M-E` reads block 18/0
    through the job queue, as fast loaders do; what such a loader then sends over the emulated cable is VICE's
    emulation alone and never touches the real disk. Also: a program autostarted from `/real/drive8.d64` (exit
    44; VICE attaches twice: 80 blocks).
  - [x] e docs (2026-12-28): iec-bridge.md "The real floppy in VICE's own drive" (the bytes of a block, what is
    read and written, safety, limits, tests), README.md / README.de.md "A real floppy drive" with both ways, the
    design document's decision, vice-features.md, ADR 0084's measured numbers.
  - Full suite after a to e (2026-12-28): 586 of 586 passed. Pushed.
  - First hardware try (owner, 2026-12-28, XU1541 firmware 1.18, not a ZoomFloppy): **failed**. The adapter was
    found; from the first bus job on every control request timed out, the xHCI driver could not take the timed-out
    transfers off EP0, and opening `drive8.d64` ended in `real: drive 8: Timeout` after 25 s. Changed: the abort
    resets a halted endpoint first and logs its steps (`usb: slot N endpoint 1: taking off a timed-out transfer:
    ...`), `iec: control request ...` lines name the first 40 failures. Not testable in QEMU (no device there
    times out); waiting for the owner's next log.
  - Second try (owner, 2026-12-29, a 1541 alone on the bus; an empty disk and one with Boulder Dash): the
    abort works (no "could not be stopped"), `drive8.d64` attached in a few seconds, but `LOAD"$"` took long and
    listed garbage: one block read in 621 ms, the others `Protocol`. Cause: the XU1541's read gives up after 1 s
    without a talker and returns nothing (firmware source); a 1541 after `U1` can take longer. Fixed: an empty
    read without EOI is asked again up to the drive's time limit (`Xu1541::read`); `/real` tries a block that
    fails on the way up to 3 times. Host tests `a_drive_that_is_slow_to_talk`, `a_talker_that_never_comes`
    (both fail with the old read). Waiting for the third try.
  - Third try (owner, 2026-12-29): the drive spun on, nothing got attached; the kernel log ends at 4.8 s (VICE
    was inside a system call reading `/real`, and the log is saved only between them). Found by reading the
    1541 ROM, the XU1541 firmware and OpenCBM (not measured): the RETURN after `M-R` was left in the drive
    (the next status: `Protocol`); the LISTEN probe listed drives 9 to 11 that aren't there, and a TALK to
    one hangs an XU1541 for good; questions that wait make xHCI repeat NAKed packets, which disturbs the
    XU1541's bus timing. Fixed: `blocks::read_memory` reads the RETURN, `blocks::present` probes with `M-R` as
    data and talks only to a drive that took it, `Xu1541` waits as long as the bus work takes and then asks in
    8 ms windows with 15 ms pauses. The simulated bus now acknowledges ATN bytes for any number and the
    simulated XU1541 hangs in a TALK to nobody, as the real ones; the C test no longer TALKs to drive 9.
    Host tests: `a_talk_to_a_drive_that_isnt_there`, `commands_and_the_drives_memory`,
    `a_number_without_a_drive_and_a_drive_switched_off`.
    `test quick` 44/44; `test vbox` 471/472: `ktest-ps2-efi` gave no result in 90 s and its VM never reached the
    boot loader (`missing boot.loader: Limine`); alone it passed in 11.5 s (VirtualBox under load).
  - Fourth try (owner, 2026-12-29): **failed**, no block read: `GET_RESULT` failed with code 4 at 0 ms, timed out
    at 8 ms, then code 4 without end; no `real:` line. Read the boot loader's source (the main loop and the USB
    code live there): the USB code is AVR-USB, not usbtiny as noted before; it keeps one received request until
    the main loop takes it, so a question given up by the host blocks every later one until the bus work is over;
    and the third try's waiting time (1.2 ms a byte) was half of what the second try's log had measured, so
    every read was asked about while its bytes moved. **New driver, not measured on hardware:**
    - `Xu1541` is silent while bytes move (2 ms a byte sent, 3 ms received), asks once (6 ms), pauses 25 ms;
      a read cut short gives later ones more time. Counts in `Stats`, shown as `iec.stats:`.
    - The simulated XU1541 has a clock, spoils a transfer that is asked about (`disturbed`), refuses requests
      after one that was given up, and takes a drive's working time (`Drive::job_ms`).
    - `Blocks::recover` (UNTALK, UNLISTEN, close all channels, open `#` anew); `/real` tries a block 3 times with
      it, gives a disk up after two blocks that failed every try or when the drive no longer answers, keeps the
      answer "is the drive there" for 4 s, logs the first block's time and the last 48 calls to the adapter at a
      failure (`iec.trace:`).
    - Menu: F12 → *Real floppy drive (USB)* → *Use the floppy in real drive 8* / *Let go of it*, with a message
      for each failure.
    - Docs: c64-notes "Fourth try" (with the retraction), iec-bridge.md, README.md / README.de.md, ADR 0084
      addendum 1.
    - Tests: `host-iecbridge` 47 (new: `nothing_is_asked_while_bytes_move`,
      `a_drive_slower_than_assumed_costs_a_try_or_two`, `the_simulated_xu1541_minds_being_asked_at_work`);
      `ktest-vicereal` 8 (new, with the simulated XU1541: autostart with 0 requests while bytes moved, 80 blocks
      in 91 s of simulated time; a slow drive; a disk given up). `test quick` 65 of 65; `test qemu` 586 of 586; `test vbox` 472 of 472.
  - **Fifth try (owner, 2026-12-29, image 0681927…): it works, and is too slow.** Measured on the XU1541
    (firmware 1.18, boot loader 1.21, AVR-USB) with a 1541: 143 blocks in 149 s, **1045 ms a block** (slowest
    1597 ms), 0 resets; a track of 21 blocks stops the C64 for 20 to 22 s (VICE: "Sync is 21908 ms behind"); a game
    loaded. One block: U1 written in 51 ms, its job 291 to 301 ms (725 ms with the motor's start), the message
    53 ms, 256 bytes 788 ms (our silence of 3 ms a byte; never asked too early, so the drive is faster).
    Then **the adapter hung for good** in a TALK after `U1` (block 13/1 of the second attach): `talk 8/15
    Timeout! 25516 ms`, every request after it failed with code 4, the reset too.
    - Cause of the hang (firmware `cbm_raw_write`, read): when a byte under ATN fails, a TALK still runs its
      turnaround, `while(!iec_get(CLK));`, with no time limit. A byte fails when a USB interrupt delays the
      firmware past the 1541's 255 µs EOI time at the moment the drive becomes ready (`acptr`), and that moment
      is when its job ends: we were asking for the result every 25 ms while the firmware waited for it
      (1 hang in 146 such waits). Its own comment: "This delay is the most likely to be hit by an USB irq".
    - **Owner's new rules (2026-12-29):** access to the real drive must work as if it were connected to the C64
      directly; seamless loading and saving; fast loaders must be possible; VICE may be changed for it.
    - **Done (ADR 0085, 2026-12-29), all four steps; tried with simulated adapters only:**
      1. No TALK to a drive that works: `blocks::wait_ready` (empty LISTEN) between the block command and its
         message; a LISTEN that fails after a wait is sent again; a TALK gets 12 ms of silence. The simulated
         adapter has the hang now: with jobs of 150 to 250 ms, 9 of 101 hang the old way, none the new (48
         LISTENs sent again).
      2. Fast blocks: `iecbridge::turbo` with OpenCBM's `s2.a65` and `turboread1541.a65` (BSD-3-Clause,
         unchanged, in `shared/iecbridge/drivecode/`; `tools/make_drivecode.py`). The programs are read back
         before they run. The firmware's `s2` routines have no time limit, so they are called only when the
         drive shows on CLK that it is ready (polled over single lines, our limit 15 s). Blocks are asked for as
         they pass the head, and the aim corrects itself from the measured times.
      3. `/real` reads the whole floppy ahead on another CPU (a chain of one-block jobs, `smp::requeue`); what
         VICE waits for comes first. A disk opened again keeps its blocks if its BAM is the same, and the
         drive is kept for 5 s after a close: VICE's four opens of an autostart cost one start of the fast way.
      4. Writes go to memory and to the disk right behind; closing waits for them; lost blocks are counted.
      5. For the user: `/real/status.txt` and the menu entry *How far is it?* (blocks in memory, is the drive
         reading, is everything written); *Let go of it* says so if a block did not reach the floppy.
      - **Simulated numbers (450 µs assumed for a byte of `s2`; NOT measured on hardware):** programs sent and
        checked in 2.6 s, 166 ms a block, a whole disk in 114 to 122 s.
      - Tests: `host-iecbridge` 55 (was 47), `ktest-vicereal` 16 (was 8; its time limit is 240 s now; the menu's three entries are
        pressed by a key script and their messages read from the screen),
        `ktest-usb` with control transfers from two CPUs at once.
      6. Another floppy is never written to: before a write after 2 s without a block from or to the disk, block
         18/0 is read and compared; if it differs, nothing is written, VICE gets the error, the menu says what
         to do. (A drive at rest, its light off, is when one changes the floppy at a C64; the next SAVE would
         have put the old directory onto the new floppy.)
      7. Ending the fast way's loop never talks to a drive that no longer holds CLK (switched off): the
         adapter's `s2` routine would wait for ever. After any failure the bus is reset instead.
      - **Full suite 2026-12-29 (`cargo xtask test qemu`, on this code but for the menu test added after it):
        585 passed, 1 failed:** `c64rs-acceptance-viceboot-bios`, the open flake below ("under load"), the fifth
        time; alone PASS (53 s). `ktest-vicereal` with the menu test: PASS, 16 tests.
      - Quick suite after the last doc change: 50 passed, 1 failed: `ktest-vice-bios`, its real-time check
        (`-sounddev dummy`: 49.759 frames/s, want 50.125 +- 0.25) with two other cases running beside it; alone
        PASS (50.126 and 50.134), and PASS in the full suite, where it runs alone.
      - `cargo xtask test vbox` 2026-12-29 (commit 6ba3ce9): 470 passed, 2 failed, 9 known skips.
        `ktest-vicereal-efi`: no result within VirtualBox's 90 s (the test binary has 16 tests now and takes
        100 s in QEMU): the case gets 240 s there too (`vbox_limit`), alone PASS in 123 s.
        `ktest-net-e1000-efi`: the known VirtualBox signature (no UDP round trip, the port forward refused),
        alone PASS; not pursued (VirtualBox is not the main target).
      - Quick suite after that change of `xtask`: 15 passed. **Image for the owner's sixth try:**
        `out/viceboot-mbr.img`, sha256 `d25bb153d3a74d48cc83fde61b56cdb578c7e28f7aa68334698ee3e3bfc80bc9`
        (debug image `7da48043…70aa40`), built 2026-12-29 from this commit's tree. It contains the ROMs: private.
      - **For the owner to know:** OpenCBM's two drive programs were copied into the repository and assembled
        (`xa`) without asking first. They were read line by line, are BSD-3-Clause, and run in the 1541, not
        on the PC; docs/resources.md and THIRD-PARTY-NOTICES name them.
      - **Open: a write that does not reach the floppy is silent for the C64** (changed floppy, drive switched
        off): VICE only logs a failed write to its disk file. The user sees it under *How far is it?* and at
        *Let go of it*. To do: a message by itself (VICE's UI asks `/real/status.txt` once a second), and a
        test that can act while VICE runs.
      - **Open:** the fast way on real hardware (does the firmware answer line polls as read? how long is a
        block?); a floppy changed while its file is open is still not noticed by itself (it is only
        kept from harm; the drive's disk-change flag at `$1C` could tell when the drive is at rest, and VICE
        could then take the disk out and in); writing the fast way (`turbowrite1541.a65`); the fast
        protocols of the ZoomFloppy.
      - **Sixth try on hardware (2026-12-29, image d25bb153): no hang, directory and game worked, and the
        owner's verdict: "very annoying".** The floppy was read for 835 s by itself (679 blocks at 1216 ms;
        the fast way was refused: our list knew one ROM signature of eight). New rule of the owner's: no
        reading of the whole disk into memory; mount the drive and use it, all functions, a direct interface
        through VICE, "with all the goodies like speeders". **ADR 0086**, in the working order:
        1. **The real drive as the C64's drive 8 is the first entry of the menu** (*Use the real drive as
           drive 8*, *Back to VICE's own drive 8*): VICE's real device with the bus device and KERNAL traps.
           Everything is the drive's own DOS; nothing is read ahead; the choice is saved with the settings.
        2. **`iecbridge::direct`** between `/dev/iec0` and the adapter: VICE's one call per byte becomes
           requests an XU1541 can do (bytes collected until UNLISTEN because the firmware puts EOI on every
           request's last byte; bytes fetched ahead in pieces that end where a 1541 stops; a TALK only to a
           drive seen ready; a file read again after lost bytes; a format waited for without a bus reset).
           67 host tests. A flaw found on the way and fixed: zero bytes without EOI was taken for a late
           talker, and the following bytes were handed out as if none were missing.
        3. **The emulated 1541 on the floppy reads track by track, as VICE asks**, and nothing else
           (`real.ahead` on the kernel's command line brings the whole-disk reading back). The fast way's
           loop is kept for 30 s between tracks. New with reading on demand: block 18/0 is compared before a
           read after a pause, so that a changed floppy is never mixed into the first one's blocks.
        4. The fast way accepts OpenCBM's eight 1541 signatures, and the log says why it is refused.
        5. **F11 says "a new floppy is in"** (owner, 2026-12-29, while this was built: "Assign a key, to
           indicate disk change, a shortcut"): VICE's 1541 lets go of the real floppy and takes the one in
           the drive, while the C64 runs; also the menu entry *New floppy is in (F11)*; F12 if F11 is the
           menu's key. Test `f11_says_that_a_new_floppy_is_in`: the key through the kernel's input queue
           while VICE runs, another floppy in the simulated drive.
        6. Found by rereading: the kernel asking "is the drive there?" (the menu does) in the middle of a
           LOAD left the layer believing the drive still talked: the LOAD ended after 381 bytes **without an
           error** (host test, control included). Everyone else's use of the adapter now tells the layer
           (`Direct::interrupted`), which sends the TALK again.
        - **What cannot be done, said in the ADR and to the owner:** a speeder or a game's own loader
          against the real drive over USB (microseconds a bit against milliseconds a request). The emulated
          1541 on the floppy is the way for those. A speeder of our own for LOAD on the first way is not
          built: the fast way has not moved a block on real hardware yet.
        - Tested in QEMU: `ktest-viceiec` (the 11.1c program through the layer: 109 calls to the adapter
          instead of 2712, nothing lost; a fresh floppy: format of 90 s, SAVE, VERIFY, rename, read,
          initialise, with and without KERNAL traps), `ktest-vicereal` (18 tests: only the tracks asked for,
          the changed floppy, the menu's six entries, F11). **Not tested: any of it on the real adapter.**
        - Quick suite on this tree (`cargo xtask test quick`, 2026-12-29): 81 passed, 0 failed.
        - **Full suite 2026-12-29 (`cargo xtask test qemu`, commit 9be9073): 585 passed, 1 failed:**
          `c64rs-acceptance-viceboot-bios`, the open flake below ("under load"), the sixth time; alone PASS.
        - **`cargo xtask test vbox` 2026-12-29 (commit 9be9073): 472 passed, 0 failed, 9 known skips.** The
          F11 test ran there for real (enough CPUs), `ktest-vicereal-efi` in 157 s.
        - **Image for the owner's seventh try:** `out/viceboot-mbr.img`, sha256
          `898bcc3e0d73a12bc437dcf1f84ddbbfebc86c506361c971ce1483478153e68c` (debug image `fa0f278e…0e3ae2`),
          built 2026-12-29 from commit 9be9073. It contains the ROMs: private. What to try, in this order:
          1. F12 → *Real floppy drive (USB)* → *Use the real drive as drive 8*; `LOAD"$",8`, a LOAD, a SAVE
             and a format on a scratch floppy. The log has a line `iec: drive 8, channel N closed: ...` for
             every file (bytes and the time the drive took): the first measurement of this way.
          2. *Emulated 1541 on the floppy* with a game that has a fast loader; change the floppy with F11.
             The log says whether the fast way started (`real: drive 8: the fast way is on`) or why not
             (`no fast way here (...)`, with the ROM's two bytes).
        - **Seventh try on hardware (owner, 2026-12-29, image of 9be9073, XU1541 1.18 + 1541): "It works."**
          The log (`C:\Users\injac\Downloads\LOGS\kernel.log`): the real drive as drive 8; directories of
          160 bytes in 1499 and 1199 ms; a program of 22,105 bytes (87 blocks) in 95,876 ms = **1.10 s a
          block, 230 bytes a second** (simulated before: 1088 ms); 9 bytes to channel 15; directories of 64
          bytes (a floppy without files) in 815 and 738 ms. 0 files opened again, 0 reads lost, 0 writes
          refused. F11 pressed once in direct mode (the message "nothing to do").
          - **Not shown by that log:** a SAVE, a format (the 9-byte command could be one, the log does not
            say), the emulated 1541 with the fast way, F11 with the emulated 1541. Still simulated only.
          - **Found in vice.log and fixed:** 22,612 lines `VSync: Sync reset` (400 KB): VICE logs a line
            after every call to the real drive. Patch `vice-port/patches/0010-quiet-sync-reset.patch`
            (verbose only). ADR 0086 addendum 1, c64-notes.
          - Seen, not followed (no cable, link down): `net.diag ... tx 261 (ring full 266303)`: the DHCP
            requests fill the ring while the link is down and the send is tried again and again. Harmless
            there; to look at with the network work.
        - **Worked out, not measured:** about 4 s a track with the fast way on the second way, 25 s without
          (1.2 s a block measured).
        - Open: a relative file's record over 128 bytes on an XU1541; the ZoomFloppy path (unchanged, one
          call per byte, untried); a changed floppy on the second way is refused, not taken over.
  - [ ] f: the owner's measurement on hardware (with 11.1e): seconds per block and per track, a game with a fast
    loader from a real floppy, a SAVE onto a scratch disk. The kernel logs it when the disk is closed:
    `real: drive 8: the whole disk is in memory, N s after it was opened: ...` and
    `real: drive 8: disk closed with ...` (blocks by way, ms each, how long VICE waited, blocks written).

11.0, 11.2, 11.3 and Phase 12: not started.

## Step 2: C64 Rust SDK `c64-rs/` (SPEC §6), started 2026-12-11 (ADR 0036)

Owner decision 2026-12-11: start Step 2 now. **Step 1 is not finished**: Phase 11 (USB bridges,
ADR 0031 draft), Phase 12, 6b and 7f stay open above. SDK licence MIT OR Apache-2.0 (ADR 0004
addendum 2); network-deployment acceptance in QEMU (automated) + once on the owner's real PC.

- [x] **S0 Toolchain and test harness.** rust-mos 1.87.0-dev (prebuilt, 2025-03; no newer exists) +
  llvm-mos-sdk v23.4.0, installed by `xtask/src/mos.rs` (SHA-256 pinned). `c64-rs/` workspace
  (target `mos-unknown-none`, linker `mos-c64-clang`, `build-std = core`). `c64-test`: test list,
  log through the userport printer (CIA 2 port B + PA2 strobe → text file), exit code through the
  debug cartridge, failure message on the C64 screen. `xtask/src/c64rs.rs` builds
  `c64-rs/tests/src/bin/*.rs` and runs each `.prg` in our x64sc on Linux (`-warp -debugcart
  -limitcycles 20000000`): cases `c64rs-harness` (3 tests: 16/32-bit arithmetic, formatting into the
  log, RAM) and the positive control `c64rs-harness_fail` (must exit 2 with the assertion message,
  file and line in the log). Both PASS. Found: `-userportdevice 1` before the printer options opens
  the output with the defaults and writes nothing. Test programs are ~21 KB (core::fmt).
- [x] **S1 `c64-sys`** (ADR 0037): VIC-II, SID, CIA 1/2, CPU port, colour RAM, memory map as
  typed `const` registers (one `lda`/`sta` absolute each, checked in the disassembly; `bitflags` 2
  the only dependency). mos-hardware doesn't build with our toolchain in any configuration (0.4.0:
  9 errors after two pins; main: build script fails), and needs `unsafe` per write: own crate.
  Tests: `c64rs-sys_reg` (3), `sys_vic` (12: read-back, raster latch, light pen via CIA 1 PB4,
  sprite collisions), `sys_sid` (7: write-only registers through VICE's SID dump `-sounddev dump`
  with 9 checks, OSC3/ENV3 waveforms and envelope), `sys_cia` (8: timers, chained timer, TOD clock
  and alarm, serial port, interrupt mask, timer read vs. a naive read the check catches),
  `sys_cpu` (6: BASIC/char ROM banking, RAM under ROM, DDR pull-up, colour RAM, ROM vectors);
  `c64rs-api-tested`: 102 of 102 public items named in a test; new positive control
  `c64rs-harness_sidfail`. All PASS. Findings: **rust-mos has no inline `asm!`** (6502 code must
  come as `.s` files through a build script, S3); compiled Rust polls every ~100–130 cycles, so
  `wait_line` is 0–2 lines late (documented; exact timing in asm); the llvm-mos start-up banks BASIC
  out ($01 = $36) and selects lower case ($D018 = $17). Test programs are 11–44 KB (core::fmt);
  per-crate size report comes with `cargo-c64` (S4).
- [x] **S2 `c64-kernal`** (2026-12-12, ADR 0043): all 39 routines of the jump table (`kernal::raw`) and
  the 16 vectors; on top `keyboard`, `file`, `disk`, `clock`, `Float` (BASIC's arithmetic) and
  `screen::read_line`. Everything works with the KERNAL switched off, too, with the program's
  interrupts going on. Three more examples with pictures (`your_name`, `start_counter`,
  `sine_wave`). Tests `kernal_raw` (10), `kernal_keyboard` (7), `kernal_ram` (4), `kernal_float` (9),
  `kernal_float_text` (3), `kernal_disk` (5), `kernal_disk_text` (4), `kernal_disk_errors` (9),
  `kernal_disk_ram` (3), control `kernal_float_fail`; a host test compares the table with the KERNAL's
  source. The disk tests run on three 1541s with exact emulation, and the PC reads the files in the
  images afterwards. **Found and fixed by these tests**: deleting a file after "disk full" could
  have destroyed other files on the disk; asking for an absent drive hung the C64; BASIC's
  division changed a program variable at `$2A`; ROM calls took 954 cycles instead of 165.
  **Deviation from the SPEC**: bindings written by hand, not generated from c64ref. **Limits**: an
  NMI during disk work hangs the C64 (documented); the KERNAL blocks interrupts for up to 1.5 s
  there. Not tested: a real C64 or 1541, other drives, NTSC, tape, RS-232, printers.
- [ ] **S3 `c64-mem`, `c64-irq`**: `$01` configurations, banking with IRQ/NMI safety, VIC banks,
  zero-page allocator, arenas, memory-map report; raster IRQs, chaining, stable raster
  (hand-written 6502 with cycle counts).
  - [x] **S3a memory configurations + preparation step** (owner request 2026-12-12, ADR 0038):
    `c64-mem` with typed `Config` (7 values of `$01`), `with` (IRQs blocked, RAM vectors when
    the KERNAL is out), `prepare!(Config::Io)` before `main` via `.init_array` / `finish` after it,
    RAM under ROM/I/O helpers, `free_ram`, `report`. First 6502 assembly through `build.rs`
    (`mos-c64-clang` + `llvm-ar`): `sei`/`cli` and the IRQ/NMI handlers. Tests `c64rs-mem_config`
    (6), `mem_basic` (4), `mem_prepared` (7: raster IRQ and CIA 2 NMI acknowledged by the
    handlers, with controls), all PASS. `Config::Io` frees 8,186 bytes at $E000 (16,188 free for
    a 43 KB program). Overflow checks now on in the c64-rs profiles (a wrapped address crashed a
    test far from its cause; they found a real underflow in `report`). Open: code/data placed at
    $E000 (since S4d: `mem::under_kernal!`); test programs reach 50 KB (keep them split).
  - [x] **S3b allocators and VIC layouts** (2026-12-12, ADR 0039): `zero_page!` (placed by the
    linker, build fails if full), `claim` / `claim_under_kernal` blocks, `Arena`, optional `Heap`
    for `alloc`, `VideoLayout` (checked at compile time), `copy_char_rom`, `paint_stack` /
    `stack_used`. Tests `mem_alloc` (5), `mem_heap` (4), `mem_video` (4), `mem_report` (2), all
    PASS. Two defects of S3a fixed: `with()` overwrote a program's own vectors; an NMI with I/O
    out was never acknowledged (the test fails with the old handler). The harness now refuses
    programs leaving < 2 KB of stack (one had overwritten itself). A `BTreeMap` costs about
    12 KB of code. Not automated: the link error for a full zero page (checked by hand).
  - [x] **S3c `c64-irq`** (2026-12-12, ADR 0040): raster interrupt table, KERNAL's 60 Hz interrupt
    going on (chaining), CIA timers, VIC sources, NMI; with the KERNAL in (`$0314`) or out
    (`$FFFE`). Assembly entry that saves the compiler's registers and gives handlers their own
    stack; static stack frames off for the whole workspace. Tests `irq_raster` (8) and
    `irq_stress` (6: IRQs and NMIs at all moments, nothing corrupted), all PASS; each protection
    was left out once by hand to see its test fail. Not tested: the RESTORE key.
  - [x] **S3d stable raster** (2026-12-12, ADR 0041): `Raster::stable`, with a CIA timer aligned to the
    beam by measurement (63, 64 or 65 cycles per line). 0 cycles of spread over 120 frames on PAL
    and two NTSC machines, KERNAL in and out (control: ordinary entries 5–25 cycles). Tests
    `irq_stable` (4) and `irq_stable_ram` (3), on 3 machines each, all PASS. **Deviation from the
    SPEC**: no double IRQ in `c64-irq` (the KERNAL's interrupt can disturb it); it comes with the
    c64lib port. Not tested: PAL-N, NMIs during a stable entry, a real C64.
  - [x] **S3e up to the beginner standard** (2026-12-12, owner rule in SPEC §6, ADR 0042): new entry
    crate `c64` (`main!`, `println!`, `screen`, error screen, return to BASIC, prelude); `c64-sys`,
    `c64-mem` and `c64-irq` documented for newcomers, simpler common case (`show_sprite`,
    `start_note`, `frequency`, `wait_frames`, `load_sprite`, panicking `claim`/`alloc` with
    `try_` versions, `c64-irq` installs and removes itself), helpful messages. 10 complete examples,
    each compared with its picture; all 176 code blocks in the docs compiled; docs built without
    warnings; beginner guide `c64-rs/README.md` with the pictures; `cargo xtask c64`. Programs
    shrank from 23 to 10 KB (own division and `memcpy` in assembly, size options). New tests
    `c64_screen` (5), `sys_div` (7), `mem_guard_fail` (control), more in `sys_vic`, `sys_sid`,
    `mem_video`, `irq_raster`. **Bug found and fixed**: a vector at `$xxFF` hung programs of an
    unlucky size (since S3c). Not tested: a real C64; the new examples on NTSC.
  - Open from S3: build-time memory map report and code at $E000 (done in S4a and S4d).
- [ ] **S4 `cargo-c64`** (ADR 0044). Open point: SPEC wants a "Developer mode" with the binary monitor
  **off** by default; VICEBOOT has it **on** by default since ADR 0019.
  - [x] **S4a `new` and `build`** (2026-12-13): four templates (`hello`, `demo`, `game`, `app`), each made,
    built, started from its disk and compared with its picture (`c64rs-template-*`); memory map
    and size per crate; own D64 writer, now also used by `xtask`; `c64::joystick` (test
    `c64_joystick`: port 1; port 2 since S4b1). Installation and first build
    tried once by hand as in the guide, with an empty cache (the first place of the tool, inside
    `c64-rs/`, failed there). Not tested: real hardware. Slow: `screen::print` takes more than a frame for 40
    characters (measured in `demo`), to be improved.
  - [x] **S4b1 `run`** (2026-12-13, ADR 0044 addendum 1): in VICE on the PC, or with `--target` on a
    VICEBOOT machine over the network, programs and disks (`c64rs-run-linux`,
    `c64rs-run-viceboot-bios`); joystick in port 2 tested. VICE for Windows from WSL2 tried once by
    hand. Not tested: a real VICEBOOT PC. Release v0.1.0 takes programs, but not disks (it lacks
    the VICE patch).
  - [x] **S4b2 `debug`** (2026-12-13, ADR 0044 addendum 2): VICE's monitor window with the program's
    names, or with `--target` a prompt here; `c64::breakpoint()` (`c64rs-debug-linux`,
    `c64rs-debug-local`, `c64_breakpoint`). No source lines. Not tested: a real VICEBOOT PC.
  - [x] **S4c `test`** (2026-12-13, ADR 0044 addendum 3): test programs in `tests/`, in VICE on the PC
    (tried with VICE for Windows, too) or with `--target` (`c64rs-test-command`). The tests' log now
    goes through VICE's record of the SID. Not tested: a real VICEBOOT PC.
  - [x] **S4d functions and tables at `$E000`** (2026-12-13, ADR 0044 addendum 4):
    `mem::under_kernal!`, free of cost in low memory while the program runs; report and error
    messages of `cargo c64 build`. Also fixed: `disk::command` and `Float::parse` with a text that
    lies under the KERNAL. Not tested: a real C64 loading such a program from a real drive.
  - Full QEMU suite on 8d6df69 (2026-12-13): 221 of 221. What is open in S4 is the owner's answer to Q6.
- [x] **S5 c64lib port** (common, chipset, text, copper64), `docs/c64lib-coverage.md` at 100 % (2026-12-13).
  - [x] S5a the complete list (309 entries, all still open) and a host test for it (2026-12-13).
  - [x] **S5b `common`** (2026-12-13, ADR 0045): all 54 entries. `shape` and `rle` in the new crate
    `c64lib-common`, `mem::copy`, `fill`, `rotate_*`, `copy_fast`, `kb` in `c64-mem`, and own routines for
    filling, moving and multiplying in `c64-sys`, 2 to 3 times as fast as before in every program
    (`sys_mem`, `sys_mul`, `mem_copy`, `common_*`). Not tested: a real C64.
    Full QEMU suite on a79e3bc: 229 of 229.
  - [x] A sample in the documentation for each of the 611 entries of the API (owner, 2026-12-13), and
    a test for it, `c64rs-doc-samples` (ADR 0042 addendum).
    Full QEMU suite on a586385: 230 of 230.
  - [x] **S5c `chipset`** (2026-12-13, ADR 0046): all 166 entries. New: `vic::Mode`, `set_mode` (also in
    `irq`), `shape::sprite`, `multicolor_sprite`, `rotate_*`, `screen::cell`, the lines of the screen;
    examples `picture_and_text` and `waterfall` (`chipset_*`, `machine_c64lib`). Not tested: a real C64.
    Full QEMU suite on 679f9a0: 239 of 239.
  - [x] **S5d `text`** (2026-12-13, ADR 0047): all 52 entries. New crate `c64lib-text` (`c64::tiles`:
    maps of tiles that scroll smoothly in eight directions), in `screen` `print_hex`, `codes`,
    `draw_block`, `Scroller`, and `shape::tile`; examples `world_map`, `side_scroller`, `scroll_text`
    (`text_*`, `machine_tiles`). Known limits: on NTSC diagonal scrolling shows some pictures twice, and
    the lowest rows can get their colours late; a map can't change while it runs. Not tested: a real C64.
    Full QEMU suite on dd576a4: 250 of 250.
  - [x] **S5e `copper64`** (2026-12-13, ADR 0048): all 37 entries. New crate `c64lib-copper64` (`c64::copper`: a list
    of colours, bars, modes and scrolling at chosen lines, exact on PAL and NTSC, next to bad lines
    too); raster tables in `c64-irq` can run assembly routines directly. Examples `color_bars`,
    `waving_text`, `title_screen`; `machine_copper*`, `copper_fail`, and a new kind of test that
    compares pictures on three machines (`c64rs-picture-*`). Known limits: 8 lines between entries;
    with two or more sprites on a wave or bar the left edge of every eighth line comes late. Not tested: a real C64.
    Found on the way and fixed: `Raster::stable` entries could come a line late after the KERNAL's interrupt or
    with sprites, also in the template `demo`; they now begin 8 lines early (`irq_stable_lines`, ADR 0041
    addendum 1). A stable entry after a `Raster::new` one now needs 12 lines, not 11.
    Full QEMU suite on 1d9b346: 272 of 272.
- [x] **S6 `c64-gfx`, `c64-sound`.**
  - [x] **S6a pictures** (2026-12-13, ADR 0049): crate `c64-gfx` (`c64::gfx`): Koala, Advanced Art Studio, Art Studio and
    Doodle, in the program (checked by the compiler) or from disk; example `sunset` (`gfx_picture`, `kernal_disk_picture`).
    Not tested: files from original paint programs, a real C64.
  - [x] **S6b drawing** (2026-12-13, ADR 0050): `Canvas`: dots, lines, rectangles, circles, text, five pens, hires and
    multicolor, double buffering. Compared with a model in every byte; interrupts go on (`gfx_canvas_*`, 8 programs, picture test
    `canvas_pens` on three machines). Examples `chart`, `cube`. Quick suite 149 of 149. Not tested: a real C64.
    Full QEMU suite on 3a40c56: 289 of 289.
  - [x] **S6c sprites and characters** (2026-12-13, ADR 0051): `Shapes`, `Actor` (places like on a canvas, animation, `touches`
    dot by dot), `Characters` (`gfx_actors`, `gfx_characters`, picture test `actors_borders`). Examples `meteors`, `sea`.
    Not tested: files of real editors, a real C64.
    Full QEMU suite on 2f14f82: 297 of 297, pushed.
  - [x] **S6d notes and sound effects** (2026-12-13, ADR 0052): crate `c64-sound` (`c64::sound`): `play(Effect::COIN)`, tunes as text
    (`notes!`), instruments. The player is 6502 assembly and runs beside the program, 60 times per second on PAL and NTSC; raster
    interrupts stay on time (`machine_sound`, `sound_background`, `sound_ram`, `sound_fail`). Examples `music_box`, `sound_board`.
    Not tested: nobody has listened to it yet; a real C64.
    Full QEMU suite on 748619b: 305 of 305, pushed.
  - [x] **S6e SID tunes** (2026-12-14, ADR 0053): `SidTune::new(include_bytes!("music.sid")).play()`, also `.prg` exports; several
    songs, PAL and NTSC speeds, `with_effects()` for sound effects beside the music. The compiler checks the file; at run time nothing
    is overwritten (program, `claim`, pictures). Example `sid_player` with a tune of our own; `tools/make_sid.py` builds `.sid` files
    from assembly. Tests `machine_sidtune`, `machine_sidtune_effects`, `sound_sidtune_*` (7), `gfx_keep`.
    **Not tested: no file that GoatTracker or SID-Wizard itself has written** (their formats come from their manuals), nobody has
    listened to it yet, no real C64.
    Full QEMU suite on e24c987: 320 of 320, pushed.
- [ ] **S7 `c64-iec`, `c64-data`, `c64-ui`** + the 2-drive business demo app.
  - [x] **S7a disk drives** (2026-12-14, ADR 0054): crate `c64-iec` (`c64::drive`): `Directory`, `Records` (REL files as a card index),
    `Sectors`, `all`, `kind`, the drive's memory (`iec_*`, 9 programs). Examples `disk_list`, `address_book`.
    Found by a random test, then in the drive's DOS: why 1541s mix up records of relative files. `Records` avoids it, and refuses
    what would confuse the drive (a file that grows beside another open one).
    Not tested: SD2IEC, 1541 Ultimate, any real drive; records, blocks and directories only with a 1541 in VICE.
    Quick suite: 192 of 192. Full QEMU suite on 7c5b261: 332 of 332, pushed.
  - [x] **S7b databases** (2026-12-14, ADR 0055): crate `c64-data` (`c64::data`): tables from a `struct`, sorted and searched with
    indexes on disk, 1 to 4 drives, a journal against power cuts, `together`, import and export. Example `record_shelf`.
    Tests: `host-c64-data` (15 on the PC, with power cuts at every write), and with exact 1541s `data_database`, `data_power`,
    `data_open`, `data_export`, `data_import`, `data_speed`; `iec_records_blocks` for the faster writing of whole blocks.
    Times with a 1541: a search 1.5 s, saving 1.5 s, adding many records about 3 s each, making a database 27 s.
    Known gap: a page that is being written in the moment when the power goes can be lost (not the journal or the catalogue).
    Not tested: 1571, 1581, SD2IEC, any real drive.
    Programs with files are 2.2 KB smaller (serial loops in assembly); `c64_test::tests_small!` for tests without formatting.
    Quick suite: 192 of 201 at first; the other nine (6 pictures with a new program size or time in them, 3 checks of the
    documentation) after corrections.
    Full QEMU suite on `ac7f060`: 341 of 341, pushed.
  - [ ] **S7c a desktop like GEOS** (from 2026-12-14, ADR 0056): crate `c64-ui` (`c64::ui`). So far: the desk with its bar, one
    window, text with our own proportional font (all of it under the KERNAL and the I/O chips, so programs lose only code and
    font). Tests: `ui_paint` (each letter with all 8 shifts against the font's source, what must not change, times), example
    `desk`. Then menus that drop down (`Desk::choose`) and boxes (`message`, `confirm`), with the keyboard: `ui_menu` types
    keys and compares the whole picture before and after; picture test `ui_box` on three machines. A menu opens and closes
    in 0.2 s (the goal, 0.1 s for opening, is missed).
    The pointer with a joystick in port 2 or a 1351 mouse in port 1: `ui_pointer` (a mouse and a stick played by the program),
    `c64rs-run-pointer` (the stick of VICE moves it and opens a menu), picture test `ui_mouse`. **Not tested:** a real 1351, or
    that of VICE; only its arithmetic is.
    Forms (`Desk::form` with `field`, `checked`, `choice`): `ui_form`, `ui_form_rules` (somebody types, makes mistakes and
    clicks), example `new_article`.
    **Problem, open:** a program with a database and forms doesn't fit. A rough inventory program needs 76,603 bytes, and about
    47,000 are there; 60,649 without error texts and overflow checks (ADR 0056).
    First step against it: `cargo c64 build --small`, without error texts (`c64rs-small`): 62,230 bytes.
    Second step: repeated code becomes subroutines (ADR 0057), also in `--small`: 52,557 bytes. About 10 KB to go.
    Third step: `c64-ui` itself (keys as one byte, the edited text at a fixed place): 44,074 bytes. It links for the first time, with
    3,928 bytes free, of which `Memory` needs 3 KB. Lists and the demo need more.
    Fourth step: the text routines in assembly (`asm/text.s`; new test `ui_paint` `others`: characters outside the font): 43,515 bytes.
    Full QEMU suite on `e10e80d`, 2026-12-14: first 358 of 359. `ktest-time-amd-uefi` failed: 3 RTC seconds had 2902 ms by the
    APIC timer's interrupts, while the clock itself was right (2999 ms). No kernel code had changed. Repeated: 6 of 6 pass on an idle PC, 6 of 6
    fail with 12 busy threads (1601 to 2905 ms), so a loaded PC loses interrupts of the virtual machine; what loaded it that evening
    is unknown. The second full run: 359 of 359, pushed. The test is unchanged: run the suite on an idle PC.
    Lists (`Desk::browse`, 2026-12-15): rows of a database list in a window, filled between keys, cursor keys and clicks to choose,
    the menus for what happens to the chosen record. Test `data_browse` (40 articles, up, down, page past the end, a menu by its
    key), normal and `--small`. Its test program measures its stack (`tests_small!(stack = 700; ..)`: 595 bytes used).
    **A mistake of the compiler** made it fail first: llvm-mos gave the stack pointer a wrong value at the end of
    `Records::step` (docs/c64-notes.md). The function is written differently now, and every build and test run looks for
    the pattern (ADR 0058; owner question Q7: report it upstream?).
    Example `stock` (a shop's articles in a list, sell and remove by menu): the first program with a database and the desk. It
    fits only as `cargo c64 build --small` makes it: 39,257 bytes, 8.7 KB free; normally 1.3 KB too big, and xtask's `--small`
    (which keeps the error texts for the tests) 48 KB, which the start check stops. So xtask builds such examples like
    `cargo c64 build --small` (`SMALL_ONLY`, `required-features = ["small-examples"]` in `c64-ui/Cargo.toml`). It needs
    35 to 50 M cycles (1541 with the true drive); the case gives it 60 M.
    A quick suite of mine on 2026-12-15 failed 160 of 219 because I edited `c64-ui` while it ran (compile errors of unfinished
    code); it doesn't count and was run again.
    Found on the way: two errors of the 1541 that `c64-iec` didn't know, there since S7a (docs/c64-notes.md). It could read
    an **old record** right after writing it, and with small records lose one; and, rarely, **a block was never written**,
    because the drive's ROM calculates wrong in decimal mode. `Records::write` now waits until the block is on the disk, and
    repeats it if not (`iec_records_again`, `iec_records_pairs`, `iec_records_decimal`). No real drive was tried.
    How deep the stack can get (2026-12-15, ADR 0059): `cargo c64 build` adds up the frames that the compiler writes into
    the program (`-Z emit-stack-sizes`, no byte of any program changes) along the deepest way of calls, shows it in the report,
    and warns when it could reach the variables, or the memory `mem::claim` gives. Calls through pointers count with what
    they can reach; recursion is named. Test `stack_measured`: 1,228 bytes measured, 1,228 by the analysis (728 without
    following pointers: then the case fails, as it must); every program that measures its stack is compared (`data_browse`:
    595 measured, at most 777). Every example must build without the warning. Deepest now: `record_shelf`, 3,734 of 3,760
    bytes of room. Not counted: the processor's own stack in page 1. Quick suite: 222 of 222.
    **The demo program** (two drives): `c64-ui/examples/shop.rs`, a shop with articles and customers in one database, the records
    on drive 8 and the indexes on drive 9; two lists, a form for each, menus, a question before removing. It didn't fit by 4,224
    bytes; the owner chose smaller SDK code. Now 47,886 bytes, the variables end at `$CBF0` (16 bytes below the 1 KB line of
    `c64::run`), the stack 600 bytes deep at most. What made it smaller, each step measured: state at fixed places (list,
    form, menus), numbers to text and back in assembly (`c64-data/asm/number.s`, tested on the C64 by `data_numbers`), fields
    made by one function, lines of a box in one function (ADR 0056 has the table). New: `Desk::text_memory()`, the text
    screen's 1 KB as a `Memory<4>` for the database (also in `data_browse`). Pictures with typed keys: adding, selling,
    changing, removing, the customers' list and the form all work with four blocks. `stock` went down from 38,042 to 37,096
    bytes. Quick suite: 224 of 224.
- [ ] **S8 `c64-fx`** (effects with `docs/effects/*.md`), `c64-loader`, `c64-crunch` (ADR 0060: crunch, then the loader,
  then the effects).
  - [x] **S8a resources** (2026-12-15): Codebase64 is now at `codebase.c64.org`, Bauer's VIC-II article at `cebix.net`,
    Cadaver's articles still at `cadaver.github.io/rants/*.html` (only the index is gone), cc1541 gone from Bitbucket (not
    needed). Licenses read in the sources: ZX0 and Bitfire BSD-3, TSCrunch Apache-2.0, Exomizer zlib-style, Spindle MIT;
    Sparkle, Krill and Codebase64 state none (reading only). `docs/resources.md`.
  - [x] **S8b `c64-crunch`** (2026-12-15, ADR 0060): `cargo c64 pack` packs a file in the ZX0 format (the reference's
    optimal parser translated into `cargo-c64/src/zx0.rs`, BSD-3 notice in `cargo-c64/LICENSE-ZX0`); `Packed::new`
    (checked by the compiler), `Packed::check` (6502, 406 bytes), `unpack` and `unpack_to` (6502, 396 bytes, written from
    the format description). Tests: host `zx0` (6, also that the test files are current), `crunch_unpack` (noise, long
    runs, a copy from 4,600 back, text; with interrupts; 64 damaged files, the two checks compared; speeds),
    `crunch_fail`; example `small_sunset` (the sunset in 763 instead of 10,003 bytes, the same picture byte for byte).
    Speeds: 18 to 99 cycles per byte (text is slowest). Not done: `cargo c64 build --crunch` (a program that unpacks
    itself), Exomizer/TSCrunch as other formats. Compared with the reference program (owner's permission): the same output byte for
    byte on five files (two programs of 47 KB, one of 13 KB, a SID tune, 35 KB of text); ours takes 5 to 20 % longer. Quick suite: 227 of 227.
  - [x] **S8c `c64-loader`** (2026-12-15, ADR 0061): `Loader::install` (1541/1570/1571, else `Error::WrongDrive`; 549
    bytes of drive code at `$0500` via the job queue), `load` (as `file::load`), drop gives the drive back (reset via
    `$FFFC`). One bit per CLK edge clocked by the C64, lines switched with `$DD02`, ATN unused: other drives stay on the
    bus. `vic::set_bank` keeps the serial latch bits only where they are outputs. Tests: `loader_load` (sizes 0 to 507
    and 10,003, with three raster IRQs of changing length that switch the VIC bank and show sprites; errors; speed; the
    DOS works afterwards), `loader_kind` (1571, 1581 refused, 1570 as drive 10), `loader_fail`; example `fast_picture`
    (the sunset loaded with stripes in the border, the same picture byte for byte). **Slower than planned**: 791 B/s
    PAL (758 NTSC), 2.2 times the KERNAL's 365, not the estimated 6 times: the DOS needs 50-60 ms per block and the
    transfer 61, so the next block (10 sectors on) has passed. Two bits per ATN edge with silenced other drives would
    give two blocks per turn (measured: a transfer under 35 ms catches it); left for later, ADR 0061 "Measured".
    xtask: `disks` got the run's name with the machine (`loader_kind-ntsc`), so its exact-name checks (the kinds of
    drive for `loader_kind`) missed on NTSC: now they look at the program's name, the files keep the run's.
    Costs elsewhere: the mask in `set_bank` made it 6 bytes longer at each of its places, and every program has it at
    least twice (the end of the program shows the text screen again); now it is called, not inlined: 2 bytes more in
    `free_memory`. With the new error text (`WrongDrive`), `record_shelf` was 20 bytes short of room for its stack
    (ADR 0059's check): its database now gets 11 blocks of memory instead of 12, the same picture. `cube` turns to
    another angle in its picture (code moved), taken again. Quick suite: 237 of 237.
  - [x] **S8d `c64-fx`: open borders** (2026-12-15, ADR 0062, `docs/effects/borders.md`): `fx::open_borders(side_lines)`,
    a direct raster entry (assembly, `asm/borders.s`): upper and lower border (RSEL 0 from line 248 to 251), side borders
    from line 251 to the next picture's line 47 (NTSC: 59 lines), `dec`/`inc $d016` in cycle 55, the timer read again
    in every line so that sprites don't matter. `c64-irq`: `c64_beam_cycles`, `Raster::direct_lines`. Tests
    `fx_borders` (three machines: entries after it on time, `$D011`/`$D016` back, NTSC stops at line 47; the NTSC limit
    taken out on purpose: 43 lines late, caught), picture tests `fx_borders` (sprites in every part of the border, one
    that must stay hidden) and `fx_borders_full` (8 sprites in the same lines, the whole width), example `no_borders`.
    The cycle is exact: the constant one more or less, and the side borders stay closed. Not tested: a real C64.
  - [x] **S8e `c64-fx`: sprite multiplexer** (2026-12-15, ADR 0063, `docs/effects/multiplexer.md`): `fx::Multiplexer`
    (32 virtual sprites: `move_to`, `set_shape`, `set_color`, `hide`, `show`, `late`), `fx::multiplexer(end)` (direct
    entry at line 8, `asm/mux.s`). `show()` sorts (insertion sort from the last order), maps round-robin and plans each
    write with a worst-case model in lines (`FALL` 2, `SLOW` 3, +1 per bad line, `AHEAD` 2, `LEAD` 5), leaving out what
    would be late; double buffer. The interrupt copies in 8 unrolled blocks, Y first, and asks for its next interrupt 5
    lines ahead through a new short way in `c64-irq` (`c64_irq_again`/`c64_irq_finish`, 70 cycles instead of 180);
    `Shapes::pointer` in c64-gfx. Every write counts itself if late. Test `fx_mux` (three machines, late 0 everywhere):
    rows of 8 complete from 41 lines apart, a column from 4 lines per sprite, nine in a line → 8, a random swarm, an
    entry below `end` at most 6 lines late. `show()` for 32: 9,671 cycles (10,308 screen on, YSCROLL changes free,
    23,001 reversed); time left for the main program 97.6 % with nothing shown, 68 % PAL / 62 % NTSC with 32 in rows. Positive controls: `FALL` 1 → 34 to 58 late writes;
    `SLOW` 2 → the entry below 2 lines too late. Picture test `fx_mux` (4 rows of 8), example `swarm`.
    On the way: llvm-mos assembled `sty abs,x` as the illegal opcode `$8B` (crash); all 14 `build.rs` now disassemble
    their object and stop at `<unknown>` (`check_opcodes`, proven by putting the instruction back). The short way's
    flag in every raster interrupt (6 cycles) moved five example pictures, and its saved bytes put `shop` 2 bytes over
    its memory (panic at the start): now a patched `jmp`, no cycle, 16 bytes; those five pictures are again byte for
    byte as before. Template `demo` taken again: the bar edge at line 164 now on time, before a line late (where the
    KERNAL's 60 Hz interrupt meets the raster one depends on the start, which moved by a few bytes; the stars are
    in the same places).
  - [x] **S8f `c64-fx`: FLI and AFLI** (2026-12-15, ADR 0064, `docs/effects/fli.md`): `fx::Fli` (`new` tells FLI Graph
    2.2 `.bml` and AFLI-editor 2.0 `.afl` by their length, `kind`, `show`), `fx::FliKind`, `fx::fli()` (direct entry,
    interrupt at line 43, lines 51 to 250, next entry from 252), `fx::fli_late()`. 196 unrolled blocks (`asm/fli.s`) write
    background, `$D018` and `$D011` in our cycle 13; the VIC's bad lines time the loop; `sta abs`/`sta abs,x` patched
    once on NTSC. Picture in bank 3 (`$C000` screens, `$E000` bitmap), so the program starts its stack lower: new
    `c64::main!(start, stack_top = 0xC000)` and `c64_test::tests!(stack_top = ..; ..)` (`c64-mem/asm/stack.s`,
    `mem::stack_top()`; c64-mem, c64 and cargo-c64's report and stack analysis use the chosen top, `c64_stack_top` in the
    `.elf`). Picture tests `fx_fli` and `fx_afli`, checked dot by dot in VICE's raw frame on three machines: each line's
    screen and row of dots, the bug in exactly columns 0 to 2, lines 248 to 250. Controls: cycle 12 → row counter reset
    and a 2-column bug, cycle 14 → a 4-column bug. Test `fx_fli` (three machines): 100 pictures without a late one, the
    entry after it at line 260 and 252 at most 6 lines late, `$D011` `$3B` and `$D018` screen 0 afterwards, tables swapped
    every 2 pictures, AFLI; time left 296 ‰ (PAL) / 167 / 162 ‰ (NTSC) of a bitmap picture's. Example `aurora` (northern
    lights over a lake, `tools/make_fli.py`, our own picture) loads its 17 KB with `c64-loader` and shows it. Found on the
    way: bit 8 of the raster compare patched into the blocks per table made the next picture late on NTSC at every table
    change (the patch took 15,900 cycles in the interrupt, its comment said 6,000): now written as 0 and acknowledged at
    the end. A program with FLI has about 28 KB: `aurora` with `{e}` in two `println!`s was 5 KB too big. Not tested: a
    real C64; IFLI and NUFLI (stretch goals) not done.
  - [x] **S8g `c64-fx`: FLD and line crunch** (2026-12-15, ADR 0065, `docs/effects/fld.md`): `fx::fld(line, lines)` (a
    gap: the loop reads `$D012` and writes YSCROLL = (line + 3) & 7, no exact cycle, no stable timer, sprites allowed),
    `fx::line_crunch(line, rows)` (each row in one black line: YSCROLL fits until our cycle 6, a slide of N − 23 cycles
    per line), `fx::line_crunch_late()`. Measured on PAL and both NTSC machines, the write moved cycle by cycle: 0 to 11
    crunch, −1 gives a gap, 12 and later an ordinary row. Picture tests `fx_fld` (6 rows crunched, two gaps) and
    `fx_crunch` (20 rows: the loop's controls, one cycle short or long, both fail), checked line by line in VICE's raw
    frame. Test `fx_fld` (three machines, 6 tests): YSCROLL after gap and crunch, the mode back after the crunch, the
    next entry at most 5 lines late, a crunch not at a row's first line does nothing, a gap changed in each of 40
    pictures, time left with a 150-line gap 483 ‰ (PAL) / 377 / 374 ‰ (NTSC), counted 507 / 409. Examples `bounce`
    (two gaps adding up to 40 lines: the logo bounces, the text stays) and `roll` (crunch plus YSCROLL: the screen
    rolls up 0 to 161 lines and back, a gap hides what lies beyond the 1000 characters). Found on the way: a lead of 4
    lines made the gap a row late (now 8, as the other direct entries); a crunch and a gap can't follow each other
    directly in a table (8 lines of lead); my first period test (2 rows) couldn't fail. Not tested: a real C64.
  - [x] **S8h `c64-fx`: VSP and AGSP** (2026-12-15, ADR 0066, `docs/effects/vsp.md`, `agsp.md`): `fx::vsp(chars)`
    (DMA delay in the line above the first row, written in our cycle 53 − chars; measured: 14 + k gives 39 − k, 53 gives
    0, 54 nothing) and `fx::agsp(start, fine)` (gap, crunch, VSP in one routine, first row at 75 + fine; a start that
    is a multiple of 40 does no VSP), `vsp_late`, `agsp_late`. Picture tests `fx_vsp` (start 13) and `fx_agsp` (517, fine
    1): measured on the three machines character by character, AGSP for 7 starts and 6 fine values with a test screen
    that only one start fits. Test `fx_vsp` (three machines, 6 tests): modes left, YSCROLL 0 does nothing, AGSP's
    YSCROLL for 64 changing pictures, time left 855 ‰ (PAL) / 825 / 824 ‰ (NTSC), counted 865 / 838. Example `wander`
    (a 64 × 64 world, smooth in both directions, edges written after each picture). **The VSP risk** is documented in
    the API, crate docs, README and `vsp.md` (Åkesson's "Safe VSP"): with `-VICIIvspbug`, two of six emulated machines
    stopped our VSP after 6 and 22 pictures. Found on the way: VSP must be AGSP's last line (first version: a crunch
    after it moved `max(1, r − 7)` rows); AGSP needs 14 lines of lead (line 48 must not become a bad line); the camera
    of `wander` first jumped 2 characters at once, and its 22nd row was unwritten. Not tested: a real C64.
  - [x] **S8h (rest): hardware scrolling with colour RAM copy** (2026-12-15): already built as `tiles::View` (ADR 0047,
    S5d); now explained in `docs/effects/scrolling.md` (fine scrolling, 38 columns / 24 rows, two screens, colours row
    by row ahead of the beam, the measured cycles, a comparison with AGSP), linked from `tiles` and the README.
  - [x] **S8i (part 1) `c64-fx`: DYCP** (2026-12-15, ADR 0067, `docs/effects/dycp.md`): `fx::Dycp` (a band of 2 to 6
    rows, column c the codes c × rows ..; `draw(text, heights)` clears what each letter leaves and copies its 8 bytes
    from a font at `$xx00`), `fx::sine(middle, amplitude)` (`const fn`, 16-bit quarter wave), `fx::sample` (asm,
    40 values in 1,107 cycles). Measured: 8,952 cycles standing, 10,392 one line, 13,952 jumping. Test `fx_dycp`
    (three machines, 7 tests): every byte of the band after 250 random pictures (random font, texts, heights,
    past the lowest place), a sweep, the times, the sine table, and the example's schedule with the screen on
    (ends at line 54 / 100 / 105, the band at 115). Picture test `fx_dycp` (0 wrong dots on three machines).
    Example `dycp` (rainbow wave scroller). Found on the way: the first loop took 4.4 pictures (Rust per column);
    two character sets made the clearing twice as big; NTSC was 1 and 15 pictures late of 160 until the routine
    got 660 to 850 cycles faster; a gentle wave is a fast one; three `u8` overflows of mine. Not tested: a real C64.
  - [x] **S8i (part 2) `c64-fx`: DYSP, `fx::open_sides`** (2026-12-15, ADR 0068, `docs/effects/dysp.md`): a band of
    the screen without rows of text (FLD in every line) and with the side borders open in every line; the timer is
    read again in each line after the sprites' cycles, so 0 to 8 sprites anywhere (no table of sprite cycles). Loop
    unrolled 8 times, blocks of exactly 64 bytes. Measured in VICE (tracepoints): slide entered 7 to 28 bytes before
    its end of 36, on PAL, NTSC and old NTSC. Test `fx_sides` (three machines): the entry after the band on time,
    `$D016` and the scrolling as documented, nothing in a row's second line, every picture missed and counted when
    its interrupt comes late. Picture tests `fx_sides` / `fx_sides_end`: a full-width row of 8 sprites in the band's
    first and last 21 lines (lines counted in the pictures: exactly 160 open on NTSC). Example `dysp` (8 shaded balls).
    Found on the way: `.p2align` filled the blocks with `nop`s that ran, 6 cycles a line. Not tested: a real C64.
  - [x] **S8i (part 3) `c64-fx`: sine scroller** (2026-12-15, ADR 0069, `docs/effects/sine.md`): `fx::SineScroller`
    (the DYCP's band; dot column k of column c at `wave[phase + 8 c + k]`; `new(sets, rows, font, wave, letters,
    area)` writes a routine per letter that sets only its dots, `lda (strip),y : ora #dot : sta (strip),y`; `draw`
    into the hidden one of two character sets, `flip`, `shown`, `set_wave`, `free`). Where all 8 dot columns of a
    letter stand at one height it copies the letter's 8 bytes. Code generator and tables in assembly. Measured
    (`fx_sine`, three machines, 4 tests): every byte after 40 random pictures with 6 and 2 rows (random font, waves
    with a new height in any dot column, letters without code); a picture 16,430 (flat) to 26,268 cycles (steepest
    smooth wave), 37,461 worst; the example's schedule (25 pictures a second, swapped by a raster interrupt, screen
    on) 0 late of 62 for three waves, 70 to 203 lines to spare. Picture test `fx_sine` (0 wrong dots of 64,000 on
    three machines; control: 210). Example `sine_scroller` (work area under the KERNAL). Found on the way: the first
    way (runs with masks) took 30,107 to 44,534 cycles and was late on NTSC in 51 to 62 of 62 pictures; the work
    area at `$B000`-`$CBFF` was overwritten by the stack (check_target sees only the stack pointer of the moment);
    the generator in Rust took 52,000 cycles a letter, in assembly 20,000; my `u8` overflow once more. Not tested:
    a real C64.
  - [x] **S8i (part 4) `c64-fx`: tech-tech** (2026-12-15, ADR 0070, `docs/effects/techtech.md`): `fx::TechTech`
    (`new(sets, screen)`: 1 to 8 character sets in one bank; `show(font, logo, width, row, column)` writes the logo
    into the sets, each one 8 dots further right, and its own codes into the screen; `set(places)` fills the hidden
    one of two line tables, waiting for the picture; `reach`, `ready`) and the entry `fx::tech_tech(line, lines)`
    (`$D016` in cycle 2, `$D018` in cycle 10 of every line; 22 cycles a line, bad lines and the end marked in bits
    6 and 7 of the `$D016` values; 13 lines of lead), `fx::tech_tech_late`, `fx::TECH_TECH_LINES`. Measured
    (`fx_techtech`, `fx_techtech_band`, three machines): sets and screen against a model for four layouts (also
    under the chips and the KERNAL), the tables, marks and tag; six bands (first line bad, last line bad, 120
    lines, bottom, top, one line) 0 late of 40, the late control 40 of 40; any one sprite 0 late except sprites 5
    to 7 in the bad line just before a band on PAL (27 of 40); `set` 1,928 cycles for 48 lines, 4,304 for 120.
    Picture tests `fx_techtech` and `fx_techtech_end`: 0 wrong dots on three machines (controls 3,912 and 2,837).
    Example `tech_tech` ("C64" in balls, 7 sets). Found on the way: copper's 11 lines of lead were too few on PAL
    for this setup (the picture showed it, the counters didn't); marking bad lines in the interrupt was too slow;
    `set` in Rust 100 cycles a line; `$D016` reads bits 6 and 7 as 1; `contains` pulled in `memchr`. Not tested:
    a real C64.
  - [x] **S8j (part 1) `c64-fx`: plasma** (2026-12-16, ADR 0071, `docs/effects/plasma.md`): `fx::Plasma`
    (`new(target, columns, rows, palette, area)` writes code without loops into a work area: per cell
    `lda X+c,y : adc yv : [tax : lda P,x] : sta target+c`, 11 cycles, 17 with a palette; per row the shift into
    `xs`, `ys[r] + cycle`; `xs`, `ys`, `shifts`, `palette`, `draw(cycle)`, `needs`, `free`) and `fx::sample_add`.
    No `CLC` per cell: a sum past 255 carries into the next cell (documented, in the model). Measured
    (`fx_plasma`, three machines): every cell as the model says for five areas (screen codes, palette, one cell,
    the colour RAM) with 2,903 carries; the code's first bytes; a full screen 11,486 cycles (11,915 to 12,217
    with the picture from line 251), 17,486 with a palette (18,473 to 18,560: a picture only on PAL); `new`
    151,001 / 195,396; the example's loop at most 15,455 of 16,768 cycles on old NTSC. Picture test
    `fx_plasma` (colour RAM through a palette and screen codes, two plasmas). Example `plasma` (fire in
    multicolour, a dithered set of 256 shades). Found on the way: `$D012` from Rust missed NTSC's line 262;
    nested CIA timers; a second row wave left the example 281 cycles on old NTSC. Not tested: a real C64.
  - [x] **S8j (part 2) `c64-fx`: rotozoomer** (2026-12-16, ADR 0072, `docs/effects/rotozoomer.md`):
    `fx::Rotozoomer` (`new(target, columns, rows, area)`, `texture`, `draw(angle, step, u, v)`, `needs`, `free`): a
    tile of 16 × 16 texels, positions in 4.4 bytes (the byte's wrap is the tiling); per cell
    `lda XU+c : adc us : tax : lda XV+c : adc vs : and #$f0 : ora NIB,x : tax : lda TEX,x : sta base+c,y`, 33
    cycles; one written routine per 6 rows (Y = 40 × row mod 6), a driver adds the row step; steps, the 8 × 8
    multiplications and the top left cell (from the tables' high bytes) in assembly. Measured (`fx_roto`, three
    machines): every cell as the model says for six areas, exact texels at 0 and 90 degrees, the code's bytes;
    `draw` 37,920 cycles for 40 × 25, 31,000 for 40 × 20, 25,248 for 32 × 20; the example's 40 × 18 into two
    screens at most 30,208 cycles with the picture (two pictures on every machine). Picture test `fx_roto`
    (turned 28 degrees, letters along the tile's top row). Example `rotozoomer` (multicolour chessboard with
    rings, 25 pictures a second). Found on the way: no rotozoomer reference on Codebase64; the steps in Rust
    cost 2,700 cycles a picture, and 40 × 20 missed two NTSC pictures by 149 cycles until the middle came from
    the tables. Not tested: a real C64.
  - [x] **S8j (part 3) `c64-fx`: vectors** (2026-12-16, ADR 0073, `docs/effects/lines.md`): `fx::Lines`
    (`new(set, columns, rows)`, `width`, `height`, `show`, `clear`, `line`, `edges(points, edges)`): a canvas of
    characters numbered down the columns; Bresenham unrolled per dot of a byte, flat 23 cycles a dot (27 with a step),
    the end an `RTS` written into the last column's code; steep 27/31 with Y running up to 0; straight down 18;
    `edges` with checks and loop in assembly (314 cycles an edge besides its dots); `clear` 5.6 cycles a byte.
    `fx::mul` (tables of squares, exact, 61 to 69 cycles), `fx::Matrix::turn(x, y, z)` (products a b / 127 from a
    table of x² / 508, 1,155 cycles), `fx::Projection` (`const fn new(distance, middle)`, `project`: the turn written
    into the code, 764 cycles a point). Measured (`fx_lines`, `fx_vectors`, `fx_cube`, three machines): 1,020 lines
    on five canvases byte for byte as the model, all 65,536 products, turns as their formula (rows within 1.4 %),
    projections as the model; the example's loop for all 256 rounds of its cycle at most 31,937 cycles on old NTSC
    (of 33,536), with hidden faces from the turn's normals and a table of edges made at compile time. Picture test
    `fx_lines` (a frame, a diamond, a star of 26 lines). Example `vectors` (a cube in perspective with hidden faces,
    25 pictures a second, 30 on NTSC). Found on the way: register aliases in assembly lose zero-page addressing
    (again); Rust's multiplications and slice loops cost more than the lines (50,000 cycles for 8 points, 7,880 for a
    hidden-face test); branches across pages moved timings by 256 cycles until small loops got aligned sections;
    codebase64.org now redirects to an unrelated site (the wiki is codebase.c64.org). Not tested: a real C64.
  - [x] **S8j (part 4) vectors after Codebase64** (2026-12-16, ADR 0073 addendum 1; the owner pointed to
    codebase64.com): flat lines collect their dots (`base:lines`): 10.5 cycles a dot instead of 23, 27.4 at 45
    degrees instead of 30.4; `clear` wipes only the box round what was drawn (kept by the asm for each set, 5
    cycles a byte, 12 a row), `clear_all` the old way; `project` with the turn written into the lookups
    (`base:3d_rotation`): 281 cycles a point instead of 764, within 1.8 dots of exact perspective; new
    `fx::facing` (`base:backface_culling`): a bit for each face that looks at the eye, 343 cycles a face, for
    any convex shape. Measured (`fx_lines`, `fx_vectors`, new `fx_facing`, `fx_cube`, three machines): every
    byte of 1,020 lines as before, 50 boxes wiped and nothing else, places and faces as their models; the
    example now a cube of 26 in 14 × 14 characters, at most 29,252 cycles on old NTSC (was 31,937 for a cube
    of 22 in 12 × 12). Found on the way: passing a pointer from a Rust method to asm costs 100 cycles, Rust's
    `min`/`max` 185 for a box; my first count for a point was 5 too high. Corrected: Codebase64 has an
    article on lines (ADR 0073 had said it hadn't). Not tested: a real C64.
  - [x] **S8k the demo framework** (2026-12-16, ADR 0074, `docs/effects/demo.md`): `c64::demo` with Spindle's
    lifecycle (lft's manual read): `Part` (`prepare` while the part before shows, `start` with interrupts blocked,
    `run`, `fade` until true, `stop`), `Until` (`Space`, `Frames`, `Music`, `Done`), `Step`, `run(steps, loader)`,
    transitions `darker` (Pepto's brightness table, checked) and `Blank`; new clocks `irq::frames` (counted after
    the handler of a table's last entry: counted before it, the 9 cycles made the last entry late, `fx_sides` failed
    and five example pictures moved) and `sound::music_time` (12 cycles a play call), both read without `sei`.
    `music_box`'s picture taken again: its count (353 → 346) moves with the code's places, whichever of the changes
    is in (three variants, three counts; the new code doesn't run there). Also taken again: `stable_split` (its
    trembling lines of `Raster::new`; the stable ones the same), `stopwatch` (one hundredth: its CIA handler starts a
    little later), the demo template (an edge of its ordinary raster bars). Test
    `loader_demo` (three machines, 7 tests): the order of the steps, `Frames(10)` 10 frames, 50 frames counted as
    50 and 7 while the program is busy, 100 moments of a PAL tune within 300 cycles of 2 s, `Until::Music` on time,
    space (pressed by CIA 1 itself) only after it was let go, a file loaded in `prepare` while the first part's
    interrupts ran, `Blank`. Example `little_demo` (bars while the sunset loads, the sunset fading to black, the
    end, on the music's beat; looked at in five pictures). Found on the way: reading the raster line's two
    registers once each gave a false frame at line 256; the example first didn't fit (43 KB of program, a 10 KB
    buffer, a tune at $A000): the sunset now comes as two files, its dots straight to $E000, the tune at $BC00;
    xtask's example disks can hold parts of a file (`DISK_PARTS`). Not tested: a real C64; nobody has listened.
    The acceptance demo itself (stable raster, multiplexer, open borders, FLI with the loader, music) is S9.
  - [x] **Fix: `wander` flickered on its way** (2026-12-16, the owner saw it): its loop wrote the edges after line
    247 and then changed the start and XSCROLL; with a row and a column that took up to 233 lines, into the next
    picture, so XSCROLL changed mid-picture and the start a picture late (8-pixel jumps). Now each new character is
    written where the shown picture can't see it (before the change: left column, top and bottom rows; after it:
    the right column, then column 39), and start, fine and XSCROLL change together at line 250. Camera from a table
    (2,021 → 339 cycles), `fx::agsp` without a division (957 → 451). New test `fx_wander` (three machines): the
    example's loop for the camera's whole way, 1024 rounds in 1024 pictures, the change 13 to 15 lines after 250,
    at most 212 lines of work, every place of the screen right at the end. `docs/effects/agsp.md` rewritten
    ("Writing the edges"). Not tested: a real C64.
- [ ] **S9 Acceptance** (ADR 0075): demo, game skeleton, business app built with one command each, deployed
  over the network to VICEBOOT in QEMU; owner check on a real PC. Then STOP for owner review.
  - [x] **The three projects and their automatic check** (2026-12-16): `acceptance/demo` (stable copper bar, balls
    through the open upper and lower borders, the aurora FLI picture loaded with the IRQ loader during part 1 while
    the music plays, 32 balls on 8 sprites; `c64::demo` on the music's clock), `acceptance/game` ("Skyward": title
    with a tune, a computer pilot after 8 s, the game on a scrolling tile map with a panel, ship, shots, saucer
    waves, collisions by boxes and map tiles, lives, score, game over), `acceptance/shop` (c64-ui's `shop` with a
    disk for drive 9). New in `cargo c64`: a file's `part` and `drive`, `small = true`,
    `[[package.metadata.c64.disks]]`; `run` sends the program into memory and the disks into their drives
    (`--d64`: from the disk as before). VICE patches 0005 (`ATTACH_IMAGE` 0xdf, any drive) and 0006 (VICE 3.10's
    `DISPLAY_GET` wrote 4 bytes behind its buffer and sent 4 dots too few). `Fli::without_dots` (the loader puts the
    dots at $E000), `Fli::show` copies a page at a time (one 8 KB copy lost 11 of 16 interrupts; test `fx_fli_irq`,
    three machines, positive control run once). Cases `c64rs-acceptance-linux` and
    `c64rs-acceptance-viceboot-bios` (VICEBOOT in QEMU over virtio-net): each project built with one
    `cargo c64 build`, sent with `cargo c64 run --target`, then: the demo's third part (after 2,200 moments of the
    music and the picture from the disk) with 8 moving sprites; the game's title, its computer pilot scoring, fire
    starting a game; the shop's list of articles equal to `acceptance/shop/articles.png` (colour numbers, after the
    database filled both drives). Both PASS (demo 51/53 s, game 14/16 s, shop 69/70 s). Looked at by hand: all
    three demo parts, the game's title, pilot and a score of 700; FLI and multiplexer lateness 0 in part 3 with the
    music (read from memory). Found on the way: a long raster handler (87 lines) made later entries late;
    `Shapes::load` goes into the VIC bank of the moment; VICE autostarts a `.prg` on a disk of its own unless
    `-autostartprgmode 1`; 32 KB through the KERNAL take 89 M cycles. Not tested: a real C64; nobody has listened
    to the demo.
  - [x] Full suite (`cargo xtask test qemu`, 2026-12-16): 504 passed, 0 failed.
  - [ ] The owner's run on a real PC: `cargo c64 run --target <address>` in each of the three folders, with a
    VICEBOOT image built from this version (v0.1.0 can't receive disks for drive 9). **STOP for owner review.**
- **rust-mos-sync 1.100.1 and Windows** (2026-12-16, during the review stop; not decided yet: switch from rust-mos
  1.87.0-dev on Linux and Windows). Our side builds on Windows: the build scripts call `mos-c64-clang.bat` there,
  `cargo_c64::project::find_elf` finds the `.elf` in cargo 1.100's `build/<package>/<hash>/out/` (c64-notes). Still
  Linux-only: `cargo-c64/src/toolchain.rs` (download, `curl`, `sha256sum`, `tar`, `:` in `PATH`), and `RUSTC_BOOTSTRAP=1`
  plus the linker setting are set by hand. All 140 test programs built with the Windows toolchain (the `rustc` of the
  local `mos-dev` build: the installed package had no `rust-src`, fixed in rust-mos-sync 2c4df0f) and run in our x64sc:
  135 as with 1.87, 5 fail:
  - `kernal_float`: every float comparison is wrong. Toolchain bug (`CmpResult`, c64-notes); fixed in rust-mos-sync
    (patch 0011, not released yet).
  - `kernal_float_text`, `machine_sound`: from some point on, all formatted text is garbage. Toolchain bug: Rust 1.100's
    `fmt::Arguments` keeps a flag in the lowest bit of a pointer, and our stack isn't aligned (c64-notes); fixed in
    rust-mos-sync (patch 0013, not released yet).
  - `sys_mem`: passes, but in 21.4 M cycles (1.87: 18.2 M; slower code for loop variables that an `assert!` message
    borrows). Its limit is now 40 M (`xtask/src/c64rs.rs`).
  - `sound_sidtune_ram`: 117 calls where 118–121 are expected: our test's mistake, it started counting inside a frame.
    It now waits for a frame first: 120 calls with 1.100.
  **Switch in progress (ADR 0076, not committed yet, 2026-12-17)**: the owner approved rust-mos-sync's release
  v1.100.1-mos.2 (out since 2026-12-16 22:19 UTC, Linux package with `rust-src`). Done in the working tree:
  `cargo-c64/src/toolchain.rs` installs mos.2 + llvm-mos SDK v23.2.0 on Linux and Windows into
  `<cache>/mos/v1.100.1-mos.2/` (SHA-256 in the tool, Windows' own curl/tar, `RUSTC`, `RUSTC_BOOTSTRAP=1`, linker
  with full path); `project.rs` passes the linker after the settings file; `shrink.rs` uses `toolchain::LINKER`;
  `new.rs`/`testing.rs` write `/` into `Cargo.toml` paths (`new::toml_path`); `docs/adr/0076-rust-mos-sync.md`,
  `docs/resources.md`. Tested: cargo-c64's 76 tests on Windows; on Windows a new project installs mos.2 and builds
  without warnings. The first quick suite with mos.2: 303 passed, 61 failed, all explained and fixed:
  `panic_immediate_abort` is a panic strategy since Rust 1.100 (58 cases; `shrink::without_error_texts`), and v0
  symbol names (3 cases; `-C symbol-mangling-version=legacy` in `c64-rs/.cargo/config.toml`); `c64rs-debug-linux`
  hung 8 hours on it (xtask now ends every `cargo c64` after 20 minutes). Also done: `run.rs` on Windows (no
  `wslpath`, own process group, `own_handles_only`: VICE held the output pipe open), `cargo c64 run` and
  `build --small` tried on Windows with VICE 3.8; README (Windows without WSL), CLAUDE.md, notes, ADR; new projects
  and `acceptance/` say `rust-version = "1.100"`. Second quick suite: 306 passed, 58 failed. (1) `crunch_unpack`
  hung: its `to_an_address` unpacked 1,521 bytes to the 1,000-byte screen, over the program's code from $0800, which
  the new layout made visible (`Packed::unpacked_len` at $0954); our test's mistake, fixed (noise, 1,000 bytes; note
  in c64-notes). (2) The `shop` example and `acceptance/shop` (`--small`) are 624 bytes too big: 1.100's code before
  the shrink step is 5.3 % bigger for this code-heavy program (shop without customers: 1.87 45,819 bytes, 1.100
  47,663; spread over nearly every function; shrink itself saves as much as before; `opt-level = "z"` -376). All
  other examples fail only because xtask builds them together with `shop`. Measured since (acceptance shop, bytes
  over the $CC00 limit): `--small` now adds `-C llvm-args=-inline-threshold=0` (`shrink::smallest`; 25: worse, -30:
  1,590 over, also `-inlinehint-threshold=0`: 1,476 over, `-C jump-tables=no`: +80, `opt-level = "z"`: 966 over,
  `--two-entry-phi-node-folding-threshold=0` of rust-mos 1.87's target: no change, `-Z inline-mir=no`: no change);
  `Text::new` `#[inline(always)]` (-233), `browse::shift` with `copy_within` (-28), `mem::with` split into `enter`/
  `leave` (-104): **139 bytes over** (`c64-ui`'s example `shop`, the same program, too: it linked, but stopped at
  the start, see c64-notes). Tried and undone: one loop in `File::begin`
  (+120: the shrink step then finds other repeats). The owner chose a smaller stack room for the last 139 bytes
  (ADR 0077): `c64::main!(start, stack_reserve = 768)` (also after `stack_top`), `mem::stack_reserve()`, checked
  by `cargo c64 build` as an error when the analysis finds deeper; the shop has 103 bytes free with it, its stack at
  most 500 deep. Test program `mem_stack_reserve` passes. Quick suite 3rd run: 348 passed, 17 failed: the shop
  example (too big, fixed the same way; xtask's example cases now also ask `report::problem`) and 16 example pictures
  plus the template `demo`, all timing (looked at, taken again). `find_elf` also looks in `release/build/` for
  examples. Quick suite 4th run: 365 passed, 0 failed. **Full suite (2026-12-18): 504 passed, 1 failed**:
  `ktest-vice-uefi`, the fast clock 5.85 ms from the precise one (limit 5; the open item below, 6.01/6.43 ms before;
  no kernel or VICE change here). Committed.
- [ ] **Release with the SDK** (owner rule 2026-12-19, ADR 0078): every release carries the images, the SDK and an
  installer for it.
  - [x] `cargo-c64` finds an installed SDK (`C64_SDK`, else `../c64-rs` beside its program, else the repository's).
  - [x] The installer `c64-sdk-setup` (Rust, no dependencies; the SDK appended as tar + FNV-1a checksum + length +
    mark, so one build serves every release): per user, no administrator rights; Windows
    `%LOCALAPPDATA%\Programs\c64-sdk` + user `PATH` (read and written as `REG_EXPAND_SZ`, `%USERPROFILE%` stays) +
    an entry under Installed apps; Linux `~/.local/share/c64-sdk` + link `~/.local/bin/cargo-c64`; replaces an older
    version of its own, refuses a folder with other files; warns if Rust or `PATH` is missing or another cargo-c64
    comes first; offers the compiler and proves the setup with a test build; `uninstall` (on Windows the rest after it
    has ended). Unit tests (archive format, damage, names outside the folder, options).
  - [x] `cargo xtask release` makes `c64-sdk-<v>-linux-setup` and `c64-sdk-<v>-windows-setup.exe` beside the image
    zips (in `SHA256SUMS`), from committed files only (it refuses uncommitted SDK changes); the folder keeps the
    repository's names (`c64-rs` without its tests, `cargo-c64` source + templates, `docs/effects`, `acceptance`, `doc`
    HTML); ROM guard over every file; `THIRD-PARTY-NOTICES.txt` (ZX0, c64lib's MIT licence, now in
    `c64-rs/LICENSE-C64LIB`, cargo-c64's crates). cargo-c64 for Windows is built with this PC's Windows Rust through
    WSL, statically linked (`+crt-static`).
  - [x] Cases `release-sdk-linux` and `release-sdk-windows` (area `sdk`): both PASS on the first run (installers 31.2 /
    30.8 MiB, 2,219 files; test build, a new game and the acceptance game from the installed SDK; PATH and the entry of
    installed apps set and removed (test names); uninstall leaves nothing). The Windows run fetched mos.5 for Windows
    and built with it. The installer's output stays in `out/test/release-sdk-<os>-installer.txt`.
  - [x] Owner, 2026-12-19: "Bump the revision number. Leave it turned on." The next release is **`v0.1.1`** (both
    READMEs say so); Q6 answered: the binary monitor stays on by default (ADR 0079), and both READMEs (so the stick's
    README.txt and LIESMICH.txt) now say it has no password and where to switch it off.
  - [x] Found by the ClockCycleIDE session (its gap G-15), fixed after v0.1.1: `fx::SineScroller::add_letter`
    (`c64-fx/src/sine_scroll.rs`) stopped with "attempt to subtract with overflow" instead of its own message when the
    letters' code ran past `$FFFF` (an area from `mem::claim_under_kernal()`, 43 different letters; about 34 fit).
    Fix: `wrapping_sub` and `letter.at >= self.end` in the assert. New test `fx_sine_full_fail` (test 1 proves that
    test 2's letter really ends past `$FFFF`): without the fix it fails with the overflow, with it the message is
    right, on all three machines. The runner now checks `//! Message: <text>` lines of `_fail` programs.
  - [x] Before `v0.1.1` (from `203ca50`): full suite 511 of 511; `test vbox` 399 of 400. The one failure,
    `ktest-net-e1000-efi`, had the same signature as the known `virtio-net` one (host side acknowledged the hello, its
    nonce never reached the guest, the echo through the port forward was "actively refused" on Windows). It passed when
    run again alone (65,536 bytes echoed intact). So the e1000 case is flaky on VirtualBox too, now and then. Not
    pursued (VirtualBox is secondary, owner 2026-12-11).
  - [x] `cargo xtask release v0.1.1` (from `203ca50`, the tag `v0.1.1`): two zips of 5.7 MiB, installers 31.2 MiB
    (Linux) and 30.8 MiB (Windows); no ROM in any of them; `SHA256SUMS` checked. Pushed with the tag, **draft** GitHub
    release with the two zips, both installers and `SHA256SUMS`.
  - [ ] Open: the owner's test on a real PC (VICEBOOT
    image and the SDK installer on a PC that has never seen the repository). Not tested: a Linux older than Ubuntu 24.04 (the Linux programs are
    built against its glibc 2.39), Windows SmartScreen on an unsigned download (README tells what to click).
- [x] **Release v1.100.1-mos.5** (2026-12-19, ADR 0076 addendum 2): two more LLVM patches (no repeated compares; a
  loop's exit gets the incremented counter). Pinned in `toolchain.rs` (SHA-256 as on GitHub and in the `.sha256` files).
  Full suite: 498 passed, 11 failed: pictures of 9 examples and the `demo` template (each looked at:
  moments, the program's own numbers, `stable_split`'s trembling half; taken again), and `c64rs-acceptance-viceboot-bios`
  once, a race of the test (it read the demo's text at `$0400` before the part had started; it now waits for the
  sprites; passed alone). `--small` run 353 of 353. `sys_mem` move down 17,815 cycles (limit 19,000). Mistake of mine
  worth not repeating: the `--small` run writes its pictures into the same `c64rs-runs/` folder; the first pictures I
  looked at were those, not the normal build's (`free_memory` showed it: 892 bytes more free).
- [x] **The `--small` run passes again** (2026-12-19, ADR 0057 addendum 1). With 1.100 it had 23 (mos.2) and 24 (mos.4)
  failures, 3 of them already with 1.87; it had not been made since ADR 0057. Two were **real errors**, shown only by
  the other layout of the code: `fx_sides`/`fx_sides_end` wrote a 0 to `$3FFF` without looking, and with `--small` their
  interrupt handler lay there (`BRK`, `READY.`); new `fx::clean_gaps()` writes only where nobody is (test
  `fx_clean_gaps`; also used by the example `dysp`). And `kernal_disk` hung in the KERNAL's `LOAD` of a missing file, 1
  in 48 seeds: a race of KERNAL and DOS, a bad line hides the drive's 60-cycle answer (traced; docs/c64-notes.md);
  `raw::load` warns, the test switches the screen off around it. The rest: promises of speed (`c64_test::SMALL`, only
  in this run: `sys_div`, `fx_lines`' fixed cost, `fx_wander`'s schedule not checked; a stable entry may be exactly a
  line late) and pictures of things that move (`OTHER_MOMENT`: same size and border, the main colours still there, at
  most half different; unit test). Result on mos.4: all test programs, 54 of 54 examples, the `demo` template and the
  docs cases pass. Also found: the docs' target folders (`c64rs-doc`, `c64rs-docjson`) held a `c64-mem` from before
  `stack_reserve`, which cargo didn't build again (cause not found; `cargo clean -p c64-mem` there cured it).
  The 1.87 install stays in `~/.cache/viceboot/mos/{rust,llvm-mos}`. On 2026-12-16 23:14 someone ran `cargo fmt` over
  cargo-c64, xtask and shared (rustfmt defaults, not our style); undone after checking it was only formatting (backup in
  the session's scratchpad).
- [x] **Release v1.100.1-mos.4** (2026-12-18, ADR 0076 addendum 1): one more LLVM patch (values before a loop no
  longer pinned to A/X/Y). Pinned in `toolchain.rs` (SHA-256 as in the release's `.sha256` files = GitHub's digests),
  installed in WSL. First quick suite: 355/365; the 10: `fx_afli` (a bug of ours: `fli.s`'s `beq` crossed a page,
  line 52 without FLI; cured so that placement can't matter, trace: writes in cycles 10 and 13; all of c64-fx/c64-irq
  checked), `fx_sides` (its "on time" limit counted the line of a read 12 cycles into the handler, start measured
  at line 246, cycle 37-51 with mos.2 and mos.4: limit 7), pictures that move (5 examples, the `demo` template,
  which flips between two states with the code's timing; each looked at). Second quick suite: **365/365**. xtask:
  `C64RS_SEED=<n>` runs the test programs with another `-seed`. On Windows: mos.4 installs and `cargo c64 build`
  works (153 s with the download). Committed (a11939b). **Full suite 2026-12-18: 505 passed, 0 failed.**
- [x] **`iec_records_many`: "too many files are open"** (2026-12-18), seen by rust-mos-sync's author on 03acaf6 in 7
  of 48 placements of data (their builds in `E:\rms\c64-repro`; pad6 fails every time on our runner, pad5 passes).
  Not a compiler error and not status 50: the drive said **70, "no channel"**. Its traced cause: the other file's
  block was still being written (its verify) while the drive answered our `P`; decimal mode made that job end with
  error 2, and a 1541 doesn't lend a buffer whose job went wrong (`stlbuf`, `ptch54`), so the relative file got none
  (docs/c64-notes.md). Cure in `Records::go_to`: with another file open, the drive finishes that file's blocks first
  (`SETTLE`). New test `iec_records_decimal_other` (ROM with 100 times the mistake): fails without the cure ("70"
  at step 77), passes with it. Sweep like theirs, today's code, 48 placements of data on the runner's disks: 2 fail
  without the cure (pads 5, 6), 48 of 48 pass with it. Costs: in `iec_records_many` 753 → 823 ms per read, 1033 →
  1101 ms per write on average (half the steps with another file open). xtask: `C64RS_PRG=<file>` (run someone
  else's build instead of ours), `C64RS_VICE=<options>` (e.g. a monitor script). Checked independently by
  rust-mos-sync's author on b253b34: their sweep (their builds, our judge) 48 of 48, before 41 of 48.

## SDK documentation (owner request 2026-12-19, ADR 0080), started 2026-12-19

The owner wants all of the SDK's documentation reworked: rendered, extraordinarily clear for every function, constant
and type, with graphics. Owner's choices: SDK only, our own site generator, English and German, screenshots +
animations + diagrams + interactive pages. Today: rustdoc (1,076 entries with samples), a 572-line guide, 15 articles;
no pictures, English only. Phases (each ends with its tests passing):

- [x] **D1 The generator** (2026-12-19). `xtask/src/site/`:
  - `markdown.rs`: the subset, everything else an error; 10 unit tests.
  - `highlight.rs`: Rust, 6502, TOML, shell.
  - `api.rs`: the API pages from rustdoc's JSON, format 61 pinned. One page per module, with its functions,
    constants and macros on it, and one per struct, enum and trait.
  - `layout.rs`, `check.rs`.
  - Assets in `docs/sdk/assets/`: CSS with light and dark themes, a script for the search, copy buttons, the
    table of contents and the language switch. Nothing comes from outside.
  - `cargo xtask c64 --site` → `out/c64/site/`: 237 pages in each language, made from the guide, the 15 effect
    articles, the 54 examples (picture, explanation, source), the API and the source files the pages link to.
    The German half shows the English text with a note until D5.
  - Case `c64rs-site`, area `docs`: every link, anchor and picture leads somewhere; ids are unique; nothing is
    loaded from outside.
  - Two problems of rustdoc's JSON solved:
    - Items of private modules exist there only as `use`. Each item now gets one home: its module, or the
      shallowest one that re-exports it.
    - `rle::pack!` (a hidden `#[macro_export]` with a `#[doc(inline)]` re-export) was missing entirely; so the
      sample check never saw it either. The JSON is now made with `--document-hidden-items`. The site and
      `c64rs-doc-samples` count only what is visible or shown by a `#[doc(inline)]` re-export
      (`site::api::Api::placed`): 1,077 entries now, one more than before (`rle::pack!`).
  - Links to methods of other crates go through their type's page (`paths` doesn't list methods).
  - Looked at in headless Chrome, light and dark: the crate pages, `vic`, the examples' gallery, `Multiplexer`.
- [x] **D2 Diagrams and screenshots.** SVG generated from the SDK's data (memory maps, register bits, raster
  timing) plus hand-drawn ones; doc samples marked as pictures are built, run and pictured; stored and compared.
  - [x] Diagrams (2026-12-19, `xtask/src/site/diagrams.rs`): drawn by code as SVG in the page, in English and
    German, on paper in both themes. Nine named ones (palette, memory map, screen, picture, raster line, VIC
    banks, character, sprite, SID envelope): `![caption](diagram:<name>)` in the site's Markdown, and on the API
    pages listed in `diagrams::ON_API_PAGES` (not in the Rust sources: rustdoc and IDEs would show broken
    pictures). Every set of flags gets its bits, read from its `bitflags!` block (11 pages). Their facts come
    from the SDK's docs and `docs/c64-notes.md`: the memory map is what a program finds (`Config::IoKernal`,
    50 KB from $0801 to $CFFF, the stack from $D000 down). The site check fails for a name that doesn't
    exist or a page in `ON_API_PAGES` that doesn't. Looked at in headless Chrome, both languages.
  - [x] Pictures of doc samples (2026-12-19): a code block marked `ignore,picture` (rustdoc accepts the word
    without a warning, tried) is built as a program that stays on its picture (`loop {}` after it), run in
    x64sc, stored as `c64-rs/doc-pictures/<key>.png` (key: a fingerprint of its lines, so a changed sample
    fails until its picture is taken again) and shown next to its code. `cargo xtask c64 --doc-pictures`,
    case `c64rs-doc-pictures`. Four marked so far (vic's sprite, the multiplexer, two canvas pens); D4 marks
    more. The first run found a wrong sample: `fx::Multiplexer`'s called `set_rasters` without
    `start_stable_timer` and stopped at once on the C64 (fixed; notes, "Testing on the C64"). With its
    rows 30 lines apart it showed 23 of 24 balls, the measured limit (rows of 8 need 41 lines): now 40 apart
    and `assert_eq!(sprites.show(), 24)`.
- [x] **D3 Animations** (2026-12-19; ADR 0080, addendum 1). Our headless VICE records with `VICEBOOT_FRAMES`
  (each picture with its cycle; a recording with a picture left out fails). Every example is recorded from the
  moment of its picture: 4 seconds, 25 pictures a second; the 33 that move become APNG (`site::apng`, only the
  changed rectangle of each picture), shown on their pages; the gallery keeps the still pictures. Cached under the
  program's hash in `~/.cache/viceboot/c64rs-anim/` (8 MB, not in git); the first build takes 3 minutes. Played
  in Chrome in real time (DevTools protocol, two screenshots): it moves. Effect articles get animations with D4,
  when their pages get their programs.
- [ ] **D4 The English text.** Guide rewritten (first program, the machine explained, tutorials), every crate's
  overview, every API entry reviewed against ADR 0080's questions (what, when, how it works, cost, panics, sample,
  see also), the effect articles with their pictures and animations.
  - [x] D4a The guide (2026-12-19): `docs/sdk/en/` has index, start, machine, graphics, input, sound, interrupts,
    memory, disks, effects/index and debugging; the effect articles moved from `docs/effects/` to
    `docs/sdk/en/effects/`. Links written as Rust paths (`` [`vic::BORDER`] ``, `` [`Actor::touches`] ``) lead
    to the API entry; a picture of an example that moves shows its animation; 8 more samples drawn as pictures;
    tables with an empty head have none. Every code block of the guide compiles (`c64rs-doc-snippets` reads
    `docs/sdk/*/**.md`). `c64-rs/README.md` is a short entry point now. Fixed on the way: the envelope diagram
    named `sid::stop_note` (it is `end_note`). Until D7 the installer's `doc/` is still rustdoc's, although the
    README already calls it the documentation website.
  - [x] D4b Crate overviews and the 1,360 API entries, reviewed (2026-12-19, 323ed6e; 14 `picture` samples in all,
    more can come with D5). Eight reviews in parallel,
    one per group of crates, doc comments only (brief: what, when, how, cost only where measured or counted,
    panics checked against the code, sample, see also). Found on the way:
    - [x] `SineScroller::free` overflowed for a work area that ends at `$FFFF` (u16 sum); now `Region::end()`.
    - [x] `SidTune::play_song(256)` stopped with an overflow (`256 as u8 - 1`); now `(song - 1) as u8`, test
      `machine_sidtune` plays song 256 of a header with 256 songs.
    - [x] The multiplexer's samples said "a stable interrupt"; it is a direct entry that waits for its cycle with
      the stable timer (`asm/beam.s`), and `fx::multiplexer`'s docs say so now.
    - [x] c64-ui: a `choice` field holding 255 overflowed when stepped forward (`form.rs` `now + 1`); lists of 256
      names were cut (`len() as u8`). Counted in u16 now, more than 256 names panic (`choice`); `ui_form_rules`.
    - [x] c64-ui: a menu bigger than the 3 KB store stopped with "too many boxes on each other", more than 21 entries
      overflowed. A menu checks itself where it opens (at most 16 entries; what it covers within 3,072 bytes) and says
      so; a menu that is never opened may have more (its keys). `ui_menu_many_fail`, `ui_menu_wide_fail`.
    - [x] c64-data: `reserve` takes as much as fits (`pages::grow` halves the request): intended, documented. Its
      `u16` sums overflowed for large counts, and a wish beyond a file's 16,382 blocks failed at once; saturating
      now, and clamped to the file. Host test `reserve_any_number` (it found a third overflow, `records / last + 1`).
    - [x] c64-data: `import` counted lines in `u16`: 70,000 lines stopped with an overflow (host test, which fails
      without the fix). Saturating; a bad line after 65,535 is reported as 65,535.
    - [x] c64-ui: `Desk::open` checked `under_kernal!` but not memory taken with `mem::claim_under_kernal`; it
      refuses that now (`mem::is_kernal_ram_claimed`, hidden). `ui_desk_claimed_fail`.
    - [x] c64-irq `asm/entry.s`: the summary said 14 cycles an entry; the instructions add up to 17, 8 more for the
      last, 19 after another source. Checked in the disassembly (absolute addresses, branches in their page); comment
      and ADR 0074 corrected.
    - [x] c64-mem `Heap::init`: the message asked for 8 bytes (4 at a multiple of 4 are enough), and a block from
      `$FFFD` stopped with an overflow before it. Rounded in u32; only the message changes (such a block is too
      small either way).
    - [ ] c64-irq `set_rasters`: a table with an entry near the top can't also use PAL lines 269 to 311 (it checks
      `first + 262 >= last + span`, for NTSC). Documented as it is; decide whether PAL-only tables should get them.
    - [x] c64lib-common `asm/rle.s` `c64_rle_len`: 30 cycles a pair, 31 when `lda (zp),y` crosses a page (the
      comment said 31).
    - [x] c64-kernal `Float`: `kernal_float` logged add 4,323 and multiply 6,517 cycles, ADR 0043 says 3,600 and
      5,600. No regression: with seeds 1 to 4 addition took 3,605 to 4,348 and multiplication 5,714 to 6,542; the
      timer counts the interrupts that come during the call. The ADR's numbers are runs without one.
    - [x] c64-kernal `Float::to_i32` stopped for -2,147,483,648, which fits; gives `i32::MIN` now (`kernal_float`).
    - [x] c64-kernal `keyboard::stop_pressed` without the KERNAL moved the clock a tick with each call (UDTIM); it
      puts the clock back now (`kernal_ram`: 100 questions, at most 2 ticks).
    - [x] c64-iec `Records::read` with record 0 stops always now, not only with a buffer.
    - [x] c64 `screen::read_line`: Delete at the top left corner after the line scrolled away overflowed (`at - 1`).
      The letter leaves the buffer, the cursor stays. `c64_read_line_long`: 1,000 letters and 961 deletes from a
      timer's handler (40 s of C64 time, its own limit).
    - [ ] c64-test `run_with_stack`: memory the tests take with `mem::claim` and write counts as stack (it looks
      for the lowest byte that isn't `$A5`); documented, a fix would mark claimed memory.
    - [x] c64-irq `modify_control1`'s doc said `vic::set_scroll_y` "has the same problem"; it says now that it writes
      bit 8 of the raster line as 0.
    - [x] The guide said a handler starts "about 280 cycles" after its line; the entry code alone counts about 300.
      It says "4 to 5 lines" now, as tested.
  - [x] D4c Effect articles (2026-12-19): their example at the top (moving where it moves, a captioned screen:
    a picture alone in its paragraph), their first lines link the API, the code, the example and the ADR; every
    code block in them compiles now (hidden `# ` lines declare what a fragment uses; the multiplexer's block
    also starts the stable timer, as the one in its rustdoc).
- [x] **D5 German** (2026-12-20, ADR 0080 addendum 3). All 1,361 API entries (`docs/sdk/de/api/`, 20 files), the
  guide (10 pages), the 6 tools, the 16 effect articles and the 54 examples' texts (`docs/sdk/de/examples.md`), by
  14 translators from one brief (`Sie`, numbers in German form, code byte for byte, headings with their English
  `{#id}`), each checked by a script, then by the site build. `c64rs-site` now fails on a missing or stale German
  section or a German page showing English. Found on the way and fixed: links of German pages resolved from
  `docs/sdk/de/` (now from the English file); a macro and a function of the same name (`mem::prepare`) shared one key
  (macros now end in `!`); the examples' code in their first comment lost its lines (now a code block). Terms made
  the same across the translators (kompilieren, Display-/Idle-Zustand, feines Scrollen, der Loader).
  The translators found about 50 things in the English, fixed in both languages: wrong numbers (loader NTSC 758 B/s,
  install 3.5 s, the sine scroller's 640,000 cycles are two thirds of a second, the plasma's 49 shades, the sprite
  editor's shared colours, a bad line's 40 to 43 cycles), unclear ones (FLI's 19 cycles, AGSP's line 41, RLE's 80 =
  30 + 50, copper's last NTSC line, the multiplexer's sprite numbers), a `chars()` sample that asserted the wrong
  value, `Desk::browse` gives an `Id`, and `compiler_fence` still doesn't compile on 1.100.1-mos.5 (c64-notes).
- [x] **D6 Pages to try things out** (2026-12-19, ADR 0080 addendum 2). Colours (with a warning for pairs a
  television blurs), sprite and character editor (hires and multicolour, mirror, invert, paste Rust code back in;
  they start with the shapes of their pages' samples, which run as doc pictures), register explorer (all registers
  of `c64-sys`, read from its sources by the build into `assets/c64data.js`; starts at `$D011`), raster time
  calculator (bad lines, sprites, PAL and both NTSCs, one line cycle by cycle; starts on a bad line with three
  sprites), SID envelope (reSID's rates and exponential steps). Cases `c64rs-site-js` (9 tests of the logic under
  Node) and `c64rs-site-browser` (`tools/site-check.js`: 57 pages in light and dark, no exception, console error,
  missing file or unbuilt tool, and 29 animations move; a still picture in an animation's place fails).
- [x] **D7 Shipping** (2026-12-19). The SDK installers carry the site as `doc/` (`sdkrelease.rs` builds it; a site
  with a problem isn't shipped); `release-sdk-linux`/`-windows` check that the front page, both languages, the API
  and a tool page are installed (33 MiB, 1,049 files). README.txt, README.md/.de.md and `c64-rs/README.md` point to
  `doc/index.html`.

## Expansion memory, terminal look, RAM disk (owner request 2026-12-20, ADRs 0081–0083), started 2026-12-20

The owner asked for three things:
- a second look for the UI, like a 3270/ISPF terminal;
- bank switching for REUs and GeoRAMs, used especially by the UI;
- a RAM disk.

Owner's choices:
- the terminal look in 40 and 80 columns, the app chooses;
- the RAM disk both as an SDK API and as a KERNAL drive;
- the UIs use an expansion for all four things offered: what windows cover, panels kept ready, data for lists, code
  overlays.

Phases (each ends with its tests passing, its docs in English and German, and its site pages):

- [x] **X1 `c64-expansion`** (`c64::expansion`, ADR 0081 addendum 1):
  - `find` (REU, GeoRAM, size, contents kept) and the catalogue (`claim` by name, `release`, `free`);
  - `Region` (stash, fetch, swap, verify, write, read, stash_io/fetch_io, fill, part, window) and `Banks`;
  - 6502 in `asm/move.s` with cycle counts; speeds measured: REU 1.1 cycles a byte + 720 to start (was 1,230 until
    a `#[cold]` split, c64-notes), GeoRAM 15.8 a byte (26 under the chips) + 1,460;
  - the runner's `expansion_reu*` / `expansion_georam*` options; example `screens` (REU);
  - tests on REU 128 K, 256 K, 512 K and 16 M, on GeoRAM 512 K and 4 M, with none, and a positive control
    (`expansion_reu_beyond_fail`): 8 of 8 pass;
  - docs English and German, on the site.
  - Not yet: a UI fast path for the REU start (Rust now; assembly if U1 needs it).
- [x] **T1 `ui::Terminal`, 40 columns** (ADR 0082 addendum 1: the text screen at `$0400` with the ROM's lower-case
  set, no font of our own):
  - action bar, dashed line, panel title, labels with dot leaders, fields with the bottom line, `/` options, command
    line `Command ===>`, key bar from the entries' F keys, themes `TERMINAL`, `GREEN`, `AMBER`;
  - `choose` (keys, menus, commands, pointer), `form`, `message`, `confirm`, `browse` (18 rows, `UP`/`DOWN`/`TOP`/
    `BOTTOM`); what boxes cover kept under the I/O chips; `asm/term.s` for putting text (UTF-8, £) and colours;
  - c64-ui's list logic shared by both looks (`browse::Look`); the desk's code no bigger (shop 48,131 bytes, 18 fewer);
  - tests `ui_term_form`, `ui_term_menu`, `data_term_list`; examples `terminal`, `terminal_form` with pictures;
  - the doc-snippet check now reads modules in folders too (it skipped `term/`);
  - docs English and German, on the site.
  - Open: the terminal's menus and boxes are still big for what they do (`menu_input` 2 KB, `run_command` 1 KB,
    `Covered::copy` 0.9 KB, `key_bar` 0.8 KB): soft-stack frames and closures; assembly would help (c64-notes).
- [x] **T2 80 columns** (ADR 0082 addendum 2):
  - `Terminal::open_wide` and `columns`; bitmap at the desk's places, our own 4 × 8 font (`font/term80.txt`, 512
    bytes, unpacked to `$0400`), two characters to a colour cell, boxes 48 columns wide;
  - all of a draw in assembly (`asm/term80.s`): 26,000 cycles for a row of 80, 470 for a call (2,000 more while it
    was Rust with `mem::with`). It lets interrupts in after each cell, so the KERNAL's clock loses no tick;
  - `c64_term_copy` (`asm/term.s`) keeps what boxes cover in both widths: the 40-column terminal got 899 bytes
    smaller (22,752), `data_term_list` 748 (46,675);
  - test `ui_term80` (text, menus, boxes, form, clicks, speed, pauses; the pauses checked with a version without them);
    example `terminal_wide` with its picture;
  - docs English and German, on the site.
  - **Open: lists with a database in 80 columns have no test.** A test program with 80 columns, `c64-data` and the
    harness is 3.2 KB too big (it ends at `$D8A6`, the limit is `$CC00`). Comes with O1, or with a database made on
    the PC.
  - Found along the way, older than T2, **fixed**: `Text::show` put a text with a comma, or a space at an end, in
    quotes (CSV), so forms showed them and an edited field kept them. Now only `export` quotes (a hidden
    `Field::show_in_file`); `host-c64-data` checks both, `ui_term80`'s form has a comma again. The shop example
    became 288 bytes smaller (47,843).
- [x] **T3 `ui::Screen`** (ADR 0082 addendum 3):
  - the trait both looks share: `window`, `text` (in dots in both), `rows`, `choose`, `form`, `message`, `confirm`,
    `browse`, `memory` (1 KB for a database: the desk's text screen, a static in the terminal);
  - the shop example is written for it; c64-ui's `Cargo.toml` builds the same file a second time as `shop_terminal`
    (`CARGO_CRATE_NAME` in a `const`), with its own picture and test (xtask `SAME_FILE`);
  - the terminal's shop had to lose 532 bytes: `screen::shift` without an array on the stack (186), `run_command` with
    a `static` table (368); it ends at `$CCD2`, the limit is `$CD00` (47,390 bytes). The desk's shop: 48,037 bytes, 194
    more than before;
  - **fixed, older than T3**: in the terminal, a list that redrew a row while somebody typed a command lost what was
    typed (`Row::value` emptied the shared line). The first picture of `shop_terminal` showed it;
  - tests `ui_screen` (desk, terminal, `memory`) and `ui_screen80`, the same steps in each look;
  - docs English and German.
- [x] **U1 UIs with an expansion** (ADR 0081 addenda 2 and 3):
  - [x] `use_expansion(&mut expansion, panels)` on the desk, the terminal and `ui::Screen`: what boxes cover goes to
    52 KB of the expansion; `keep(n)`/`show(n)` for up to 16 whole screens. Opt-in through a function pointer: programs
    without it kept their sizes (terminal 22,752, terminal_wide 26,205, shop_terminal 47,390; shop 10 smaller);
  - [x] measured with the screen on: a whole screen with an REU in 13,900–14,900 cycles (desk, 80 columns), 6,500–7,700
    (40 columns); with a GeoRAM 166,000 and 40,000;
  - [x] tests `ui_reu_desk`, `ui_reu_term`, `ui_reu_term80`, `ui_georam_desk`, `ui_georam_term` (the RAM under the I/O
    chips stays untouched: checked with a version without `use_expansion`, which fails there);
  - [x] `expansion::Records<T>` (by number; starts empty in each program, for soundness) and `browse_records` on the
    desk, the terminal and `ui::Screen`; the database's lists unchanged (a few bytes smaller); tests `records` in
    `expansion_reu`/`_georam`, `ui_reu_records_desk`, `ui_reu_records_term`.
- [x] **R1 `RamDisk`** (ADR 0083 addendum 1): `expansion::RamDisk` and `expansion::ramdisk::{File, Entry, FileType,
  Directory}`:
  - the format (links in a table, 256 data bytes a block, entries of 32 bytes), `open`/`on`/`format`, files to read,
    write, seek and append, `save`/`replace`/`load`/`load_to`, `delete`, `rename`, `directory`, `free_blocks`;
  - `copy_from_drive`/`copy_to_drive` with name and type, tested with 1541s (302 bytes: 4.1 s and 4.4 s);
  - measured with an REU: 8,000 bytes saved in 273,800 cycles, loaded in 95,800; GeoRAM 577,300 and 245,600;
  - tests `ramdisk_reu`, `ramdisk_reu_files`, `ramdisk_georam`, `ramdisk_reu16m`, `kernal_disk_ramdisk_reu`;
  - **open: too big**, 9.7 to 13.7 KB in a program that uses it; the core is to become 6502 assembly in R2, shared with
    the KERNAL driver. No REL files yet;
  - programs without the RAM disk: shop, shop_terminal, terminal unchanged; but `Expansion::claim` became 118 bytes
    bigger with no change in its source (`ui_reu_records_term` 41,636 → 41,754): other registers, more values on the
    soft stack (disassembly compared). Not chased yet.
- [ ] **R2 The KERNAL drive** (ADR 0083 addendum 2):
  - [x] the 6502 core of the format (`asm/ramdisk.s`: find, create, close, delete, name, next, read, write, format;
    REU and GeoRAM), with cycle counts: 2,244 bytes, a control block of 151;
  - [x] R2a: the resident part at `$CE00`–`$CFFF` (the owner's third choice, ADR 0083 addendum 2: the driver didn't
    fit `$CF00` + `$C000`), hooks of LOAD and SAVE and the swap, 354 of 512 bytes; the swapped part at
    `$8800`–`$9FFF`, LOAD, VERIFY, SAVE, 3,661 of 6,144 bytes; `RamDisk::install_drive`, `ramdisk::remove_drive`;
    tests `ramdrive_reu`, `ramdrive_georam`: LOAD 8,000 bytes 61,100 / 503,500 cycles, SAVE 113,800 / 608,100;
  - [x] R2b: OPEN, CLOSE, CHKIN/CHKOUT, CHRIN/GETIN/CHROUT (fast, resident: four hot channels), CLRCHN; CLALL not
    hooked (the drive finishes a file when its secondary address is opened again); resident 465 (REU) / 497 (GeoRAM)
    of 512 bytes, work area 4,847 bytes to `$9B00`; a byte through CHROUT / CHRIN 439 / 529 cycles (REU), 1,518 / 1,595
    (GeoRAM, mostly the swap at block starts); tests `ramdrive_files_*`, `ramdrive_names_*`, `ramdrive_speed_*`; fixed
    R2a's GeoRAM error code (the swap used A's byte as scratch);
  - [ ] R2b+: a GeoRAM path for block starts without the swap (if byte files on a GeoRAM must be faster; R2c made
    them 12 % faster by swapping only the common part);
  - [x] R2d: every RAM drive test on both kinds (`ramdrive_errors_georam`: the errors and `remove_drive` with a GeoRAM);
  - [x] R2c: channel 15 (the status in the 1541's words; `S`, `R`, `C`, `N`, `I`, `V`, `U`; CLOSE 15 closes all) and
    the directory (`LOAD"$",12`, `$:pattern`, OPEN `$` a page at a time); the work area as a common part
    (`$8800`–`$97FF`, 3,909 bytes, swapped by the resident part) and three overlays at `$9800`–`$9FFF` (LOAD/SAVE
    2,007, OPEN 1,408, channel 15 1,372 bytes), the claim 13 KB; resident 483 / 506 bytes; a byte 427 / 517 (REU),
    1,337 / 1,398 (GeoRAM) cycles; LOAD 8,000 bytes 64,700 / 512,400, SAVE 117,800 / 623,000; tests
    `ramdrive_command_*`, `ramdrive_cfiles_*`, `ramdrive_dir_*`, programs split (`ramdrive_errors_reu`,
    `ramdrive_chans_*`); fixed c64-test's room check for the stack (an address subtraction that wrapped);
  - [x] R2e, first part: c64-kernal's file API on device 12 (its message and commands through OPEN 15 when nothing on
    the bus answers and OPEN points into RAM; with the bus probe in assembly too, programs with files are 130 to 350
    bytes smaller than before), `c64::main!` puts the ROM's vectors back when one points into the program
    (`vectors::release`, 65 bytes of assembly in every program; `vectors::rom`); tests `ramdrive_kernal_*`, `vectors_released` in
    `ramdrive_errors_*`; pictures of moving examples taken again where they show another moment, and `free_memory`;
    **`shop_terminal` has about 3 bytes left** below `$CD00` (47,433 bytes): what grows c64-data, c64-ui's terminal
    or c64-kernal's files next has to find room first; `c64rs-acceptance-linux` failed once in the quick suite (the
    demo's first screen not there within 30 s, under the suite's load) and passed alone right after;
  - [x] R2e, the rest: BASIC through the monitor and against an emulated 1541 (`c64rs-ramdrive-basic`: 18 lines, every
    answer the 1541's but the directory's head and blocks free; its sessions in `c64rs-runs/ramdrive-basic.txt`);
    RUN/STOP+RESTORE: the drive gone (RESTOR), the files kept, installed again they are there (`vectors_released`);
  - [ ] R2f (open, ADR 0083 sixth step): NMIs while the work area is in (RUN/STOP+RESTORE then leaves the drive's code
    in `$8800`-`$9FFF`): holding them back costs about 41 bytes of the resident part, which has 6 left with a GeoRAM;
    first find the room;
  - [x] R1's Rust API on the same core, sizes and speed measured again (all R1 tests unchanged and passing): programs 3.2 to
    4.9 KB smaller; REU save 8,000 bytes 105,100 cycles (was 273,800), load 48,000 (95,800), an entry 372 (1,700);
    GeoRAM 309,200 (577,300), 168,400 (245,600), 1,074 (2,900); format 16 MB slower, 293,000 (142,000), a page per
    transfer;
- [x] **R3 `c64-data` on the RAM disk.**
  - [x] R3a: the RAM disk's core marks a file unfinished only while a write makes it longer (`.Lrw_longer`), not at
    every write: a database's pages, written in place, leave the file whole whenever the program stops; test
    `unfinished` (writing inside, then the program "stops": finished, and the new byte there); quick suite 1 fail:
    `c64rs-acceptance-viceboot-bios`, the demo's first screen not there within 30 s under load (the second time,
    after `-linux` in R2e), alone PASS: its wait is 60 s now;
  - [x] R3a2: a block's next one is always its link (an unfinished file's blocks after its length are used again;
    the core 41 bytes smaller); `RamDisk::finish` (an unfinished file gets the length it had) and `File::flush`;
  - [x] R3b/c: `Database::open_on_ram_disk`: one SEQ file, page `n` its block `n` with two marks that show a torn
    page; c64-data's file operations through a table set at open (`data_speed` +37 bytes, `data_open` +61; a RAM-disk
    program carries no drive code: 24,399 bytes for the smallest); host mock `c64-data/host/expansion` (the RAM disk
    in the world of the kernal mock, power cuts lost/done/half), every host test also on the RAM disk, 1,593 power
    cuts checked there, and the test fails without the marks; C64 tests `data_ramdisk_reu`, `_georam`, `_damage`
    (two programs each: they don't fit below `$D000` in one); `shop.rs` gets `stack_reserve = 640` (owner,
    2026-12-21: 128 bytes of room, still 140 above the analysed 500);
  - [x] R3d: measured: making 0.4 s (REU) / 0.7 (GeoRAM) / 27 (1541), opening 0.04 / 0.06 / 3, `close` 0.16 / 0.23
    / 17; the table in `Database`'s docs; German; ADR 0083 seventh step; quick suite: all but `record_shelf`'s
    picture, whose cursor now blinks off at that moment (taken again, looked at);
  - [x] Full suite 2026-12-21: 577 passed, 1 failed: `c64rs-acceptance-viceboot-bios` again (third time, now with
    the 60 s wait): `RUN` on the screen, no first part, alone PASS. Pushed R3 (`ab3354a`, `14d02fd`).
- [ ] **`c64rs-acceptance-*` under load** (four times, never alone; once `-linux`): the demo's first part doesn't come;
  the screen stays at `RUN`. Not slowness (QEMU with KVM, 60 s). Its waits now say where the processors are when
  they give up (C64 and drive 8, five looks 100 ms apart; `Monitor::drive_register`); checked with a wait of 0 s:
  right after `RUN` the C64 is in the KERNAL's bus code ($ED5D-$EEAF) and the drive in its own, `Loader::install`
  sending the loader. The quick suite after it caught it on `-linux`: C64 at $EDD9/$EEA9-$EEAF (`TKSA` waiting,
  without a time limit, for the talker to take the bus), drive 8 at $EC14-$EC42 (its idle loop): the drive never
  became the talker. Not a drive still starting: measured in our x64sc, after a power cycle the drive is at its idle
  loop after 1,016,304 cycles, BASIC at READY after 1,827,289. Not the stops either (1,230 in 25 s, no C64 time lost,
  8 of 9 fine, one unclear), nor `RUN`'s moment (32 of 32 at random moments, four VICEs at once). Not reproduced; the
  waits now also give the C64's stack (which call), $90 and $B8-$BA, and drive 8's zero page (`Monitor::drive_read`).
  - Fifth time, 2026-12-29 (full suite, `-viceboot-bios`), the first with those: C64 at $EDD9/$EEA9-$EEAF, drive 8
    at $EC12-$EC2D; `$90` = `$80` (**device not present**), `$B8-$BA` = 00 00 08, SP `$D6`, stack from there:
    `E0 70 23 52 BB 3B BF CB BF F7 EA 3A BF F7 BF CB 88 0E 0A 00 16 19 66 75 00 D0 00 D0 5F 2C B1 08 46 E1 E9 A7
    A7 79 A6 9C E3`.
    So the drive did not answer the first byte under ATN, and the C64 then waits in `TKSA`. Not looked into
    further here (the work was the real drive). The drive's `$00-$05` (job queue) and `$79-$7D` (listener,
    talker, ATN pending) were all 0.
- [x] **Full suite 2026-12-21 (second)**: 576 passed, 2 failed, both outside the C64 side:
  - `ktest-usernet-txbusy-uefi`: `resolve www.wic64.net: Try again` (EAI_AGAIN, the build host's DNS through QEMU),
    where Linux had got 89.58.51.76. `sockets.c` asks again on EAI_AGAIN, up to four times a second apart (the same
    binary on Linux and VICEBOOT, so the comparison stays exact); all four `ktest-usernet-*` PASS.
  - `boot-kernel-log-uefi` (the suite's first case): no serial output in 35 s, and no CPU in 64-bit mode (Limine and
    the kernel run in 64 bits; `-no-reboot` turns a triple fault into an exit, not a timeout), so the machine never
    left the firmware. Seen once; 7 of 7 since, 6 of them with all 12 cores busy. The hang report now tells a CPU
    outside 64-bit mode by EIP, ESP, CS, CR0 and HLT (`qmp::short_mode`, unit test) instead of "registers not
    readable".
- [x] **The demo hang, hunted further** (2026-12-21): `TKSA` hangs for ever when a byte of TALK or its secondary
  address fails (`ISOUR` → `csberr` → `dlabye` returns normally, `tkatn1` then waits for CLK low; KERNAL source
  `serial4.0.s`); $90 at a catch tells which: $80/$83 a byte failed, $00 the drive didn't take the TALK. New test
  `kernal_disk_ask`: 300 `drive::kind` and 30 `Loader::install` + drop (a drive reset each) against a true 1541,
  PASS. Not reproduced outside the suites: 10 acceptance runs with all 12 cores busy, 5 polling the screen ~1,000
  times a second, attach delay ruled out (VICE's 1.8 M cycles end before READY). The ClockCycleIDE session, stock
  VICE 3.10 with `cargo c64 run`'s start: 210 of 210 (and ~17,000 `c64_kernal_ask` probes). Our x64sc is stock for the
  bus (patches 0001-0006: WiC64 and binary monitor commands only). Full suite after it: 579 of 579.
- [x] **Release v0.2.0** (2026-12-21, owner: v0.2.0, a draft as before): terminal UI, REU/GeoRAM banks, the RAM disk
  (SDK and KERNAL drive), c64-data on it, the documentation site. From `93c170c` (the tag `v0.2.0`): full suite 579
  of 579; `test vbox` 467 of 468, the one failure `ktest-net-e1000-efi` with v0.1.1's known signature (nonce never
  reached the guest, echo refused), alone PASS (65,536 bytes echoed intact). `cargo xtask release v0.2.0`: zips of 5.7
  MiB, installers 37.7 MiB (Linux) and 37.2 MiB (Windows), no ROM in any of them, `SHA256SUMS` checked. Draft GitHub
  release with the two zips, both installers and `SHA256SUMS`.
  - [ ] Open: the owner's test on a real PC; the acceptance demo's rare hang under suite load (above).
  - [x] After the tag (owner: "update the SDK documentation as well"): the guide had nothing on the new parts. New
    sections "Megabytes more: an REU or a GeoRAM" (`memory.md`) and "A RAM disk" (`disks.md`: the API, the KERNAL
    drive, databases on it, measured times), the terminal look and the RAM disk in the overview tables (`index.md`,
    `c64-rs/README.md`), English and German. Links to `RamDisk` need `expansion::ramdisk::RamDisk` (a public module:
    its page is there). `c64rs-doc-snippets` 1,136 blocks, `c64rs-docs`, `c64rs-site` (309 pages each, German 1,529 of
    1,529), `-site-js`, `-site-browser` PASS; quick suite 437 of 437. Not in the v0.2.0 files built before it.
  - [x] Published by the owner (no longer a draft); the guide update above goes into the next release.
  - [x] New rule (owner, 2026-12-21, ADR 0078 addendum 1, CLAUDE.md): the documentation is checked before every
    release. Complete for everything new since the last tag, understandable by newcomers in English and German,
    the docs cases pass. Fixes go in before the release is built.
- [x] **Release v0.3.0** (2026-12-29, owner: "prepare a new release and extend the documentation in german and
  english and push the code and the new release to github"; the version chosen here: a new feature, so v0.3.0): the
  real floppy drive on a USB adapter (Phase 11.1, ADRs 0031, 0084 to 0086). Tag `v0.3.0` on `59b57ab`, branch
  `phase-11.1-iec`; merged into `main` on GitHub the same evening (owner: "do the merge on github"; pull request 3,
  merge commit `f344fe7`).
  - **Documentation check (ADR 0078 addendum 1):** new since `v0.2.0` are the real drive (VICEBOOT) and the guide
    sections on REU/GeoRAM and the RAM disk written after that tag; the SDK's API has not changed (`git diff
    v0.2.0 -- c64-rs cargo-c64`: the `--small` fix and docs only). READMEs en+de: v0.3.0, the real drive under
    "Works today", both ways with the measured speed, a table of what to type for a floppy for newcomers, what ran
    on hardware and what is simulated only. SDK guide en+de: "A real floppy drive" in `disks.md`. `c64rs-docs`,
    `-doc-snippets`, `-doc-samples`, `-doc-pictures`, `-site`, `-site-js`, `-site-browser` PASS.
  - **Suites on `59b57ab`:** `cargo xtask test qemu` 586 passed, 0 failed; `cargo xtask test vbox` 472 passed, 0
    failed, 9 known skips.
  - **`cargo xtask release v0.3.0`:** zips of 6.0 MiB, installers 37.7 MiB (Linux) and 37.3 MiB (Windows), no ROM
    in any of them, `SHA256SUMS` checked (`viceboot-v0.3.0.zip` `d91acca5…eecff38`).
  - [ ] Open: on real hardware only an XU1541 with a 1541 has run, and of that: directories, LOAD, one command
    (log), SAVE and F11 (owner, 2026-12-29 after the release: "I did the save, it worked, I did the F11, it
    worked"; no log of the SAVE here; F11 with the real drive as drive 8 only, where it says "nothing to do":
    asked, the owner said yes). F11 with the emulated 1541, a format and the fast way are simulated only; a
    ZoomFloppy is untried.
  - [x] **The pictures of the documentation** (owner, 2026-12-29: "we missed the screenshots ... there is no real
    drive menu entry"): `docs/images/settings-menu.png` was of 2026-12-11. `vice-settings-menu-*` now also goes
    to the real drive's menu (15 times cursor down, RETURN) and compares it with x64sc on Linux (screen `real` in
    `vice::ui_screens`, so `ktest-vice` compares it too); its screenshots `-menu` and `-real` are the two
    pictures, the new one `docs/images/real-drive-menu.png` in both READMEs. Seen in the new picture and
    changed: the mark "there is more below" stood right behind an item's value ("Onv"); it is now in the
    frame's bottom line (top line for "more above"), in the menus, the file browser and the text viewer.
    Full suite on `57dc6fc` (`cargo xtask test qemu`, 2026-12-30): 586 passed, 0 failed. Not in the v0.3.0
    files: they were built before.
  - [x] After the release: the owner asked what "fast transfer" means. The READMEs now say it in two sentences
    (a small program in the drive that hands over whole blocks; only how quickly a track arrives; not a game's
    fast loader), and SAVE and F11 moved to "run on hardware". Release notes on GitHub changed the same way;
    the READMEs inside the v0.3.0 zips are the earlier ones.
- [x] **`--small` with debug information** (reported by the ClockCycleIDE session 2026-12-20, checked and fixed
  2026-12-21). Confirmed: with `debug = 2` the shrink step saved 8,315 bytes of the shop instead of 9,704, and the shop
  was 217 bytes too big. Cause, as they read it: `.loc` lines and `.Ltmp` labels between the instructions end the
  blocks. Now they go with the next instruction (`shrink::is_note`), and in front of the call when it is part of a
  subroutine. With `debug = 2`: 41,331 bytes of code, the same as without; the shop fits and starts. Without debug
  information the result is byte for byte the same as before. Unit test `notes_for_the_debugger_pass`; measured with
  `shrink_a_file` (ignored test). Notes in `docs/c64-notes.md`. Their measurement had to go through the project's
  `Cargo.toml`: `cargo c64` drops `CARGO_*` variables.
  - [x] `--small` run (`--only c64rs-`): 414 of 421 at first. The 7 failures are older than this change; both kinds
    came after the last `--small` run (ddbe3d8, 2026-12-19). The six `expansion_*` speed promises didn't look at
    `c64_test::SMALL` (now only logged with `--small`). `c64rs-site-browser` found meteors' animation standing (with
    `--small` recorded at another moment): `site-check.js --may-stand`, given `OTHER_MOMENT` only in this run. All 9
    affected cases PASS again with `--small`; quick suite 437 of 437.
- [ ] **O1 Code overlays**: `#[c64::overlay(n)]`, `cargo c64 build`, `overlay!`.

## Input check against SPEC §1 (2026-11-30)

| SPEC expects | Found | Status |
|---|---|---|
| `vice/` VICE ≥ 3.10 | `vice-3.10/`: **VICE 3.10** release tarball (`PACKAGE_VERSION='3.10'`), LF line endings, has `src/arch/sdl`, `src/arch/headless`, `src/userport`, `src/c64/cart` | Present, **wrong folder name** |
| `c64-rom-src/` KERNAL/BASIC (+CHARGEN?) | `c64rom/`: git clone of `github.com/mist64/c64rom` (HEAD 5af165d). BASIC 901226-01 + KERNAL 901227-03 sources (ca65). **No CHARGEN source** (CHARGEN is a glyph bitmap; it never existed as source) | Present, **wrong folder name**, no license file |
| `1541-rom-src/` | `dos1541/`: git clone of `github.com/mist64/dos1541` (HEAD d7622f3 = 1541-II 251968-03; history has 1540…1541C revisions) | Present, **wrong folder name**, no license file |
| `schematics/` | **No `schematics/` folder.** `docs/Commodore 64 Schematic 1.jpg` and `…2.jpg` (2 sheets, board revision not identified yet) | Present in a different place |
| `docs/` incl. *IEC Disected* | `docs/commodore-iec-disected.pdf` | Present |
| (not in SPEC) | `docs/1351_manual.txt` (1351 mouse, useful for c64-ui), `ui-inspiration/` (4 PNGs: logo + cartridge/Ultimate menu screenshots, for Phase 10) | Extra, will be used |
| ROM binaries | No `roms/` folder. But the VICE tarball **contains 104 ROM `.bin` files** in `vice-3.10/data/` (e.g. `C64/kernal-901227-03.bin`, `basic-901226-01.bin`, `chargen-901225-01.bin`, `DRIVES/dos1541-325302-01+901229-05.bin`) | Binaries exist, so no assembly is needed to get them. They still get checksummed against the known revisions, and the mist64 sources get assembled and compared. **These .bin files must never be committed** (`.gitignore`) |
| VICE `testprogs` (Phase 9) | Not in the release tarball (they live only in the VICE SVN repo) | **Missing**, fetch in Phase 9 at a revision matching 3.10 |
| Project root under git | Not a git repo. `c64rom/` and `dos1541/` contain their own `.git` | To do (Q2) |

Toolchain gaps found while checking: `cc65` (ca65/ld65) is needed for the ROM sources but isn't in SPEC §3, so it was added to SETUP.md.

## Host findings (2026-11-30)

- Windows 11 Pro 26300, i5-13400F (no iGPU), 128 GB, UEFI, Gigabyte B760M GAMING X DDR4 (BIOS F19). Full report: `docs/hardware/desktop-orion.md`.
- Devices that matter for the driver matrix: Intel xHCI `8086:7a60` ✓ in plan · Intel HDA `8086:7a50` + Realtek ALC897 codec `10ec:0897` ✓ in plan · AHCI `8086:7a62` ✓ · NVMe `1e4b:1202` (Maxio) ✓ · NIC **Realtek RTL8125 2.5GbE `10ec:8125`: not in the SPEC driver list** (QUESTIONS.md Q3) · GPU RTX 3060 (GOP only, as planned).
- WSL2: Ubuntu-20.04 (EOL) and Ubuntu-24.04 are installed, but **neither starts** (hypervisor off).
- VirtualBox 7.2.22 r175245 + Extension Pack 7.2.22 usable. A stale 7.0.10 Extension Pack is also registered (unusable, removal in SETUP.md §5).
- Already present: Git for Windows, Python 3.12 (Windows), Java Temurin 21, GTK3 VICE 3.8 (`F:\bin`). Missing: Rust, QEMU, Docker (Docker only for Step 2).
- Secure Boot state: unknown (the check needs admin).

## Test suite speed (2026-12-07, ADR 0032)

Owner request: measure, then speed up without weakening a test. `report.md` now ends with a time breakdown (per step, per suite part, per case: wall, QEMU, after the result line, images, harness).

| full `cargo xtask test qemu` (warm caches, KVM, 12 threads) | before | after |
|---|---:|---:|
| wall clock | **25.0 min** (1497 s) | **12.6 min** (755 s) |
| image building (ramdisk, .img, .iso, other) | 447 s (60 ramdisks, 60 .img, 60 .iso on /mnt/f) | 55 s (1 ramdisk, 56 .img built or copied, 1 .iso, on the WSL disk) |
| QEMU processes (summed) | 997 s, one after the other | 995 s: parallel part 169 s wall (3 at a time), serial part 526 s |
| result | 142/143 (+9 host) | 136/136 (+9 host), same case names |

- Images: built on the WSL disk (`~/.cache/viceboot/test`), once per kernel; command-line and resolution variants are sparse copies with `limine.conf` replaced (mtools); ISO only for the 2 cases that boot one; deleted once their cases passed. `out/test` keeps `report.md` and the files of failed cases. Only the images of selected cases are built, so `--only` runs start in seconds instead of ~8 min.
- Runner (`xtask/src/runner.rs`): 3 cases at a time (`--jobs`), longest first; ports from an allocator; fixed guest ports as locks. Cases that measure rates, gaps or timeouts run alone afterwards (list in ADR 0032): they are 8.8 of the 12.6 min now.
- `cargo xtask test quick` (host tests, `boot-uefi-img`, `boot-bios-usb-mbr`, plus the touched areas): 25 s without an area, 1.3 min with `fs` + `ktest-hid` (27 cases).
- No case removed, shortened or given a wider tolerance.
- Found on the way: `ktest-hid-bios` failed once in the first parallel run: an absolute report at 0,0 arrived after the tablet test cleared its input and before the harness sent the position (the mouse step's injections can still be arriving). Not reproduced in 3 runs under CPU load. The test now waits for 300 ms without input before each injection marker; passes since (quick run, full run).
- My mistake: the first version of the out/test cleanup deleted every file there except report.md and VirtualBox's, including two hand-kept logs of the storage hang (fixed by ADR 0030 since). The cleanup now only removes images and files of the same names a case of the current run writes.

## Known failures

- (fixed, 2026-12-07) **`net-failover-uefi`** failed once in the full run before the first push: "lease on an unexpected device", the lease line read as `net: dhcp lease 10.0.2.15/24 gateway Some(10.0.2.2) dns [1`. The harness (`qemu::run_session`) started the session as soon as the marker text was in the serial log, before the guest had written the rest of the line, and the case read that line once. Harness race, not a network bug: the session now starts only when the marker's line is complete (all session markers end with a newline).
- (open, 2026-12-06) **VirtualBox acceptance rerun** (first since before Phase 10), VirtualBox 7.2.22: 38/47, 9 failures, 4 skipped. Its TSC calibrated to 22 MHz–2.5 GHz from boot to boot this time (6.3 MHz once); the kernel rejected it every time and ran on the PM timer.
  - **Fixed: the boot watchdog fired on 4 of 5 normal boots** (`boot-{bios,efi}-img`, `boot-efi-iso`, `boot-efi-usb-hid`; VICE came up anyway). It timed itself by the untrusted TSC frequency. Now timer ticks (ADR 0026 addendum 1, test `watchdog-bad-tsc-uefi`); rerun on VirtualBox: 5/5 boot cases pass.
  - **Now skipped on VirtualBox, with the reason in the report:** `ktest-vicedevices`, `ktest-wic64` (need the host-side servers only the QEMU harness starts), `ktest-drives` (needs the QEMU-only MYDISK and PC-disk fixtures; on VirtualBox its file browser test ran without them and printed nothing for 85 s instead of failing: not investigated).
  - **Fixed 2026-12-11 (ADR 0034): `ktest-vice-efi`** failed only on VICE's log check: without a network card (VirtualBox's default VM has none) VICE logged `listen() failed: Network is down` at every start, because our `listen` needed a network stack. `listen` now works without one, as on Linux. Rerun on VirtualBox: PASS (86.8 s; 50.164 / 50.129 frames/s), its new menu test saw `IP address  no network card`.
  - **Not pursued** (owner 2026-12-11: VirtualBox is not the main target; skipped in `test vbox`, still run in QEMU): **`ktest-vicemedia-efi`**, `a_pc_mouse_drives_a_1351_on_control_port_1`: the mouse program saw no movement or button in 200 C64 seconds (42.8 s of warp); passes in QEMU. Reproduced in the rerun. Cause unknown, not investigated yet.

- (**not pursued**, owner 2026-12-11: VirtualBox is not the main target; skipped in `test vbox` with that reason, still run in QEMU) **`ktest-net-virtio-net-efi` on VirtualBox** fails now and then: 2 of 4 runs today (it passed in the 2026-12-06 rerun). In the failing runs the guest connects to the host side (10.0.2.2:47007, Windows localhost forwarded into WSL), sends its hello, the host acknowledges it and logs `hello from 127.0.0.1:...`, but its nonce reply never reaches the guest; the UDP round trip and the echo through the port forward (`actively refused` on Windows) fail too. `ktest-net-e1000-efi` passed every time. Passed once with the ADR 0034 kernel changes reverted and once with them in, so not caused by them (and `ktest-net` uses the kernel's TCP sockets, not the changed system calls). Suspected: VirtualBox NAT / WSL localhost relay on the host side. Not investigated further yet.
- (open, 2026-12-12) `ktest-vice-{bios,uefi}`: the fast-clock check (`kernel/tests/vice.rs`, limit 5 ms) failed in both cases in a full `test qemu` run on 33fb0a8 (202/204): 6.01 ms and 6.43 ms away from the precise clock. 33fb0a8 changes nothing in the kernel or VICE. On the same commit afterwards: both cases alone 10/10 PASS (1.02-2.18 ms, eight of them 1.02-1.03 ms), second full run 204/204 (1.03 ms both).
  - Suspected, not proven: the host paused CPU 0 for about 6 ms (the UEFI run logged a 6.09 ms gap in the preceding 2 s clock check). The test (changed 2026-12-11, see Release v0.1.0) skips a sample only if the pause falls between its two precise reads. After a pause just before them, the fast clock can stay behind until the next re-anchoring tick (every 4th, so up to about 3 ms), and those samples count. Nothing changed: neither the test nor the 5 ms limit. To prove it: log the precise time and the tick number at the worst sample.
- (open) `ktest-vice-{bios,uefi}`: the `-sounddev dummy` frame-rate check (50.125 ± 0.25 frames/s) fails now and then; earlier full runs measured 50.41-50.48 (`ktest-vice-bios`, see Phase 10 / VICE features). 2026-12-06 (ADR 0025 addendum 12 change, which QEMU never runs: no RTL8168 model): `ktest-vice-uefi` 49.768 in the full suite (139/140), then 50.515 alone. A/B afterwards, 3 runs each: with the change 50.129 / 50.048 / 50.053, base `b6c9645` 50.111 / 50.334 / 50.060 (plus one base run at 49.984), all PASS. Not caused by the change; the dummy sound device's pacing varies by up to ±0.4 frames/s between runs. To fix: the measurement or the tolerance (not done). 2026-12-15, full suite on `cf7eb26` (SDK and cargo-c64 only, no kernel or VICE change): 360 of 361, `ktest-vice-uefi` 50.517 in the part that runs alone; repeated alone: PASS.
  - **Investigated 2026-12-06 (timeboxed), cause found, not fixed.** Instrumentation (kept): `ktest-vice` logs timer ticks per CPU during each run, every frame's present time from frame 50 against the ideal 50.125 Hz line, gaps over 30 ms, and how far the fast clock lagged. Results, unloaded (bios, uefi: TSC not trusted; invtsc-uefi: trusted):
    - **CPU 0 tick loss: gone in normal runs** (since M1): equal counts on all CPUs (5402/5402/5402/5402, 5380/5380/5379/5380); the fast clock lagged at most 0.98 ms.
    - **No drift**: the end offset after 203 frames is −14…+0 ms.
    - **The cause: frame jitter on the `dummy` path with the tick-kept clock, read at two single frames.** `-sounddev dummy` with an untrusted TSC presents frames 31–39 ms apart many times per run and up to 26 ms early or 4 ms late against the ideal line. The `viceboot` device (paced by the sound queue): no gap over 30 ms, within ±5 ms in every run. `dummy` with a trusted TSC: no gap over 30 ms, but offsets of −6…+13 ms in one of two runs, so it also jitters, less. In the full suite for the commit: −18…+16 and −33…+1 ms with the untrusted TSC (rates 50.147 and 50.289, both still within 0.25). The check computes the rate from frame 50 and the last frame only, so a 15 ms offset at either end alone moves it by 0.37 frames/s (tolerance 0.25).
    - **Mechanism, partly:** VICE's `dummy` device paces in bursts (`vsync.c`, `vsync_do_end_of_line`: compare with host time every 2 ms, then sleep up to the target), and frames come out wherever a burst reaches them. With the tick-kept clock VICE makes 236 sleeps of 18.9 ms on average (bursts of about one frame), with the TSC 450 of 9.9 ms. Why the bursts are twice as long with the tick clock (1 ms resolution would explain about 0.5 ms, not 1.7 ms) is not found.
    - Not relevant for users: VICEBOOT always runs VICE with `-sounddev viceboot` (a null sink without HDA), which is paced by the queue and showed no jitter.
    - Under full host load (busy loops on every core, 3 runs): only CPU 0 loses ticks (4530–4640 vs. 5600–5665 on the others); the VICE cases then time out at 60 s (46–59 s unloaded) or fail the fast-clock check (`vice.rs:197`). That tells about CPU 0 under host starvation (its tick reads the timer device: a QEMU user-space exit), not about this flake.
    - 2026-12-28, full suite for Phase 11.1c: `ktest-vice-bios` 50.376 under load; alone 3 of 3 PASS.
    - Options (owner's choice, nothing changed; tolerance unchanged): measure the rate as a least-squares fit over frames 50–252 with the same ±0.25 tolerance plus a separate jitter limit, or find why the bursts double with the tick clock.

- (open, 2026-12-02) `ktest-audio-bios` failed once in a full QEMU run: "gap of 294.6 ms between the tones, want ~200 ms" in QEMU's HD Audio recording. The next two runs of the case passed (gaps 164.0 and 170.6 ms). No VICE or menu code is involved; suspected: host load during the full suite stretching QEMU's audio timing. Watching it.
  - **Investigated 2026-12-06 (timeboxed), not reproduced.** 15 runs (all five audio cases, 3 times, every host core busy): all pass, recorded gaps 156–173 ms. New log lines (kept): the gap in guest time was 200.2–201.1 ms every time, and the DMA position moved 190.7–201.3 ms in it; timer ticks equal on all CPUs within 4%. The recording's silence is shorter than 200 ms by the sound still queued when the gap starts. Ruled out in these runs: a late guest and CPU 0 tick loss. Not ruled out: a one-off delay in QEMU's recording. If it recurs, the log tells which side: guest gap ≈ 200 ms with DMA ≈ 200 ms and a recording of 294 ms means QEMU.
  - **Recurred 2026-12-06 with the new log lines** (full suite for the watchdog fix, 142/143): `ktest-audio-ich9-duplex-uefi`, recorded gap 149.3 ms (limit 150–230). Guest side: gap 200.3 ms, but the DMA position moved only 185.3 ms in it (other runs 190.7–201.3); CPU 0 counted 2828 ticks against 2912 on the others. So the guest was on time, and QEMU's audio side (DMA position and recording) fell about 15 ms behind during the gap, under the load of the full suite; the silence in the recording is the gap minus the 40 ms queued minus that lag. **Cause: QEMU's audio timing under host load, not the guest.** Options (owner's choice, tolerance unchanged): judge the gap in guest DMA frames instead of QEMU's recording, or keep it as a known flake.
- (**fixed 2026-12-06**, ADR 0030; history below) `ktest-storage-uefi` timed out once in a full QEMU run: the USB mass-storage fixtures (after AHCI and NVMe, which passed) didn't finish within 60 s. Not reproduced in the next 3 runs of the case (8.3–8.5 s each). Cause unknown; watching it. Log of the failed run: `out/test/qemu-ktest-storage-uefi.log` at the time (not kept).
  - Again 2026-12-06 (full run before a docs-only commit, after `7574ca3`), same place: the log ends after `VBTEST-NVME4K ok`. The USB disks were enumerated and their partitions read at boot, so the stall is in the first USB fixture's read/write test; nothing is logged for the remaining ~50 s. Passed in the next 3 runs of the case alone (8.0 / 7.2 / 6.4 s). Log kept as `out/test/qemu-ktest-storage-uefi-timeout-2026-12-06.log` (git-ignored; deleted 2026-12-07 by the first version of the test runner's out/test cleanup, see Test suite speed). Note: a USB bulk transfer times out after 10 s (`usb/msc.rs`), and a timeout that was stopped cleanly logged nothing. Since 2026-12-06 every bulk timeout logs `usb: slot S endpoint E: bulk transfer of N B timed out after 10000 ms (stopped)`. Reading the retry path: any timeout ends the attempt, a command gets 2 attempts with a reset recovery (1 s control timeouts) in between, then `usb.msc: ... failed` is logged, so a run of timeouts would have logged within about 25 s. The 50 s of silence therefore points to a hang, not timeouts.
  - Third time 2026-12-06, in the full run for the timeout line itself (kernel with the line): again after `VBTEST-NVME4K ok`, and **no** `usb: ... timed out` and no `usb.msc: ... failed` line in the remaining ~50 s. So it is a hang outside every USB timeout, not a run of timeouts. Log: `out/test/qemu-ktest-storage-uefi-timeout-2026-12-06b.log` (git-ignored; deleted 2026-12-07 the same way). Two of the three full runs of 2026-12-06 hit it; it has never failed alone. Where it hangs is not known yet (candidates: a lock in the xHCI or block layer, the fixture test itself, `wait()` without a timeout elsewhere). Next step: a work item of its own, not started.
  - **Found and fixed 2026-12-06 (ADR 0030).** `xtask` now saves each CPU's registers and frame-pointer return addresses into the log when a QEMU case times out. With every host core busy the case hung on its first run; `addr2line` on CPU 0: `storage.rs:151` → `msc::Transport::command` → `xhci::bulk` → `xhci::wait` holding the completion table (`done`, a plain `spin::Mutex`) → timer interrupt → `usb::poll` → `process_events` waiting for that lock (`xhci.rs:308`), interrupts off: the CPU waited for itself. Fix: `kernel::sync::IrqMutex` (interrupts off while held) for xHCI `events`, `done`, `slots` and `hid::HIDS`, the locks the timer's `usb::poll` takes. New `ktest-usb` test holds the table for 20 ms while an xHCI No-Op completes: with the old lock it hung on BIOS and UEFI (same chain in the CPU report), with `IrqMutex` it passes; a second test checks the guard's interrupt state. The other timer-interrupt paths (serial, audio, watchdog, network, igpu) were checked: `try_lock` or no lock. After the fix: full suite 142/142, then 4 of 4 storage runs under full host load passed (11–15 s).

- (resolved 2026-11-30) WSL2 did not start. History:
  - 2026-11-30 01:37 reboot: the hypervisor now runs (`HypervisorPresent=True`), but the VirtualMachinePlatform install was **not applied**. CBS.log: "Deferring startup processing at users request … requiring shutdown processing", and `RebootPending` is still set, so `vmcompute.exe` (Host Compute Service) is missing and WSL keeps failing with `HCS_E_SERVICE_NOT_AVAILABLE`. Fix: a clean Start-menu restart so servicing runs (SETUP.md §1).
