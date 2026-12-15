# ADR 0058: Every program is checked for a known mistake of the compiler

Status: accepted (2026-12-15)

## The question

In S7c a test of `c64::ui`'s list (`data_browse`) failed with nonsense: wrong rows, and a report of the panic in which the
text was garbled. VICE's monitor, which logged each write to `$03`, showed why: the end of `Records::step` gave the high
byte of the stack pointer the value of `__rc17` (docs/c64-notes.md, with the code). From there on the stack lay in the zero
page or on the text screen.

That is a mistake of llvm-mos (clang 24.0.0git `a40207a`, in rust-mos 1.87), not of our code. It is rare: one function in
1,883 programs built until then. But when it happens, the program goes wrong somewhere else, much later, and nobody would
look in that function. A user of `cargo c64` would have no chance to find it.

## Options

1. **Only avoid it where it was found** (the function is written differently now). Next time it is the same search again.
2. **A newer compiler.** Nothing shows that it is fixed, and ADR 0005/0036 pin the toolchain on purpose.
3. **Look for the pattern in every program**: after `ADC #` or `SBC #`, a load into A (`LDA`, `PLA`, `TXA`, `TYA`), then
   `STA $02` or `STA $03`. Correct code never stores a loaded value right after calculating the stack pointer: either it
   stores the sum, or it sets the pointer from a load without calculating (the interrupt entry, `try`).

## Decision

Option 3, and option 1 for the place where it was found.

- `cargo-c64/src/check.rs` walks every function of the linked program (the `.elf` beside it) with the disassembler.
- `cargo c64 build` stops with the function's name and what to do: change that function a little (one `return` less,
  `#[inline(never)]` on a function it calls), and tell us if it is the SDK's.
- `xtask` checks each test, example, picture test and template before it runs, so the suites can't pass with such code.
- Unit tests: the code as it was found is found; a correct release of the frame, the interrupt entry's stack switch and
  `try`'s restore are not.

## Consequences

- A few milliseconds per build. 0 hits on all programs of the SDK now; the old build of `data_browse` gives exactly the place.
- It finds this one form only. Another mistake of the same kind (e.g., with `X` or `Y`) would go unnoticed; if one shows, the
  check gets it too.
- With `--small`, repeated code becomes subroutines (ADR 0057) before the program is linked. If a subroutine cut the pattern in
  two, the check would miss it. It has not happened; checking the assembly text before shrinking would close the gap.
- Whether to report it to llvm-mos is the owner's decision (QUESTIONS.md Q7).
