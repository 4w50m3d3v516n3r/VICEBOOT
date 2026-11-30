# Hardware compatibility

Results on real PCs. One row per machine and test; newest first. Probe reports per machine are in
`docs/hardware/`.

## Boot / framebuffer (Phase 1 image: test pattern)

| Date | Machine | Firmware mode | Result | Notes |
|---|---|---|---|---|
| 2026-11-30 | DESKTOP-ORION: Gigabyte B760M GAMING X DDR4 (BIOS F19), i5-13400F, RTX 3060 (`docs/hardware/desktop-orion.md`) | not recorded (owner: "boots and shows the screen") | **PASS**: test pattern shown | Tested by the owner from a USB stick (`docs/usb-stick.md`). Resolution and bpp unknown (no serial port; on-screen log comes in Phase 2). |

## Driver matrix

Filled in per phase (SPEC §5: PS/2, xHCI, HID, AHCI, NVMe, USB MSC, HDA, NICs).
