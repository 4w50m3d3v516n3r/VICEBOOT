# ADR 0042: an entry crate for beginners, documentation that is run, and smaller programs

Date: 2026-12-12 · Status: accepted · Step 2, SPEC §6 first ground rule

## Context

The owner's rule: the API has to be very easy for beginners, documented in detail, with
concrete, complete examples that the tests build and run. `c64-sys`, `c64-mem` and
`c64-irq` were written before it: a first program needed `#[no_mangle] extern "C" fn main`,
a panic handler, KERNAL calls for text and three crates in the right order, and the doc
examples were fragments nobody compiled.

## Decision

**An entry crate `c64`.** `c64::main!(start)`, `use c64::prelude::*`, `println!`, text
functions (`screen`), and all other crates inside it (`vic`, `sid`, `cia`, `mem`, `irq`).

- **An error screen** as the panic handler: red border, what is wrong, file and line. It
  is part of `main!`, so a program with a handler of its own (our tests) can use the
  crate, too.
- **A program may end.** Interrupts off, picture as found, back to BASIC with `READY.` below
  the text (llvm-mos's `save-basic.o` and `exit-return`, in `.cargo/config.toml`; its default
  is an endless loop).

**The short name panics, `try_` returns an `Option`**: `claim`/`try_claim`,
`alloc`/`try_alloc`. A beginner can't do anything useful with "no memory left"; the error
screen says how to get more. Messages say what is wrong and what to do. Writing over the
program, its stack or the zero page with `ram_write` and the like is refused.

**`c64-irq` installs itself** with the first `set_rasters`/`set_cia1_handler`/
`set_vic_handler`, and switches itself off when the program ends.

**Documentation is run** (`xtask/src/c64examples.rs`):

- 10 example programs in the crates' `examples/`. Each runs in x64sc for a fixed number of
  cycles, and the last picture must equal the PNG beside it in every pixel. The same PNGs
  are the pictures in `c64-rs/README.md`. `melody` is also checked for its 15 notes.
- Every code block in the docs is compiled (176 of them); whole programs exactly as printed.
- The docs are built by the PC's rustdoc (rust-mos has none) with warnings as errors:
  broken links, public items without a description.

Each check was shown to fail once on a planted mistake. Pictures are taken without warp
(`-speed 1000`): 60 runs at once on 12 cores gave 60 identical pictures. VICE records no
sound at that speed, so `melody` runs a second time with warp.

**Smaller programs.** The first bouncing ball had 23,296 bytes. Now:

| Step | `bouncing_ball` | `hello` |
|---|---|---|
| First version | 23,296 | 23,816 |
| Text as bytes, not `char`s (32 bits each) | 21,210 | 21,668 |
| `core` with `optimize_for_size` | 17,968 | 18,012 |
| Own division | 15,218 | 15,262 |
| Number formatting only where numbers are printed | 10,107 | 13,299 |
| Own `memcpy` | 9,563 | 12,755 |

The division (8, 16, 32 bits, with and without sign) and `memcpy` are 6502 assembly in
`c64-sys/asm`, for the whole program. CPU cycles, with the call, in x64sc (they vary by a
few percent with the picture's bad lines):

| | before | now |
|---|---|---|
| 40,000 / 10 (16 bits) | 1,589 | about 680 |
| 65,535 / 300 (16 bits) | 1,055 | about 570 |
| 40,000 / 10 (32 bits) | 3,054 | about 1,950 |
| 4,000,000,000 / 10 | 6,077 | about 3,550 |

## A bug this found

`two_colors` hung after an unrelated change of size. `c64_irq_vec` had come to lie at
`$41FF`, and `jmp ($41FF)` takes its high byte from `$4100` (the NMOS 6502's bug). Every
program since ADR 0040 could have been hit, depending on its size. The three vectors are
now at even addresses, which can't end in `$FF`; `irq_raster` checks that. No test had
noticed: none had the wrong size by chance.

## Alternatives

- *Everything in one crate*: the parts stay usable alone, and an expert can leave out
  `c64`.
- *`Result` instead of panics in the common case*: every first program would be full of
  `unwrap()`, with worse messages.
- *Doc tests with `cargo test --doc`*: needs rustdoc for the 6502, which rust-mos doesn't
  have.
- *`panic_immediate_abort`*: saves more, but there is no message then.
- *Strong symbols for the division*: clash with llvm-mos's `libcrt`, whose object has
  them all. Weak ones in front of it work, as long as they cover every name that would
  pull in that object.

## Limits

- All of it in x64sc only, nothing on a real C64 yet.
- `PAL_HZ` is used in `melody` and `stopwatch`: on an NTSC C64 they are 4 % too fast.
  Finding out the machine comes with a later crate.
- Text in a bitmap picture, and text from an interrupt handler, don't work (documented).
- The division check for 64 bits isn't ours: that code is compiler_builtins'.

## Addendum (2026-12-13): a sample for every entry

The owner wants a sample for each and every entry of the API. Nearly all functions had one, but
not six methods of `Joystick` and most registers, constants and types. Now all 611 entries
have one: the number of code blocks grew from 316 to 460.

`c64rs-doc-samples` keeps it so. It takes the list of entries from rustdoc's JSON, because
macros make many of them (`bitflags!`), which a search in the sources would miss. Functions,
macros, types, traits and constants need a code block of their own. Variants, flags and fields
must be named in a code block on the page of their type: 13 little samples for the 13 disk
errors would help nobody. Not counted: what a derived or implemented trait repeats, and the
methods `bitflags` gives to every set of flags. The JSON format is unstable; the toolchain is
pinned, and a crate without any entries fails the test.

`c64rs-doc-snippets` compiles all samples, but compiling isn't running. The new ones that claim
a result were run once in x64sc by hand (two programs, not kept). One was wrong: it wrote a text
file with `File::write`, which doesn't translate the characters; `writeln!` does.
