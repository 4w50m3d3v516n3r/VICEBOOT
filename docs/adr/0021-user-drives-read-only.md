# ADR 0021: The owner's own FAT32 drives, read-only under /disks

Status: accepted, 2026-12-03 (owner report: a FAT32 partition "mydisk" added to the boot stick with
Windows did not appear in the file browser).

## Context

VICEBOOT used only its boot partition: `/disks` is the `disks` folder on it. That partition is an
EFI system partition, so Windows gives it no drive letter, and copying C64 files there needs
`diskpart`. The natural way, and what the owner did, is to add a FAT32 partition of one's own
(or use a second stick) and copy files onto it in Explorer.

## Decision

At boot, after the boot partition, every other partition with a FAT32 filesystem is mounted
**read-only** at `/disks/<volume label>`, so the file browser (which starts in `/disks`) shows it
as a folder. Left out: the boot partition, and EFI system partitions (GPT type ESP, MBR type 0xEF),
which on a PC are the system disk's boot partitions. Labels become directory names (letters,
digits, `-`, `_`; others `_`; `DRIVE<n>` without a label; `-2`, `-3` for duplicates). The kernel
log has one `fs.drive:` line per partition (mounted, or why not), shown in System info.

## Why read-only

VICEBOOT's FAT32 code is tested on volumes it made itself and by fsck after its own writes
(ADR 0013), not on whatever Windows tools produce. Writing to the owner's disks risks their data
for no need: settings, snapshots and saved disks go to the boot partition. Mounting writes nothing
(no dirty flag, no access times); `ktest-drives` checks that the partition is byte for byte the
same after a run that opens, lists, reads and tries to write it.

## Alternatives

- **Only the boot partition** (as before): needs diskpart, or a way to give the ESP a drive
  letter. Not what owners expect.
- **Read-write**: possible later, as an option, once VICEBOOT's FAT32 writer has been tested
  against Windows-formatted volumes.
- **Hot-plug** (a stick plugged in after boot): not yet; USB mass storage is enumerated at boot.
  Plug the stick in before switching on.
- **exFAT/NTFS**: not supported (ADR 0013); such partitions are listed as "not FAT32" in the log.
  Sticks larger than 32 GB are formatted exFAT by Windows by default.

## Consequences

- Test: `ktest-drives-{bios,uefi}`: the boot image grown by a FAT32 partition "MYDISK" with a PRG
  and a subfolder, plus a second disk with an EFI system partition. Checks: the folder, its
  listing and contents, read-only errors for create/write/mkdir/remove/rename, `/disks` itself
  still writable, the ESP hidden, VICE starting the PRG, and the menu path F12 → File browser →
  MYDISK → TEST.PRG starting the program. xtask compares the partition before and after.
- A folder in `/disks` with the same name as a drive label is hidden by the drive.
