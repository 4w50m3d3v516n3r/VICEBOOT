# ADR 0045: c64lib `common`, and faster filling, moving and multiplying for every program

Date: 2026-12-13 · Status: accepted · Step 2, SPEC §6 (`c64lib-*`)

## Context

SPEC §6 wants c64lib ported completely. Its library `common` (0.5.0, MIT) has 54 macros, functions,
constants and subroutines. Most of them give KickAssembler what Rust has built in: calculating with
16 bits, parameters, far jumps. Copying them one by one would give beginners a second, worse way to
write `a + b`.

## Decision

`docs/c64lib-coverage.md` names for each entry what to use instead, and the test that shows it.

- **Rust has it** (39 entries: arithmetic, assignments, parameters, jumps, addresses): nothing new, but
  c64lib's own test cases run against it (`common_c64lib`).
- **Memory goes into `c64-mem`**, where people look for it: `copy`, `fill`, `rotate_left`,
  `rotate_right`, the unrolled `copy_fast` and `rotate_left_fast`, `kb`.
- **The crate `c64lib-common`** has the rest: `shape` (characters drawn as text) and `rle`. In a
  program they are `c64::shape` and `c64::rle`, also in the prelude.

Alternative: one crate with c64lib's names. It would help only those who know c64lib, and the list
is there for them.

**Runtime routines in `c64-sys`**, because measuring showed that the functions above would be slow
without them. Every Rust program uses them without knowing it. CPU cycles in x64sc, screen off:

| | before | now |
|---|---|---|
| fill 1,000 bytes | 30,288 | 9,507 |
| `copy_within` of 1,000 bytes | 47,402 to 49,597 | 16,893 to 17,743 |
| five `u8 * u8` with 16-bit result | 2,475 | 1,470 |
| five `u16 * u16` with overflow check | 6,916 | 3,906 |
| `screen::clear()` | 64,178 | 18,849 (one frame has 19,656) |

(The five multiplications include 972 cycles for the loop around them.) Multiplying uses shift and
add, 99 to 115 cycles for a byte, and skips bytes that are 0. Tables of squares would be faster
still, but need 1 to 2 KB: something for `c64-gfx`, where many multiplications come together.

**RLE checks before it writes.** `rle::unpack` first adds up the counts (31 cycles per run), so
damaged data or a small target stops the program with a message. The format is c64lib's.

## What c64lib 0.5.0 does differently from its description

Its routines, assembled as they are and run in x64sc:

- `asl16` turns $0140 into $0180: it shifts the high byte only if a bit moves into it.
- `rotateMemRight` rotates one byte more than it is told: 7 bytes of `ABCDEFG+` become `+ABCDEFG`.
  Its own test passes because the right letter happens to follow in memory.
- `rotateMemRightFast` rotates to the left: `ABC` becomes `BCA`.

Read in the source, not run: `copyLargeMem*` with a length of 0 copies 64 KB.

Our functions do what the names say. Nothing was reported to c64lib; that is the owner's decision.

## Limits

`rle` packs with the compiler: a file may have 32,767 bytes. `copy_fast` takes 6 bytes of program per
byte. Tested in x64sc, not on a real C64.
