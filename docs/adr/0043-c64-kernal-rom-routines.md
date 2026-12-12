# ADR 0043: `c64-kernal`: the ROM's routines, safe files, BASIC's decimals

Date: 2026-12-12 · Status: accepted · Step 2 S2, SPEC §6

## Context

The SPEC asks for every KERNAL routine of the jump table (`$FF81`–`$FFF3`) with the right
registers and flags, the vectors `$0314`–`$0333`, and the useful BASIC routines (decimals,
printing numbers), "generated from c64ref data and verified against the ROM sources". The owner's
first rule: very easy for beginners.

## Decision

**Two layers.** `kernal::raw` has one function per routine, with Rust types for registers and
error numbers. On top: `keyboard`, `file`, `disk`, `clock`, `Float`, and `screen::read_line`
in `c64`. A beginner writes `file::save("scores", &scores)`.

**Written by hand, not generated** (deviation from the SPEC). The table has 39 entries; what
matters is their documentation, and c64ref's texts come from many authors. Instead a host test
reads `c64-rom-src/kernal/vectors.s` and compares each function's address and name with the
n-th `jmp`. All 39 agree. The other addresses (BASIC's, `$028F`, ...) were checked by hand in
the disassembly; wrong ones would fail the C64 tests.

**One way into the ROM**: `c64_kernal_call` (assembly) loads A, X, Y and the carry, calls, and
returns all four registers as one `u32`, which the compiler keeps in registers. The interrupt
flag is restored, because many routines end with CLI.

**It works without the KERNAL, too.** A program with `mem::prepare!(Config::Io)` gets the ROM
switched in for each call. Interrupts go on meanwhile: `$0314` and `$0318` lead to two small
routines that put the program's memory configuration back and enter its own handlers as if the
CPU had called them. They come 64 cycles later (measured). Many calls in a row: `with_kernal`.

**Files are safe by default:**

- After "disk full" the 1541 leaves a file unfinished, with a last block that was never
  written. Deleting it ("scratch") follows whatever link is in that block: on a used disk, into
  other files. So `save` and `replace` read the free blocks from the directory first and write
  nothing if it won't fit, `replace` deletes the old file only then, and `delete` refuses
  unfinished files (`Error::Unfinished`) and says how to repair the disk.
- No `@:` (save and replace): it is known to destroy files in some ROM versions.
- Status and commands go over TALK/LISTEN, without OPEN: closing channel 15 closes all files in
  the drive.
- Is a drive there? After LISTEN, only the addressed drive holds DATA low. The KERNAL itself
  can't tell when there are several drives, and TKSA then waits forever.

**`Float` uses BASIC's arithmetic.** The ROM covers `$A000`–`$BFFF`, where the program can be. So
the code that switches it in, and both numbers, lie in BASIC's input buffer (`$0200`–`$024F`).
BASIC's zero page (`$22`–`$2A`, `$4E`–`$72`, for text also to `$8A`) belongs to the compiler here:
saved and restored, IRQs blocked meanwhile. Errors come back through the vector `$0300`.

**`Debug` of the errors prints the same sentence as `Display`**: `unwrap()` then says what went
wrong, and Rust's indented printing (4 KB) stays out of the program.

## Measured (x64sc, PAL)

| | first version | now |
|---|---|---|
| `kernal::call` without the routine | 954 cycles | 165 |
| `raw::readst()` | 1,039 | 151 |
| `with_kernal`, KERNAL in / out | 277 / 463 | 10 / 611 |
| `Float` addition | 8,465 | about 3,600 |
| `Float` multiplication | 10,304 | about 5,600 |
| `Float` sine / square root | 34,500 / 58,400 | 29,700 / 53,700 |

For comparison, Rust's `f32`: addition 534, multiplication 1,751, division 2,167 cycles. It has no
roots or sines on the C64, and printing one crashes rustc (SIGSEGV, rust-mos 1.87). `Float` is
for those; `From<f32>` and `to_f32` connect the two.

Disk (1541, exact emulation): reading 410 bytes per second; 1,000 bytes saved in 6.1 s, loaded
in 3.0 s. The KERNAL blocks interrupts for up to 1.5 s at a time, and 206 of about 450 raster
interrupts happened during 9 s of disk work.

## Limits

- **No NMIs while the disk works.** The drive sends bits without a handshake; a handler that
  runs meanwhile loses some, and the KERNAL waits forever. Nothing can block an NMI, so this is
  documented, in `file` and in `set_nmi_handler`.
- A file with one byte reads back as four (a mistake in the 1541's ROM); an empty one gets a
  RETURN. `save` isn't affected.
- An NMI handler must not use `zero_page!` variables while the main program calculates with
  `Float`.
- `save`, `replace` and `delete` read a short directory first, which takes extra time.

## Not tested

A real C64 and a real 1541; other drives (1571, 1581, SD2IEC); NTSC; tape, RS-232 and printers; a
drive that is switched off in the middle of a file.
