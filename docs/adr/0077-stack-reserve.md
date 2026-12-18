# ADR 0077: a program can keep less than 1 KB for its stack (`c64::main!(start, stack_reserve = ..)`)

Status: accepted (2026-12-17). The owner chose this of three ways to make `acceptance/shop` fit again.

## The question

Every program must end 1 KB below the stack's top (`mem::STACK_RESERVE`, checked by `cargo c64 build` and by `c64::run`
at the start); `mem::claim` leaves the same. That number is older than ADR 0059: since then `cargo c64 build` knows how
deep the stack of a program can get. With Rust 1.100 (ADR 0076) the acceptance shop, built with `--small`, was 139 bytes
too big after every compiler setting and SDK trim that helped (PROGRESS.md), while its stack gets at most about 500 bytes
deep: half of the 1 KB stood empty.

## Options

1. **A setting for the stack's room, checked by the analysis** (chosen).
2. **The shop's first records and the code that writes them under the KERNAL** (`mem::under_kernal!`): the shop would
   then run with the KERNAL switched out, a change to the program the owner is about to test.
3. **More trimming in the SDK** until it fits: unpredictable, because the shrink step of `--small` finds other repeats
   after each change (one attempt made it 120 bytes worse).

Where the setting is written:

- **`[package.metadata.c64]` in `Cargo.toml`**, given to the build as an environment variable that `c64-mem` reads with
  `option_env!`: works only through `cargo c64`, and the number would be compiled into a library crate.
- **A parameter of `c64::main!`**, as `stack_top` already is (chosen): it stays with the program, a plain `cargo build`
  has it too, and `cargo c64 build` reads it from the finished program, as it reads `c64_stack_top`.

## Decision

- `c64::main!(start, stack_reserve = 768)` and `c64::main!(start, stack_top = 0xC000, stack_reserve = 768)`: 256 to 4096
  bytes (checked when compiling). The macro writes the number into `c64_stack_reserve` (for the tool) and calls
  `mem::set_stack_reserve` before the program begins.
- `mem::stack_reserve()` says what the program keeps; `mem::STACK_RESERVE` stays the default. `c64::run`'s check at the
  start, `mem::claim` and `mem::free_low` use `stack_reserve()`.
- `cargo c64 build` (`report.rs`): the program must end `stack_reserve` below the top. **With the setting, the analysis
  must hold it, as an error, not a warning**: the stack can't get deeper than the setting, no function calls itself, and
  there is an analysis at all. The analysis is the only thing that speaks for less than 1 KB.
- When a program is too big and its stack is shallow enough that a smaller room would make it fit, the error says so,
  with a number (the deepest stack, at least 256, rounded up to 64).

## Consequences

- `acceptance/shop` and c64-ui's example `shop` (the same program) say `stack_reserve = 768`: 103 bytes free, the
  stack at most 500 bytes deep.
- xtask's example cases ask `cargo c64 build`'s question too (`report::problem`, with the program's top and reserve)
  before they start a program: an example that is too big fails with that message, not with an error screen.
- Not counted, as in ADR 0059: the processor's own stack in page 1, and interrupt handlers, which have stacks of their
  own (ADR 0040). A call through a pointer the analysis can't see would be missed; the 1 KB without the setting stays
  the safe default.
- Tests: `report.rs` (`a_smaller_stack_reserve`: the limit moves, too deep, recursion, no analysis, the hint),
  `stack.rs` (`the_chosen_reserve`), the C64 program `mem_stack_reserve` (`claim` and `free_low` follow it, not one byte
  more), the documentation's samples of both forms (`c64rs-doc-snippets`), and the acceptance shop on our x64sc and on
  VICEBOOT (`c64rs-acceptance-*`).
