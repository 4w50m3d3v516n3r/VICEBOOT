# ADR 0054: `drive`: directories, records, blocks and the drive's memory

Date: 2026-12-14 · Status: accepted · Step 2, SPEC §6 (`c64-iec`), step S7a

## Context

SPEC asks for "DOS commands and error channel, directory reading, SEQ/PRG/USR/REL files, block-level access (U1/U2, B-P,
B-A/B-F), M-R/M-W/M-E, multi-drive support (8-11), drive detection (1541/1571/1581/SD2IEC/Ultimate, via M-R signatures/UI
command)". `c64-kernal` already has files, commands and errors (`file`, `disk`). The business part of the SDK (`c64-data`,
`c64-ui`) needs the rest.

## Decision

- **A crate `c64-iec`, in programs `c64::drive`**, on top of `c64-kernal`: the same drive selection, the same `disk::Error`. An object
  stays with the drive in which it was opened, so two drives work at the same time without any parameter.
- **`Directory`**: `while let Some(file) = directory.next()? { println!("{}", file.name); }`. Names are ASCII, ready for
  `File::open`.
- **`Records`**: REL files as a card index: `open(name, size)`, `write(7, data)`, `read(7, &mut buffer)`. The drive's bugs stay inside.
- **`Sectors`**: `read`, `write`, `allocate`, `free`. `allocate` goes on to the next free block and leaves the directory's track out.
- **`kind(n)`** asks with `X?` and then looks into the ROM. **Not with `UI`**, as SPEC proposes: that resets a 1541 and closes its files.
- **`read_memory`, `write_memory`, `run`**: M-R, M-W, M-E in any length.

## The bugs of relative files

A 1541 can mix up records after one was written across the end of a block. The cause and the cure are in `docs/c64-notes.md`.
`Records` goes back to the last record before the next one, but only in the case that needs it, so most accesses cost
nothing more.

The drive also damages the file if it grows while another file is open, and can hang later if a relative file is opened when its buffers are
short. Both can't be repaired from outside: `Records` refuses them with `Error::TooManyFiles` before anything happens.

Addendum (2026-12-14): two more errors, both in writing. The drive begins to write a block and doesn't wait. So it can read the
same block again before that, and it doesn't notice if writing fails, which the 1541's ROM causes itself now and then. So
`Records::write` comes back only when the block is on the disk, and has it written again if necessary. It sends the drive 26 bytes
of 6502 code that call the DOS's own routine for that. That costs 1.6 to 3 % of the time (`iec_records_blocks`: 300 s instead of 291),
and more in databases, which write more: adding 60 records takes 6 % longer with one drive and 9 % with two, closing 6 % (`data_speed`).
Asking from the C64 whether the block is written cost 7 % and 1.2 KB, and each question could disturb the drive again. Waiting only before
the next access would be faster if the program has something else to do meanwhile. But then commands for another file could come in
between, and `write` couldn't say that it failed. A 1581 has another DOS; there, `write` doesn't wait.

## Alternatives

- "Send `P` twice", as many books say: cures one of the two errors. Found out by a random test, then in the DOS source.
- Own records in `Sectors` or in normal files: no drive bugs, but nothing that other programs can read, and slower over the KERNAL.
- A fast loader protocol: belongs to `c64-loader` (S8).

## Limits

- 1 to 254 bytes per card, but not 42, 58 or 63: the 1541 can't hear these sizes.
- `Records`, `Sectors` and `Directory` are tested with a 1541. `kind` with 1540, 1541, 1541-II, 1570, 1571 and 1581.
- **An SD2IEC was not tried**, only its source read: VICE has none. A drive of the 1541 Ultimate says "1541", JiffyDOS and CMD
  drives probably `Other`. No real drive was tried.
- `kind` and everything else hang with a 1540 while the screen is on, as all programs do.

## Tests

`iec_kind` (four drives at once; an open file isn't disturbed), `iec_kind_old`, `iec_memory`, `iec_directory` (two drives),
`iec_records` (15 sizes, errors), `iec_records_open` (what may be open together; the drive's bug, provoked on purpose),
`iec_records_many` (130 random steps against a model, beside another file; both files compared byte by byte in the disk's image),
`iec_records_again`, `iec_records_pairs` and `iec_records_decimal` (the errors in writing; the last one with a copy of the ROM
that makes its mistake 100 times as often, made by xtask in its cache),
`iec_sectors`, `iec_high` (program and buffers under the KERNAL).

A one-off stress test ran the same random program with 24 combinations of card size (2 to 254 bytes) and order: all right. Before the cures it
failed with several of them.

Eighteen deliberate breakages: 13 were noticed at once and four after better tests; the last one (pieces of 63 bytes instead of 64) is no fault.
