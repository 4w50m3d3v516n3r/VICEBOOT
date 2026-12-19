# Interrupts and the raster beam

Music that plays while the game runs, two background colours on one screen, a picture above and text below, more
than eight sprites: nearly every trick of the C64 is an **interrupt**. It stops your program for a moment, calls a
function of yours (the **handler**), and lets the program go on as if nothing had happened.

## A colour at a line

The VIC draws the picture line by line ([the machine](machine.md#the-raster-beam)). A **raster interrupt** comes
when it reaches a line of your choice: change a colour there, and the rest of the picture has the new one. This is a
whole program:

```rust,picture
#![no_std]
#![no_main]

use c64::prelude::*;

c64::main!(start);

// The C64 calls these in every picture, at the lines of TABLE.
extern "C" fn sky() {
    vic::BORDER.write(Color::LightBlue);
    vic::BACKGROUND0.write(Color::LightBlue);
}

extern "C" fn grass() {
    vic::BORDER.write(Color::Green);
    vic::BACKGROUND0.write(Color::Green);
}

// Line 5 is above the picture, 180 in the lower half of the screen.
static TABLE: [Raster; 2] = [Raster::new(5, sky), Raster::new(180, grass)];

fn start() {
    screen::clear();
    irq::set_rasters(&TABLE);
    loop {} // the program could do anything here
}
```

[`Raster::new`] makes an entry of the table, [`irq::set_rasters`] starts it, and the program goes on. Line 51 is the
screen's first, 250 its last ([`vic::FIRST_LINE`], [`vic::LAST_LINE`]); the border is above and below.
[two_colors](../../../c64-rs/c64-irq/examples/two_colors.rs) counts the seconds meanwhile.

![One picture, line by line](diagram:frame)

## A list instead of functions

Most handlers change a colour, a mode or the scrolling at a line. [`copper`] has them ready, as entries of a
list, named after the Amiga's chip that did this in hardware:

```rust
static LIST: Copper<3> = Copper::new([
    copper::border_and_background(51, Color::Black, Color::Blue),
    copper::bar(120, &[Color::Red, Color::Orange, Color::Yellow, Color::White, Color::Yellow, Color::Orange, Color::Red]),
    copper::border_and_background(200, Color::Brown, Color::Black),
]);
LIST.start();
```

A picture above and text below is three entries ([title_screen](../../../c64-rs/c64lib-copper64/examples/title_screen.rs));
bars that swing ([color_bars](../../../c64-rs/c64lib-copper64/examples/color_bars.rs)) change an entry each picture
with [`Copper::set`].

## Once per picture, or at any speed

- **Once per picture** (50 times a second, 60 on NTSC): a table with one entry, for example at line 251, below the
  screen. That is the place for moving things and for music: what you change there shows in the next picture
  whole, never half old and half new.
- **At any other speed**: a [`irq::Timer`] and [`irq::set_cia1_handler`].
  [stopwatch](../../../c64-rs/c64-irq/examples/stopwatch.rs) counts hundredths of a second.

[`sound`] uses an interrupt of its own: tunes play beside yours without your doing anything.

## The rules for handlers

1. **Write `extern "C" fn name()`.** The interrupt's code is assembly and calls functions the way C does.
2. **Be quick.** A picture has about 19,000 cycles for everything. While a handler runs, the program stands still
   and other interrupts wait. If the screen flickers or the program hangs, a handler usually takes too long.
3. **Share variables through [`zero_page!`]** or [`mem::ZeroPage`]. If a shared value has more than one byte, the
   program reads and writes it inside [`irq::critical`].
4. **Don't print, and don't allocate memory** in a handler: the program could be in the middle of the same thing.
5. **Change `$D011`** (screen on or off, vertical scrolling) **with [`irq::modify_control1`]** while raster interrupts
   run, also in the program: its bit 7 is two different things for reading and writing.

## Exact to the cycle

A handler starts 4 to 5 lines after its line begins (the entry code alone takes about 300 cycles), and not always after the same time: it varies by about a
line, because the processor first finishes the instruction it is in, and the VIC may be reading a
[bad line](machine.md#a-lines-63-cycles). For a colour that changes exactly between two characters, or for opening
the border, [`Raster::stable`] starts its handler on the same cycle in every picture. It needs
[`irq::start_stable_timer`] once before [`irq::set_rasters`]:

```rust
extern "C" fn split() {
    vic::BACKGROUND0.write(Color::Red);
}
static TABLE: [Raster; 1] = [Raster::stable(100, split)];
irq::start_stable_timer();
irq::set_rasters(&TABLE);
```

![The cycles of a raster line](diagram:raster-line)

[stable_split](../../../c64-rs/c64-irq/examples/stable_split.rs) shows the difference;
[the demo effects](effects/index.md) build on it.

## For experts

- It works with the KERNAL switched in (its 60 Hz interrupt goes on, so keyboard and clock work) and without it
  (after [`mem::prepare!`]).
- Handlers run with interrupts blocked, on a stack of their own of 256 bytes ([`irq::irq_stack_used`]). The entry
  code is assembly, with its cycles counted in `asm/entry.s`; it programs the next line before it calls the handler,
  so a slow handler delays the next one but loses none.
- No KERNAL calls in handlers. NMIs: [`irq::set_nmi_handler`].
