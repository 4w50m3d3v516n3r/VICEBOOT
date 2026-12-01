# ADR 0013: Own FAT32 and GPT code, power-loss-aware writes, the boot partition is the data partition

Status: accepted, 2026-12-01 (Phase 4b)

## Context

SPEC §3 names "`fatfs` crate or equivalent" for FAT32. VICEBOOT writes to the stick it boots
from (`/config`, `/disks`, `/logs`, SPEC §3), so FAT bugs can make a stick unbootable, and real
PCs get switched off without warning.

`fatfs` (rafalh/rust-fatfs, MIT): the last release on crates.io, 0.3.6, needs `std` or the
`core_io` crate for `no_std`. `core_io` is pinned to old nightlies and doesn't build on ours. The
`no_std` rework is only on the unreleased master branch (0.4). Checked 2026-12-01 with
`cargo info fatfs`.

## Decisions

1. **Own FAT32 code in `shared/fat32`** (`no_std` + `alloc`, ~900 lines plus tests), not `fatfs`.
   - Reasons: no released `no_std` version; a git dependency on unreleased code is not a stable
     base; and we need control over write ordering (point 3), which `fatfs` doesn't promise.
   - FAT32 only. FAT12/16 and exFAT volumes are refused with a clear error. Our image is always
     FAT32; other sticks with disk images can come later (Phase 10, its own ADR if needed).
   - Long names are read and written (VFAT LFN). Names that fit 8.3 get a short entry with the NT
     lower-case flags, as Windows does. Lookups are case-insensitive and match long and short names.
2. **Own GPT reader in `shared/gpt`**: header + entry-array CRC32, bounds checks, backup table if the
   primary one is damaged (UEFI spec §5.3.2). It is about 150 lines; there's no reason to pull in a
   crate for it.
3. **Write ordering and atomic replace** (the "power-loss-safe config writes" of SPEC §5 Phase 4):
   - The sector cache knows whether a sector is data, FAT or directory. Write-back (eviction or
     `sync`) always goes data → FAT → directory, so a directory entry never reaches the disk before
     what it points to. A crash leaves at worst lost clusters.
   - `rename(tmp, existing)` rewrites the existing file's 32-byte directory entry in place, one
     sector write, to point at the new data. Then it removes the temp entry, then frees the old
     data, with a flush after each step. After a power cut the file is either complete-old or
     complete-new.
   - A cut between steps can leave two entries for one cluster chain (temp + target). `remove` of a
     file whose chain is shared with another entry in the same directory deletes only the entry. So
     the next "write temp, rename" cleans up safely. A cut in the last step leaks the old clusters
     until a `chkdsk`/`fsck`. That is space, never data.
   - FAT[1]'s clean-shutdown bit is cleared before the first change and set again after `sync`, so
     Windows/fsck check the volume if we were cut off in between.
4. **The boot partition is the data partition.** SPEC §3 puts `/roms`, `/disks`, `/config`, `/logs`
   on the FAT32 boot partition, and SPEC §4 asks for one FAT32 partition. So the kernel looks for
   the partition it was booted from, using Limine's executable-file info (GPT partition GUID, then
   disk GUID + partition index). If Limine gives no GUID, it falls back to the partition named
   `VICEBOOT` with the ESP type. Boots from the ISO/CD have no writable FAT32: then nothing is
   persistent, and the boot report says so.

## Testing

Host tests (`cargo xtask test`, rows `host-gpt`, `host-fat32`) run against the reference tools:

- `mkfs.fat` makes volumes: 512 B and 4 KiB sectors, 1 and 8 sectors per cluster, on 512 B and
  4 KiB block devices.
- mtools writes files with long, Unicode and nested names, and our reader must read them back
  byte for byte.
- After our writes (dirs, long names, overwrite across clusters, append, sparse extend, shrink,
  rename/move, case-only rename, replace, remove, 300-entry directory growth, filling the disk to
  `NoSpace`), `fsck.fat -n` must report nothing and mtools must read the same bytes.
- **Power-cut test:** "write temp file, rename over the old one", with the power cut after every
  single sector write of the sequence (28 cut points). After each cut the volume mounts, the
  file is exactly the old or the new version, and the next replace works and leaves a volume that
  fsck accepts. A deliberate bug in the cleanup step (freeing a shared chain) makes this test fail.
- Damaged volumes: cluster-chain loops and out-of-range links give `Corrupt`, not a hang; FAT16,
  non-FAT, and a partition smaller than the volume are refused.
- GPT: tables made by `sgdisk` (the tool `xtask` uses for the real image), Unicode partition names,
  damaged primary header or entry array → backup table, both damaged → error, I/O errors passed on.

## Alternatives

- `fatfs` master via git: unreleased, and no guarantee on write order. Rejected (see above).
- `embedded-sdmmc`'s FAT: FAT16/32, but 8.3 names only. Rejected (disk images have long names).
- A second data partition (FAT32 or our own format) next to the boot partition: protects the boot
  files from our writes, but Windows shows only one partition per USB stick on older versions and
  SPEC asks for one partition. Rejected for now; the ordered writes protect the boot files instead.
  (Writes only ever touch `/config`, `/disks`, `/logs`; nothing writes to `/boot` or `/EFI`.)

## Drivers and integration (added when 4b was done)

- **Block layer** (`kernel/src/block`): one `BlockDevice` trait (whole blocks, explicit LBA,
  `flush`); every device's GPT is read at registration; `PartitionDisk` gives FAT32 a bounds-checked
  view of one partition. All drivers poll (no interrupts): storage I/O happens at boot and on
  saves, never in a hot path. Each uses a 64 KiB DMA bounce buffer.
- **AHCI**: BIOS/OS handoff, AHCI mode, no HBA reset (the firmware already brought the links up,
  and a reset costs up to a second per port); ATA disks only (ATAPI is reported and skipped);
  READ/WRITE DMA EXT, FLUSH CACHE EXT, 28-bit fallbacks; port restart after an error.
- **NVMe**: controller reset, admin queue + one I/O queue pair, every active namespace with
  512 B–4 KiB blocks and no metadata; PRP list for the bounce buffer; MDTS respected.
- **USB mass storage**: Bulk-Only Transport + SCSI (class 08/06/50), all LUNs, READ/WRITE(10) or
  (16), READ CAPACITY(10/16), TEST UNIT READY with sense handling ("no medium" vs "becoming ready"),
  SYNCHRONIZE CACHE (devices that reject it have no cache to flush), STALL → clear halt, phase
  error → BOT reset recovery, one retry per command. Needed bulk endpoints in the xHCI driver.
- **Finding the boot partition**: by the GPT partition GUID from Limine's executable-file
  response. The `limine` crate 0.6.5 misses the `unused` u32 after `media_type` in
  `struct limine_file` (checked against limine-protocol `include/limine.h`), so its
  `partition_index` and GUID fields read the wrong bytes; `boot.rs` reads them at the header's
  offsets. Without a GUID (CD/ISO boot) a single `VICEBOOT` ESP partition is used; several are
  refused rather than guessed.
- **Mounts**: the whole volume at `/vol/boot`; its `config`, `disks`, `logs` directories at
  `/config`, `/disks`, `/logs` (a `SubdirFs` wrapper). The image builder creates the three
  directories, so a first boot doesn't have to write. `fs::write_atomic` = write `<name>.tmp~`,
  sync, rename over the target.

### Kernel and pipeline tests

- `ktest-storage` (BIOS + UEFI): boot partition found by GUID and mounted; atomic config writes
  incl. cleanup of a leftover temp file; long-name disk images with in-place sector writes,
  rename into a new directory, removal. Then six fixture disks, each GPT + FAT32 made by
  `mkfs.fat` with the ramdisk's `/selftest` files copied in by mtools: on the chipset's AHCI
  controller, on a second AHCI controller, on two NVMe controllers (512 B and **4 KiB** logical
  blocks), on a USB stick on a root port, and one behind a USB hub. Each is read byte for byte
  through its driver, written (1 MB, uneven chunks), checked, cleaned up (free space restored),
  and raw blocks after the partition are written and read across several bounce-buffer chunks;
  out-of-range and partial-block requests are refused.
- `ktest-persist` (BIOS + UEFI): two boots of one writable image. Boot 2 must find what boot 1
  wrote; after each boot mtools reads the same token on the host and `fsck.fat` finds nothing.
- `boot-{bios,uefi}-img`: boot partition found by GUID on SATA, `/config`, `/disks`, `/logs`
  mounted. `boot-{bios,uefi}-iso`: "nothing writable" is reported.
  `boot-{bios,uefi}-usb`: the image as the **only** drive, a USB stick: the partition must be
  found on `usb0…` through the USB storage driver, which is how real PCs boot VICEBOOT.
