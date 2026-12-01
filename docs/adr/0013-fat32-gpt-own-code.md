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
