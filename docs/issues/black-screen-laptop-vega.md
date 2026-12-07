# Issue: black screen on LAPTOP-VEGA after picking the stick (owner report, 2026-12-05)

Status: **closed 2026-12-05: not reproduced since `68379d1`, cause unknown** (owner test 3: 20 of 20 boots reached the C64, 10 with and 10 without the cable). See "Resolution" at the end, ADR 0026, ADR 0027 addenda 1-2, `PROGRESS.md`.
Follow CLAUDE.md as always: no fake progress, ADR (or addendum) for the decisions below, failures
stay visible in `PROGRESS.md`.

## Owner report

- Machine: LAPTOP-VEGA (Lenovo LOQ 17IRX10, BIOS R3CN37WW, `docs/hardware/laptop-vega.md`).
- Stick: MBR (`viceboot-mbr.img`). It is listed in the F12 boot menu. Secure Boot is off.
- After picking the stick the screen goes black right away and **most of the time stays black**:
  no C64, no blue panic screen. Sometimes it boots.
- Not stated yet: which build is on the stick (the `out/` images are from 2026-12-05 00:50; the
  ASPM-before-start change from addendum 9 may not be in it).
- Not tried yet: booting with the Ethernet cable unplugged, or the debug image.

## What we know

- The black screen right after F12 is expected: `limine.conf` has `timeout: 0` + `quiet: yes`, and
  nothing is drawn until VICE shows its first frame (~2 s). If it **stays** black, the kernel stops
  somewhere between Limine's handover and VICE's first frame without panicking, or the first frame
  never comes. A non-debug boot gives no clue where, and `/logs/kernel.log` isn't written before
  VICE starts (`logsave::enable` is on the VICE path, the first save is at 15 s).
- Not the firmware: the same machine and BIOS booted every build from 2026-11-30 to 2026-12-02
  (`docs/hardware-compat.md`). Don't chase BIOS settings or updates.
- **Prime suspect: the r8169 driver (rounds 2-9, 2026-12-03 to 12-05).** The RTL8168H has written
  outside its ring and buffers: past the end-of-ring bit, with DMA to address 0 (addendum 6), a
  dirty guard page after the ring wrapped (round 8), data in other buffers when started with
  ASPM/L1SS on (addendum 9). `iommu::init` switches firmware DMA protection off before any driver
  starts, so nothing stops a stray write. `net::init` is the last step of `kernel::init`. With the
  cable in, DHCP and broadcast frames arrive within milliseconds. A stray write into kernel memory
  then gives a hang that depends on timing and memory layout, which is a good fit for "most of the time".
- Other candidates the tests below must rule in or out: `iommu::init` itself (DMA protection
  off while firmware-owned DMA is still running), USB init, and audio (DSP driven as HDA, ADR 0024).

## Tasks

### 1. Find out where it stops (first; owner tests, results in PROGRESS.md and hardware-compat.md)

Build from HEAD so the results match the code, and tell the owner which images to write:

1. `viceboot-mbr.img`, **cable unplugged**: 5 boots, count how many reach `READY.`.
2. Same image, cable plugged in: 5 boots.
3. `viceboot-debug.img`, cable plugged in: on a hang, a phone photo of the screen. The last
   `step` / driver line shows where it stops.

If 1 boots every time and 2 doesn't, it's the NIC. If 1 also fails, the NIC is **not** the
(only) cause: follow the debug image's last line and don't present the r8169 changes as the fix.

### 2. No more silent black screens: boot watchdog

If VICE hasn't shown its first frame within ~8 s of the handover, switch the on-screen console on,
draw the kernel log (the console's shadow buffer already exists) and a clear line
`VICEBOOT: boot stalled after step <last step>`. It must also work when the boot CPU hangs with
interrupts off, so run the check on an AP. Optional: then try a `/logs/kernel.log` save if storage
is up, and make sure a failed save can't hang the watchdog.

Test (QEMU, screenshot test as in ADR 0006): a test-only command-line word that stalls a chosen
step (e.g. `test.stall=net`) gives the stall line and the log on screen. Negative control: a normal
boot never shows the watchdog.

### 3. `nonet` command-line word

`nonet` skips `net::init` entirely: no network chip is touched, no DMA. VICE starts as usual, and
the network menus/WiC64 say the network is off. Document it in `docs/usb-stick.md` (how to add it to
`limine.conf` on the stick) and add it to System info. Test: QEMU boot with `nonet` + virtio-net
attached: no net device registered, VICE reaches READY.

### 4. The r8169 must not be able to corrupt the kernel

- Check that the build has receive (and bus mastering) off until ASPM/L1SS are off and the
  ring is set up (addendum 9 order). Log the order in the boot report so a photo proves it.
- Any sign of DMA outside the ring at any time (landing-zone hit, dirty guard page, completion
  past end-of-ring): stop the chip (ChipCmd 0, receive and transmit off), **clear Bus Master in the
  PCI command register**, log the reason, mark the network as off, and carry on to VICE. Today a
  landing-zone hit only switches receive off. Extend it to the guard page and to bus mastering.
- ADR candidate, not for now: instead of switching firmware DMA protection off, keep VT-d on and
  map only the NIC's rings and buffers. Write down the trade-off; don't build it in this task.

## Done when

- `cargo xtask test qemu` passes, including the new watchdog and `nonet` cases.
- Owner on LAPTOP-VEGA: 10 boots with the cable, 10 without, all reach `READY.` (or, with a remaining
  fault, the watchdog screen names the step). Recorded in `docs/hardware-compat.md`.
- `PROGRESS.md` says what was fixed, what was only made visible, and what is still open.

## Resolution (2026-12-05)

- Owner test 1, round 10 build `5b2acf3`: black with and without the cable. The log of a black boot
  shows VICE running for 3 minutes, so it was a display problem, not a stall and not the NIC.
- Owner tests 2 and 3, build `68379d1`: 2 boots, then 20 of 20 (10 with, 10 without the cable),
  all reached the C64.
- Ruled out by register state: PSR and FBC (off at boot), panel power and backlight (on, 100%).
- VT-d hypothesis: switching translation off on the iGPU's unit (code since `a1870b0`, after the
  last good boots on 11-30 to 12-02). In every log we have, translation on that unit was already
  off, and `iommu::init` did nothing to it. That includes a confirmed black boot (the 14:57 log
  of owner test 1). That boot argues against the hypothesis, but logs from other black boots do
  not exist. Kept as a precaution: translation on an iGPU-only unit is no longer switched off,
  and the display state is logged right after `iommu::init` (ADR 0027 addendum 2).
- Cause: unknown. If it comes back, the `igpu` lines in `/logs/kernel.log` (boot, after-iommu,
  2/10/60 s after VICE's first frame; let the machine run 70 s) show the display engine's state.
