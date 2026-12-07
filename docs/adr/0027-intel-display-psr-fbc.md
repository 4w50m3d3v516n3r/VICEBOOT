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

## Addendum 1 (2026-12-05): owner test with this build. The PSR/FBC hypothesis is wrong

LAPTOP-VEGA with the `68379d1` build: the owner reports that it booted to the C64, both normally and
with `cmdline: igpu.keep`. The saved log is from the `igpu.keep` boot. Its display state at boot
is normal:
- pipe A running (frame counter moving), plane 1 on;
- surface 0 = the GOP framebuffer at aperture + 0;
- **PSR off on all transcoders, FBC off**, no DC states allowed;
- panel power on, backlight enabled, PWM duty 100%;
- one DDI buffer on.

So PSR and FBC were not what blanked the screen in that boot, and switching them off fixed
nothing: there was nothing to switch off. The log of the boot without `igpu.keep` was
overwritten, so whether PSR was on there is unknown. The log ends at 2.8 s, before the first
timed dump, so there is no display state from later in the run.

What the black boots had and these do not is still unknown. Two good boots after a run of black
ones prove nothing for an intermittent fault. Changes from the round 10 build:
- network bus mastering off before the IOMMU change, r8169 DMA only after its rings are set;
- the watchdog;
- the `igpu` step itself (reads only, with `igpu.keep`).

The state dumps stay: on the next black boot they show whether the display engine still scans out
the framebuffer (frame counter, plane, panel, backlight). PSR/FBC off stays as a harmless guard.

## Addendum 2 (2026-12-05): 20 good boots; VT-d on the iGPU's unit left alone

Owner test 3 (`68379d1`): 20 of 20 boots reached the C64 (10 with, 10 without the cable). The
issue is closed as "not reproduced since `68379d1`, cause unknown".

The owner's remaining candidate was `iommu::init` (since `a1870b0`, 2026-12-04, after the last
good boots). It switches translation off on every VT-d unit, including the one whose only device
is the iGPU. If the firmware sometimes leaves translation on there, switching it off under a
running GOP display could blank the panel while VICE keeps running.

Evidence: in the newest log and in the log of a **confirmed black boot** (owner test 1), the
iGPU's unit `0xfed90000` reported translation **off** at hand-over, and nothing was written to
it. So that black boot was not caused this way. The candidate stays only because other black
boots left no log. Changes:
- `iommu.rs` reads the DRHD device scopes. On a unit whose only scope is PCI endpoint 00:02.0
  (`(iGPU 00:02.0 only)` in the log), translation found on is **left on** and logged. Protected
  memory regions are still switched off as before. The cost is that the firmware's translation
  tables for the iGPU must stay intact: if they lie in memory the kernel reclaims, the display
  would break. The log line shows whether this case ever happens.
- `igpu::dump_now("after-iommu")` logs the display state right after `iommu::init`, so a change
  there shows up next to the boot dump.
