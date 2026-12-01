# Booting VICEBOOT on a real PC from a USB stick

**Status:** booted on LAPTOP-VEGA (UEFI) since Phase 1; results in `docs/hardware-compat.md` and
`docs/hardware/laptop-vega.md`.

## What to write

Use `out/viceboot.img` (raw GPT disk image, boots BIOS and UEFI). `out/viceboot.iso` also works
when written raw (it's a hybrid ISO), but the `.img` is the one we test as a disk.

Writing the image **erases the whole stick**.

## Windows: Rufus

1. Download Rufus from https://rufus.ie (portable version is fine).
2. Device: select the USB stick. Double-check the drive letter and size.
3. Boot selection: **SELECT** → `F:\src\c64power\out\viceboot.img`.
   Rufus recognises a raw disk image and greys out the partition/file system options.
   If it asks, choose **"Write in DD Image mode"**.
4. START, and confirm the warning.

## Windows: balenaEtcher

1. Download from https://etcher.balena.io.
2. "Flash from file" → `viceboot.img`, "Select target" → the stick, "Flash!".

## Linux

```bash
lsblk                       # find the stick, e.g. /dev/sdX. NOT a partition (/dev/sdX1)
sudo dd if=out/viceboot.img of=/dev/sdX bs=4M conv=fsync status=progress
```

(`cargo xtask usb-image /dev/sdX` from SPEC §4 is not implemented yet. It can't be tested from
WSL2, which has no direct access to USB drives.)

## Which image shows what

| Image | On screen |
|---|---|
| `out/viceboot.img` | Phase 1 test pattern (colour bars, checkerboard), then the machine stops |
| `out/viceboot-debug.img` | The kernel log, then an input echo (keys, mouse, gamepads) |
| `out/viceboot-video.img` | The Phase 5 **C64 test picture** through the real picture pipeline at 50 Hz |

All three are the same kernel; only `cmdline:` in `limine.conf` differs (none, `debug`,
`video-test`). `cargo xtask build` makes all three.

### The C64 test picture (`viceboot-video.img`)

A C64-sized test frame: a dark grey ring (only visible with "debug" borders), an orange ring
("full"), the light blue C64 border ("normal") and the 320×200 text area with 1-pixel grid lines
and 8×8 colour cells. It is scaled by an integer factor and centred, and every grid line must look
equally thick. The status line at the top shows the screen size, the settings, the scale factor
and how long the last frame took to draw.

| Key | Effect |
|---|---|
| `1` `2` `3` `4` | border mode: normal (384×272) / full / debug / none (320×200 only) |
| `A` | pixel-aspect correction on/off (C64 pixels are slightly narrow; columns become 2 or 3 pixels wide) |
| `S` | scanlines on/off |
| `N` | PAL / NTSC (also switches the frame rate, 50.125 / 59.826 Hz) |
| `M` | a moving white bar: shows tearing (a horizontal seam, expected without vsync) and stutter |

Power off to end. A photo of the screen with the status line readable is the best report.

## Saving settings and disk images (Phase 4)

VICEBOOT writes `/config`, `/disks` and `/logs` to the stick it booted from. Whether that works
depends on how the stick was written:

| How the stick was written | Partition table | Saving |
|---|---|---|
| `viceboot.img` with Rufus in **DD image mode**, balenaEtcher, or `dd` | GPT | works (partition found by its GPT GUID) |
| Rufus with the ISO in **ISO image mode**, or files copied onto a FAT32 stick formatted by Windows | usually MBR + FAT32 | works (found by the MBR disk ID + partition number, since 2026-12-01) |
| `viceboot.iso` written raw (DD) | ISO 9660 (hybrid) | **no**: the ISO filesystem is read-only (not tried on a real stick yet; the boot log says why) |
| exFAT or NTFS stick | any | **no** (FAT32 only, ADR 0013) |

In the debug log, the line `fs.boot-volume:` tells you: either the partition and how it was
found, or `none (...)` with the reason. `boot.media:` shows what Limine reported.

## Firmware settings on the PC

- **Secure Boot: off** (VICEBOOT is unsigned, SPEC §2.1).
- UEFI boot: pick the stick's "UEFI: ..." entry in the boot menu (F12 / F8 / F11 / Esc, depending on the board).
- Legacy BIOS boot: enable **CSM** and pick the stick's non-UEFI entry.
- Gigabyte B760M (your PC, `docs/hardware/desktop-orion.md`): F12 = boot menu; Secure Boot and CSM are under *Boot*.
  With CSM on, the RTX 3060 needs a legacy-capable VBIOS for a picture. If the screen stays black with CSM, that is the likely cause.

## What you should see (Phase 1)

A full-screen test pattern: a white frame, 16 vertical bars in the C64 palette (black, white,
red, cyan, purple, green, blue, yellow, orange, brown, light red, dark grey, grey, light green,
light blue, light grey) and a black-and-white checkerboard in the lower quarter. The machine then
just stops (that's expected); power it off.

## Debug mode: kernel log on screen

Real PCs have no serial port. To see the kernel log on screen, write
**`out/viceboot-debug.img`** instead of `viceboot.img` (same kernel; its `limine.conf` adds
`cmdline: debug`). `cargo xtask build` always produces both.

Instead of the test pattern you then get the kernel log in light grey on black. It scrolls, and
it ends with a `---- summary ----` block: firmware, number of CPUs, reclaimed memory, clock source and
the TSC verdict, screen mode, PCI device count. A phone photo of that last screen is the most
useful bug report. A kernel panic always shows a blue panic screen with a red title bar, debug mode or
not. (Tested automatically in QEMU: `debug-console-*` cases.)

Editing `limine.conf` on an already-written stick is possible but awkward: the stick's FAT32
partition is an EFI system partition, and **Windows assigns no drive letter to it**, so it doesn't
show up in Explorer. In an Administrator prompt, `mountvol X: /s` mounts the *running PC's* ESP, not
the stick. For the stick, use `diskpart` → `list disk` → `select disk N` (the stick!) → `list partition`
→ `select partition 1` → `assign letter=X`, then edit `X:\boot\limine\limine.conf` (add `cmdline: debug`
below `path:`), and `remove letter=X` afterwards. Writing the debug image is simpler.

Skewed checkerboard squares, wrong colours or a partial picture mean a framebuffer-format
problem. Please take a phone photo. Real PCs have no serial port, so on-screen logging and a
log file on the stick come in later phases (SPEC §4).
