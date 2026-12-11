# Booting VICEBOOT on a real PC from a USB stick

**Status:** booted on LAPTOP-VEGA (UEFI) since Phase 1; results in `docs/hardware-compat.md` and
`docs/hardware/laptop-vega.md`.

## What to write

**Use `out/viceboot-mbr.img`** (raw MBR disk image, boots BIOS and UEFI; ADR 0022). Windows
gives its partition a drive letter (`VICEBOOT`), so you can open the folders VICEBOOT writes to
in Explorer:

| Folder | What's in it |
|---|---|
| `disks` | your C64 files (copy them here), disks and files saved from the C64 |
| `output` | printer output (`print.dump`, `prngfx000.bmp`, ...) |
| `config` | the saved settings, snapshots |
| `logs` | `vice.log`, `crash.txt` |

Leave `EFI` and `boot` alone: without them the stick doesn't start. Eject the stick in Windows
before unplugging it.

`out/viceboot.img` (GPT) is the same system with an EFI system partition, for which Windows shows
no drive letter; use it if a PC refuses to boot the MBR image. `out/viceboot.iso` also boots
when written raw (it's a hybrid ISO), **but then nothing is saved**: the ISO filesystem is
read-only, so settings (F12 > Save settings), snapshots and logs live in RAM and are gone at
power-off. The menu's *Save settings* says so, and *System info* shows where `/config` is
(`fs.mount: /config fat32` = on the stick, `memfs` = RAM only). The ISO is for trying VICEBOOT
out; write the `.img` to keep settings. (Exception: if another connected drive has a partition
named `VICEBOOT`, e.g. a stick written from the `.img`, an ISO boot saves there.)

Writing the image **erases the whole stick**.

## Windows: Rufus

1. Download Rufus from https://rufus.ie (portable version is fine).
2. Device: select the USB stick. Double-check the drive letter and size.
3. Boot selection: **SELECT** → `F:\src\c64power\out\viceboot-mbr.img`.
   Rufus recognises a raw disk image and greys out the partition/file system options.
   If it asks, choose **"Write in DD Image mode"**.
4. START, and confirm the warning.

## Windows: balenaEtcher

1. Download from https://etcher.balena.io.
2. "Flash from file" → `viceboot-mbr.img`, "Select target" → the stick, "Flash!".

## Linux

```bash
lsblk                       # find the stick, e.g. /dev/sdX. NOT a partition (/dev/sdX1)
sudo dd if=out/viceboot-mbr.img of=/dev/sdX bs=4M conv=fsync status=progress
```

(`cargo xtask usb-image /dev/sdX` from SPEC §4 is not implemented yet. It can't be tested from
WSL2, which has no direct access to USB drives.)

## Which image shows what

| Image | On screen |
|---|---|
| `out/viceboot-mbr.img` (recommended), `out/viceboot.img` | **The C64** (Phase 9): VICE starts straight away, `READY.` with a blinking cursor after about 2 s |
| `out/viceboot-debug.img` | The kernel log (ending with `VICEBOOT-RESULT: PASS` / `VICEBOOT-HOLD`), a 10 s countdown, then the C64. With `cmdline: debug input-echo`: an input echo (keys, mouse, gamepads) instead of the C64 |
| `out/viceboot-input.img` | The kernel log, then every key, mouse and gamepad event as a line on screen (input hardware check without VICE) |
| `out/viceboot-video.img` | The Phase 5 **C64 test picture** through the real picture pipeline at 50 Hz |

All three are the same kernel; only `cmdline:` in `limine.conf` differs (none, `debug`,
`video-test`). `cargo xtask build` makes all three. (`cmdline: test-pattern` brings back the
Phase 1 test pattern instead of VICE.)

**The images `cargo xtask build` makes contain the C64 ROMs from `roms/`. Use them on your own
machines only; never publish or share them** (the ROMs are copyrighted, ADR 0004). The release
images (`cargo xtask release <version>`, ADR 0035) contain no ROMs: copy the `C64` and `DRIVES`
folders of VICE for Windows into the stick's `roms` folder (README.md, step 2). That works with
the development images too.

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

VICEBOOT writes `/config`, `/disks`, `/logs` and `/output` (printer output) to the stick it booted from. Whether that works
depends on how the stick was written:

| How the stick was written | Partition table | Saving |
|---|---|---|
| `viceboot-mbr.img` with Rufus in **DD image mode**, balenaEtcher, or `dd` (recommended) | MBR | works (found by the MBR disk ID + partition number); Windows shows the files |
| `viceboot.img` the same way | GPT | works (partition found by its GPT GUID); no drive letter in Windows |
| Rufus with the ISO in **ISO image mode**, or files copied onto a FAT32 stick formatted by Windows | usually MBR + FAT32 | works (found by the MBR disk ID + partition number, since 2026-12-01) |
| `viceboot.iso` written raw (DD) | ISO 9660 (hybrid) | **no**: the ISO filesystem is read-only; settings are kept in RAM only (confirmed on a real PC 2026-12-02; the menu's Save settings says so) |
| exFAT or NTFS stick | any | **no** (FAT32 only, ADR 0013) |

In the debug log, the line `fs.boot-volume:` tells you: either the partition and how it was
found, or `none (...)` with the reason. `boot.media:` shows what Limine reported. The same lines are
in F12 > *System info*, with `block.part:` (every partition found) and `block.gpt:` (why a drive
has no usable partition table). `fs.mount: /disks fat32` means the stick's folder is used; `memfs`
means RAM only (nothing saved, files copied in Windows not visible).

Sticks that had a GPT before (e.g. `viceboot.img`, or a partition added in Windows) keep an old
backup GPT in their last sector when `viceboot-mbr.img` is written over them. Builds before
2026-12-03 then found no boot partition; fixed since (the MBR wins).

## Your own C64 files (disk images, PRGs)

The simplest way (ADR 0021): give the stick a FAT32 partition of your own and copy the files
onto it in Explorer.

1. Write `viceboot-mbr.img` to the stick (see above). It uses only the first 128 MB. (You can also copy files straight into its `disks` folder; a partition of your own keeps them apart from VICEBOOT and read-only.)
2. Windows: *Disk Management* (right-click Start). On the stick, right-click the unallocated
   space → *New Simple Volume* → file system **FAT32**, any label (e.g. `MYDISK`). FAT32 is
   offered only up to 32 GB; exFAT and NTFS are not read by VICEBOOT.
3. Copy `.d64`, `.prg`, `.t64`, `.crt` etc. onto the new drive, folders are fine.
4. Boot from the stick, press **F12** → *File browser (autostart)*: the partition is a folder named
   after its label (`MYDISK`). Pick a program or disk image and press RETURN.

A second stick with a FAT32 partition works the same way if it is plugged in **before** the PC is
switched on. VICEBOOT only **reads** these partitions: it never writes to them, so nothing can be
lost there. Saved disks, snapshots and settings go to the boot partition (`/disks`, `/config`).
Your PC's own EFI system partitions are not shown. *System info* lists every partition found
(`fs.drive:` lines), with the reason when one isn't shown.

## Firmware settings on the PC

- **Secure Boot: off** (VICEBOOT is unsigned, SPEC §2.1).
- UEFI boot: pick the stick's "UEFI: ..." entry in the boot menu (F12 / F8 / F11 / Esc, depending on the board).
- Legacy BIOS boot: enable **CSM** and pick the stick's non-UEFI entry.
- Gigabyte B760M (your PC, `docs/hardware/desktop-orion.md`): F12 = boot menu; Secure Boot and CSM are under *Boot*.
  With CSM on, the RTX 3060 needs a legacy-capable VBIOS for a picture. If the screen stays black with CSM, that is the likely cause.

## What you should see (Phase 9)

![The C64 start screen](images/c64-ready.png)

The C64 start screen, scaled to fill the screen: `**** COMMODORE 64 BASIC V2 ****`, `READY.` and
a blinking cursor, after about 2 seconds (the C64's own cold start runs in warp mode until READY,
then real time). Keyboard (positional layout, docs/keymap.md) and the first gamepad (port 2) are
connected to VICE, but not yet tested end to end (Phase 9c); please report what works. If VICE
stops, a blue screen titled **VICE STOPPED** shows the reason and the log path
(`/logs/vice.log`, `/logs/crash.txt` on the stick) for 5 seconds, then VICE starts again.

The earlier Phase 1 test pattern (white frame, 16 bars in the C64 palette, checkerboard) is still
in the kernel: `cmdline: test-pattern`.

## If the screen stays black: the stall screen

If VICE has not shown its first frame 8 seconds after the kernel started, a blue screen with a red
title bar appears: **`VICEBOOT: boot stalled after step <name> (in <name>)`**, then the newest
kernel log lines. Please take a phone photo; the step names say where the boot stopped (ADR 0026).
If the screen stays black longer than ~10 s, either VICE runs but the panel shows nothing (the
Intel display state is then in `/logs/kernel.log`, lines starting with `igpu`; ADR 0027), or
the boot stopped before the CPUs' timers run (very early).

## Network settings: DHCP or a fixed address

By default VICEBOOT gets its address from your router (DHCP). For a fixed
address, open the settings menu (F12) → *Network*:

- *Address from*: RETURN switches between `DHCP` and `static`.
- *Static address* (with the network size, e.g. `192.168.1.50/24`),
  *Gateway* (your router, e.g. `192.168.1.1`), *DNS servers* (up to four,
  separated by spaces). An entry that isn't a valid address is refused.
- *Save network settings* writes them to `config\network.conf` on the stick
  (the file can also be edited in Windows). They are used from the **next
  start**.

```text
mode=static
address=192.168.1.50/24
gateway=192.168.1.1
dns=192.168.1.1 1.1.1.1
```

`mode=dhcp` keeps the other lines but doesn't use them. If the file can't be
used, the kernel log says why (`net.conf: ... not used`) and DHCP runs. A
`net=static:...` word in `limine.conf` (for tests) wins over the file.

## A PC without a network card

VICEBOOT does not need a network card: everything except the network features works without one.
If it finds no network card it supports (or none at all), VICE shows two lines in the bottom border
for the first 10 seconds:

```text
No network card detected:
WiC64, RS232/TCP, monitors won't work.
```

These are the features that need the network: WiC64, RS232 over TCP (modem/BBS), and VICE's
binary and telnet monitors. They stay switched on as set, so they work again on a PC with a network
card. The Network menu's *IP address* shows `no network card`; RETURN on it gives the same
explanation. VICE's log has the line `VICEBOOT: no network card detected`.

## Network off: `nonet`

`nonet` on the kernel command line starts VICEBOOT without any network: no network chip is
touched (only its bus mastering is switched off, so nothing it was left doing by the firmware can
write to memory), no DHCP. VICE starts as usual. System info shows `net: off: nonet on the command
line`, the Network menu's IP address shows `network off`, and WiC64 programs find no IP address.
VICE shows the same notice as without a network card (below).

To set it on the MBR stick (`viceboot-mbr.img`, Windows shows its files): open
`X:\boot\limine\limine.conf` (X = the stick's drive letter) in Notepad and add a line
`cmdline: nonet` directly below the `path:` line. If there already is a `cmdline:`
line, add ` nonet` to its end instead (words are separated by spaces, e.g. `cmdline: debug nonet`).
Remove it again to get the network back.

## Realtek network chip: start modes (`r8169.boot=`)

For the RTL8168H receive fault (ADR 0025 addenda 11, 12). On the RTL8168H the chip's first start
after the firmware loses the second frame it receives. Since 2026-12-06 the driver therefore starts an
RTL8168H twice at boot by default (`twice`); that was clean in 6 of 6 boots on LAPTOP-VEGA. Other Realtek
chips start once (`plain`). If the driver still sees the fault, it restarts the chip by itself (up to
3 times). The kernel log says how the start went:
- `r8169.order: ... (start mode twice, default for this chip)`: the mode used and where it came from;
- `r8169.restart: ...` for each restart;
- `r8169.health: ... healthy: the ring of 256 wrapped ...` once a full ring lap of frames arrived
  intact. On a quiet network that takes several minutes; with `tools/rx_blaster.py --loop` seconds;
- `net: off: ...` if it gave up.

To compare how the chip is started at boot, add one of these words to the `cmdline:` line in
`limine.conf` (as for `nonet` above), one per boot. Check that System info → Kernel log shows it in
the `boot.cmdline:` line before keeping the log:

| Word | Start at boot |
|---|---|
| (none) | the chip's default: `twice` on the RTL8168H, `plain` on the others |
| `r8169.boot=plain` | one start (the old default) |
| `r8169.boot=twice` | two full starts in a row |
| `r8169.boot=link` | no start until the cable has had link for 1 s |
| `r8169.boot=linux` | Linux's order: drain the chip's FIFOs before the reset, plus the 8168H steps Linux does and we did not |

A boot whose log has `r8169.health: ... (... 0 restarts)` started cleanly the first time.

**Full receive checks (`r8169.diag`).** By default the driver checks only the first 16 bytes of
each received buffer and one descriptor behind the ring. That is enough for the automatic restart,
and costs almost nothing. For a fault hunt, add `r8169.diag` to the `cmdline:` line (it can be
combined with an `r8169.boot=` word). Then every buffer is filled with a pattern and every frame is
checked whole (`partial` counted), and once a second the area behind the ring and the guard
buffers are checked. `r8169.order:` says which checks run: `receive checks full (r8169.diag)` or
`receive checks 16-byte head, ...`. `r8169.matrix` turns the full checks on by itself.

## Debug mode: kernel log on screen

Real PCs have no serial port. To see the kernel log on screen, write
**`out/viceboot-debug.img`** instead of `viceboot.img` (same kernel; its `limine.conf` adds
`cmdline: debug`). `cargo xtask build` always produces both.

Instead of the C64 you then get the kernel log in light grey on black. It scrolls, and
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
