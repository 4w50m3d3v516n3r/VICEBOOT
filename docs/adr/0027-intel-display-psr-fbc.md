# ADR 0027: Intel display engine: state in the log, PSR and FBC off

Status: accepted, 2026-12-05 (issue `docs/issues/black-screen-laptop-vega.md`); **not yet verified on LAPTOP-VEGA**

## Context

The owner's first test for the issue (2026-12-05): LAPTOP-VEGA shows a black screen with and without
the network cable. The `/logs/kernel.log` of such a boot (cable in) shows a healthy kernel:
- init done at 767 ms;
- VICE's first frame at 822 ms;
- `vice.ready: READY on screen` at 1347 ms;
- VICE then ran for 3 minutes (a disk was autostarted, settings saved, 182 s of network log).

So the kernel was writing VICE frames into the framebuffer, and the panel did not show them. This
is not a boot stall (the boot watchdog, ADR 0026, does not fire: VICE frames exist), and the
network is not the cause.

The NVIDIA GPU is not on the bus (hybrid mode), and the panel is driven by the Intel iGPU
`8086:a788` (Raptor Lake-S, display version 12) through the framebuffer that the GOP set up.
VICEBOOT never programs the display engine. Two GOP features make a CPU-written framebuffer
invisible on eDP laptops:
- **Panel Self Refresh (PSR1/PSR2):** after a few unchanged frames, the panel shows its own stored
  copy and the engine stops fetching. Linux's i915 ends PSR on every frontbuffer update; plain CPU
  writes do not.
- **Framebuffer compression (FBC):** the engine shows a compressed copy that CPU writes do not
  invalidate.

Either way the screen keeps the last image the firmware showed (black, with `quiet: yes`). That
"sometimes it boots" fits a timing-dependent PSR entry, but this is a hypothesis: no register
state from LAPTOP-VEGA exists yet. Backlight or panel power off are the other candidates.

## Decision

`kernel/src/igpu.rs`, for Intel display version 12+ only (Tiger Lake, Rocket Lake, Alder Lake,
Raptor Lake, Meteor Lake, by device ID); older generations are only named in the log.
- **Read-only state in the log** (`igpu*` lines):
  - per active pipe: transcoder on/running, frame counter over 20 ms, plane 1 enable, surface and
    live surface, stride and size;
  - PSR1/PSR2 control and state per transcoder;
  - FBC control and status;
  - allowed DC states and power wells;
  - panel power status and control, backlight PWM controllers (enable, duty in %);
  - enabled DDI buffers;
  - where the GOP framebuffer lies (aperture offset, which should equal the plane surface).

  Logged at boot (step `igpu`, after PCI enumeration), after the change below, and 2 s, 10 s and
  60 s after VICE's first frame. Each of those three dumps triggers a save of `/logs/kernel.log`,
  so a black-screen boot leaves the evidence on the stick.
- **PSR1, PSR2 and FBC switched off** if the GOP left them on, the way i915 does: clear the
  enable bit, then wait for the PSR state to go idle (up to 100 ms). Nothing else is written.
  `igpu.keep` on the command line skips the change (log only), so a boot with and one without it
  can be compared.

Register offsets from Linux (`i915_reg.h`, `intel_psr_regs.h`, `intel_fbc_regs.h`,
`intel_pps_regs.h`, `intel_backlight_regs.h`).

## Alternatives

- Keep PSR and touch the plane's surface register after every frame (i915's flush on frontbuffer
  writes). That keeps the power saving, but costs a register write per frame and has more ways
  to go wrong. Switching off is simpler, and VICE redraws at 50 Hz anyway.
- A native display driver (mode setting): out of scope (SPEC §2: GOP/VBE only).
- Turn the backlight on if it is found off: not done before the log shows that it is off. eDP
  panels may instead use DPCD (AUX) backlight control, which this does not touch.

## Test

QEMU has no Intel display engine: only the "no Intel graphics" path runs there (`igpu: none` in
every QEMU boot log). The real test is LAPTOP-VEGA, `igpu` lines in `/logs/kernel.log`.
