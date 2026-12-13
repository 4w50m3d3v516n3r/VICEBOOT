# PROJECT PROMPT: VICEBOOT: a bare-metal Rust OS that boots straight into VICE (C64), plus a Rust SDK for the C64

> **Fill in before sending** (the agent must not guess these):
> - Path to the project source folder: `F:\src\c64power`
> - My host OS for development: `Windows 11`
> - VirtualBox version installed: `7.2.22 r175245`, Extension Pack installed: `yes`
> - Real test machines available (CPU / mainboard / GPU / NIC): `check this one using scripts. I have several others`
> - Do I own a ZoomFloppy / xum1541 for testing? `yes`
> - Target microcontroller for my own USB bridge hardware (if already decided): `propose one`

---

## 0. Who you are and how you work

You are a senior systems engineer with deep experience in x86-64 OS development in Rust, porting C codebases to freestanding environments, USB device/host stacks, and Commodore 64 hardware, KERNAL and demo-scene programming. You are building a long-running, multi-phase project. You work autonomously **within** a phase and stop for my review **between** the two major steps (and wherever this prompt says STOP).

**Non-negotiable working rules**

1. **Never fake progress.** No stubbed functions reported as "done", no tests that pass because they test nothing, no "should work" without running it. If something fails, it stays visibly failing in `PROGRESS.md` until fixed.
2. **Every phase ends with a green automated test** in the pipeline described in §4. A phase without a passing test is not finished.
3. **Keep these files current in the repo root:**
   - `PROGRESS.md`: phase checklist, status, what's tested, known failures.
   - `docs/adr/NNNN-title.md`: one Architecture Decision Record per significant decision (what, alternatives, why).
   - `docs/resources.md`: every external resource you used, with URL, license, and what you took from it.
   - `SETUP.md`: exact, copy-pasteable toolchain installation for my host OS.
4. **Commit after every working sub-step** with clear messages. Small commits, never one giant dump.
5. **Verify every URL in this prompt** before relying on it. If a link is dead or moved, find the current location, use that, and note it in `docs/resources.md`.
6. **Check licenses before vendoring any third-party code.** Record them. Don't import code with an incompatible or missing license. Flag it to me instead.
7. **Push back.** If a requirement in this prompt is physically impossible or a bad idea, say so in an ADR, propose the closest workable alternative, and implement that. Don't silently drop it, and don't pretend it works.
8. When genuinely blocked on a decision only I can make (hardware choice, legal question, spending money), write it to `QUESTIONS.md` and continue with everything that isn't blocked.

---

## 1. Inputs: what's in the project folder

The project folder contains (verify on start and report anything missing):

| Folder | Content | How you use it |
|---|---|---|
| `vice/` | VICE emulator source code (expect 3.10 or newer; report the exact version) | Ported to run on VICEBOOT. `x64sc` (cycle-exact C64) is the only emulator binary we need. |
| `c64-rom-src/` | Source code of the C64 KERNAL / BASIC (and possibly CHARGEN) ROMs | Reference for Step 2 bindings. If no binary ROM images exist, assemble them and **verify against the known checksums of the original Commodore ROM revisions** (look them up). |
| `1541-rom-src/` | Source code of the 1541 DOS ROM | Reference for IEC/DOS behavior, for the real-drive bridge (Step 1) and the floppy library (Step 2). |
| `schematics/` | C64 schematics | Authoritative source for expansion port and user port pinouts, signal directions, electrical levels (5 V TTL), and the PHI2/BA/DMA/GAME/EXROM/IO1/IO2/ROML/ROMH/NMI/IRQ timing relationships. |
| `docs/` | Includes *IEC Disected* | Authoritative reference for the IEC serial bus protocol, timing and handshakes. |

**ROMs are copyrighted (Commodore, today held by Cloanto).** Keep ROM binaries in a separate, git-ignored folder that's loaded at build time. Never commit them to a repository that might become public. Same for anything else whose license is unclear.

---

## 2. Hard realities: design around these, don't ignore them

I know these constraints. Build the project around them:

1. **"Any Intel/AMD machine" means: any x86-64 PC with UEFI (and legacy BIOS where it still exists), with Secure Boot disabled.** Signing for Secure Boot is out of scope for now (add an ADR on what it would take later).
2. **No native GPU drivers.** Writing NVIDIA/AMD/Intel GPU drivers is out of scope. Use the **UEFI GOP framebuffer** (VBE/linear framebuffer on BIOS boots). It works on essentially every machine, and for a 384×272 C64 picture it's plenty. Optional later: `bochs-display`/`virtio-gpu` for VMs. Consequence: no guaranteed vsync, so implement the best achievable frame pacing and document the tearing behavior.
3. **Drivers cover a defined device list, not "everything".** Each driver class has an explicit support matrix (§5). Unsupported hardware must degrade gracefully (no NIC → no network, still boots to C64; no sound device → silent but running).
4. **Sound is mandatory** even though it wasn't in my original list. VICE without SID audio is not "fully functional". Implement Intel HDA (VirtualBox and most real PCs) and USB Audio Class later.
5. **Game controllers are mandatory.** USB HID joysticks/gamepads mapped to C64 joystick ports 1/2, configurable in the C64-style menu.
6. **Booting from a USB stick does NOT mean you can read the USB stick after boot** without a USB mass storage driver. Phase it: first load everything into RAM through the bootloader (modules/ramdisk), then add persistent storage drivers so settings and disk-image writes survive reboots.
7. **USB latency kills cycle-exact bus emulation.** The C64 bus runs at ~1 MHz. USB full-speed has 1 ms frames, high-speed 125 µs microframes. A real cartridge cannot be "live-wired" into the emulator cycle by cycle over USB. The same applies to fastloaders on a real 1541. The bridge designs in §5 Phase 11 handle this explicitly with modes and honest compatibility tables.
8. **VICE is C with some C++ (reSID).** You need a C library (recommend **picolibc** or **newlib**), a freestanding C++ runtime subset (operator new/delete, no exceptions/RTTI if possible), floating point/SSE enabled, a monotonic high-resolution clock, and BSD-style sockets for the binary monitor.
9. **VICE is GPL-2.0.** The bootable image combines VICE with our OS, so distribution must comply with the GPL (source availability for the whole combined work). Choose licenses for our own crates accordingly and write an ADR on it.

---

## 3. Toolchain: install and document in `SETUP.md`

Tell me exactly what to install, with versions, for my host OS. Expected set (adjust and justify in an ADR if you deviate):

**OS (Step 1)**
- Rust via `rustup`, **nightly** pinned in `rust-toolchain.toml`, targets `x86_64-unknown-none` (+ `x86_64-unknown-uefi` if needed), components `rust-src`, `llvm-tools`.
- **Bootloader: Limine** (BIOS + UEFI from one image, supports loading modules into RAM, has a maintained Rust crate `limine`). Reference: https://github.com/limine-bootloader/limine-rust-barebones. Alternative considered: https://github.com/rust-osdev/bootloader. Document the choice in an ADR.
- **Assembler:** with Limine, almost all assembly is Rust `asm!`/`global_asm!` (LLVM integrated assembler). Only install **NASM** if a standalone stub truly needs it (e.g. SMP AP trampoline), and say exactly why.
- Cross C/C++ toolchain for VICE: **clang/LLVM** targeting `x86_64-unknown-none-elf` (or a `x86_64-elf-gcc` cross compiler, justify the choice), `lld`, `make`, `autoconf/automake/libtool` (VICE's build), `pkg-config`, `xa` (VICE build dependency), `dos2unix`.
- C library: **picolibc** (or newlib), built for our target with our syscall layer.
- Image tools: `xorriso`, `mtools`, `sgdisk`/`parted`, `dosfstools`.
- **QEMU** (`qemu-system-x86_64`) + **OVMF** (UEFI firmware) + SeaBIOS (bundled).
- **VirtualBox** `VBoxManage` CLI (already installed on my machine).
- `gdb` (or `lldb`) for kernel debugging through QEMU's gdbstub.
- Python 3 for test-harness scripts (screenshot comparison etc.) and an image library (Pillow).

**C64 SDK (Step 2)**
- **rust-mos** (Rust fork with the llvm-mos backend; experimental, not an upstream Rust target): https://github.com/mrk-its/rust-mos. Prefer the prebuilt Docker image `mrkits/rust-mos` (pin a specific tag) over compiling LLVM.
- **llvm-mos-sdk** (`mos-c64` target, linker scripts, startup code): https://github.com/llvm-mos/llvm-mos-sdk
- Examples to learn from: https://github.com/kassane/rust-mos-examples
- **VICE on the host** (`x64sc`) for headless CI tests of C64 code.
- **Kick Assembler** (Java) **only** to build and verify the c64lib reference code. Our own C64 code uses the llvm-mos assembler (inline asm / `.s` files). Optionally `64tass`/`ACME` for assembling scene sources you are porting.
- `cc1541` (D64 creation, reference) and/or our own D64 writer: https://bitbucket.org/ptv_claus/cc1541
- Crunchers (see §7): Exomizer, TSCrunch, ZX0/dali.

---

## 4. Test pipeline (build this FIRST, before any OS feature)

A single entry point: `cargo xtask <command>`. Must run from my host (if host is Windows, build in WSL2 and call `VBoxManage.exe` from there; verify this works).

**Commands**
- `xtask build`: build kernel + VICE + userland → `out/viceboot.img` (raw GPT disk image, BIOS+UEFI bootable, one FAT32 partition) and `out/viceboot.iso`.
- `xtask qemu [--bios|--uefi] [--devices <profile>]`: interactive run.
- `xtask test qemu`: **automated, headless, per-commit test suite** (fast loop):
  - Serial console (`-serial stdio` / file) is the kernel log and test channel.
  - `isa-debug-exit` device for pass/fail exit codes.
  - In-kernel test framework (`#![custom_test_frameworks]`), one test binary per subsystem.
  - Device profiles exercise each driver: `qemu-xhci` + `usb-kbd`/`usb-mouse`/`usb-tablet`, `e1000`, `e1000e`, `virtio-net`, `rtl8139`, `intel-hda` + `hda-duplex`, `ahci`, `nvme`, `usb-storage`, PS/2 default.
  - Screenshot tests via QMP `screendump`, compared against golden images with tolerance (e.g. "C64 BASIC READY screen visible within N seconds of power-on").
- `xtask test vbox`: **integration/acceptance suite on VirtualBox** (my real target VM):
  - Convert image with `VBoxManage convertfromraw` → VDI, create/refresh a VM via `VBoxManage` scripts.
  - Run both `--firmware efi` and `--firmware bios`.
  - Serial port to file (`--uart1 0x3F8 4 --uartmode1 file <log>`), `startvm --type headless`, `controlvm screenshotpng`, `controlvm poweroff`.
  - NIC matrix: Intel PRO/1000 (82540EM / 82545EM), virtio-net, PCnet if feasible. Audio: HDA. USB: xHCI (check whether my VirtualBox version needs the Extension Pack for it).
  - Network test: host-only or NAT with port forwarding, so the host can talk to the VM (needed for Step 2 deployment).
- `xtask usb-image /dev/sdX` (Linux) / documented Rufus/balenaEtcher procedure (Windows): write the image to a USB stick for real hardware.
- **Real hardware has no serial port**, so the kernel must also log to the screen (debug mode) and to a log file on the FAT32 partition. A boot option shows the log instead of starting VICE.

Each phase in §5 adds its tests to this pipeline. CI-style: `xtask test all` runs everything that can run without real hardware.

---

## 5. STEP ONE: the OS ("VICEBOOT") and VICE

### Architecture (decide and record in ADRs; these are my defaults)

- **Kernel:** Rust, `no_std`, x86-64, higher-half, 4-level paging, single address space for the kernel.
- **VICE runs as a single ring-3 process** with a small syscall ABI (POSIX-like subset that picolibc needs: `open/read/write/close/lseek/fstat/mmap-lite/brk/clock_gettime/nanosleep/socket/...`). Rationale: a VICE crash must not take down the machine. The kernel shows an error screen and restarts VICE. If you believe a unikernel (VICE in ring 0) is clearly better, argue it in an ADR.
- **Threads:** VICE may use threads (sound, monitor). Support kernel-scheduled threads for that one process; SMP optional (start single-core, ADR if multi-core is needed for timing).
- **Video/Audio/Input integration with VICE:** Default route = **port SDL2 to VICEBOOT** by writing an SDL2 video/audio/events/joystick backend (model it on SDL's `dummy`/`offscreen` drivers), then build VICE's **SDL2 UI** unmodified as far as possible. That keeps VICE patches minimal, and VICE's SDL UI already renders its menus inside the emulator surface, which is the natural base for the C64-style menu. Alternative = a new VICE `src/arch/` port based on the headless arch. Evaluate both in Phase 9 and record the decision.
- **Filesystem:** FAT32 boot partition (`fatfs` crate or equivalent). Layout: `/boot` (Limine, kernel), `/roms`, `/disks` (D64/G64/CRT/PRG), `/config` (VICE `vicerc`, VICEBOOT settings), `/logs`.

### Phases (each ends with tests in the pipeline)

**Phase 0: Repo, toolchain, pipeline skeleton**
Cargo workspace, `xtask`, empty kernel that prints to serial and exits via `isa-debug-exit`. Runs in QEMU (BIOS+UEFI) and VirtualBox (BIOS+EFI). `SETUP.md` complete.

**Phase 1: Boot**
Limine on GPT disk + ISO, both firmware modes. Kernel receives memory map, framebuffer, RSDP, modules. Draws to the framebuffer. Test: screenshot shows a test pattern in all four configurations.

**Phase 2: Kernel core**
GDT/TSS, IDT, exception handlers with readable panic screen (+ serial), physical frame allocator, paging, kernel heap, ACPI table parsing (`acpi` crate), Local APIC + IOAPIC, timers (HPET/APIC timer, TSC calibrated), monotonic clock, PCI/PCIe enumeration (ECAM via MCFG). Test suite per component.

**Phase 3: Input**
- PS/2 keyboard + mouse (VirtualBox default, many real PCs/laptops still route internal keyboards this way).
- **xHCI host controller driver** (mandatory for modern PCs), USB enumeration, hubs.
- USB HID: keyboard (boot protocol, then report protocol), mouse, **gamepads/joysticks** (generic HID report-descriptor parser).
- **Positional C64 keymap** (default) + symbolic keymap, both selectable later in the menu. RESTORE, RUN/STOP, C=, CTRL, £, ↑, ← mapped sensibly on PC keyboards; document the default mapping in `docs/keymap.md`.
- EHCI only if needed for real test machines (ADR).
Tests: QEMU `usb-kbd`/`usb-mouse` + `sendkey` via QMP, verify events arrive.

**Phase 4: Storage**
- 4a: Ramdisk from Limine modules: ROMs, VICE data files, config, disk images. **Enough to boot VICE.**
- 4b: AHCI (SATA), NVMe, USB Mass Storage (bulk-only + SCSI), all exposing a block device → FAT32 read/write. Find "our" partition by GPT GUID/label.
- Settings and disk-image writes persist. Power-loss-safe config writes (write temp file, then rename).

**Phase 5: Graphics**
GOP/VBE framebuffer driver, double buffering in RAM, fast blit, **integer scaling with optional aspect correction**, configurable border cropping (VICE border modes), basic CRT-style filter optional and off by default. Measure and log achieved frame times. Native resolution detection; prefer the highest GOP mode and scale.

**Phase 6: Audio**
Intel HDA controller + codec discovery (widget graph walking), 44.1/48 kHz stereo PCM output, ring buffer with latency target ≤ 40 ms, underrun handling. Later: USB Audio Class 1/2. Test in QEMU `intel-hda` (capture to wav, compare tone) and VirtualBox HDA.

**Phase 7: Network**
Drivers, in this order: `virtio-net`, Intel `e1000`/`e1000e` (VirtualBox, many older PCs), Realtek `RTL8139`/`RTL8169/8111` (very common on real boards), then Intel I210/I219/I225/I226 (modern Intel boards; ADR on scope). Optional: USB CDC-ECM/NCM adapters as a "works everywhere" fallback.
TCP/IP: **smoltcp** (https://github.com/smoltcp-rs/smoltcp), DHCP client, static IP option, socket layer for the syscall ABI.
Test: DHCP lease in QEMU + VirtualBox, TCP echo server reachable from host.

**Phase 8: Userland: libc, syscalls, C/C++ runtime**
Port picolibc (or newlib) with our syscalls; C++ runtime subset for reSID; `errno`, `stdio` on FAT32 files, time, sockets. Test: small C and C++ programs (file I/O, malloc stress, floating point, sockets) run as ring-3 processes.

**Phase 9: VICE port: boot straight into a C64**
- Port SDL2 (backend for VICEBOOT) **or** write a VICE arch layer (decided by ADR).
- Build `x64sc` with: reSID, keyboard/joystick, binary monitor (TCP, port 6502, docs: https://vice-emu.sourceforge.io/vice_13.html), disk image support, cartridge support. Disable what we can't support (GTK, printing to host printers, etc.).
- **Power-on to blinking cursor with nothing else shown:** no bootloader menu (Limine timeout 0, hidden), no kernel text in normal mode, full-screen, no window decorations (there are no windows).
- Accuracy check: run a selected subset of the VICE test programs (`testprogs` in the VICE repository) on VICEBOOT and on host VICE; results must match.
- Boot-time target: report measured time from firmware hand-off to READY prompt; target < 3 s on VirtualBox.
- Crash handling: VICE crash → error screen with log path → automatic restart.

**Phase 10: C64-style settings UI (rewrite of VICE's settings menu)**
Goal: the VICE menu looks and feels as if it's running **on the C64 itself**, in the spirit of modern C64 cartridge menus (1541 Ultimate, Kung Fu Flash, EasyFlash 3 menu). Reference for UI style and for cartridge-bus handling: https://github.com/KimJorgensen/KungFuFlash
Requirements:
- 40×25 character grid (optionally 80-col mode for long file lists), rendered with **the real C64 character set** loaded from the CHARGEN ROM, C64 palette (use VICE's palette files), PETSCII box-drawing frames, reverse-video selection bar.
- Opens with a hotkey (default F12, configurable). Emulation pauses, menu overlays the C64 screen.
- Keyboard (cursor keys, RETURN, RUN/STOP = back, F-keys), joystick and mouse navigation.
- Sections, at minimum: Disk drives (attach/detach D64/G64/D71/D81 per drive 8–11, drive type, true drive emulation on/off, real-device bridge), Cartridges (attach CRT, real-cartridge bridge), User-port devices (incl. the bridge), Joystick mapping, Keyboard mapping, Video (scaling, borders, palette, PAL/NTSC), Audio (SID model 6581/8580, filter, volume, stereo SID), Machine (model, reset soft/hard, warp), Network (DHCP/static, dev-mode on/off for the binary monitor), Snapshots, **File browser** for `/disks` with PETSCII-friendly filenames, System info (detected hardware, driver status, log viewer).
- Every option writes to VICE resources and persists in `/config`.
- Built as an internal UI toolkit in C (or Rust via FFI, ADR) that plugs into VICE's SDL menu system, so VICE's menu definitions stay the data source where possible and future VICE upgrades stay mergeable.
- Screenshot tests for every top-level screen.

**Phase 11: Hardware bridges for real C64 peripherals over USB**
The physical bridge devices don't exist yet. You define the protocol, the host drivers, VICE integration, a **software simulator** of each device, and a **reference firmware design**. Read the schematics and *IEC Disected* first.

*11.0 Common design*
- Transport abstraction with two implementations: **USB** (vendor-specific class, bulk + interrupt endpoints) and **TCP** (same framing over the network). With the TCP transport, every bridge can be tested in VirtualBox/QEMU against a host-side simulator without USB passthrough, so the pipeline covers the drivers and the VICE integration automatically.
- Framing: versioned header, command/response, sequence numbers, CRC, capability descriptor (what the device supports), firmware version query, error codes.
- Reference MCU suggestion to evaluate (ADR): RP2040/RP2350 (PIO state machines are ideal for bus timing) **with proper 5 V ↔ 3.3 V level shifting**, because the C64 is 5 V TTL. Flag all electrical risks (C64 PLA/CIA are irreplaceable-ish, so damage must be designed out).
- Document everything in `docs/protocols/`: `common.md`, `iec-bridge.md`, `expansion-bridge.md`, `userport-bridge.md`: wire format, state machines, timing diagrams, latency measurements, compatibility tables.

*11.1 Real 1541 (and 1571/1581) drives over the original IEC DIN-6 connector*
- **Implement the xum1541 USB protocol** (ZoomFloppy-compatible) as the first target. That way existing ZoomFloppy hardware works for testing immediately, and my own future hardware can be protocol-compatible (and therefore also usable with OpenCBM/nibtools on a PC). References: OpenCBM https://sourceforge.net/p/opencbm/ (mirror https://github.com/zeldin/OpenCBM), Rust implementation for reference: https://docs.rs/crate/xum1541
- Integrate with VICE's existing **real device / OpenCBM** support by providing an OpenCBM-compatible API shim on VICEBOOT (port the opencbm client library + xum1541 plugin onto our USB stack, or reimplement the API in Rust behind a C ABI; ADR).
- **Be explicit about the limit:** this works at KERNAL protocol level (LISTEN/TALK/byte transfers). Fastloaders, custom drive code and copy protections that depend on cycle-exact bus timing between C64 and drive **will not work** this way. Write the compatibility table. Then propose (design document only, no implementation yet) an "advanced IEC bridge" where the MCU executes known fastloader protocols locally, and estimate whether it's worth building.

*11.2 Real cartridges over an original expansion-port connector*
Implement as a new cartridge type in VICE's cartridge system (`vice/src/c64/cart/`), with explicit modes:
- **Mode A: Dump & emulate (default, reliable):** the bridge reads ROML/ROMH contents (all banks, by driving the cartridge's bank-switch registers through IO1/IO2 per known cartridge types), identifies the type, and VICE runs it as an emulated `.crt`. Optional: save the dump as `.crt` to `/disks`. Covers the vast majority of game/utility cartridges.
- **Mode B: Live bus access (experimental):** for cartridges with logic that can't be dumped: forward ROML/ROMH/IO1/IO2 reads and writes over USB, with MCU-side caching of ROM banks and register-write forwarding. Measure the real latency, document which cartridge classes work (simple bank-switchers: likely, freezers with NMI/DMA/bus-snooping like Action Replay/Retro Replay: almost certainly not, explain why), and never present it as cycle-exact.
- Handle GAME/EXROM line states, and NMI/IRQ from the cartridge where possible.
- Simulator: host-side fake cartridge serving a known `.crt` over the TCP transport. Tests: boot-to-cartridge screenshot for a set of test CRTs.

*11.3 Real user-port hardware over an original user-port connector*
- VICE already has a userport device framework (`vice/src/userport/`). Add a **"USB user-port bridge" device** there. If the framework lacks hooks we need (e.g. FLAG2 edge interrupt, CNT/SP serial shift register, PA2, PC2 handshake, reset, ATN, 9 V AC / 5 V presence), **extend VICE** cleanly, in a way that could be upstreamed.
- Map CIA2 port B (PB0–PB7) + PA2 + PC2/FLAG2 + SP/CNT. Define update semantics: write-through on port writes, input sampling via interrupt endpoint with a configurable polling rate, edge events for FLAG2.
- Compatibility table by device class: parallel printer interfaces/Centronics, RS-232 adapters/modems (at which baud rates does it still work?), joystick adapters (4-player), RTC modules, parallel cables (e.g. for SpeedDOS/Dolphin DOS, likely too timing-critical, explain), Ethernet/WiFi user-port modems.
- Simulator: fake user-port devices (loopback plug, simple RTC, RS-232 echo) over TCP. Tests in the pipeline.

**Phase 12: Polish and hardening**
Boot-time optimization, fail-safe mode (hold a key at boot → log screen + default config), config reset, watchdog, firmware-update path for my bridge devices (DFU), `docs/user-manual.md` (end-user facing, assume a C64 fan, not a developer), `docs/hardware-compat.md` (tested PCs/NICs/audio/USB controllers).

**STOP after Step 1. Give me:** a summary, the test report, the compatibility matrices, open questions, and what you recommend before Step 2.

---

## 6. STEP TWO: Rust SDK for the C64 ("c64-rs")

### Goals
Write C64 programs in Rust (via rust-mos/llvm-mos), with zero-cost abstractions over the hardware, the KERNAL, the 1541, and a library ecosystem good enough for **demos, games and business applications**. One command builds, packages and runs the code on the VICEBOOT machine over the network.

### Ground rules for Step 2
- **VERY IMPORTANT (owner, 2026-12-12): the API must be very, very easy to use, also for beginners, and documented in detail with concrete examples.** This applies to every crate. In practice:
  - The common case takes a few lines, with safe functions, clear names and sensible defaults. Expert control (exact cycles, registers, `unsafe`) is there, but nobody needs it to get started.
  - The documentation assumes no C64 hardware knowledge: it explains each C64 term where it first appears, and says what a function does, when to use it and what can go wrong.
  - Examples are concrete and complete: programs that build and run as they are, not fragments. Every crate has at least one beginner example, and the tests build and run the examples.
  - **Every entry of the API has a sample in its documentation** (owner, 2026-12-13): each function, macro, type, constant and register its own; variants, flags and fields appear in the sample of their type. A test checks it.
  - Error messages say what is wrong and how to fix it.
- `no_std`, no heap by default. A heap only via the opt-in memory library.
- **Timing-critical code (stable raster, sideborder, FLI, multiplexer IRQ cores, loaders, decrunchers) is hand-written 6502 assembly** with cycle counts in comments, exposed through safe-as-possible Rust APIs. Rust handles setup, logic and data. Don't pretend LLVM output is cycle-exact.
- Every public function: doc comment, usage example, and an **automated test running in headless VICE** (host `x64sc` with `-debugcart` for exit codes and `-limitcycles` as timeout). Effects get screenshot tests.
- Size and speed matter: report code size per crate and cycles for hot routines. Compare against the reference assembly implementations where they exist.
- Research before writing: build on https://github.com/mlund/mos-hardware (C64 register definitions for rust-mos; check its license and either depend on it, contribute to it, or explain why you diverge) and the *Ultimate Commodore 64 Reference* https://github.com/mist64/c64ref (KERNAL/BASIC/memory map/I/O data in machine-readable form, a good source for generating bindings).

### Crates (workspace `c64-rs/`)

| Crate | Content |
|---|---|
| `c64-sys` | All VIC-II, SID, CIA1/2, CPU port ($00/$01), colour RAM, memory-map constants; typed volatile registers, bitflags. |
| `c64-kernal` | **Every KERNAL jump-table routine** ($FF81–$FFF3: CINT, IOINIT, RAMTAS, RESTOR, VECTOR, SETMSG, SECOND, TKSA, MEMTOP, MEMBOT, SCNKEY, SETTMO, ACPTR, CIOUT, UNTLK, UNLSN, LISTEN, TALK, READST, SETLFS, SETNAM, OPEN, CLOSE, CHKIN, CHKOUT, CLRCHN, CHRIN, CHROUT, LOAD, SAVE, SETTIM, RDTIM, STOP, GETIN, CLALL, UDTIM, SCREEN, PLOT, IOBASE) with correct register/flag conventions, plus vectors ($0314–$0333) and the useful documented BASIC ROM entry points (float math, number printing). Generated from c64ref data + verified against the ROM sources in the project folder. |
| `c64-mem` | **Memory management:** typed `$01` configurations (e.g. BASIC off → +8 KB at $A000–$BFFF; KERNAL off; I/O off for RAM under $D000), safe banking wrappers that handle IRQ/NMI correctly while ROM/I/O is banked out, VIC bank selection helpers, compile-time zero-page allocator, arena/bump allocators, optional small heap, "RAM under ROM" access helpers, linker-script fragments for llvm-mos, and a build-time **memory map report** (what lives where, what's free). |
| `c64-irq` | Raster IRQ setup, IRQ chaining, NMI handling, stable raster (double-IRQ and timer-based methods), CIA timers. |
| `c64lib-*` | **Complete Rust port of c64lib** (https://c64lib.github.io/), all four libraries: `common` (https://github.com/c64lib/common), `chipset` (https://github.com/c64lib/chipset), `text` (https://github.com/c64lib/text), `copper64` (https://github.com/c64lib/copper64; table-driven raster "copper list"). Enumerate **every** macro/subroutine in those repositories, produce `docs/c64lib-coverage.md` (KickAss name → Rust API → test → status), and reach 100 %. KickAss macros become Rust `const fn`/macros/inline functions as appropriate. Look at their test suites (they use 64spec) and port the tests. |
| `c64-iec` | Floppy access: DOS commands and error channel, directory reading, SEQ/PRG/USR/**REL** files, block-level access (U1/U2, B-P, B-A/B-F), M-R/M-W/M-E (drive memory and code upload), multi-drive support (8–11), drive detection (1541/1571/1581/SD2IEC/Ultimate, via M-R signatures/UI command). Verified against the 1541 DOS sources and *IEC Disected*. |
| `c64-data` | **Data-driven applications across multiple 1541 drives:** record-oriented storage on REL files, simple indexed tables (B-tree or hash index on disk), multi-drive volume spanning (e.g. data on 8+9, index on 10), record caching in RAM, journaling for crash safety, import/export (SEQ/CSV-like). Document honestly: the IEC bus is serial, so drives are accessed sequentially, not truly in parallel. Design around that (caching, batching, per-drive buffers). |
| `c64-ui` | **UI framework for business applications:** screen/form manager, widgets: label, text field (with max length, PETSCII filtering), number field (int, fixed-point, currency, with range validation), date field, checkbox, radio group, list box, drop-down, button, menu bar, dialog/message box, scrollable table/grid, status line, help line. Focus/tab order, keyboard navigation (CRSR, RETURN, RUN/STOP, F-keys, hotkeys), optional joystick and 1351 mouse support, validation and error display, colour themes, declarative form definition (Rust macro), data binding to `c64-data` records. Memory budget per widget documented. Demo app: a small inventory/customer database using 2 drives. |
| `c64-gfx` | Text/bitmap/multicolour modes, charset and sprite helpers, Koala/Art Studio/Hires image loading and display, fast screen clear/copy, double buffering. |
| `c64-fx` | Demo effects (list below). |
| `c64-sound` | SID helpers, sound effects, music-player integration (init/play of standard SID tunes at their load address; GoatTracker / SID-Wizard exports), PSID header parsing. |
| `c64-loader` | Integration of IRQ loaders (see resources) for loading while effects run, with a Rust API. |
| `c64-crunch` | Decrunchers (6502 side) + host-side packing in the build tool. |
| `cargo-c64` | The build/deploy tool (below). |

### Demo effects to research and implement in `c64-fx`
For each: read the reference material/source, write an explanation in `docs/effects/<name>.md` (how it works, cycle budget, VIC-II quirks involved, PAL vs NTSC), implement, test with screenshots, add an example program.

- Stable raster (double IRQ, timer jitter correction), raster bars, colour splits
- **Sprite multiplexing** (sorting multiplexer, IRQ-based; study Cadaver's article and code: https://cadaver.github.io/rants/)
- Open top/bottom border, **open side borders** (incl. sprites in the side border)
- FLD, line crunch, VSP/DMA delay (document the VSP crash risk on some machines), AGSP, hardware scrolling with colour RAM copy
- **FLI, AFLI**, (NUFLI/IFLI as stretch goals), image display + preloading of images while another effect runs (with the IRQ loader)
- DYCP, DYSP, sine scrollers, tech-tech, plasma, rotozoomer/charset-based effects, vector/line routines (fast line drawing in charset/bitmap)
- Fullscreen effects (sprites over open borders, "no borders" screens)
- Music + effect timing integration, part sequencing (a "demo framework": parts, transitions, loader calls)

**Resources to download/study** (verify links, record licenses, don't copy code with unclear license; reimplement from understanding instead):
- Codebase64 wiki: https://codebase64.org (huge archive of routines and articles on all of the above; check if it moved)
- Cadaver / Covert Bitops: https://cadaver.github.io/rants/ (sprite multiplexing, game engine techniques)
- VIC-II reference: Christian Bauer's "The MOS 6567/6569 video controller (VIC-II) and its application in the Commodore 64" (search for the current location)
- Exomizer (cruncher + 6502 decruncher): https://bitbucket.org/magli143/exomizer
- TSCrunch (fast decrunch): https://github.com/tonysavon/TSCrunch
- ZX0 (and the dali packer for C64 that's included in Bitfire): https://github.com/einar-saukas/ZX0
- Bitfire (IRQ loader + packer framework): https://github.com/bboxy/bitfire
- Spindle (loader/demo-linking system by lft): https://linusakesson.net/software/spindle/
- Sparkle (loader): search for the current repository (spartaomg)
- Krill's loader: on CSDb (https://csdb.dk), check license terms
- CSDb itself for effect source releases and documentation

### Build system: `cargo c64`
- `cargo c64 new <name> [--template demo|game|app]`: project templates with sensible `$01` config, linker script, IRQ skeleton.
- `cargo c64 build [--release]`: builds via rust-mos, links with our asm objects, output **`.prg`** and/or **`.d64`** (own D64 writer: BAM, directory, interleave, multiple files, custom disk name/ID; optional cc1541-compatible features), optional crunching (Exomizer/TSCrunch/ZX0 selectable), memory map report, size report.
- `cargo c64 run --target <ip|hostname>`: deploys to the **VICEBOOT machine over the network** using the **VICE binary monitor protocol** (TCP port 6502): reset, load PRG into memory or autostart PRG/D64, run. Also `--local` to run in host VICE.
- `cargo c64 debug`: breakpoints/memory view via the binary monitor; optionally emit VICE monitor label files from the linker map.
- `cargo c64 test`: runs the crate's tests headless in host VICE (debugcart exit codes), optionally on the VICEBOOT machine.
- On VICEBOOT: a "Developer mode" toggle in the C64-style menu enables the binary monitor on the network (off by default; it has **no authentication**, so restrict it to the local subnet and document the risk).

**Acceptance for Step 2:** a demo (stable raster + multiplexer + open borders + FLI picture loaded with an IRQ loader + music), a game skeleton, and the 2-drive business demo app all build with one command each, deploy over the network to VICEBOOT in VirtualBox, and run. c64lib coverage = 100 %. All tests green.

**STOP after Step 2** with the same report format as Step 1.

---

## 7. Deliverables checklist (final)

- [ ] Bootable `viceboot.img` / `.iso`: BIOS + UEFI, HDD + USB stick, VirtualBox + real PCs
- [ ] Drivers: PS/2, xHCI, USB HID (kbd/mouse/gamepad), USB MSC, AHCI, NVMe, GOP framebuffer, Intel HDA, virtio-net, e1000/e1000e, RTL8139/8169, smoltcp TCP/IP
- [ ] VICE `x64sc` booting full-screen to READY, sound, joysticks, persistent config, binary monitor
- [ ] C64-style settings UI replacing VICE's menu look
- [ ] USB bridge protocols + host drivers + VICE integration + simulators for IEC (xum1541-compatible), expansion port (dump & live modes), user port
- [ ] `docs/protocols/*`, `docs/hardware-compat.md`, `docs/user-manual.md`, `docs/keymap.md`, ADRs, `SETUP.md`, `PROGRESS.md`, `docs/resources.md`
- [ ] `c64-rs` workspace with all crates above, c64lib at 100 % coverage, effect library with docs and examples
- [ ] `cargo c64` build/deploy/test tool with network deployment to VICEBOOT
- [ ] Full automated test pipeline (`cargo xtask test all`, `cargo c64 test`) green

