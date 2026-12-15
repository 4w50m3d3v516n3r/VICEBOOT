# ADR 0068: DYSP as an open band (`fx::open_sides`), timed with the timer in every line

Status: accepted (2026-12-15)

## The question

DYSP ("different Y sprite positions") shows eight sprites at their own heights over the whole width of the picture,
through the side borders. The side border opens only with a write in cycle 55 of every line, and only in lines
without a bad line; the sprites take 0 to 19 cycles of each line, depending on which of them are drawn there. How
does the SDK offer it?

## Decision

**An entry, `fx::open_sides(line, lines)`, that opens a band of the screen**: no row of text begins there (the
vertical scrolling changed in every line, as by `fx::fld`), and the side borders are open in every line. What the
sprites do in the band is the program's business, with the ordinary sprite registers. A DYSP is this band plus a few
lines of Rust (the example `dysp`); the same band serves sprite logos in the borders, or a sprite scroller across
the whole width.

**The time is measured in every line**: after the sprites' cycles the routine reads the CIA timer that runs in step
with the beam and jumps into a slide that ends in cycle 50. The sprites may be anywhere, any number, expanded or not;
nothing has to be prepared per picture.

**The loop is unrolled 8 times**, one block of exactly 64 bytes for each line & 7, with that line's value for `$D011`
built in: `ldy #` / `sty` is all a line needs for its scrolling. The slide (`lda #`, `bit zp`, `nop`) keeps the carry,
so the timer arithmetic needs no `sec`. Measured in VICE on PAL, NTSC and old NTSC: the slide is entered 7 to 28 bytes
before its end, of 36.

**The rules that follow from the VIC**: the band lies in the screen's lines (51 to 250); the line before it must not
be a bad line (the entry's first write of `$D011` would crunch it), so a band can't begin in a row's second line,
and then the entry does nothing; the vertical scrolling stays changed after the band, as with `fx::fld`. A picture
whose interrupt came late shows without the band, and `fx::open_sides_late` counts it.

## Alternatives

- **`$D017` stretching** (Compyx, Codebase64): all 8 sprites on in all lines and Y-expanded; switching the expansion
  per line lets each show its lines only where it should be. Every line costs the same, so no timing per line is
  needed. But each sprite has only 19 lines of picture, and the band is as high as the loop is long (64 lines there).
- **A table of cycles per sprite combination** (Compyx, Codebase64): each picture, mark the lines of each sprite and
  look up the waiting time (256 entries, found by trying). It costs time in every picture and a table built for one
  kind of machine; the timer needs neither.
- **A `Dysp` object that moves the sprites** (waves as parameters). The motion is where DYSPs differ; `fx::sine` and
  `vic::set_sprite_pos` make it in a few lines.

## Consequences

- From 13 lines before the band to its end the main program gets no time: with 160 lines on PAL, 138 of 312 lines
  are left.
- No rows of text in the band. Text above and below it, the rows after it moved down by the band (as with FLD).
- A multiplexer can't reuse sprites inside the band (its interrupts would come in the middle of the loop): 8 sprites.
