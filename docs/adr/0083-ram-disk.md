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
- the same format as on a 1541, so a database can be copied between the two (*not so*: see the seventh step);
- the journal stays: a crash of the program must not break the data, even if a power cut loses it anyway.

## Alternatives

- **The 1541's format (D64) inside the expansion.** Familiar, but 254 data bytes per block, and the directory and BAM
  limits of a single-sided disk. A D64 image can still be copied there as a file. Rejected as the native format.
- **Only the KERNAL drive.** Then SDK programs would go through the slow byte-by-byte KERNAL interface even for
  their own data. Rejected by the owner's choice.
- **The driver under the KERNAL ROM or in the GeoRAM window.** Under the ROM it must switch the ROM off for every
  byte (and BASIC programs may use that RAM); the window doesn't exist on an REU. Kept as a later option for GeoRAM.

## Addendum 1 (2026-12-20): R1 as built, `expansion::RamDisk`

**As built** (`c64-expansion/src/ramdisk.rs`, module `expansion::ramdisk`):
- `RamDisk::open(&mut Expansion)` (the claim `ramdisk`, or a new one in all that is free), `RamDisk::on(region)` (any
  region; formats it if it holds no RAM disk of this size), `format`, `free_blocks`, `directory()`.
- Files: `create` (SEQ), `open_file` (read, and write from the start), `append`; a `File` has `read`, `write`, `seek`,
  `position`, `len`, `close`. Whole files: `save`/`replace` (PRG with the address in front, as BASIC's SAVE), `load`
  (to its own address) and `load_to` (elsewhere), `delete`, `rename`.
- Drives: `copy_from_drive(drive, name)` and `copy_to_drive(name, drive)`, with name and type.
- Errors: `c64-kernal`'s `disk::Error` (`NotFound`, `FileExists`, `DiskFull`, `Unfinished`, `BadName`, `TooBig`,
  `WrongType`, and the drive's own when copying); so c64-expansion depends on c64-kernal now (no cycle: c64-kernal
  depends only on c64-mem and c64-sys).

**The format as built**, a little more exact than above:
- Block 0: `C64RSRD\x01`, blocks (2 bytes), free blocks (2), where to look for a free block (2), the directory's first
  block (2), the disk's name (16, `$A0` after it).
- The table from block 1: 2 bytes a block, 0 free, `$FFFF` the end of a chain, otherwise the next block. Block 0, the
  table and the directory's first block are marked used when it is formatted.
- Directory entries of 32 bytes: type (`$81` SEQ, `$82` PRG, `$83` USR; bit 7 clear while the file is written),
  first block (2; 0 for an empty file), length (3), from byte 16 the name in PETSCII.
- A disk has at most 65,535 blocks: the catalogue keeps page 0 of a 16 MB REU, so `$FFFF` is never a block.

**Decisions inside it.**
- **No REL files in R1.** Nothing in the SDK API needs them; `copy_from_drive` refuses one with `WrongType`. R2 decides
  whether the KERNAL drive gets them.
- **A file is unfinished while it is written**, as on a 1541, and `open_file` refuses one (`Unfinished`). Unlike on a
  1541, deleting such a file is safe (its blocks are linked before they are used), so `delete` allows it.
  *Changed in R3 (2026-12-21)*: only while a write makes it longer than its entry says. Writing over bytes inside a
  file leaves it finished, because its length is still right; a database that writes its pages in place would
  otherwise be unfinished after any program that stopped between a write and the close.
- **A finished file's chain has exactly the blocks its length needs**; writing relies on it (the last block's link
  isn't read). *Changed in R3*: writing always follows the link, and adds a block only at the chain's end ($FFFF); so
  a file whose program stopped while it grew keeps its blocks after its length, and uses them again.
- **`copy_from_drive` reads the drive's directory first** for the file's type and to refuse a `*` file: 302 bytes took
  4.1 s from a 1541, longer than a `file::load` would. Opening with `,P,R`, then `,S,R` would save the directory for
  PRG files but couldn't see an unfinished file. Kept simple and safe.

**Measured** (screen off): with an REU, saving 8,000 bytes 273,800 cycles, loading 95,800; a GeoRAM 577,300 and
245,600; a 1541 needs about 49 and 22 seconds. A first version needed 346,400 to save: nine accesses to the expansion
for each new block, each 700 to 1,500 cycles before a byte moves. The count and the hint of free blocks side by side
(read and written together) and the end of a chain known without reading it made it six.

**Size: too big, open.** A program using the RAM disk gets 9.7 to 13.7 KB of its code (`ramdisk_reu_files`,
`kernal_disk_ramdisk_reu`): 32-bit arithmetic and the 32-byte `File` moved through the soft stack. Its tests had to be
spread over five programs. R2 needs the same format in hand-written 6502 for the KERNAL driver; the plan is to share
that core with the SDK's API and measure both again.

**Tests:** `ramdisk_reu` (empty, programs), `ramdisk_reu_files` (files, names, many, full, unfinished),
`ramdisk_georam` (files, speed), `ramdisk_reu16m` (65,535 blocks: files in blocks above 60,000, a search for a free
block that goes round to find none; speed), `kernal_disk_ramdisk_reu` (with 1541s: a PRG and a SEQ file there and back,
the errors NotFound, NoDrive, BadName, DiskFull, WriteProtected, FileExists).

## Addendum 2 (2026-12-20): where the KERNAL driver lives (R2)

**What the decision above missed.** "At the top of BASIC's memory, MEMTOP lowered by its size" works for BASIC, but an
SDK program fills the memory from `$0801` to about `$CC00` while it runs (its stack ends at `$D000`): a driver at
`$9800` or `$CF00` is overwritten by the next SDK program, whose KERNAL calls then jump into nothing. And the driver
couldn't even be installed by an SDK program without overwriting the program itself.

**Prior art.** Commodore's RAMDOS kept 256 bytes resident and swapped its 8 KB driver in from the REU whenever needed;
"too much swapping is one reason for RAMDOS to be relatively slow at sequential file access" (Richard Hable,
C=Hacking #8, docs/resources.md).

**Decision** (the owner chose the place, 2026-12-20, asked three times: see the corrections below):
- **A resident part of two pages at `$CE00`–`$CFFF`** (RAMDOS had one page at `$CF00`; ours didn't fit in one). It
  holds the hooks of the KERNAL's vectors (`$031A`–`$0333`: is it our device? otherwise on to the routine that was
  there), the swap, and later the state of the open channels and the fast path of CHRIN, CHROUT and GETIN: one byte from
  or to the expansion, without swapping. Only for one kind, the one found at install (REU or GeoRAM). Conflicts: BASIC
  machine code that reaches `$CE00` (52736); `$C000`–`$CDFF` stays free for it.
- **SDK programs keep below it**: an SDK program's stack ends at `$D000`; one that installs the drive starts it at
  `$CE00` (`c64::main!(start, stack_top = 0xCE00)`), and `install_drive` refuses otherwise. Whether every other SDK
  program unhooks the drive at its start and hooks it in again at its end (the first plan) is decided in R2e. SDK
  programs use the RAM disk through the Rust API, not through drive 12.
- **Corrected** (2026-12-20): the owner first chose the tape buffer (`$033C`–`$03FB` with `$02A7`–`$02FF`), because the
  question said that neither BASIC nor the SDK uses it. That was wrong: BASIC programs commonly keep sprites at 832–1023,
  the SDK's own docs recommend `$0340`, `$0380` and `$03C0` for sprites, and c64-ui's 40-column terminal keeps its
  pointer at `$0380` and `$03C0`. Asked again with this, the owner chose `$CF00`. The third choice offered, only the 89
  bytes at `$02A7`–`$02FF` with everything else swapped in, would have cost a swap for every byte read with GET# or
  INPUT#: about 1,100 cycles with an REU, about 15,000 with a GeoRAM, slower than a 1541.
- **Corrected again** (2026-12-20): built and measured, the driver didn't fit `$CF00` and a work area at
  `$C000`–`$CEFF`: the resident part was 262 bytes, the work area 62 bytes too big. Asked again with the numbers, the
  owner chose two resident pages at `$CE00`–`$CFFF` and 6 KB swapped at `$8800`–`$9FFF`.
- **The rest swapped in** for OPEN, CLOSE, LOAD, SAVE, the directory and channel 15: assembled for a fixed work area
  (6 KB, `$8800`–`$9FFF`), kept in the expansion beside the RAM disk. With an REU, SWAP exchanges it with what is there and back
  afterwards (half as fast as a copy: two accesses to the C64's memory per byte): nothing of the program is lost. With a
  GeoRAM the same by copying through the window, slower, but only once per OPEN, LOAD or SAVE.
- **One 6502 core for the Rust API too**: R1's `RamDisk` is 9.7 to 13.7 KB of Rust; it is to call the same routines,
  linked into the program, without swapping. Both get measured.

**Alternatives** (the owner was asked): the tape buffer (see the correction); only `$02A7`–`$02FF`; the top of BASIC's memory (the same problem, and 256
bytes less for BASIC); a relocatable driver placed at install (flexible, more code and tests).

**Tests planned:** c64-kernal's own file API against device 12 (`disk::select(12)`: `file::save`, `load`, `File`,
`disk::delete`, `rename`, `free_blocks` through `$`, `status` through channel 15), an SDK program that runs while the
driver is installed, and BASIC through the monitor (`LOAD"$",12`, `SAVE`, `OPEN`/`PRINT#`/`INPUT#`).

**First step built** (2026-12-20): the core, `c64-expansion/asm/ramdisk.s`, 2,244 bytes and a control block of 151
(the disk, the arguments, the scratch values, a 64-byte buffer). Each open file is a channel of 17 bytes that the
routines copy in and back, so the KERNAL driver can keep its channels in the tape buffer and the core anywhere. Bytes
move through two routines the user of the core provides (`c64_rd_reu_go`, `c64_rd_geo`): the library brings its own,
the driver will bring others. R1's `RamDisk` now calls it, with all of R1's tests passing unchanged: 2.6 times as fast
with an REU and 3.2 to 4.9 KB smaller (c64-notes, REU). With the driver's own code the swapped part will be more than
2 KB: probably `$C000`–`$CEFF`. Swapping 4 KB costs about 9,000 cycles each way with an REU (2.2 a byte, ADR 0081),
but about 120,000 with a GeoRAM (29 a byte): to be measured, and to be weighed against a smaller part for the GeoRAM.
A LOAD can aim at the work area itself (`LOAD"ML",12,1` to `$C000`): while the driver's code is swapped in there, the
program's bytes for those pages belong in the expansion, where the swap keeps what was there, and must go there.

**Second step built** (2026-12-20): LOAD, VERIFY and SAVE on the third layout. `asm/drive/resident.s` (354 of 512
bytes at `$CE00`: the hooks of LOAD and SAVE, the swap) and `asm/drive/drive.s` (3,661 of 6,144 bytes at `$8800`: names
with `@:`, `0:`, `*` and `?`, the KERNAL's messages, SA 0 and 1, VERIFY, errors 4, 8 and 16), linked with the core
(2,257 bytes now: `?` in names) by `asm/drive/drive.ld` in c64-expansion's `build.rs` into two images, which
`RamDisk::install_drive` writes; `ramdisk::remove_drive` takes the hooks out again. What a LOAD or SAVE moves to or from
`$8800`–`$9FFF` goes through a 32-byte buffer to or from the program's copy of those pages in the expansion; a LOAD that
would overwrite `$CE00`–`$CFFF` gives ?OUT OF MEMORY. *Measured* (`ramdrive_reu`, `ramdrive_georam`): a LOAD of 8,000
bytes takes 61,100 cycles with an REU and 503,500 with a GeoRAM, of which 331,776 are the two swaps (27 cycles a byte,
counted); a SAVE 113,800 and 608,100. For the GeoRAM a smaller swapped part pays: the swap is two thirds of its LOAD.
OPEN, the directory and channel 15 follow (R2b, R2c); until then they still go to the serial bus.

**Third step built** (2026-12-20): files through OPEN, CHKIN, CHKOUT, CHRIN, GETIN, CHROUT, CLRCHN and CLOSE. The
resident part now holds four *hot channels*: for each, the secondary address, the mode, the block's place in the
expansion, the offset in the block and where the block ends. A byte inside a block goes straight between the
expansion and the program (an REU moves one byte by DMA, a GeoRAM reads it through its window); only the first byte of
a block, OPEN and CLOSE swap the work area in, where the core moves to the next block and keeps its 17-byte channel in
step (`sync` before, `refresh` after). The resident part is built twice, as `kind_reu.s` and `kind_geo.s` are linked
with the common code (465 and 497 of 512 bytes); the work area is the same for both (4,847 bytes, up to `$9B00`), and
`build.rs` checks that. OPEN follows the 1541's rules (`1541-rom-src/open.s`): SA 0 reads and 1 writes a program, 2 to
14 take the mode (`R`, `W`, `A`, `M`) and type (`S`, `P`, `U`) after the name, a new file is SEQ, `@` replaces, a file
that is there isn't written over (63), a file being written can't be read (60) and a type must match (64). Until
channel 15 exists (R2c) these errors show only as a file that reads nothing: status 66 and 13 at the first GET#.
CLALL isn't hooked: the KERNAL's own only empties its table, and the drive finishes a file that is still open when its
secondary address is opened again. *Measured*: a byte through CHROUT and CHRIN takes 439 and 529 cycles with an REU,
1,518 and 1,595 with a GeoRAM (213 of each are the call from Rust and the drive's least work, measured as CHROUT to a
file without a channel; `ramdrive_speed_reu`, `ramdrive_speed_georam`); LOAD and SAVE of 8,000 bytes 57,400 and 110,500 with an REU, 455,300 and 565,900 with a GeoRAM, a little faster than R2a
because the work area is smaller. For the GeoRAM the swaps at block starts are most of a byte's cost; a path for them in
the resident part is the next thing to try if that matters. Tests: `ramdrive_files_reu` and `_georam` (lengths at
block edges, reading past the end, `,A`, `@0:`, types, SA 0 and 1, two files written at once, a fifth file, CLALL),
`ramdrive_names_reu` and `_georam` (a name and a LOAD inside the swapped memory), `ramdrive_reu` (all 13 vectors back
after `remove_drive`, OPEN's own errors 6 and 2).

**Fourth step built** (2026-12-20): channel 15 and the directory, and with them **overlays in the work area**. Channel
15 is the resident part's fifth hot channel for good: its page in the expansion holds the status text at its end,
so reading it is reading a file whose last byte is the return, and the next read after it comes to the work area,
which writes the next status there; a command written to it lands at the page's start and runs at CLRCHN (the 1541
runs it at UNLISTEN), or at once as the name of OPEN 15. The commands: `S` (with patterns and several names; files
being read or written end with it), `R`, `C` (several sources joined), `N` (an empty disk; every open file ends), `I`,
`V`, `U` (`UJ`, `U:`, `UI` give 73, `UI+`, `UI-` nothing), each with the 1541's error numbers and words (`erproc.s`):
30 to 34, 60 to 64, 70, 72; 73 is the drive's own message, `C64-RS RAM DRIVE`. CLOSE 15 closes all of the drive's
files. The directory is made a line at a time from the RAM disk's entries, with the 1541's columns (`lstdir.s`): it is
the bytes of a LOAD (`LOAD"$",12`, also `$0`, `$:pattern`), or a page at a time in the drive's page for it, from
where the resident part reads it as a file (`OPEN 1,12,0,"$"`, one at a time). A 1541 gives raw directory blocks on
secondary addresses other than 0; ours gives the listing on every one (a program that reads the raw blocks parses a
1541's sectors, which a RAM disk doesn't have). An unfinished file shows `*` and 0 blocks, as on a 1541, which writes
the blocks into the entry when it closes the file.

*The work area didn't fit*: with all of this, the common code, the core, the commands and the listing came to 7,277
bytes, 1,133 more than `$8800`–`$9FFF`. Kept: the owner's layout. Changed: only the **common part** (the head, the
dispatch, OPEN's and CLOSE's KERNAL work, the block starts of files, names, the core and every lasting variable:
3,909 bytes, `$8800`–`$97FF` now) is what the resident part swaps. After it, `$9800`–`$9FFF` is an **overlay's place**:
LOAD and SAVE with the listing for LOAD (2,007 bytes), OPEN of a file with the listing for OPEN (1,408), and the
command channel (1,372) are each linked for that place on their own; `ovl_run` in the common part puts the program's
bytes from there into the work image's tail (where the code that moves a LOAD's or SAVE's bytes finds them, as for the
common part), brings the overlay from its copy in the expansion, calls it, and puts the program's bytes back. Each
overlay link includes the whole common part, and `build.rs` checks that its bytes are the same in all six links (two
kinds, three overlays), that a kind's resident part is the same with every overlay, and an overlay with both kinds. The
claim grew to 13 KB: the work image, the resident copy, the pages of channel 15 and the listing, three 2 KB overlays.
*Measured*: a byte at a block's start costs less now, as the resident part swaps 3.9 KB instead of 4.8: through CHROUT
and CHRIN 427 and 517 cycles with an REU, 1,337 and 1,398 with a GeoRAM (was 1,518 and 1,595); LOAD and SAVE of 8,000
bytes cost more, as they bring their overlay in: 64,700 and 117,800 with an REU, 512,400 and 623,000 with a GeoRAM.
Alternatives: a smaller layout with more swaps (slower); the commands and the listing left out (not a 1541); a larger
work area (the owner's choice was `$8800`–`$9FFF`). Tests: `ramdrive_command_*` (the status, every command, its
errors, PRINT# with and without a return, too long, OPEN's name), `ramdrive_cfiles_*` (open files and S, N and CLOSE
15), `ramdrive_dir_*` (the listing's bytes for 0, 1, 2 and 3 digits, a 16-character name, an unfinished file,
patterns, `$` and `$0`, SA 1 to `$0401`, OPEN with its address, one at a time), `ramdrive_names_*` (names in both
parts of the work area), `ramdrive_errors_reu`, `ramdrive_chans_*` (split off: the programs had grown too big).

**Fifth step built** (2026-12-20, R2e's first part): the SDK's own file API on the drive, and the next program.
*c64-kernal on device 12*: `File`, `file::save` and `load` go through the KERNAL's OPEN, CHKIN and CHRIN, which the
drive hooks, but c64-kernal reads a drive's message and sends its commands over the serial bus itself (LISTEN, TALK:
not vectored), and first asks the bus whether the drive is there (`answers`): for device 12, `NoDrive` at once. Now a
device that doesn't answer on the bus while the OPEN vector points below `$E000` (into RAM: no KERNAL keeps its own
routines there) gets its command channel through the KERNAL: OPEN of logical file 127 with secondary address 15 and
the command as its name, CHKIN, CHRIN up to the RETURN, and the file taken out of the KERNAL's table again (one less in
`$98`: OPEN put it at the end) without CLOSE, which would close every file of the drive. It is in the assembly that the
bus path already calls (`c64_kernal_in` with `until` `$81` and `c64_kernal_out` with `second` `$0F` ask the bus
themselves and go on to `c64_kernal_15` if nobody answers), 83 bytes; a Rust version cost 500 to 1,570. The bus probe
(`answers`) moved into the same assembly (39 bytes instead of 181 and more in Rust), and the message's PETSCII is
turned into ASCII by a simpler rule, so programs with files are now 130 to 350 bytes *smaller* than before
(`kernal_disk` 37,800 to 37,450, `data_term_list` 45,957 to 45,829; `shop_terminal`, which has its shared code in
subroutines, 26 bytes bigger). Not only for our drive: any drive in the KERNAL's routines works so.
*The next program*: an SDK program whose stack begins at `$D000` overwrites the resident part, and the first KERNAL
call (a `println!` through CHROUT) would jump into its bytes. `c64::main!` now gives every vector that points into
`$0800` up to the program's stack top back to the ROM: if one does, all of them get the ROM's routines from the
table RESTOR copies (found through RESTOR's own code, `$FD30` in Commodore's KERNAL), with the KERNAL ROM switched
in and interrupts waiting (`vectors::release`, hidden: 65 bytes of assembly in every program, 287 cycles when nothing
is to do; `vectors::rom`, public, reads the same table). Not RESTOR itself, which was shorter: it writes the table
into the RAM under the KERNAL too, where a program may keep its bytes. A first version that compared and put back
each vector needed 95 bytes, and two of the biggest examples no longer fit. The drive is then gone until installed again; the RAM disk stays. The first plan, unhooking at the start and
hooking in again at the end, would need the drive's place to survive the program, which it doesn't. Tests:
`ramdrive_kernal_*` (save, load, `File`, rename, delete, free blocks, a command, the message; the KERNAL's table empty
afterwards), `ramdrive_errors_*` (`vectors_released`: none below `$CE00`, all ten at `$D000`, device 12 gone), installed
again: the file saved before is there).

**Sixth step built** (2026-12-21, R2e's rest): BASIC and RUN/STOP+RESTORE. *BASIC*: `c64rs-ramdrive-basic` types 18
lines through the monitor's keyboard buffer, as a user would, first for device 12 and then the same for an emulated
1541 on device 8: SAVE, LOAD, LIST, VERIFY, a program that writes and reads a sequential file with PRINT# and INPUT#,
reads the command channel, scratches, SAVEs over an existing file (63, FILE EXISTS), `LOAD"$"` and a file that isn't
there. Every answer is the 1541's, to the letter ("SEARCHING FOR PROG", "VERIFYING", "OK", " 1 FILES SCRATCHED 1"),
but the directory's head and its blocks free. *RUN/STOP+RESTORE*: the KERNAL's NMI routine calls RESTOR, so the
drive is gone afterwards, as every drive in the KERNAL's routines is (Commodore's RAMDOS too); the RAM disk and its
files stay, and installing again finds them (tested). Pressed while the drive works, which is up to a fifteenth of a
second with an REU and half a second with a GeoRAM for a LOAD of 8,000 bytes, the warm start comes with the work area
swapped in: the drive's code stays in `$8800`-`$9FFF` instead of the program's bytes, and the operation's changes
that were only in the work area are lost. Not guarded, for now: holding NMIs back while the work area is in (an NMI
hook that remembers one and calls the routine before afterwards) costs about 41 bytes of the resident part, simply
dropping them about 22, and the resident part has 6 bytes left with a GeoRAM, 29 with an REU. Dropping would also lose
CIA 2's NMIs, which RS-232 lives on, where today the KERNAL's routine runs, harmlessly, in the ROM. To be decided
with the room: what the resident part can give up (R2f, open).

**Seventh step built** (2026-12-21, R3): `c64-data` on the RAM disk, `Database::open_on_ram_disk(&ram, name,
memory)`.
- *One file of the type SEQ, page `n` its block `n`*: bytes 0-253 the page, 254 and 255 two marks. Writing a page
  writes the first mark with a new number, then the page, then the second mark; reading finds them different if the
  program stopped in between, and the page counts as torn, as a sector of a 1541 that lost its power does. So the
  journal works on the RAM disk as it was made for the 1541, unchanged: the host test `survives_power_cuts` stops the
  program at each of the RAM disk's writes, lost, done or half done (1,593 times, each checked afterwards), and fails
  if the marks aren't checked. Not the plan's "same format as on a 1541": a 1541's database is a relative file, a
  record of 254 bytes each; a copy between the two would be an export and import. New pages come at the end of the
  file and are finished at once (`File::flush`): a program that stops while the file grows leaves it unfinished, and
  opening it again gives it the length it had (`RamDisk::finish`).
- *What touches the files goes through a table* (`pages::Store`), set when a database is opened: a program that only
  uses drives doesn't carry the RAM disk's code (`data_speed` 37 bytes bigger, `data_open` 61), nor the other way
  round (a program that only opens a database on the RAM disk: 32,623 bytes with the drives' code, 24,399 without).
  The RAM disk's part is 2,580 bytes; a Rust version with `u32` places and `Result<File>` everywhere was 3,350.
- *Two changes in the RAM disk itself*: a file is unfinished only while a write makes it longer (R3a; writing over
  its bytes leaves it finished, so a database's pages don't make it unfinished), and a block's next one is always its
  link, also after the length (R3a2: an unfinished file's blocks after its length are used again when it grows,
  never lost; 41 bytes less in the core, also in the KERNAL drive). New: `RamDisk::finish`, `File::flush`.
- *Measured* (`data_ramdisk_*`, 60 records of 63 bytes, `Memory::<12>`), REU / GeoRAM / 1541: making 0.4 / 0.7 / 27
  s, opening 0.04 / 0.06 / 3, `find` 0.07 / 0.08 / 1.5, `add` 0.08-0.15 / 0.08-0.17 / 0.7-4, `close` 0.16 / 0.23 /
  17. On the RAM disk the time is the 6502's: B-trees and the journal, not the bytes.
- *Errors*: the RAM disk is "drive 0" in `Error::Disk`; a file of the name that isn't whole blocks is
  `Error::NoDatabase`, and stays as it is.
- *Tests*: host `c64-data` (the model, little memory, a full disk, reserving, power cuts: all on the RAM disk as well),
  `data_ramdisk_reu`, `_georam` (speed; a program that stops), `data_ramdisk_reu_damage`, `_georam_damage` (torn
  catalogues and pages, another file of the name, a database file left unfinished). Two programs for each kind:
  `c64-data`, the RAM disk and the tests' code don't fit below `$D000` in one.
