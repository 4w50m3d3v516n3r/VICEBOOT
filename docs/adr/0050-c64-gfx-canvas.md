# ADR 0050: `gfx::Canvas`: drawing on a picture

Date: 2026-12-13 · Status: accepted · Step 2, SPEC §6 (`c64-gfx`), step S6b

## Context

SPEC asks for bitmap modes, fast clearing and double buffering. A C64 picture is awkward to draw on: the eight bytes of a
field lie one below the other, x needs nine bits, and the usual place is under the KERNAL, where the processor can write but not
read.

## Decision

- **One type, `Canvas`**, for hires and multicolor: `dot`, `line`, `rect`, `fill_rect`, `circle`, `disc`, `text`, `clear`,
  `dot_at`, and the colours of fields. `Canvas::on_screen()` draws into a loaded picture.
- **Coordinates are `i16`, and what is outside isn't drawn.** Things move in and out at the border without any care of
  the program. (A panic there would be a trap for beginners; `u16` would make "left of the border" impossible.)
- **Pens** `Draw`, `Draw2`, `Draw3`, `Erase`, `Invert`. A shape touches each dot only once, so that `Invert` twice gives the old
  picture.
- **`text` takes anything that can be printed** (`impl Display`): a text, a number, `format_args!`.
- **Double buffering is part of the same type**: `double(place)` once, then `flip()` after each picture.

## Details

- `byte = (byte | or) ^ xor` with two small tables does every pen with the same code.
- A dot under the KERNAL: IRQs blocked, KERNAL out, read, write, back, less than 40 cycles. Whole bytes of filled shapes
  are only written, which needs no switching.
- Lines: Bresenham in assembly. If an end is outside, the first visible step and its error value are calculated exactly, so the
  visible dots are the same as those of the whole line. A first version looked at each dot instead and was several times
  as slow, and it showed: the cube of the example got slower when it touched the border.
- The second picture can't lie in memory that `mem::claim` has given away: that is checked, for the first one too.

## Measured (PAL, screen on, under the KERNAL, clock cycles)

| | |
|---|---|
| `clear` | 45,000 (2.3 pictures) |
| line, 320 dots | 30,200 (without the KERNAL 23,000) |
| `disc`, radius 60 | 118,000 (first version 246,000) |
| `fill_rect` 100 x 100 | 81,000 (131,000) |
| ten letters | 31,000 (54,000) |
| example `cube`, one picture | 154,000: about 6 per second (first version 256,000) |

A raster interrupt comes at most one line later while something is drawn, three with text.

## Alternatives

- Tables with the address of each line (as in many C64 programs): 400 bytes, and about 60 cycles less for each shape, not for
  each dot.
- Filling by columns of fields, and circles completely in assembly: perhaps later, with `c64-fx` (S8), which needs a faster
  line anyway.

## Limits

- Clearing takes more than two pictures, so full-screen animation at 50 pictures per second isn't possible this way.
- No filling of any outline (flood fill), no thick lines.
- An NMI in just the 40 cycles of a dot is acknowledged, but doesn't reach the program's handler (as with `mem::with`).
- No real C64.

## Tests

`gfx_canvas_*`: a model draws each shape a second time with the simplest arithmetic, and all 8000 bytes are compared
(hires and multicolor, all pens, over each border, 32 lines); `gfx_canvas_irq` with raster interrupts and a fast NMI timer;
`gfx_canvas_fail`; picture test `canvas_pens` on PAL and two NTSC machines. Examples `chart` and `cube`. Of seven
deliberate breakages six were found at once. Without the blocked interrupts the first version of `gfx_canvas_irq` still passed; it
now counts against a timer, and finds that and the same mistake in the code for whole bytes.
