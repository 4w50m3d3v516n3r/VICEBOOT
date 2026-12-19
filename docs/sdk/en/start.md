# Your first program

Five minutes from nothing to a game of your own on the C64's screen.

## What you need

- Linux or Windows (64-bit), or Windows' **WSL2** (Linux inside Windows);
- **Rust** from [rustup.rs](https://rustup.rs). On Windows its installer also offers Microsoft's C++ build tools,
  which Rust needs there: say yes;
- **VICE**, the C64 emulator, from [vice-emu.sourceforge.io](https://vice-emu.sourceforge.io), to see your program
  run. VICE for Windows is fine, also from WSL2;
- **the SDK**: the installer from a VICEBOOT release, `c64-sdk-<version>-windows-setup.exe` or
  `c64-sdk-<version>-linux-setup`. It puts everything for you alone into one folder (Windows
  `%LOCALAPPDATA%\Programs\c64-sdk`, Linux `~/.local/share/c64-sdk`), makes `cargo c64` work, and takes it all away
  again with `uninstall` in that folder. Or, from this repository, install the tool yourself:

```sh
cargo install --path cargo-c64
```

## Make a program, and start it

Anywhere you like:

```sh
cargo c64 new my-game --template game
cd my-game
cargo c64 run
```

The first time, `cargo c64` downloads the compiler for the C64's processor, about 700 MB:
[rust-mos-sync](https://github.com/4w50m3d3v516n3r/rust-mos-sync) (Rust 1.100 for the 6502) and the
[llvm-mos SDK](https://github.com/llvm-mos/llvm-mos-sdk). That takes a few minutes, once. Then it builds your game
into `target/c64/my-game.prg` and starts it in VICE.

If it doesn't find VICE, tell it where it is: in PowerShell `$env:C64_VICE="C:\vice\bin\x64sc.exe"`, under Linux or
WSL2 `export C64_VICE=/mnt/c/vice/bin/x64sc.exe`.

A `.prg` file is a C64 program. You can drop it onto VICE's window, or give it to friends; on a real C64 you load it
from a disk or an SD card adapter and type `RUN`.

## Four templates

Each is a complete program in one file, `src/main.rs`, made to be changed:

| | |
|---|---|
| ![hello](../../../cargo-c64/templates/hello/picture.png) | **[hello](../../../cargo-c64/templates/hello/main.rs)**: text, colours and the keyboard. What you get without `--template`. |
| ![demo](../../../cargo-c64/templates/demo/picture.png) | **[demo](../../../cargo-c64/templates/demo/main.rs)**: colour bars, sprites, a running text and a tune. Put your own text in first. |
| ![game](../../../cargo-c64/templates/game/picture.png) | **[game](../../../cargo-c64/templates/game/main.rs)**: catch the apples, with the joystick or the cursor keys. |
| ![app](../../../cargo-c64/templates/app/picture.png) | **[app](../../../cargo-c64/templates/app/main.rs)**: a list of notes that stays on the disk. |

Change something small first: a colour, a speed, a text. Then `cargo c64 run` again.

## What `build` shows you

`cargo c64 build` makes the program without starting it, and shows where it is in the C64's memory:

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

That is the whole C64, all 64 KB of it, and your place in it. The [memory page](memory.md) explains each line, and
what to do when a program gets too big.

## Everything `cargo c64` does

| Command | What it does |
|---|---|
| `cargo c64 new <name>` | A new program in a folder of that name; `--template hello`, `demo`, `game` or `app`. |
| `cargo c64 build` | Compiles it: `target/c64/<name>.prg`, and shows its memory. `--d64` also makes a disk with it and its files ([disks](disks.md)); `--small` makes it as small as possible ([memory](memory.md#a-smaller-program)). |
| `cargo c64 run` | Builds it and starts it in VICE; with `--target <address>` on a VICEBOOT machine (below). |
| `cargo c64 debug` | Starts it and stops in VICE's monitor where it calls [`breakpoint`] ([finding mistakes](debugging.md)). |
| `cargo c64 test` | Runs the tests in `tests/` on a C64 ([finding mistakes](debugging.md#tests-that-run-on-the-c64)). |
| `cargo c64 pack <file>` | Packs a file of data for [`crunch`] ([memory](memory.md#packed-data)). |

`--example <name>` builds or runs an example of the package instead of its program, `-p <package>` chooses the
package where there are several.

## The examples of this SDK

In the folder of this repository:

```sh
cargo xtask c64            # all 54 examples, as .prg files in out/c64/
cargo xtask c64 hello      # only this one
cargo xtask c64 --site     # this documentation: out/c64/site/index.html
```

Each example has a page here, with its picture and its whole source: [the examples](@/examples/index.html). Three
bigger projects, as `cargo c64 new` makes them, are in the folder `acceptance/` of the repository: a demo in three
parts, the skeleton of an action game, and a shop with its database on two disks. Go into one and type
`cargo c64 run`.

## On a VICEBOOT machine

Do you have a PC that starts as a C64, with VICEBOOT? Send your program there:

```sh
cargo c64 run --target 192.168.1.50
```

The machine shows its address in its menu (F12) under Network. The C64 is switched off and on, and your program
starts a few seconds later. If `Cargo.toml` names files for the disk, the whole disk goes over and lands in drive 8,
while the program goes straight into memory: a real C64 would need a minute and a half to load 40 KB. With `--d64`
it is loaded from the disk instead, as on a C64. What your program saves on a disk lives only in the PC's memory: it
is gone when the next disk comes or the PC is switched off.

This uses VICE's "binary monitor", a remote control **without a password**: whoever is in your network can use it.
You can switch it off in the same menu.
