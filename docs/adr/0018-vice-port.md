# ADR 0018: The VICE port: pristine source + overlay, Linux binary, kernel device files

Status: accepted, 2026-12-01 (Phase 9).

## Context

SPEC §5 asks for VICE x64sc in one ring-3 process with reSID, keyboard, joysticks, sound, the
binary monitor on TCP 6502, disk images and cartridges, and patches that stay "minimal and
upstreamable". ADR 0017 made the userland a Linux x86-64 subset with musl, so VICE can be built as
an ordinary Linux program.

VICE 3.10 has four UIs (GTK3, SDL1/2, headless). GTK and SDL need libraries that need a display
server or their own driver stack; the headless UI needs nothing but libc and does no drawing.

## Decision

1. **Build**: `xtask/src/vice.rs` mirrors the untouched `vice/` tree into the cache, puts the
   overlay (`vice-port/`) over it, and runs VICE's own `configure --host=x86_64-linux-musl
   --enable-headlessui` with two generated compiler wrappers (`vb-cc`, `vb-c++`: clang, musl,
   libc++, zlib from the cache, static, non-PIE). zlib 1.3.1 is built from the pinned release
   tarball. **`vice/` itself carries no patch.** The binary is stripped and goes into the ramdisk
   as `/bin/x64sc`; VICE's palettes and symbol files go to `/vice/C64`, the ROMs stay in `/roms`
   (passed with `-kernal`/`-basic`/`-chargen`/`-dos1541II`).
2. **Overlay = three files of the headless UI**, each a copy of VICE's file with additions:
   - `video.c`: renders the draw buffer with VICE's renderer into a 0x00RRGGBB frame and hands
     it to the kernel (`ioctl(/dev/vbvideo, VB_IOC_PRESENT)`), which scales it with the Phase 5
     pipeline (ADR 0014). Options `-vbaspect`, `-vbscanlines`.
   - `vsyncarch.c`: once per frame reads `/dev/vbinput` and applies C64 matrix keys, RESTORE and
     joystick bits (`keyboard_set_keyarr_any`, `machine_set_restore_key`,
     `joystick_set_value_absolute`). SHIFT is combined there from the user's SHIFT keys and the
     keymap's "shift on/off" requests.
   - `ui.c`: registers a sound device `viceboot` through VICE's public
     `sound_register_device()`: 16-bit PCM to `/dev/vbaudio`, free space reported, so VICE can
     use the audio queue as its timing source.
   VICE's OSS driver was the SPEC's idea for sound; VICE 3.10 has no OSS driver anymore.
3. **Kernel side** (`kernel/src/user/dev.rs`, C header `vice-port/include/viceboot.h`): device
   files `/dev/vbvideo`, `/dev/vbaudio`, `/dev/vbinput` (plus `/dev/null`, `/dev/zero`).
   Keyboard translation stays in Rust with the tested `c64keymap` (positional, ADR 0011):
   VICE never sees PC key codes, so VICE's `.vkm` keymaps aren't used. The first gamepad is
   control port 2, the second port 1.

4. **Real time** comes from VICE's own pacing against our clock and our audio queue. Without
   audio hardware `/dev/vbaudio` is a null sink that drains at 48 kHz with the same queue limit,
   so VICE paces identically with and without a sound card.
5. **The VIC-II renders 1:1** (384×272 with VICE's normal borders): the overlay's `archdep.h`
   turns VICE's double size/double scan off, the kernel scales (ADR 0014).

6. **Boot**: the normal kernel starts VICE under a supervisor (`kernel/src/vicerun.rs`): restart
   when it ends, an error screen with the log paths plus `/logs/crash.txt` and a restart after a
   crash. Without ROMs a screen says which ROM is missing and where to put it.
7. **Fast cold start**: the C64 needs 2.3 s of its own time from power-on to READY (RAM test,
   BASIC init) with nothing to see. The overlay runs that in warp mode and switches warp off as
   soon as READY is in screen memory (at the latest after 3 C64 seconds, e.g. with a cartridge
   that never prints READY; never if warp was already on). The screen afterwards is the same;
   only host time is saved. `+vbfastboot` turns it off. Alternative considered: VICE snapshots
   of the booted machine; rejected for now (a stale snapshot after a ROM or setting change would
   show a machine that doesn't match the configuration).
8. **READY detection** (boot time, tests): the overlay looks for `READY.` (screen codes) at the
   start of a row in $0400–$07E7 and tells the kernel (`VB_IOC_READY`), which logs
   `vice.ready:` with the time since the kernel started, when VICE started and its first frame.

## Findings while porting (all fixed, all covered by `ktest-vice`)

- VICE's `-default` resets `-directory` given before it: `-directory` goes last.
- In warp mode VICE skips rendering by wall-clock time, so a frame comparison must not use
  `-warp`.
- `src/Makefile` builds a library only when it is missing: after a header change (the overlay's
  `archdep.h`) the old objects stayed. xtask runs each library's own Makefile.
- User stdout was mirrored to the serial port synchronously: VICE's log cost it about a second
  of emulation (QEMU in WSL2 is nested virtualisation, every UART byte is a VM exit). Serial
  output now goes through a ring drained by the timer tick, and user stdout/stderr is kept per
  process (tests, crash screen) and shown on screen only in debug mode; VICE writes its own log.
- A stub `readlink` returned EINVAL; `/proc/self/exe` now answers with the program path.
- The test harness had QEMU write the serial log onto /mnt/f (9P to Windows): ~230 µs per byte,
  felt by the guest (the 6 KB boot report took 1.1 s, VICE started 1.4 s after the kernel). The
  log now lives on the Linux filesystem until the run ends: 7 µs per byte, VICE starts after
  120–250 ms. Not a product problem: real PCs have no UART or a fast one.
- VICE 3.10 has no `WarpMode` resource (`vsync_set_warp_mode()`), and `vsync_init()` applies the
  start-up warp setting after the first frame has been drawn: the fast cold start begins in
  `vsyncarch_presync()`, which only the running frame loop calls.
- What looked like 6 % slow emulation was VICE's one-off start-up work (≈370 ms before the third
  frame, the same on Linux). From frame 50 on, the rate is 50.11–50.14 frames/s (PAL: 50.125),
  with the HPET clock, with the invariant TSC, with and without the sound device.

## Testing

`ktest-vice` (QEMU BIOS + UEFI, plus `ktest-vice-invtsc-uefi` with the invariant TSC real PCs
have):
- the frame VICE renders after 3 C64 seconds is byte-identical to the same binary's frame on
  Linux (xtask records the Linux run; `VICEBOOT_LASTFRAME` dumps the frame on both);
- 5 C64 seconds with `-sounddev viceboot` and with `-sounddev dummy`: 250–255 frames,
  50.125 ± 0.25 frames/s from frame 50 on; no VICE errors except the drive ROMs we don't ship;
- the clock is monotonic without stalls ≥ 50 ms; appending log lines to FAT32 costs < 2 ms.

`ktest-testprogs-invtsc-uefi`: 66 of VICE's own test programs (see docs/resources.md) give exit
0 on Linux and the same on VICEBOOT. xtask refuses a Linux reference that isn't all 0: the first
version of this test "passed" while VICE failed to start on both sides (the program path must be
VICE's last argument).

`ktest-vicerun` (BIOS + UEFI): a crashing program gets the error screen, `/logs/crash.txt` and a
restart; a normal end restarts without the error screen.

## Limitation: clock reads without a usable TSC

VICE reads `CLOCK_MONOTONIC_RAW` once per raster line. Without an invariant TSC (QEMU's default
CPU; VirtualBox on Hyper-V, whose TSC the kernel rejects as unstable) each read is an HPET or PM
timer access, a VM exit costing 5–16 µs in nested virtualisation. Real time is unaffected
(measured), but warp mode tops out at about 4× real time instead of about 7×, and the testprogs
run takes 9 minutes instead of 2. Real PCs from the last 15 years have an invariant TSC. A
vDSO with a coarse clock would remove the cost; not worth it now.

## Why

- A pristine `vice/` with a small overlay is easy to update to a new VICE release: re-diff three
  files. The overlay touches no emulation code.
- The same `x64sc` binary runs on Linux (WSL) and on VICEBOOT. Emulation results (cycle-limit
  runs, testprogs, screenshots) can be compared with the reference build directly.
- Device files + ioctl keep the syscall ABI Linux-shaped (ADR 0017): no new syscall numbers.

## Alternatives

- SDL2 UI on our own SDL backend: much larger port (SDL video/audio/input drivers), for features
  (menus, virtual keyboard) the settings UI of Phase 10 will provide differently. Rejected.
- Patching VICE's headless UI in `vice/` directly: harder to update, and the SPEC wants upstream
  VICE kept recognisable. Rejected in favour of the overlay.
- `/dev/fb0`-style framebuffer mapping: VICE would have to scale itself; the kernel's scaler is
  already tested. Rejected.
