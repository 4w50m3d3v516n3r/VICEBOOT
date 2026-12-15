# ADR 0060: S8: effects, a loader and a cruncher: order, and what we write ourselves

Status: accepted (2026-12-15)

## The question

S8 (SPEC §6) brings three crates: `c64-fx` (demo effects, each with `docs/effects/<name>.md`), `c64-loader` (loading
while effects run) and `c64-crunch` (packed data, unpacked by the C64; packing in `cargo c64 build`). The acceptance of
Step 2 needs from them: a demo with stable raster, sprite multiplexer, open borders, an FLI picture loaded by an IRQ
loader, and music. Questions: in which order, and do we take existing loaders and crunchers or write our own?

What exists, with its license (read in the sources themselves, `docs/resources.md`, 2026-12-15):

| | License | What it would mean here |
|---|---|---|
| ZX0 (Einar Saukas) | BSD-3 (compressor); decompressors free, credit in the documentation | small format (3 kinds of blocks), small and fast 6502 decompressors exist |
| Exomizer | zlib-style | best ratio, slower decrunching, a C tool |
| TSCrunch | Apache-2.0 | fastest decrunching, worse ratio, a Python tool |
| Bitfire (bboxy) | BSD-3 | an IRQ loader with its own disk layout, ACME assembler, own packer (`dali`, ZX0 format) |
| Spindle 3.1 (lft) | MIT | loader + linker for trackmos, own disk layout, own build tools |
| Sparkle 2, Krill's loader | no license stated | reading only |

## Decision

**Order**: `c64-crunch` first (small, clear, needed by the loader and the demo), then `c64-loader`, then the effects
(borders, raster bars, multiplexer, FLI, ...), then the demo framework.

**Cruncher: the ZX0 format**, written by us in two halves:
- packing on the PC in `cargo-c64` (`src/zx0.rs`): the optimal parser of the reference compressor, translated to Rust
  under its BSD-3 license (notice in the file and in the third-party notices). A host test packs and unpacks many kinds
  of data with our own unpacker; the C64 tests unpack with the 6502 code, written separately from the format
  description. Compared once with the reference program (owner's permission to build and run it, 2026-12-15): on two
  programs of 47 and 46 KB, one of 13 KB, a SID tune and 35 KB of text, the output is the same byte for byte.
- unpacking on the C64: our own 6502 code in `c64-crunch/asm`, written from the format description, with cycle counts.
  ZX0 is credited in the crate's documentation, as its author asks.
- Data with a 2-byte header (the unpacked length) so that `unpack(&packed, &mut buffer)` can be safe; `cargo c64 pack`
  makes such files; `cargo c64 build --crunch` packs the whole program into a self-unpacking one.
- Exomizer and TSCrunch: not now. Selectable as SPEC §6 lists them, when a program needs their ratio or speed; both
  licenses would allow it.

**Loader: our own**, not Bitfire or Spindle. Both are good and licensed openly, but each brings its own assembler, its
own disk layout and its own build tools, and they are made for demos that are linked into one disk image. Ours has to
work with the files of a normal disk (written by `cargo c64` or by the 1541 itself, readable with `LOAD` as well), with
the llvm-mos assembler, and with the tests that run on VICE's exact 1541. The plan, to be decided in its own ADR: drive
code that reads sectors through the DOS's job queue and sends each byte two bits at a time, clocked by the C64, so that
interrupts and bad lines can pause the C64 at any moment without losing a bit. Slower than Bitfire, but never wrong.
If it proves too slow for the demo, Bitfire (BSD-3) is the way out.

**Effects**: our own, from Bauer's VIC-II article, Cadaver's multiplexer article and the VIC-II's behaviour in VICE
(exact x64sc); no code is copied from sources without a license (Codebase64, Sparkle, Krill).

## Consequences

- One more format to support in the long run, but a common one: data packed by other ZX0 packers (v2, forward) unpacks
  with ours too.
- The loader is a large piece of work with real risk (drive code, timing on PAL and NTSC, drive ROM versions). Its tests
  run on VICE's exact 1541 and on other drive kinds where VICE has them; a real 1541 stays an owner check.
