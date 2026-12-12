# ADR 0040: `c64-irq`: assembly entry, own stacks, no static frames

Date: 2026-12-12 · Status: accepted · Step 2, S3c (SPEC §6 `c64-irq`)

## Context

rust-mos has no interrupt calling convention and no inline assembly, so the
compiler doesn't know which functions are interrupt handlers. Three things
make "just call Rust from the IRQ vector" wrong:

1. Compiled code keeps values in A, X, Y and in "registers" in the zero page
   (`__rc2`–`__rc19` belong to the caller).
2. It moves its soft stack pointer (`__rc0`/`__rc1`) one byte at a time. An
   interrupt between the two sees an address 256 too high, in the middle of
   the callers' variables.
3. llvm-mos gives functions that aren't recursive fixed addresses for their
   variables ("static stack") if it thinks they can't be active twice. It
   can't know about our handlers. In our programs `memcpy` was one of them.

## Decision

- **Assembly entry code** (`c64-irq/asm/entry.s`) for `$FFFE` (KERNAL out),
  `$0314` (KERNAL in), `$FFFA`/`$0318` (NMI): saves A, X, Y and
  `__rc2`–`__rc19`, switches to a soft stack of its own (IRQ 256 bytes, NMI
  128 bytes), then calls an `extern "C" fn()`. About 120 cycles to save, 140 to
  restore.
- **`-C target-feature=-static-stack` for the whole workspace.** Costs under
  1 % of code (29,316 → 29,466 bytes in `mem_heap`) and frees 282 bytes of
  RAM. `c64-irq`'s build script refuses to build without it. rustc prints a
  warning "unknown and unstable feature" per crate; there is no other switch
  for it in rust-mos 1.87.
- **Raster table**: `static` entries of line and handler. The entry code
  programs the next line before it calls the handler, so a slow handler delays
  the next one but loses none. Lines must be 4 or more apart.
- **KERNAL in**: CIA 1 timer A goes straight on to the KERNAL's handler with
  IRQs allowed, 50 cycles after the entry.
- **NMI**: one at a time; those arriving while the handler runs are counted.
  I/O is switched in for the handler.
- **`modify_control1`** for `$D011`: its bit 7 is the beam when read and the
  compare line when written.

## Alternatives

- *Keep static frames, forbid shared functions in handlers*: can't be checked,
  and `memcpy` is called by the compiler itself.
- *Handlers on the main program's soft stack*: fails because of point 2.
- *Handlers in C with llvm-mos's `interrupt` attribute*: clang and rustc don't
  optimise together here, so the attribute doesn't reach the Rust functions.
- *Several NMIs nested*: would need a stack per level.

## Tests (x64sc), each shown to fail without what it checks

| Left out on purpose | Failing test |
|---|---|
| static frames off | `irq_stress` `copies_in_both`: `memcpy` returns a wrong pointer 86 times |
| own soft stack | `irq_stress` `stack_pointer_between_its_two_bytes`: 12 bytes of the callers overwritten |
| saving `__rc10`–`__rc19` | `irq_stress` `nothing_is_corrupted` |
| bit 7 of `$D011` | `irq_raster` `d011_changes_keep_the_lines`: an interrupt 256 lines late |

These four were run by hand on a changed copy; they are not part of the
pipeline. The first versions of three of these tests passed without the
protection and were rewritten.

`irq_raster` (8, KERNAL in): 80 frames, 4 lines: the handlers' reading comes 4–5
lines after the line, at most 1 line of variation, 60 jiffies in 50 PAL frames.
`irq_stress` (6, KERNAL out).

Not tested: the RESTORE key (the headless x64sc has no keyboard).

## Consequences

- A handler starts about 280 cycles after its line: fine for colour changes in
  the border, splits with a few lines of slack, music, game logic. Exact timing
  comes with the stable raster (S3d).
- `compiler_fence` can't be compiled by rust-mos ("cannot select: G_FENCE"):
  values shared with handlers must be volatile (`ZeroPage`), and values of more
  than a byte read inside `critical`.
