# Plasma: clouds of colour, a cell at a time

[`c64::fx::Plasma`], [`fx::sample_add`] · code: [`c64-rs/c64-fx/asm/plasma.s`](../../../../c64-rs/c64-fx/asm/plasma.s), [`c64-rs/c64-fx/src/plasma.rs`](../../../../c64-rs/c64-fx/src/plasma.rs) · test:
`c64rs-fx_plasma`, picture test `fx_plasma` · example [`plasma`](../../../../c64-rs/c64-fx/examples/plasma.rs) · decision: [ADR 0071](../../../adr/0071-plasma.md)

![The example `plasma`: fire over the whole screen, 256 shades in multicolour](../../../../c64-rs/c64-fx/examples/plasma.png)

## What you see

Soft clouds of colour that drift, swirl and melt into each other over the whole screen, like a lava lamp or
the sea under a sunset. The plasma is the demoscene's oldest screensaver and still a favourite: it costs no
graphics at all, only arithmetic, and the C64 has a surprising amount of that to spare.

The trick is a sum of waves. Each cell of the screen gets a value `v = wave1(column) + wave2(row) + ...`, and the
value picks a colour. The waves move a little each picture, and the hills and valleys of their sum flow over
the screen. The more waves, the less it repeats; the softer the steps between neighbouring colours, the more
it looks like clouds and the less like a chessboard.

The references, four routines on Codebase64 (read only, none states a licence): Testicle's
[plasma under a proportional font](https://codebase.c64.org/doku.php?id=base:proportional-charset-noter_with_plasma-effect)
(1995: 14 rows of colours, two sines and two counters per cell, about 30 cycles), his
[AFLI plasma](https://codebase.c64.org/doku.php?id=base:afli-plasma), and Cruzer's plasmas
[with sprites](https://codebase.c64.org/doku.php?id=base:colorcycleplasma) and
[in FLI](https://codebase.c64.org/doku.php?id=base:copper_style_fli_plasma) (2002-2004). Our routine is our own.

## Three tables and a sum

`fx::Plasma` gives each cell in row `r`, column `c`:

```text
v = xs[c + shifts[r]] + ys[r] + cycle        (wrapping at 256)
```

- `xs`: 256 values along a line. Fill it from a sine with `fx::sample`, or two with `fx::sample_add`.
- `ys`: a value per row. Without the shifts, every row would be the same line, just lighter or darker.
- `shifts`: where each row starts reading in `xs`. Rows that slide against each other bend the plasma
  diagonally, and that is what makes it look like clouds instead of a woven cloth. It is free: an index
  register does it.
- `cycle`: added to everything, so the colours run through the plasma without a single new table.

The byte written is `v` itself, or `palette[v]`. Into a screen, the values are screen codes: with a character
set of 256 shades (the example makes one), the plasma shows the shades. Into the colour RAM at `$D800`, the
values are colours: through a palette of the 16 colours, a full-block character on the screen.

## Code without loops: 11 cycles a cell

A loop over 1,000 cells costs time in its counters: an `inx`, a `cpx`, a branch, 7 cycles a cell, and the
address of the row's cell must come from somewhere. `Plasma::new` writes the code instead, once, for exactly
the area it gets: each row begins with

```text
ldy S+r          ; 4  the row's shift
lda Y+r          ; 4
clc              ; 2
adc cycle        ; 3
sta yv           ; 3
clc              ; 2  18 cycles
```

and each cell is

```text
lda X+c,y        ; 4  X at a multiple of 256: no page is crossed
adc yv           ; 3
sta target+c     ; 4  11 cycles, 8 bytes
```

With a palette, `tax : lda P,x` comes before the `sta`: 17 cycles, 12 bytes. Every address is in the
instructions themselves; nothing is counted. A full screen is 8,877 bytes of code (12,877 with a palette).

**No `CLC` in a cell.** Where a cell's sum passes 255, the carry goes into the next cell of the row: it gets one
more. On a plasma no eye sees it, and it saves 2 cycles of 11, one sixth. The test's model counts the carry
exactly (2,903 carries in its random tables, 0 wrong cells).

## Measured

`c64rs-fx_plasma`, on PAL, NTSC and old NTSC:

| | without the picture | with it, from line 251 |
|---|---|---|
| 40 × 25 screen codes | 11,486 cycles | 11,915 (PAL) to 12,217 (old NTSC) |
| 40 × 25 through a palette | 17,486 | 18,473 to 18,560 |
| `new` (writes the code) | 151,001 / 195,396 | |

A picture has 19,656 cycles on PAL, 17,095 on NTSC and 16,768 on old NTSC. So a full screen of codes runs at
50 or 60 pictures a second on every C64 with room to spare, and through a palette (for the colour RAM) only on
PAL, with little left over. For NTSC, draw fewer rows, or every second picture.

The example's whole loop (draw, then the next tables with `fx::sample`) takes at most 15,195 cycles on PAL,
15,452 on NTSC and 15,455 on old NTSC in 50 rounds: 50 and 60 pictures a second. A second wave in the rows with
`fx::sample_add` (32 cycles a value) cost another 850 to 1,000 cycles and left 281 cycles on old NTSC: too
little for an example that you will add to, so it went.

## No tearing: draw below the screen

The plasma writes into what the VIC shows. If the beam passes a row while it is half written, that picture
shows two halves of two pictures. The cure here is simple: start at line 251, below the screen. Then each row is
written after the VIC has shown it in this picture and before it shows it in the next. With screen codes a row
takes about 460 cycles, a little less than the 464 that the VIC needs for its 8 lines; the writer starts
ahead and stays ahead. With a palette, 700 cycles a row: slower than the beam, but it starts 112 lines ahead
of it on PAL, and the last row is written about 11 lines before the beam reaches it (measured total: 18,473
cycles from line 251). These are the measured totals spread evenly over the rows, not a measurement of each
row.

## Using it

```rust
# const SCREEN: u16 = 0x8400;
# const AREA: mem::Region = mem::Region { start: 0x9000, len: 0x2400 };
# static WAVE: [u8; 256] = fx::sine(64, 63);
# static BEND: [u8; 256] = fx::sine(8, 8);
# let (a, b, c, t) = (0u8, 0u8, 0u8, 0u8);
let mut plasma = fx::Plasma::new(SCREEN, 40, 25, None, AREA); // AREA at a multiple of 256, Plasma::needs bytes
loop {
    vic::wait_line(251);
    plasma.draw(t);
    fx::sample(&WAVE, a, 5, &mut plasma.xs()[..56]);          // 40 columns + the largest shift
    fx::sample(&WAVE, b, 7, plasma.ys());
    fx::sample(&BEND, c, 9, plasma.shifts());
    // a, b, c, t: on by different steps
}
```

- `shifts[r] + columns` must not pass 256: beyond it the cells read the palette's page (and take a cycle more).
- Several plasmas can live side by side, each in its own area (the picture test runs two).
- `draw` writes its own jump: not from an interrupt while the main program draws.

## Try it

`cargo xtask c64 plasma` builds the example: fire over the whole screen in multicolour, black through red and
orange to yellow. The character set holds 49 shades, mixed with a 4 × 4 dither pattern, each value up to 127
and down again, so the waves wrap without a seam. Change the colours in `start`, or the steps in the loop: a
larger step in `xs` makes finer clouds; a larger one in `shifts` makes them swirl.
