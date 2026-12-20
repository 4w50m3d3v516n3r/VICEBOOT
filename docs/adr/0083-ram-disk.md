# ADR 0083: a RAM disk in the expansion: an SDK file API, a KERNAL drive, and a store for `c64-data`

Status: accepted, 2026-12-20. Owner: "We need then a RAM Disk implementation as well." Asked how it should appear, the
owner chose: both, an SDK API and a drive for the KERNAL.

## Decision

### Where it lives

A region claimed by the name `ramdisk` (ADR 0081), as large as asked for (default: all that is free). It survives a
reset and other programs, as long as the power stays on. In VICE, `-reuimage <file> -reuimagerw` (and the GeoRAM
equivalents) keep it in a file; the documentation says so.

### The format

Blocks of 256 bytes.
- **Block 0:** signature, name, block count, where the tables are.
- **A table of 2 bytes per block:** the next block of the file, "free" or "end". A file's blocks keep all 256 bytes
  for data; unlike the 1541's, the links live outside the data. A 16 MB disk has 65,536 blocks and a table of
  128 KB, in the expansion itself.
- **The directory:** entries of 32 bytes, 8 to a block, in a chain of its own. Each entry has:
  - a name of 16 characters, as on a 1541;
  - the type (PRG, SEQ, USR, REL);
  - the first block and the length in bytes (3 bytes);
  - for REL files, the record length.

### The SDK API: `expansion::RamDisk`

`RamDisk::open(&mut Expansion)` makes a new one if there is none.
- **Files:** `create`, `open`, `append`. A `File` reads and writes and has `seek` and `len`.
- **Whole files:** `delete`, `rename`, `directory()`, `free()`.
- **Programs:** `load(name, address)`, `save(name, from, len)`.
- **Disks:** `copy_from_drive(drive, name)` and `copy_to_drive(drive, name)`, so work can be saved before the
  power goes off.
- Errors as in `c64-kernal`'s `disk::Error` where they mean the same ("file not found", "file exists", "disk full").

### The KERNAL drive

`RamDisk::install_drive(device)` (default 12) makes the disk a device for every program and for BASIC:
- `LOAD"NAME",12`, `SAVE`, `OPEN`/`PRINT#`/`INPUT#`/`GET#`, `CLOSE`, and the directory with `LOAD"$",12`;
- the error channel 15 with the usual messages and a few commands (`S:` scratch, `R:` rename, `I`).

How:
- A resident driver in hand-written 6502 hooks the KERNAL's vectors `$031A`–`$0332`: OPEN, CLOSE, CHKIN, CHKOUT,
  CLRCHN, CHRIN, CHROUT, GETIN, CLALL, LOAD, SAVE.
- It handles its own device and passes everything else to the routines that were there before.
- It lives at the top of BASIC's memory (MEMTOP lowered by its size, about 2 KB), so it stays after the SDK program has
  returned to BASIC.
- Its buffers are one page per open channel.
- A reset removes the hooks (the KERNAL sets the vectors again); `SYS` to the driver's address, which
  `install_drive` prints, puts them back.

### A store for `c64-data`

`Database::open_on_ram_disk(&mut ramdisk, ...)`:
- the database's 256-byte pages become blocks of one file on the RAM disk, read and written by DMA or the window
  instead of the IEC bus;
- the same format as on a 1541, so a database can be copied between the two;
- the journal stays: a crash of the program must not break the data, even if a power cut loses it anyway.

## Alternatives

- **The 1541's format (D64) inside the expansion.** Familiar, but 254 data bytes per block, and the directory and BAM
  limits of a single-sided disk. A D64 image can still be copied there as a file. Rejected as the native format.
- **Only the KERNAL drive.** Then SDK programs would go through the slow byte-by-byte KERNAL interface even for
  their own data. Rejected by the owner's choice.
- **The driver under the KERNAL ROM or in the GeoRAM window.** Under the ROM it must switch the ROM off for every
  byte (and BASIC programs may use that RAM); the window doesn't exist on an REU. Kept as a later option for GeoRAM.
