# The machine

The C64 is small enough to understand completely, and that is half its charm. Four chips do nearly everything:
a processor, a graphics chip, a sound chip and two chips for timers and ports. This page shows each of them, and
where the SDK lets you reach it. You don't need it for your first program, but everything after that is easier
with it.

## The processor

A **MOS 6510**, a 6502 with a small port of its own. It does about a million steps a second: 985,248 on a PAL C64
(Europe, [`PAL_HZ`]), 1,022,727 on an NTSC one (America, [`NTSC_HZ`]). Each instruction takes 2 to 7 of these
**cycles**. A PC does several billion; that is why C64 programmers count cycles, and why this SDK says what its
functions cost.

The 6502 has three registers of 8 bits for numbers (A, X and Y), a stack of 256 bytes at `$0100`, and works best
with the first 256 bytes of memory, the **zero page**, which it reaches one cycle faster. You don't write any of
that by hand: the compiler (llvm-mos, through Rust) turns your Rust into 6502 instructions, keeps its own variables
in the zero page, and keeps the local variables of your functions on a stack of its own, which grows down from
`$D000`. Where it counts, the SDK's functions are written by hand in 6502 assembly, with the cycles counted.

What this means for you: `u8` is the processor's own size and fast, `u16` takes two steps, `u32` four, and numbers
with decimals are done in software ([`Float`]).

## Memory

64 KB, and every byte has an address from `$0000` to `$FFFF` (C64 people write addresses in hexadecimal, with a `$`).
The 64 KB are all RAM, but at three places something lies on top of it: the KERNAL's ROM, the chips, and BASIC's
ROM. When your program starts, the SDK switches BASIC off, so that your program has 50 KB in one piece:

![The C64's memory as your program finds it](diagram:memory-map)

The lower 2 KB belong to the machine: the zero page, the processor's stack, and at `$0400` the **screen**: 1,000 bytes,
one for each character you see. Your program is loaded to `$0801` and grows up; the compiler's stack grows down
from `$D000`. `cargo c64 build` shows where everything is, and [memory](memory.md) how to get the RAM under the ROMs
and the chips as well.

Which of RAM, ROM and chips the processor sees is decided by three bits at address `$01`. [`mem::Config`] names
all seven combinations; [`mem::prepare!`] chooses one for the whole program, [`mem::with`] for the length of a
function call.

## The VIC-II: the picture

The VIC-II draws the picture: a **screen** of 40 × 25 characters, or 320 × 200 dots, in the middle, and around it a
**border** in a single colour.

![The screen](diagram:screen)

In text mode, the VIC reads two things for each of the 1,000 places: a byte from the screen at `$0400`, which says
which character it is, and 4 bits from the **colour RAM** at `$D800`, which say its colour. [`screen::cell`] gives a
place's number; the same number counts in both:

```rust,picture
screen::clear();
// Column 12, row 6: the character's byte, and its colour.
let place = screen::cell(12, 6);
mem::ram_write(0x0400 + place, b'*');
color_ram::write(place, Color::Yellow);
```

Usually you don't do that yourself: [`println!`](c64::println) and the functions of [`screen`] do it, and
[`gfx`] draws pictures. But every one of them ends in these two bytes.

### 16 colours

The C64 has 16 colours, and no others. [`Color`] names them:

![The 16 colours](diagram:palette)

[`vic::BORDER`] is the border's, [`vic::BACKGROUND0`] the screen's background, and each character has its own in
the colour RAM.

### Characters

A character is a picture of 8 × 8 dots: 8 bytes, one for each row, the left dot in the highest bit. The C64 has two
sets of 256 in its ROM, and you can draw your own ([`Characters`], [`shape`]):

![How a character is made](diagram:character)

In **multicolour** mode, two bits make a dot that is twice as wide, and a character can have four colours.

### The raster beam

The VIC sends the picture to the television line by line, 50 times a second (60 on NTSC), as the beam of an old
television drew it. It always knows which line it is at, and you can ask: [`vic::raster_line`].

![One picture, line by line](diagram:frame)

What you change while the beam is in the middle of the picture shows from that line on. This program waits for line
100, makes the border white, waits for line 150 and makes it black again, over and over:

```rust,picture
screen::clear();
vic::BORDER.write(Color::Black);
loop {
    vic::wait_line(100);
    vic::BORDER.write(Color::White);
    vic::wait_line(150);
    vic::BORDER.write(Color::Black);
}
```

A white band in a black border: half the tricks of the C64 begin like this. A program that waits like this can do
nothing else meanwhile; [interrupts](interrupts.md) do the same and leave the program free.

### A line's 63 cycles

In one raster line the processor has 63 cycles (65 on NTSC). In most of them it runs. But every 8th line of the
screen, the VIC needs the bus itself to read the next row of characters, and stops the processor for 40 to 43
cycles (40 to read, up to 3 to stop it): a **bad line**. Sprites take 2 cycles each in the lines where they are:

![The cycles of a raster line](diagram:raster-line)

This is why effects that change something in every line are written in assembly, with every cycle counted, and why
[`fx`] has them ready.

### Sprites

Eight small pictures of 24 × 21 dots that the VIC draws on top of the screen, anywhere, even in the border. Moving
one means writing two numbers: nothing has to be erased or drawn again. A sprite's shape is 63 bytes, 3 for each
row:

![How a sprite is made](diagram:sprite)

The [graphics](graphics.md#sprites) page shows how to make one fly. [`fx::Multiplexer`] shows 32 of them with the
VIC's 8.

### The VIC's 16 KB

The VIC sees only 16 KB at a time, one of four **banks**, and the screen, the characters and the sprites' shapes must
all be in it, at "round" addresses. [`VideoLayout`] knows the rules: a wrong address is an error when you build the
program, not a mess on the screen.

![The VIC's four banks](diagram:vic-banks)

## The SID: sound

Three voices, each with its own tone, its own waveform (triangle, sawtooth, pulse or noise) and its own
**envelope**: how fast a note gets loud, how much of it stays while it is held, and how slowly it fades.

![The SID's envelope](diagram:sid-envelope)

A filter shapes the sound of all three, as in a synthesizer: that is what makes the SID sound like no other chip.
[`sound`] plays tunes and effects by itself; [`sid`] is the chip itself, for your own sounds. More on the
[sound page](sound.md).

## The CIAs: keyboard, joystick, timers, drives

Two chips with ports and timers:

- **CIA 1** at `$DC00` reads the keyboard and the two joysticks ([`joystick`], [`keyboard`]), and its timer
  interrupts the processor 60 times a second for the KERNAL, which reads the keyboard then.
- **CIA 2** at `$DD00` talks to the disk drives over the serial bus, and chooses the VIC's bank.

Both have two timers and a clock with hours, minutes, seconds and tenths: [`cia`], [`clock`].

## The ROMs: KERNAL and BASIC

The **KERNAL** (8 KB at `$E000`) is the C64's operating system: it reads the keyboard, prints, and loads and saves
files. [`file`], [`keyboard`] and [`Float`] use it. A program that switches it off gets 8 KB more RAM and gives that
up ([memory](memory.md)).

**BASIC** (8 KB at `$A000`) is what greets you after switching on. A `.prg` begins with a tiny line of BASIC that
jumps into the machine code; the SDK switches BASIC's ROM off while your program runs, and on again when it ends.

## Disk drives

A 1541 is a computer of its own: a 6502, 2 KB of RAM, and a ROM that knows the disk's format. The C64 sends it
commands over a slow serial bus: a few hundred bytes a second. [`file`] loads and saves as BASIC does, [`drive`]
reaches everything else the drive can do, and [`loader`] sends a small program into the drive that loads more than
twice as fast. More on the [disks page](disks.md).

## PAL and NTSC

C64s for Europe (PAL) and America (NTSC) differ: 312 lines of 63 cycles against 263 of 65, 50 pictures a second
against 60, a slower and a faster clock. The SDK's functions work on both, and its tests run on both. Where a number
depends on it, the documentation says so.
