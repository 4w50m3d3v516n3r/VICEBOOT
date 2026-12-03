# ADR 0022: Deliver an MBR image, so Windows shows the stick's files

Status: accepted, 2026-12-03 (owner chose this over writing to their own partitions).

## Context

`viceboot.img` is a GPT disk whose FAT32 partition is an EFI system partition. Windows gives such
a partition no drive letter, so the folders VICEBOOT writes to (`config`, `disks`, `logs`,
`output`: printer output, screenshots, recordings, saved disks) can't be opened in Explorer
without `diskpart`. The owner's own partitions are read-only (ADR 0021).

## Decision

`cargo xtask build` also writes `out/viceboot-mbr.img`: the same boot filesystem on an MBR disk,
one bootable FAT32 partition (type 0x0C) from sector 2048, disk signature `0x56494345`. Windows
gives it a drive letter (label `VICEBOOT`). It is the recommended image for USB sticks; the GPT
image stays (it was the only format before, and some firmware may prefer it).

VICEBOOT already finds its partition on MBR sticks (by the disk signature and partition number
Limine reports, since 2026-12-01: LAPTOP-VEGA with a Rufus stick).

## Tests

- `boot-{bios,uefi}-usb-mbr`: the image as a USB stick, VICE starts, the boot volume is found.
- `ktest-persist-{bios,uefi}-mbr`: two boots writing and replacing a file in `/config`, read back
  by mtools, `fsck.fat` clean after each boot (as for GPT).

## Consequences and risks

- Windows now writes to the VICEBOOT partition too (copying files into `disks`). VICEBOOT's FAT32
  code reads long names and Windows' directory entries (tested with mtools, which writes the same
  structures). Eject the stick in Windows before unplugging; VICEBOOT reports a volume that was
  not cleanly unmounted (`fs.boot-volume: ... was not cleanly unmounted`).
- The boot files (`EFI`, `boot`) are visible and can be deleted by mistake; the stick then no
  longer boots (write the image again).
- Every MBR image has the same disk signature. With two VICEBOOT MBR sticks plugged in at once
  VICEBOOT doesn't guess which one it booted from and saves nothing (logged). Windows may give
  one of them a new signature; VICEBOOT reads the signature from the disk, so that still works.
- An MBR disk has at most four primary partitions: enough for VICEBOOT plus the owner's own.
- **Found on the owner's stick (2026-12-03):** the image is 128 MB, so writing it leaves the rest
  of the stick as it was. A stick that had a GPT before (the GPT image, plus a partition added in
  Windows, which moves the backup GPT to the disk's real end) keeps a backup GPT header in its last
  sector. VICEBOOT read the MBR only if *neither* GPT header existed, so it saw the stale backup
  (or failed on it) and found no partition with the MBR disk ID: `/disks` and `/config` were RAM
  only, the files copied in Windows invisible. Fixed with `gpt::read_table`: without a primary GPT,
  a real (non-protective) MBR wins over a backup GPT, as the UEFI spec intends (the backup is for
  disks with a protective MBR). Tests: `host-gpt` (stale, damaged and unreadable backup) and
  `boot-uefi-usb-mbr-stale-gpt` (such a stick in QEMU). System info now shows `block.part:` and
  `block.gpt:` lines (the partitions found, or why a disk has none).
