# Write programs for the Commodore 64 in Rust

This is an SDK for the C64: the computer with the blue screen that a whole generation
learned to program on. It has 64 KB of memory, a processor that runs a million cycles per
second, a graphics chip with hardware sprites, and a sound chip that people still make
music with today. You can reach all of it from here, and you don't have to know the
machine to start.

```rust
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Black);
    screen::clear();
    println!("Hello, C64!");
}
```

That is a whole program. The first two lines say that there is no operating system
below it, `c64::main!` says where it begins, and the rest reads like any other Rust.

## In five minutes

You need Rust from [rustup.rs](https://rustup.rs), [VICE](https://vice-emu.sourceforge.io) to see your program,
and the SDK: the installer from a VICEBOOT release, or from this repository `cargo install --path cargo-c64`. Then:

```sh
cargo c64 new my-game --template game
cd my-game
cargo c64 run
```

The first time, `cargo c64` downloads the compiler for the C64's processor, about 700 MB; then the game starts in
VICE. Everything about it: [your first program](../docs/sdk/en/start.md).

## The documentation

The whole documentation is a website, in English and German: every function, constant and type of the SDK with a
sample, pictures of what the samples draw, diagrams of the chips, every example with its picture (moving where the
example moves), articles on the demo effects, and pages to try things out (a sprite editor, the raster time, the
SID's envelope). In the SDK's installer it is `doc/index.html`; from this
repository, `cargo xtask c64 --site` makes it in `out/c64/site/index.html`.

The guide, readable here as well:

1. [Your first program](../docs/sdk/en/start.md): install, the templates, what `cargo c64` does.
2. [The machine](../docs/sdk/en/machine.md): processor, memory, the VIC, the SID, the CIAs, with diagrams.
3. [Graphics](../docs/sdk/en/graphics.md): text, colours, characters, sprites, pictures, drawing, scrolling.
4. [Joystick and keyboard](../docs/sdk/en/input.md).
5. [Sound and music](../docs/sdk/en/sound.md): effects, tunes written as notes, `.sid` files, the SID itself.
6. [Interrupts and the raster beam](../docs/sdk/en/interrupts.md): two colours on one screen, and more.
7. [Memory](../docs/sdk/en/memory.md): how much you have, the stack, 8 KB more, smaller programs, packed data.
8. [Disks and files](../docs/sdk/en/disks.md): load and save, the fast loader, databases.
9. [Demo effects](../docs/sdk/en/effects/index.md): fifteen articles, every cycle counted.
10. [Finding mistakes](../docs/sdk/en/debugging.md): the error screen, the monitor, tests on the C64.

## The examples

54 whole programs of about 20 to 200 lines, each with its picture next to it: start with
[hello](c64/examples/hello.rs), [bouncing_ball](c64-sys/examples/bouncing_ball.rs) and
[meteors](c64-gfx/examples/meteors.rs). In the folder of this repository:

```sh
cargo xtask c64            # all examples, as .prg files in out/c64/
cargo xtask c64 hello      # only this one
```

The folder [`acceptance`](../acceptance) has three bigger projects, as `cargo c64 new` makes them: a
[demo](../acceptance/demo/src/main.rs) in three parts on the beat of the music, the skeleton of an action
[game](../acceptance/game/src/main.rs), and a [shop](../acceptance/shop/src/main.rs) with its database on two
drives. Go into one and type `cargo c64 run`.

## Good to know

- If the program stops with a red border, read the text: it says what was wrong and
  where.
- When `start` returns, the C64 is back in BASIC. A game ends with `loop {}`, or never
  leaves its main loop.
- A small program has about 10 KB. Printing numbers adds 3 to 7 KB, the first one only.
- `u8` is fast, `u16` is fine, `u32` is slow. Numbers with decimals are slower still: `f32`
  for adding and multiplying, [`Float`](c64-kernal/src/float.rs) for roots, sines and
  printing.

## What is where

| Crate | What it does |
|---|---|
| [`c64`](c64/src/lib.rs) | The one to use. Program start, text on the screen, the error screen, demos of several parts (`demo`); all others are in it. |
| [`c64-sys`](c64-sys/src/lib.rs) | The chips: graphics (`vic`), sound (`sid`), timers and ports (`cia`), the processor (`cpu`). |
| [`c64-mem`](c64-mem/src/lib.rs) | Memory: which part is free, own characters and sprites, switching off the built-in ROMs. |
| [`c64-irq`](c64-irq/src/lib.rs) | Interrupts: functions the C64 calls at a line of the picture or many times per second. |
| [`cargo-c64`](../cargo-c64/src/lib.rs) | The tool for your PC: `cargo c64 new`, `build`, `run`, `debug`, `test` and `pack`. |
| [`c64-kernal`](c64-kernal/src/lib.rs) | Keyboard, files on disk, the clock, numbers with decimals: what the C64's ROM can do. |
| [`c64lib-common`](c64lib-common/src/lib.rs) | Characters and sprites drawn as text in your program (`shape`), pictures that take less memory (`rle`). |
| [`c64-iec`](c64-iec/src/lib.rs) | More from disk drives: directories, card indexes (relative files), single blocks, which drives there are, and programs that run inside a drive (`drive`). |
| [`c64-data`](c64-data/src/lib.rs) | Databases on one to four disks or on a RAM disk: records, sorted and searched with indexes, safe against power cuts, import and export for spreadsheets (`data`). |
| [`c64-ui`](c64-ui/src/lib.rs) | A desktop for business programs, or a text terminal in 40 or 80 columns, with menus, questions, forms and lists of a database's records, for keyboard, joystick and mouse (`ui`). |
| [`c64-sound`](c64-sound/src/lib.rs) | Tunes, written as notes, `.sid` files from music programs, and sound effects, which play by themselves while your program goes on (`sound`). |
| [`c64-gfx`](c64-gfx/src/lib.rs) | Pictures from paint programs, in the program or from disk, drawing your own, sprites as actors, and characters of your own (`gfx`). |
| [`c64-crunch`](c64-crunch/src/lib.rs) | Data packed on the PC with `cargo c64 pack`, often to half its size, and unpacked by the C64 when it is needed (`crunch`). |
| [`c64-fx`](c64-fx/src/lib.rs) | Demo effects, exact to the cycle: open borders, a sprite multiplexer for 32 sprites, FLI and AFLI pictures, FLD and line crunch, VSP and AGSP, DYCP, DYSP, a sine scroller, tech-tech, plasma, a rotozoomer, and lines and 3D for vectors (`fx`). |
| [`c64-loader`](c64-loader/src/lib.rs) | Files from a 1541, 1570 or 1571 more than twice as fast as the ROM, while interrupts go on (`loader`). |
| [`c64-expansion`](c64-expansion/src/lib.rs) | An REU or a GeoRAM: up to 16 MB more memory, found by itself, shared by name, and switched in by banks; a RAM disk, also as a drive for BASIC (`expansion`). |
| [`c64lib-copper64`](c64lib-copper64/src/copper.rs) | Colours, bars, graphics and scrolling at chosen lines of the picture, with a list (`copper`). |
| [`c64lib-text`](c64lib-text/src/lib.rs) | Worlds much bigger than the screen, made of small pictures, that scroll in all directions (`tiles`). |

Everything in the documentation is tested: each code block compiles, each example and
each template runs in VICE, and its picture must be the one the documentation shows. Nothing has been tried on a real
C64 yet.

Licence: MIT or Apache-2.0, as you like. Your programs are yours. The packer in `cargo-c64` is a translation of
Einar Saukas' ZX0 compressor and keeps its BSD-3 licence (`cargo-c64/LICENSE-ZX0`); `c64-crunch` unpacks the ZX0 format.
