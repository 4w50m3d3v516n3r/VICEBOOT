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

## Your first program, in five minutes

You need:

- Linux or Windows (64-bit), or Windows' **WSL2** (Linux inside Windows);
- **Rust** from [rustup.rs](https://rustup.rs). On Windows its installer also offers Microsoft's
  C++ build tools, which Rust needs there: say yes;
- the SDK: the installer from a VICEBOOT release, `c64-sdk-<version>-windows-setup.exe` or
  `c64-sdk-<version>-linux-setup`. It puts everything for you alone into one folder (Windows
  `%LOCALAPPDATA%\Programs\c64-sdk`, Linux `~/.local/share/c64-sdk`), makes `cargo c64` work, and
  takes it all away again with `uninstall` in that folder. Or, from this repository, go into its
  folder and install the tool:

```sh
cargo install --path cargo-c64
```

Now make a program, anywhere you like:

```sh
cargo c64 new my-game --template game
cd my-game
cargo c64 run
```

This builds the game and starts it in [VICE](https://vice-emu.sourceforge.io), the C64 emulator,
if you have it; VICE for Windows is fine, also from WSL2. If the tool doesn't find it, tell it
the place: in PowerShell `$env:C64_VICE="C:\vice\bin\x64sc.exe"`, under Linux or WSL2
`export C64_VICE=/mnt/c/vice/bin/x64sc.exe`.

The first time, it downloads the compiler for the C64's processor, about 700 MB
([rust-mos-sync](https://github.com/4w50m3d3v516n3r/rust-mos-sync), Rust 1.100 for the 6502, and
the [llvm-mos SDK](https://github.com/llvm-mos/llvm-mos-sdk)); that takes a few minutes, once.
Your program is then in `target/c64/my-game.prg`.

A `.prg` file is a C64 program. You can also drop it onto VICE's window, or give it to
friends. On a real C64 you load it from a disk or an SD card adapter and type `RUN`.
`cargo c64 build` makes the file without starting it.

There are four templates to begin with. Each is a complete program in one file,
`src/main.rs`, made to be changed:

| | |
|---|---|
| ![hello](../cargo-c64/templates/hello/picture.png) | **[hello](../cargo-c64/templates/hello/main.rs)**: text, colours and the keyboard. What you get without `--template`. |
| ![demo](../cargo-c64/templates/demo/picture.png) | **[demo](../cargo-c64/templates/demo/main.rs)**: colour bars, sprites, a running text and a tune. Put your own text in first. |
| ![game](../cargo-c64/templates/game/picture.png) | **[game](../cargo-c64/templates/game/main.rs)**: catch the apples, with the joystick or the cursor keys. |
| ![app](../cargo-c64/templates/app/picture.png) | **[app](../cargo-c64/templates/app/main.rs)**: a list of notes that stays on the disk. |

### What `build` shows you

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

That is the whole C64, all 64 KB of it, and your place in it. If a program gets too big, the
tool says so, and the second list shows where to look.

**The stack** is where your functions keep their local variables while they run. It begins at
`$CFFF` and grows down, towards your variables, and nothing on the C64 stops it there. So `build`
looks through the finished program, follows every call from the start, and adds up the local
variables along the deepest way: here 279 bytes. If that way could reach your variables (or the
memory that `mem::claim` gives), it warns before the program ever runs, and names the functions
with the largest local variables. A big array inside a function is the usual cause; in a `static`
the linker counts it, and says so if it doesn't fit.

**Not enough?** Under the KERNAL, the C64's built-in routines, lie another 8 KB of memory. A game
that switches the KERNAL off can put tables and functions there:

```rust
#![no_std]
#![no_main]

use c64::prelude::*;

mem::prepare!(mem::Config::Io); // without the KERNAL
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

Everything else works as before; [title_under_kernal](c64-mem/examples/title_under_kernal.rs) is
a bigger program that does it.

### A smaller program

When something is wrong, your program tells you what, and in which line. The texts for that travel
along in it. Once your program works, build it without them:

```sh
cargo c64 build --small
```

A program with a form becomes 13 KB smaller, 24 KB instead of 37. `cargo c64` also looks for pieces of
code that come more than once and keeps only one of each, which makes the program a little slower.
All checks stay: if something goes wrong after all, the
program stops and shows the address (`THE PROGRAM STOPPED AT $0889.`). Build it without `--small`
and do the same again, and you read the reason.

A program that fits only that way says so in its `Cargo.toml`, and every `cargo c64` command builds it
small:

```toml
[package.metadata.c64]
small = true
```

### Packed data

Pictures, levels and long texts often need half the room when they are packed:

```sh
cargo c64 pack data/title.koa
data/title.koa.packed: 4,812 instead of 10,003 bytes (48%)
```

The program carries the packed file and unpacks it when it needs it:

```text
use c64::prelude::*;

c64::main!(start);

static TITLE: Packed = Packed::new(include_bytes!("../data/title.koa.packed"));

fn start() {
    let room = mem::claim(TITLE.unpacked_len() as u16).into_slice(0);
    Picture::new(TITLE.unpack(room)).show();
}
```

The example [`small_sunset`](c64-crunch/examples/small_sunset.rs) does that, and [`crunch`](c64-crunch/src/lib.rs)
tells more.

### Loading fast

`file::load` asks the drive for a file as the C64's ROM does, at about 360 bytes per second, and
nothing else runs while it waits. A game between two levels or a demo between two parts wants
more: [`loader`](c64-loader/src/lib.rs) puts a small program of its own into the 1541 and loads
more than twice as fast, while your interrupts go on playing music and moving the picture:

```text
let mut loader = Loader::install()?;
let level = loader.load("level2", &mut room)?;
```

The example [`fast_picture`](c64-loader/examples/fast_picture.rs) loads a picture with stripes in
the border.

### Demo effects

The VIC-II can do more than its makers wrote into the manual. [`fx`](c64-fx/src/lib.rs) has the
tricks of demos, exact to the clock cycle and as entries of a raster table, so that they run beside
your music and your other interrupts:

```text
static TABLE: [Raster; 1] = [fx::open_borders(40)]; // sprites in the border, all around
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

And 32 sprites where the VIC has 8: `fx::Multiplexer` sorts them from top to bottom and moves each of
the VIC's sprites further down as soon as it has drawn one.

And colours for every line instead of every eighth: `fx::Fli` shows FLI and AFLI pictures, the files
of the classic editors. The picture needs all of `$C000` to `$DFFF`, so its program starts the stack
lower:

```text
c64::main!(start, stack_top = 0xC000);
static TABLE: [Raster; 1] = [fx::fli()];
fx::Fli::new(file).show();
```

And rows of text that move without moving a byte: `fx::fld` opens a gap in which the VIC begins no
row, `fx::line_crunch` squeezes rows into one line each.

```text
static TABLE: [Raster; 2] = [fx::fld(51, 20), copper::scroll_y(258, 3)];
```

And the screen begun anywhere in its 1024 characters, to scroll in every direction without copying it:
`fx::vsp` moves it sideways, `fx::agsp` combines a gap, a crunch and VSP. On some C64s VSP corrupts
memory ([why, and what demos do about it](../docs/effects/vsp.md)).

```text
static TABLE: [Raster; 1] = [fx::agsp(517, 1)];
```

And a scroll text whose letters each stand at their own height, drawn into a character set:

```text
let mut dycp = fx::Dycp::new(0xA000, 6, 0x8000);
fx::sample(&WAVE, phase, 8, &mut heights);
dycp.draw(text, &heights);
```

Or every column of dots at its own height, the letters bending along the wave, 25 pictures a second:

```text
let mut scroller = fx::SineScroller::new([0xA000, 0xA800], 6, 0x8000, &WAVE, MESSAGE, area);
scroller.draw(text, phase);
VideoLayout::text(SCREEN, scroller.flip()).apply();
```

Or a logo whose every line sways to the side on its own, 0 to 63 dots, with up to 8 character sets:

```text
static LIST: Copper<1> = Copper::new([fx::tech_tech(115, 64)]);
tech.show(&FONT, &LOGO, 24, 8, 5);
tech.set(&places); // one place per line, once a picture
```

Or a plasma: clouds of colour over the whole screen, 11 cycles a cell, written by code made for the area:

```text
let mut plasma = fx::Plasma::new(SCREEN, 40, 25, None, AREA);
fx::sample(&WAVE, a, 5, &mut plasma.xs()[..56]);
plasma.draw(t);
```

Or a rotozoomer: a tile of 16 × 16 texels, turned and scaled under the screen, a texel per cell:

```text
let mut roto = fx::Rotozoomer::new(SCREEN + 3 * 40, 40, 18, AREA);
roto.texture().copy_from_slice(&TILE);
roto.draw(angle, step, 0x80, 0x80);
```

Or vectors: lines in a canvas of characters, 10.5 cycles a dot when flat, 3D and hidden faces from tables of
squares:

```text
let mut canvas = fx::Lines::new(0x8800, 14, 14);
VIEW.project(&fx::Matrix::turn(a, b, 0), &CUBE, &mut points);
let shown = fx::facing(&points, &FACES); // a bit for each face that looks at the eye
canvas.clear();
canvas.edges(&points, edges_of(shown));
```

Or sprites at any height through the side borders, in a band of 160 lines:

```text
static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);
```

How each trick works, with every cycle counted, is in [`docs/effects`](../docs/effects/borders.md)
([borders](../docs/effects/borders.md), [multiplexer](../docs/effects/multiplexer.md),
[FLI](../docs/effects/fli.md), [FLD and line crunch](../docs/effects/fld.md), [VSP](../docs/effects/vsp.md),
[AGSP](../docs/effects/agsp.md), [DYCP](../docs/effects/dycp.md), [DYSP](../docs/effects/dysp.md), [sine scroller](../docs/effects/sine.md),
[tech-tech](../docs/effects/techtech.md), [plasma](../docs/effects/plasma.md), [rotozoomer](../docs/effects/rotozoomer.md), [vectors](../docs/effects/lines.md)); the classic scrolling of
`tiles::View`, by copying, in
[scrolling](../docs/effects/scrolling.md).

And a whole demo: parts that follow one another on the beat of the music, the next one loading while
the one before still shows ([demo](../docs/effects/demo.md)):

```text
demo::run(
    &mut [demo::Step::new(&mut bars, Until::Music(900)), demo::Step::new(&mut picture, Until::Music(1500))],
    Some(&mut loader),
);
```

### A disk

`cargo c64 build --d64` also makes `target/c64/my-game.d64`: a floppy disk with your program on
it. More files (levels, pictures, music) go on it when you name them in `Cargo.toml`:

```toml
[[package.metadata.c64.files]]
path = "data/level1.bin"   # on your PC
name = "level1"            # on the disk
```

The program reads it with `file::load("level1", &mut buffer)`. For a text that it reads line by
line with `File::open`, add `type = "text"`: the C64 has its own codes for letters, and the
tool translates.

One file can also become several: `part = [0x2502, 0x4442]` puts only those bytes of it on the
disk (from the first number up to the second). A demo loads the 8,000 dots of an FLI picture
that way straight to where the VIC shows them, and needs room for only the rest
(`fx::Fli::without_dots`).

A program for two drives (a database with its indexes on a second disk, say) gets a disk for
drive 9 like this; `drive = 9` on a file puts it there:

```toml
[[package.metadata.c64.disks]]
drive = 9                  # 9 to 11
disk-name = "my indexes"   # otherwise the name of the first disk
```

`cargo c64 build --d64` then writes `my-game-9.d64` as well, and `cargo c64 run` puts each disk
into its drive, a 1541 each, in VICE on your PC and on a VICEBOOT machine. The project
`acceptance/shop` in this repository works that way.

### Looking inside

What is my program doing there? Write `breakpoint();` into a line that interests you, and start
the program with

```sh
cargo c64 debug
```

When the program comes to that line, it stops, and VICE opens its monitor: a window in which
you see every register and every byte of the C64. `x` lets it go on, `z` executes a single
instruction of the processor, `shl` lists your functions and variables by name. Without a
`breakpoint()` it stops at the beginning.

For a [VICEBOOT machine](#on-a-viceboot-machine), add `--target` and its address. Then you type
here in the terminal. This program counts points in a `static` called `SCORE`:

```text
c64::breakpoint() was called
PC $0B43  A $00  X $64  Y $00  SP $F2  ........  raster line 296
main+269:
  $0B43  A0 00     LDY #$00
> m SCORE
  $0022  64 00
  = 100
> w SCORE
Stop 2: SCORE ($0022) when it is written to
> c
Stop: SCORE ($0022) when it is written to
```

`h` shows all commands. Two things to know:

- The compiler builds small functions into those that call them; `start` becomes a part of
  `main`. With `#[inline(never)]` in the line above, a function keeps its name.
- Variables inside of functions are mostly in registers and have no name in the memory. A
  `static` has one. Or print the value, which is often the fastest way.

### Tests that run on the C64

A test tells you at once when a change breaks something that worked yesterday. Make the first one
with

```sh
cargo c64 test --new rules
cargo c64 test
```

```text
rules (16,904 bytes)
  the_c64_can_count ... ok
rules: passed

Passed: 1 of 1 test programs.
```

That was a whole C64: switched on, program loaded, tests run, switched off, in two or three
seconds. The tests are in `tests/rules.rs`, a list of small functions:

```rust
#![no_std]
#![no_main]

fn the_c64_can_count() {
    assert_eq!(40 + 2, 42);
}

fn clear_puts_the_cursor_into_the_corner() {
    c64::screen::clear();
    assert_eq!(c64::screen::cursor(), (0, 0));
}

// Every test has to be in this list.
c64_test::tests!(the_c64_can_count, clear_puts_the_cursor_into_the_corner);
```

To test functions of your own, put them into `src/lib.rs` (its first line: `#![no_std]`) and
make them `pub`. Then `src/main.rs` and the tests can both use them, as `my_game::...`. A test
can also look at what reached the sound chip or the disk: see
[`c64-test`](c64-test/src/lib.rs).

With `--target` and an address the tests run on a VICEBOOT machine.

### On a VICEBOOT machine

Do you have a PC that starts as a C64, with VICEBOOT? Send your program there:

```sh
cargo c64 run --target 192.168.1.50
```

The machine shows its address in the menu under Network. The C64 is switched off and on, and
your program starts a few seconds later. If `Cargo.toml` has files for the disk, the whole disk
goes over and lands in drive 8 (and drive 9's in drive 9), while the program goes straight into
memory: a real C64 would need a minute and a half to load 40 KB. With `--d64` it is loaded from
the disk instead, as on a C64. What your program saves on a disk is gone when the next disk comes
or the PC is switched off: it is only in the PC's memory.

This uses VICE's "binary monitor", a remote control **without a password**: whoever is in your
network can use it. You can switch it off in the same menu.

## Build and start the examples

In the folder of this repository:

```sh
cargo xtask c64            # all examples, as .prg files in out/c64/
cargo xtask c64 hello      # only this one
cargo xtask c64 --doc      # the documentation: open out/c64/doc/c64/index.html
```

## Three whole programs

The folder [`acceptance`](../acceptance) has three projects of their own, as `cargo c64 new`
makes them: go into one and type `cargo c64 run`.

- [**demo**](../acceptance/demo/src/main.rs): three parts on the beat of the music. A copper bar
  and balls flying through the opened borders; a FLI picture that the fast loader brings while
  the first part still runs; 32 balls on the C64's 8 sprites.
- [**game**](../acceptance/game/src/main.rs): "Skyward", the skeleton of an action game: a title
  with a tune, the computer playing when nobody presses fire, a landscape that scrolls under a
  panel, a ship, shots, saucers in waves, collisions, lives, a score and the best one.
- [**shop**](../acceptance/shop/src/main.rs): the example `shop` with its two disks, for drives
  8 and 9.

## The examples

Each one is a complete program of about 20 to 200 lines. Read them in this order, and change
something in each: another colour, another speed, another tune.

| | |
|---|---|
| ![hello](c64/examples/hello.png) | **[hello](c64/examples/hello.rs)**: text, colours and a loop. Start here. |
| ![error_screen](c64/examples/error_screen.png) | **[error_screen](c64/examples/error_screen.rs)**: a mistake on purpose. The C64 shows what went wrong and in which line. |
| ![bouncing_ball](c64-sys/examples/bouncing_ball.png) | **[bouncing_ball](c64-sys/examples/bouncing_ball.rs)**: a sprite, a picture that moves over the screen. |
| ![melody](c64-sys/examples/melody.png) | **[melody](c64-sys/examples/melody.rs)**: the sound chip plays Beethoven. |
| ![your_name](c64-kernal/examples/your_name.png) | **[your_name](c64-kernal/examples/your_name.rs)**: the keyboard: the program asks for your name, and you steer a star with the cursor keys. |
| ![start_counter](c64-kernal/examples/start_counter.png) | **[start_counter](c64-kernal/examples/start_counter.rs)**: a file on the disk: the program knows how many times you have started it. High scores work the same way. |
| ![disk_list](c64-iec/examples/disk_list.png) | **[disk_list](c64-iec/examples/disk_list.rs)**: which drives are there, and what is on the disk. |
| ![address_book](c64-iec/examples/address_book.png) | **[address_book](c64-iec/examples/address_book.rs)**: cards with names and towns on the disk. The drive finds number 60 as fast as number 1. |
| ![record_shelf](c64-data/examples/record_shelf.png) | **[record_shelf](c64-data/examples/record_shelf.rs)**: a record collection as a database: sorted by artist, and you can search it. Pull the plug whenever you like. |
| ![desk](c64-ui/examples/desk.png) | **[desk](c64-ui/examples/desk.rs)**: a desktop with menus, a window and questions, for programs that mean business. |
| ![new_article](c64-ui/examples/new_article.png) | **[new_article](c64-ui/examples/new_article.rs)**: a form with text, a price, a date and a box to tick. Each field knows what belongs into it. |
| ![shop](c64-ui/examples/shop.png) | **[shop](c64-ui/examples/shop.rs)**: articles and customers in a database on two drives, in lists and forms: sell, add, change, remove. |
| ![sine_wave](c64-kernal/examples/sine_wave.png) | **[sine_wave](c64-kernal/examples/sine_wave.rs)**: numbers with decimals, calculated by the BASIC in the C64's ROM. |
| ![two_colors](c64-irq/examples/two_colors.png) | **[two_colors](c64-irq/examples/two_colors.rs)**: two background colours at once, with a raster interrupt: the trick behind most C64 games. |
| ![picture_and_text](c64-irq/examples/picture_and_text.png) | **[picture_and_text](c64-irq/examples/picture_and_text.rs)**: a picture of single dots above, text below. Adventure games look like this. |
| ![scroll_text](c64/examples/scroll_text.png) | **[scroll_text](c64/examples/scroll_text.rs)**: a line of text that runs smoothly through the picture, as in every demo. |
| ![sunset](c64-gfx/examples/sunset.png) | **[sunset](c64-gfx/examples/sunset.rs)**: a picture on the whole screen, painted by the compiler. Yours comes from a paint program. |
| ![small_sunset](c64-crunch/examples/small_sunset.png) | **[small_sunset](c64-crunch/examples/small_sunset.rs)**: the same picture, packed on the PC: 763 bytes in the program instead of 10,003. |
| ![no_borders](c64-fx/examples/no_borders.png) | **[no_borders](c64-fx/examples/no_borders.rs)**: balls fly through the border below and above the text, from one edge of the picture to the other. |
| ![swarm](c64-fx/examples/swarm.png) | **[swarm](c64-fx/examples/swarm.rs)**: 32 balls on the VIC's 8 sprites. Where too many meet on the same lines, you see them flicker. |
| ![aurora](c64-fx/examples/aurora.png) | **[aurora](c64-fx/examples/aurora.rs)**: northern lights over a lake, an FLI picture with other colours in every line, loaded with the IRQ loader. |
| ![bounce](c64-fx/examples/bounce.png) | **[bounce](c64-fx/examples/bounce.rs)**: a logo bounces on a gap of empty lines, and the text below it stands still. |
| ![roll](c64-fx/examples/roll.png) | **[roll](c64-fx/examples/roll.rs)**: the screen rolls up line by line and back, without a byte moving. |
| ![dysp](c64-fx/examples/dysp.png) | **[dysp](c64-fx/examples/dysp.rs)**: eight shaded balls in a snake, through both side borders. |
| ![sine_scroller](c64-fx/examples/sine_scroller.png) | **[sine_scroller](c64-fx/examples/sine_scroller.rs)**: a rainbow text on two waves, every column of dots at its own height, 25 pictures a second. |
| ![tech_tech](c64-fx/examples/tech_tech.png) | **[tech_tech](c64-fx/examples/tech_tech.rs)**: "C64" in balls, every line swaying on its own through 7 character sets, 50 pictures a second. |
| ![plasma](c64-fx/examples/plasma.png) | **[plasma](c64-fx/examples/plasma.rs)**: fire over the whole screen, a dithered character set of 256 shades in multicolour, 50 and 60 pictures a second. |
| ![rotozoomer](c64-fx/examples/rotozoomer.png) | **[rotozoomer](c64-fx/examples/rotozoomer.rs)**: a chessboard with rings that spins and swoops, 40 × 18 cells into two screens in turn, 25 pictures a second. |
| ![vectors](c64-fx/examples/vectors.png) | **[vectors](c64-fx/examples/vectors.rs)**: a cube of lines that tumbles in perspective and hides its back faces, in two canvases of 14 × 14 characters in turn, 25 pictures a second. |
| ![dycp](c64-fx/examples/dycp.png) | **[dycp](c64-fx/examples/dycp.rs)**: a rainbow scroll text on a wave, every letter at its own height. |
| ![wander](c64-fx/examples/wander.png) | **[wander](c64-fx/examples/wander.rs)**: a world of 64 × 64 characters glides by in every direction, and the screen is never copied (AGSP). |
| ![fast_picture](c64-loader/examples/fast_picture.png) | **[fast_picture](c64-loader/examples/fast_picture.rs)**: the same picture again, loaded from disk while an interrupt paints stripes into the border. |
| ![little_demo](c64/examples/little_demo.png) | **[little_demo](c64/examples/little_demo.rs)**: a demo in three parts with `c64::demo`: colour bars while the sunset loads, the sunset, which fades to black, and the end, on the beat of the music. |
| ![chart](c64-gfx/examples/chart.png) | **[chart](c64-gfx/examples/chart.rs)**: a chart with numbers and names: lines, bars and text on a picture. |
| ![cube](c64-gfx/examples/cube.png) | **[cube](c64-gfx/examples/cube.rs)**: a cube turns in space, without flicker. |
| ![sea](c64-gfx/examples/sea.png) | **[sea](c64-gfx/examples/sea.rs)**: hundreds of waves move, and only one character changes. |
| ![meteors](c64-gfx/examples/meteors.png) | **[meteors](c64-gfx/examples/meteors.rs)**: a small complete game: fly between the meteors with the joystick. |
| ![music_box](c64-sound/examples/music_box.png) | **[music_box](c64-sound/examples/music_box.rs)**: a minuet with two voices plays by itself, and the program counts meanwhile. |
| ![sound_board](c64-sound/examples/sound_board.png) | **[sound_board](c64-sound/examples/sound_board.rs)**: ten sound effects on ten keys, with drums behind them. |
| ![sid_player](c64-sound/examples/sid_player.png) | **[sid_player](c64-sound/examples/sid_player.rs)**: music from a `.sid` file, as GoatTracker and SID-Wizard write it, with a laser in between. |
| ![color_bars](c64lib-copper64/examples/color_bars.png) | **[color_bars](c64lib-copper64/examples/color_bars.rs)**: three bars of colour swing up and down, across the border, too. |
| ![waving_text](c64lib-copper64/examples/waving_text.png) | **[waving_text](c64lib-copper64/examples/waving_text.rs)**: text that waves like a flag. |
| ![title_screen](c64lib-copper64/examples/title_screen.png) | **[title_screen](c64lib-copper64/examples/title_screen.rs)**: a picture above, text below, in one list of three lines. |
| ![stopwatch](c64-irq/examples/stopwatch.png) | **[stopwatch](c64-irq/examples/stopwatch.rs)**: a function that runs 100 times per second beside your program. |
| ![back_to_basic](c64/examples/back_to_basic.png) | **[back_to_basic](c64/examples/back_to_basic.rs)**: a program that ends, and leaves the C64 as it found it. |
| ![own_characters](c64-mem/examples/own_characters.png) | **[own_characters](c64-mem/examples/own_characters.rs)**: characters you draw yourself. Whole landscapes are made of them. |
| ![waterfall](c64lib-common/examples/waterfall.png) | **[waterfall](c64lib-common/examples/waterfall.rs)**: characters that move: half of the screen flows, and only 24 bytes change. |
| ![world_map](c64lib-text/examples/world_map.png) | **[world_map](c64lib-text/examples/world_map.rs)**: fly over an island that is much bigger than the screen, in all directions. |
| ![side_scroller](c64lib-text/examples/side_scroller.png) | **[side_scroller](c64lib-text/examples/side_scroller.rs)**: the beginning of a game: the landscape runs by, the score stands still. |
| ![packed_picture](c64lib-common/examples/packed_picture.png) | **[packed_picture](c64lib-common/examples/packed_picture.rs)**: a picture of 720 bytes that needs only 125 in the program. |
| ![title_under_kernal](c64-mem/examples/title_under_kernal.png) | **[title_under_kernal](c64-mem/examples/title_under_kernal.rs)**: a title picture in the memory under the KERNAL, so that it takes none from the program. |
| ![free_memory](c64-mem/examples/free_memory.png) | **[free_memory](c64-mem/examples/free_memory.rs)**: how much memory you have, and how to share it out. |
| ![stable_split](c64-irq/examples/stable_split.png) | **[stable_split](c64-irq/examples/stable_split.rs)**: colours that change in the middle of a line, exact to the clock cycle. For demo makers. |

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
| [`c64-data`](c64-data/src/lib.rs) | Databases on one to four disks: records, sorted and searched with indexes, safe against power cuts, import and export for spreadsheets (`data`). |
| [`c64-ui`](c64-ui/src/lib.rs) | A desktop for business programs, with menus, questions, forms and lists of a database's records, for keyboard, joystick and mouse (`ui`). |
| [`c64-sound`](c64-sound/src/lib.rs) | Tunes, written as notes, `.sid` files from music programs, and sound effects, which play by themselves while your program goes on (`sound`). |
| [`c64-gfx`](c64-gfx/src/lib.rs) | Pictures from paint programs, in the program or from disk, drawing your own, sprites as actors, and characters of your own (`gfx`). |
| [`c64-crunch`](c64-crunch/src/lib.rs) | Data packed on the PC with `cargo c64 pack`, often to half its size, and unpacked by the C64 when it is needed (`crunch`). |
| [`c64-fx`](c64-fx/src/lib.rs) | Demo effects, exact to the cycle: open borders, a sprite multiplexer for 32 sprites, FLI and AFLI pictures, FLD and line crunch, VSP and AGSP, DYCP, DYSP, a sine scroller, tech-tech, plasma, a rotozoomer, and lines and 3D for vectors (`fx`). |
| [`c64-loader`](c64-loader/src/lib.rs) | Files from a 1541, 1570 or 1571 more than twice as fast as the ROM, while interrupts go on (`loader`). |
| [`c64lib-copper64`](c64lib-copper64/src/copper.rs) | Colours, bars, graphics and scrolling at chosen lines of the picture, with a list (`copper`). |
| [`c64lib-text`](c64lib-text/src/lib.rs) | Worlds much bigger than the screen, made of small pictures, that scroll in all directions (`tiles`). |

Everything in the documentation is tested: each code block compiles, each example and
each template runs in VICE, and its picture must be the one you see above. Nothing has been tried on a real
C64 yet.

Licence: MIT or Apache-2.0, as you like. Your programs are yours. The packer in `cargo-c64` is a translation of
Einar Saukas' ZX0 compressor and keeps its BSD-3 licence (`cargo-c64/LICENSE-ZX0`); `c64-crunch` unpacks the ZX0 format.
