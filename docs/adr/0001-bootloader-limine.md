# ADR 0001: Bootloader is Limine (v12), disk layout GPT + FAT32

Status: accepted, 2026-11-30 (Phase 0)

## Decision

- Boot with **Limine 12.11.3**, using the Limine boot protocol (base revision 6) through the
  `limine` crate `=0.6.5`.
- Limine binaries come from the **GitHub release tarball** `limine-binary.tar.xz`. Its GPG signature
  (key `05D29860D0A0668AAEFB9D691F3C021BECA23821`, Mintsuki) was verified once, and `xtask` now
  checks the pinned SHA-256 `db529e27…07b7b` on every fresh download.
- Disk image `out/viceboot.img`: raw GPT disk, 128 MiB (will grow with VICE and disks).
  - Partition 1: **FAT32**, type EF00 (ESP), GPT name `VICEBOOT`, LBA 2048 to end. This is the only filesystem.
    It holds `/EFI/BOOT/BOOTX64.EFI`, `/boot/kernel`, `/boot/limine/{limine.conf,limine-bios.sys}`.
  - Partition 2: type EF02 "BIOS boot", LBA 34–2047 (about 1 MiB), no filesystem. Holds Limine's BIOS stage 2.
- ISO `out/viceboot.iso`: hybrid El Torito BIOS + UEFI, built with the exact `xorriso` call from Limine's `USAGE.md`.
- `limine.conf`: `timeout: 0`, `quiet: yes`, so there is no menu and no bootloader output.

## Deviation from SPEC §4

SPEC asks for "one FAT32 partition". **Limine v12 refuses to install its BIOS stage on GPT unless
there is a BIOS boot partition** (`error: Installing to a GPT device, but no BIOS boot partition
specified or detected`; observed 2026-11-30). The older Limine template got by with one partition.
The closest workable layout keeps FAT32 as the only *filesystem* and adds the small EF02 partition
in the alignment gap in front of it, so it costs no usable space. Partition 1 stays the one
VICEBOOT later finds by name/GUID (Phase 4b).

## Alternatives considered

- **rust-osdev/bootloader**: pure Rust, but BIOS and UEFI need separate images, there is no hybrid ISO,
  and loading modules into RAM (needed for the Phase 4a ramdisk) isn't as direct. Rejected.
- **GRUB + Multiboot2**: heavyweight, GPL, and the menu is harder to hide completely. Rejected.
- **Own UEFI loader**: no BIOS support without more work. Rejected.
- **MBR instead of GPT** (one partition, no EF02 needed): SPEC asks for GPT, and some UEFI firmware
  is pickier with MBR. Rejected.

## Notes

- The Limine repo is maintained on GitHub (`Limine-Bootloader/Limine`, v12.11.3 released 2026-11-28).
  A Codeberg copy exists but stopped at v11.2.1 (April 2026), so it is not used.
- The `limine` crate moved maintainers. Owners on crates.io include Limine's author (48cf) and the
  previous maintainer, and 0.6.x is published by robotman2412 (repo `robotman2412/limine-boot-rust`).
  The 0.5 → 0.6 API break is why the version is pinned with `=`.
- Limine is BSD-2-Clause. Its `LICENSE` and `3RDPARTY.md` are copied into `/boot/limine/` on every image.
