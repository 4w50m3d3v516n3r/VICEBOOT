# DYSP: sprites at any height, through the side borders

[`c64::fx::open_sides`], [`fx::open_sides_late`] · code: [`c64-rs/c64-fx/asm/sides.s`](../../../../c64-rs/c64-fx/asm/sides.s) · test: `c64rs-fx_sides`, picture
tests `fx_sides` and `fx_sides_end` · example [`dysp`](../../../../c64-rs/c64-fx/examples/dysp.rs) · decision: [ADR 0068](../../../adr/0068-dysp-open-sides.md)

![The example `dysp`: eight shaded balls in a snake, through both side borders](../../../../c64-rs/c64-fx/examples/dysp.png)

## What you see

Eight sprites waving through the picture, out of the screen into the left border, back across, out into the right
border, each at its own height, as if the C64's frame weren't there. "Different Y Sprite Positions", DYSP, is the
sprite cousin of [DYCP](dycp.md), and a classic of demos since the late eighties.

Eight sprites at eight heights is nothing special on the C64: every sprite has its own Y register. The trick is
*where* they are. The side borders hide everything outside the 320 dots of the screen, sprites too. To show them
there, the border has to be opened in **every line** they cross, and that is where it gets hard.

The references are two articles by Compyx (2016) on [Codebase64](https://codebase.c64.org/doku.php?id=base:dysp_d017):
[DYSP with `$D017` stretching](https://codebase.c64.org/doku.php?id=base:dysp_d017) and
[with a cycle table](https://codebase.c64.org/doku.php?id=base:dysp_cycle_table). Our code is our own; it goes a
third way.

## Two tricks in every line

**The side border.** The VIC closes the right border when its beam reaches the right edge of the screen: X 344 with
40 columns, X 335 with 38. Switch from 40 to 38 columns exactly between the two, in cycle 55 of the line, and it
never sees its edge: the border stays open to the end of the line and on into the left border of the next one
([borders](borders.md), `fx::open_borders`). One cycle early or late and it closes. `dec $d016` / `inc $d016`
writes in cycles 54 and 55.

**No bad lines.** In the screen's area the VIC begins a row of text every 8 lines, and in that line it takes
40 cycles from the processor: a *bad line*. With the processor stopped, no write lands in cycle 55. So the band
must have no rows at all: in each line the routine sets the vertical scrolling to a value that fits no line near
it, the trick of [FLD](fld.md). The VIC then shows its background in the band (and the last byte of its memory, as
black dots: put a 0 at `$3FFF`).

## The sprites take their cycles

Every sprite that is drawn in a line takes 2 cycles of it from the processor, and the VIC asks for the bus 3 cycles
early: 0 to 19 cycles a line, depending on *which* sprites are in it. A DYSP moves its sprites all the time, so
every line differs from the last, and the write in cycle 55 must still be exact.

The classic answers:

- **`$D017` stretching** (Compyx's first article): all 8 sprites always in all lines, Y-expanded, and the Y-expand bit
  switched in each line so that a sprite shows its lines only where it should be. The cost is the same in every line.
  But a sprite has only 19 lines of picture, and all 8 are on in the whole band.
- **A cycle table** (the second): each picture, a table of which sprites are in which line, and from it how many
  cycles to wait (brute-forced for all 256 combinations).

`fx::open_sides` measures instead. In each line, after the sprites' cycles, it reads the CIA timer that runs in step
with the beam (`irq::start_stable_timer`) and waits the rest in a *slide*: a row of 2-cycle instructions it jumps
into, so that it lands in cycle 50 whatever the sprites took. No table, no preparation per picture: the sprites may
be anywhere, any number, Y-expanded or not.

## The loop, cycle by cycle

One line of the band is 13 instructions:

| | cycles |
|---|---|
| `ldy #v` / `sty $d011`: the scrolling for this line | 6 |
| `lda #K` / `sbc $dd06`: the timer, read in its last cycle *c* | 6 |
| `sta` / `jmp` into the slide, *n* bytes before its end | 7 |
| the slide: `lda #$a9` ..., `bit $ea`, `nop` | *n* + 1 |
| `dec $d016` from cycle 50: writes in 54 and 55 | 6 |
| `inc $d016` (after the sprites of the next line) | 6 |
| `dex` / `bne` | 5 |

The value for `$d011` depends on the line (`(line + 3) & 7`), so the loop is unrolled 8 times, one block for each
line & 7, the value built into the block. Every block is exactly 64 bytes, block 0 at the beginning of a page: then
only the low byte of a slide's address must be computed, `K − timer`, and the 8 blocks' constants differ by 64.

Small things that count here:

- The slide is made of `lda #$a9` (2 cycles) and ends with `bit $ea` (3) and `nop` (2): entered *n* bytes before its
  end it takes *n* + 1 cycles. `lda` and `bit` leave the carry alone, so `sbc` needs no `sec` in the loop.
- **The assembler's alignment is code too.** The first version had blocks of 61 bytes and a `.p2align 6` before each.
  The assembler filled the 3 bytes with `nop`, and the processor ran them, 6 cycles in each line. VICE's CPU history
  showed it. Now each block ends with `bne next` / `jmp out` and is exactly 64 bytes.

**Measured** in VICE with a tracepoint on each block's `sta` (the picture test with all 8 sprites in 21 lines):

| | no sprites | all 8 sprites in the line |
|---|---|---|
| PAL | read in cycle 15, slide *n* = 26 | 32, *n* = 9 |
| NTSC | 13, 28 | 31, 10 |
| old NTSC | 14, 27 | 32, 9 |

The slide has 36 bytes: 6 cycles to spare on the one side, 8 on the other. (After block 7's `jmp` back to block 0, 2
cycles less; across the page from block 3 to 4, 1 less.)

## Using it

```rust
static LIST: Copper<2> = Copper::new([fx::open_sides(75, 160), copper::scroll_y(258, 3)]);
LIST.start();
```

- **The band**: lines `line` to `line + lines − 1`, within the screen (51 to 250). Let it begin with a row of text
  (51, 59, ... with the usual vertical scrolling of 3): a row that began before is shown to its end. In a row's
  second line (52, 60, ...) the entry does nothing, because there the line before the band would be a bad line.
- **After the band** one more line of background, then the rows go on: the screen's rows 3, 4, ... if the band began
  with row 3. As with FLD **the vertical scrolling stays changed**: `copper::scroll_y(258, 3)` puts it back for the
  next picture.
- **Sprites**: anywhere, with the ordinary registers. A sprite at X 0 is in the left border, at X 344 in the right one.
  Change their places after the band (`vic::wait_line`).
- **Time**: the interrupt comes 13 lines before the band; the main program has the lines from the band's end to then.
  With a band of 160 lines on PAL (lines 62 to 236 for the entry) 138 of 312 lines are left.
- **Late**: if another interrupt holds the entry up, that picture shows without the band, the screen as it is;
  `fx::open_sides_late()` counts such pictures. The test `fx_sides` makes it happen on purpose.

## PAL and NTSC

The same code: the slide's constants are computed with the line's length (63, 64 or 65 cycles), and the NTSC
machines' extra cycles come after cycle 55. Both test programs and both picture tests run on all three.

## Try it

- `dysp` (example of `c64-fx`): eight shaded balls in a snake, two waves to the side and one up and down
  (`fx::sine`), through both borders.
- The picture tests `fx_sides` and `fx_sides_end`: a full-width row of 8 sprites in the band's first and last lines,
  where any late line would show the border.
