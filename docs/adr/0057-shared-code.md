# ADR 0057: Repeated code becomes subroutines (`cargo c64 build --small`)

Status: accepted (2026-12-14)

## The question

A program with a database, forms and menus doesn't fit into the C64 (ADR 0056): 62 KB without the texts of errors, and about
47 KB are there. Ten options of the compiler changed that by 1.5 % at most. Why is the code so big?

29,000 instructions, and most of them carry values through the zero page, or save registers at the beginning of a function
and put them back at its end. The same sequences come again and again. For other processors LLVM makes subroutines of them
("machine outliner"); for the 6502 that doesn't exist.

## The decision

`cargo c64` does it itself, in `cargo-c64/src/shrink.rs`, as a part of `--small`:

1. It stands before the compiler (`RUSTC_WORKSPACE_WRAPPER`) and asks for the program's assembly text as well
   (`--emit=asm`). With `lto` and one codegen unit, that is the whole program in one file.
2. It stands before the linker, finds sequences that come more than once, and makes subroutines of those that save the most
   bytes, in rounds, until there are none left. Then it calls the assembler and the linker.

What keeps it safe:

- `JSR` and `RTS` change no register and no flag. A sequence may use the stack only if it takes no more than it has put there.
- If it ends with `RTS` or `JMP`, it is jumped to instead of called. Then the stack doesn't matter.
- It never goes beyond a label or a branch, so nothing jumps into the middle.
- Hand-written assembly and `under_kernal!` stay as they are, and so do loops of one block, for their speed.
- **Each build proves it**: the tool puts all subroutines back and compares with the original text. If there is a
  difference, the build stops.

| Program | `--small` without this | With it |
|---|---|---|
| form (`new_article`) | 28,438 | 24,314 |
| rough inventory program (ADR 0056) | 62,321 | 52,557 |

The price: about 13 % of the speed where the C64 calculates (`music_box` counts to 301 instead of 346), and 2 bytes of the
processor's stack in each level. What has to be in time, interrupts and pictures, is mostly assembly and stays as fast.

## Tests

- Unit tests for each rule.
- `c64rs-small`: a form made by `cargo c64 build --small` shows the same picture, a wrong index the right address.
- **`cargo xtask test qemu --small --only c64rs-`**: all test programs and examples of the SDK, built this way. To be run after each
  change of `shrink.rs`. Pictures of things that move may differ there.

That run has also found two errors in `c64-iec` that had nothing to do with it: the other speed was enough (docs/c64-notes.md, "A
1541 can read a block again before it has written it" and "A 1541 can lose a block because of decimal mode").

## Alternatives

- **An outliner in llvm-mos**: the right place, and something for later. It needs our own build of the compiler, for each
  system that people use.
- **Changing the object file** instead of the text: the jumps would have to be calculated again. The assembler does that.
- **Everything in assembly by hand**: smaller still, but only for what we write, not for other people's programs. For the
  biggest parts it remains an option.
- **As the default**: no. While you write a program, its texts of errors and its speed are worth more.
