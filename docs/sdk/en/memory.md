# Memory

64 KB sounds like nothing today, and it is plenty for a game, a demo or a database, if you know where it goes. This
page shows how much your program has, how to see where it went, and how to get more.

## How much do I have?

Your program, its variables and its stack share 50 KB, from `$0801` to `$CFFF`
([the memory map](machine.md#memory)). `cargo c64 build` shows how they are shared out:

```text
Memory:
  $0801-$4F75  18,293  your program, with its texts and tables
  $4F76-$500A     149  variables
  $500B-$CBFF  31,733  free (mem::claim gives you some of it)
  $CC00-$CFFF   1,024  stack: the local variables of your functions
  $D000-$DFFF   4,096  the chips: picture, sound, keyboard
  $E000-$FFFF   8,192  KERNAL: the C64's built-in routines
  Stack: up to 279 bytes deep; the largest local variables on that way: my_game::start 66, core::fmt::num::imp::fmt_u32 49, core::fmt::write 29
  Zero page (the fastest memory): 0 of 110 bytes used

What takes the space (bytes):
   6,566  ########################  core: Rust's core: printing numbers, error messages
   3,495  #############             my_game: your code, with the small functions it uses
```

A small program has about 10 KB. Printing numbers adds 3 to 7 KB, the first one only. The second list shows where
the bytes go, by crate. The program itself can ask too: [`mem::free_low`] gives the free bytes, [`mem::report`]
prints the whole map.

## The stack

The stack is where your functions keep their local variables while they run. It begins at `$CFFF` and grows down,
towards your variables, and nothing on the C64 stops it there. So `build` looks through the finished program,
follows every call from the start, and adds up the local variables along the deepest way: 279 bytes in the list
above. If that way could reach your variables, or the memory that [`mem::claim`] gives, it warns before the program
ever runs, and names the functions with the largest local variables.

A big array inside a function is the usual cause. In a `static` the linker counts it, and says so if it doesn't
fit:

```rust
static mut LEVEL: [u8; 2000] = [0; 2000]; // counted by the linker, not on the stack
```

1 KB stays free for the stack ([`mem::STACK_RESERVE`]); a program that needs less can say so with
`c64::main!(start, stack_reserve = 768)`, and one that needs the room at `$C000` with `stack_top = 0xC000`
([`c64::main!`]).

## Big tables and buffers

[`mem::claim`] gives you a piece of the free memory, for as long as the program runs:

```rust
let level: &mut [u8] = mem::claim(2000).into_slice(0); // 2000 bytes, all 0
level[0] = 1;
```

- [`mem::Arena`]: many small things that are all thrown away together, for example everything of one level;
- [`mem::Heap`]: if you want Rust's `Vec`, `Box` and `String`;
- [`zero_page!`]: a few variables in the fastest memory the C64 has.

[free_memory](../../../c64-rs/c64-mem/examples/free_memory.rs) shows how much there is, and shares it out.

## 8 KB more: without the KERNAL

The KERNAL, the C64's built-in operating system, is 8 KB of ROM at `$E000`, and under it is RAM. A game that reads
the joystick itself can do without it. Then `$E000` to `$FFF9` is yours: [`mem::claim_under_kernal`] gives it, and
[`mem::under_kernal!`] puts functions and tables there:

```rust
#![no_std]
#![no_main]

use c64::prelude::*;

mem::prepare!(mem::Config::Io); // without the KERNAL, outside of any function
c64::main!(start);

mem::under_kernal! {
    static ROAD: [u8; 8] = *b"--/  \\--";

    fn draw_road() {
        for c in &ROAD {
            print!("{}", *c as char);
        }
    }
}

fn start() {
    draw_road();
}
```

What you give up: the keyboard through the KERNAL, files and its clock. When the program ends, everything is as
before. With [`kernal`] you can have both: it brings the KERNAL back for as long as a call takes.
[title_under_kernal](../../../c64-rs/c64-mem/examples/title_under_kernal.rs) keeps a title picture there.

The 4 KB under the chips at `$D000` are RAM too: [`mem::with`] switches the chips away for the length of one
function call, and [`mem::ram_copy_in`] and [`mem::ram_copy_out`] reach them, and the RAM under the KERNAL, from
anywhere.

## Megabytes more: an REU or a GeoRAM

The C64's 64 KB can't grow, but a cartridge in the port at the back brings much more: an **REU** (Commodore's 1700,
1764 and 1750 had 128 to 512 KB; today's up to 16 MB) or a **GeoRAM** (512 KB, clones up to 4 MB). The processor
doesn't see that memory directly: [`expansion`] brings bytes in and out, with one API for both.

```rust
let Some(mut found) = expansion::find() else {
    println!("No REU or GeoRAM here.");
    return;
};
let Ok(screens) = found.claim("screens", 4096) else {
    println!("The expansion is full.");
    return;
};
screens.stash(0, 0x0400, 1000); // the text screen, put away
screens.fetch(0, 0x0400, 1000); // and back
```

[`expansion::Expansion::claim`] gives your program a part by name. Nobody else gets that part, and your program gets
it back after a reset, as long as the power stays on.

**An REU copies by itself**, one byte a cycle: a whole text screen comes back in about 2,000 cycles. **A GeoRAM** shows
256 bytes at a time at `$DE00`, and the processor copies them, about 16 cycles a byte. That is slower, but still
thousands of times faster than a disk.

- [`expansion::Region::write`] and [`expansion::Region::read`] put Rust data there.
- [`expansion::Records`] keeps thousands of values by number.
- [`expansion::Banks`] switches parts of it into a window of the C64's memory.
- [`ui`] keeps what its windows cover there.
- A [RAM disk](disks.md#a-ram-disk) can live there too.

[screens](../../../c64-rs/c64-expansion/examples/screens.rs) keeps four screens and shows them in turn. In VICE, start
it with `-reu -reusize 512` or `-georam -georamsize 512`.

## A smaller program

When something goes wrong, your program tells you what, and in which line ([finding mistakes](debugging.md)). The
texts for that travel along in it. Once it works, build it without them:

```sh
cargo c64 build --small
```

A program with a form becomes 13 KB smaller: 24 KB instead of 37. `cargo c64` also looks for pieces of code that
come more than once and keeps one of each, which makes the program a little slower. All checks stay: if something
goes wrong after all, the program stops and shows the address (`THE PROGRAM STOPPED AT $0889.`). Build it without
`--small` and do the same again, and you read the reason.

A program that fits only that way says so in its `Cargo.toml`, and every `cargo c64` command builds it small:

```toml
[package.metadata.c64]
small = true
```

## Packed data

Pictures, levels and long texts often need half the room when they are packed:

```sh
cargo c64 pack data/title.koa
data/title.koa.packed: 4,812 instead of 10,003 bytes (48%)
```

The program carries the packed file, and unpacks it when it needs it, into memory it claims:

```text
static TITLE: Packed = Packed::new(include_bytes!("../data/title.koa.packed"));

let room = mem::claim(TITLE.unpacked_len() as u16).into_slice(0);
Picture::new(TITLE.unpack(room)).show();
```

[small_sunset](../../../c64-rs/c64-crunch/examples/small_sunset.rs) does it: 763 bytes in the program instead of
10,003. [`crunch`] has the details; the format is ZX0, which unpacks in 17 to 99 cycles a byte, measured. Data that stays on
the disk until it is needed takes no room at all: [disks](disks.md).
