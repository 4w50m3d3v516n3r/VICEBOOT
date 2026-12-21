# Write programs for the Commodore 64 in Rust

The C64 is the computer with the blue screen that a whole generation learned to program on: 64 KB of memory,
a processor that does about a million steps a second, a graphics chip with hardware sprites, and a sound chip that
musicians still write for today. This SDK lets you reach all of it from Rust, and you don't have to know the
machine to start:

```rust,picture
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

fn start() {
    vic::BORDER.write(Color::Black);
    screen::clear();
    println!("Hello, C64!");
    loop {}
}
```

That is a whole program. `#![no_std]` and `#![no_main]` say that there is no operating system below it,
[`c64::main!`] names the function where it begins, and the rest reads like any other Rust. The picture next
to it is not drawn by hand: the documentation's build runs every program marked as a picture in a C64 emulator,
and compares what it draws with what you see here.

## Where to begin

1. **[Your first program](start.md)**: install the SDK, make a game from a template, and start it. Five minutes.
2. **[The machine](machine.md)**: what is inside the C64, with pictures. Everything else builds on it.
3. Then what you want to make:
   - **[Graphics](graphics.md)**: text, colours, your own characters, sprites, pictures;
   - **[Joystick and keyboard](input.md)**;
   - **[Sound and music](sound.md)**;
   - **[Interrupts and the raster beam](interrupts.md)**: the trick behind nearly every game and demo;
   - **[Memory](memory.md)**: how much there is, and how to get more;
   - **[Disks and files](disks.md)**: loading, saving, databases, loading fast;
   - **[Demo effects](effects/index.md)**: what the VIC can do beyond its manual, with every cycle counted;
   - **[Finding mistakes](debugging.md)**: the error screen, the monitor, and tests that run on the C64.
4. **[The examples](@/examples/index.html)**: 54 whole programs, each with its picture, from
   "hello" to a rotozoomer. Read them, change them.
5. **The API reference**, on the left: every function, type and constant, each with what it does, how, and a
   sample.

## What you can make

| | |
|---|---|
| ![meteors](../../../c64-rs/c64-gfx/examples/meteors.png) | **Games**: sprites, scrolling worlds of tiles, sound effects, joystick and keyboard. [meteors](../../../c64-rs/c64-gfx/examples/meteors.rs) is a small whole game; `cargo c64 new --template game` gives you another to change. |
| ![tech_tech](../../../c64-rs/c64-fx/examples/tech_tech.png) | **Demos**: raster bars, open borders, 32 sprites, FLI pictures, scrollers, plasma, vectors, and a framework of parts that follow the music ([`demo`](../../../c64-rs/c64/src/demo.rs)). |
| ![shop](../../../c64-rs/c64-ui/examples/shop.png) | **Programs that mean business**: a desktop with menus, forms and lists, or a text terminal in 40 or 80 columns ([`ui`](../../../c64-rs/c64-ui/src/lib.rs)), and databases on one to four disks that survive a power cut, or on a RAM disk ([`data`](../../../c64-rs/c64-data/src/lib.rs)). |

## What is where

You use one crate, `c64`, and `use c64::prelude::*;` gives you the rest under short names:

| Name | Crate | What it does |
|---|---|---|
| [`screen`], [`println!`](c64::println), [`demo`] | [`c64`](../../../c64-rs/c64/src/lib.rs) | The program's start, text on the screen, the error screen, demos of several parts. |
| [`vic`], [`sid`], [`cia`] | [`c64_sys`](../../../c64-rs/c64-sys/src/lib.rs) | The chips: graphics, sound, timers and ports, the processor. |
| [`mem`] | [`c64_mem`](../../../c64-rs/c64-mem/src/lib.rs) | Memory: what is free, where the picture's data goes, switching off the ROMs. |
| [`irq`] | [`c64_irq`](../../../c64-rs/c64-irq/src/lib.rs) | Interrupts: functions the C64 calls at a line of the picture, or many times a second. |
| [`file`], [`keyboard`], [`clock`], [`Float`] | [`c64_kernal`](../../../c64-rs/c64-kernal/src/lib.rs) | What the C64's ROM can do: files, the keyboard, the clock, numbers with decimals. |
| [`gfx`] | [`c64_gfx`](../../../c64-rs/c64-gfx/src/lib.rs) | Pictures from paint programs, drawing, sprites as actors, characters of your own. |
| [`sound`] | [`c64_sound`](../../../c64-rs/c64-sound/src/lib.rs) | Tunes written as notes, `.sid` files, sound effects; they play by themselves. |
| [`shape`], [`rle`] | [`c64lib_common`](../../../c64-rs/c64lib-common/src/lib.rs) | Characters and sprites drawn as text in your program; pictures that take less memory. |
| [`copper`] | [`c64lib_copper64`](../../../c64-rs/c64lib-copper64/src/lib.rs) | Colours, bars and scrolling at chosen lines of the picture, from a list. |
| [`tiles`] | [`c64lib_text`](../../../c64-rs/c64lib-text/src/lib.rs) | Worlds much bigger than the screen, made of small pictures, that scroll in every direction. |
| [`fx`] | [`c64_fx`](../../../c64-rs/c64-fx/src/lib.rs) | Demo effects, exact to the cycle. |
| [`crunch`] | [`c64_crunch`](../../../c64-rs/c64-crunch/src/lib.rs) | Data packed on the PC (`cargo c64 pack`), unpacked when the program needs it. |
| [`loader`] | [`c64_loader`](../../../c64-rs/c64-loader/src/lib.rs) | Files from a 1541 more than twice as fast as the ROM loads them, while interrupts go on. |
| [`drive`] | [`c64_iec`](../../../c64-rs/c64-iec/src/lib.rs) | More from disk drives: directories, relative files, single blocks, programs inside the drive. |
| [`data`] | [`c64_data`](../../../c64-rs/c64-data/src/lib.rs) | Databases: records, indexes, safe against power cuts, import and export. |
| [`ui`] | [`c64_ui`](../../../c64-rs/c64-ui/src/lib.rs) | A desktop, or a text terminal in 40 or 80 columns: menus, questions, forms, lists; keyboard, joystick and mouse. |
| [`expansion`] | [`c64_expansion`](../../../c64-rs/c64-expansion/src/lib.rs) | An REU or a GeoRAM: up to 16 MB more, shared by name, switched in by banks; a RAM disk, also as a drive for BASIC. |

On your PC, the tool [`cargo c64`](start.md) makes, builds, starts, debugs, tests and packs.

## Good to know

- Everything in this documentation is tested: each code block compiles, each example and each template runs in
  the emulator, and each picture is the one the program draws today. Nothing has been tried on a real C64 yet.
- If a program stops with a red border, read the text: it says what was wrong, and in which line.
- When `start` returns, the C64 goes back to BASIC. A game ends with `loop {}`, or never leaves its main loop.
- `u8` is fast, `u16` is fine, `u32` is slow. Numbers with decimals are slower still: `f32` for adding and
  multiplying, [`Float`] for roots, sines and printing.

Licence: MIT or Apache-2.0, as you like. Your programs are yours. The packer in `cargo-c64` is a translation of
Einar Saukas' ZX0 compressor and keeps its BSD-3 licence; `c64-crunch` unpacks the ZX0 format.
