# DYCP: every letter at its own height

[`c64::fx::Dycp`], [`fx::sine`], [`fx::sample`] · code: [`c64-rs/c64-fx/asm/dycp.s`](../../../../c64-rs/c64-fx/asm/dycp.s) · test: `c64rs-fx_dycp`, picture test
`fx_dycp` · example [`dycp`](../../../../c64-rs/c64-fx/examples/dycp.rs) · decision: [ADR 0067](../../../adr/0067-dycp.md)

![The example `dycp`: a rainbow scroll text on a wave, every letter at its own height](../../../../c64-rs/c64-fx/examples/dycp.png)

## What you see

A scroll text that rides on a wave: every letter at its own height, the wave rolling through them, the text
sliding along, smoothly, 50 times a second. "Different Y Character Position" is one of the oldest demo effects
and still one of the nicest. It is a drawing trick, not a timing trick: no register is changed at an exact
cycle, the VIC just shows a character set that the program redraws in every picture.

The reference is the C=Hacking net magazine #6 (Pasi 'Albert' Ojala, 1991–92, "The Demo Corner: DYCP"), read
on [Codebase64](https://codebase.c64.org/doku.php?id=magazines:chacking6). Our code is our own.

## The trick: a column of characters is a strip of memory

A letter of the C64's font is 8 bytes, one per line. To put it 3 lines lower, you'd have to draw it across two
characters, the top 5 lines in one and the bottom 3 in the one below. DYCP makes that easy with a special screen:

- A **band** of `rows` rows (2 to 6) in which every place shows a different character code. Column `c` holds the
  codes `c × rows` to `c × rows + rows − 1`, one below the other.
- In the character set those codes follow each other, so the dots of one column are **one strip of `8 × rows`
  bytes**: byte 0 is the column's top line, byte `8 × rows − 1` its bottom line.
- A letter drawn at byte `y` of its strip stands `y` lines down. Any `y` from 0 to `8 × rows − 8`.

With 6 rows the band uses 40 × 6 = 240 of the 256 codes, and each letter can stand anywhere in 41 lines.

## Drawing a picture

For each of the 40 columns, `Dycp::draw` does two things:

1. **Clear what the letter leaves.** It knows where the column's letter stood (`old`) and where it will stand
   (`new`). Only the bytes of the old place that the new one doesn't cover get zeros: a letter that moved down 2
   lines needs 2 bytes cleared, not 48.
2. **Copy the letter's 8 bytes** from the font to byte `new` of the strip.

The 6502 code keeps the column in X and reads the heights, the text and the places with `absolute,X`, their
addresses written into the loop when it starts. The letter's address in the font, minus `new`, goes into a
zero-page pointer, so that one index Y serves both the font and the strip: `lda (font),y / sta (strip),y / iny`,
13 cycles a byte. The font must begin at a multiple of 256 (its page plus `code / 32` is the high byte, `8 × code`
the low one).

**Measured** (`fx_dycp`, screen off, 40 columns):

| the letters | cycles | a column |
|---|---|---|
| stand still | 8,952 | 224 |
| all move one line | 10,392 | 260 |
| all jump 8 lines or more | 13,952 | 349 |
| a wave of 16 angle steps a column, 4 a picture | 9,172 to 12,715 | |
| the example's wave: 8 steps a column, 3 a picture | 9,534 to 11,496 | |

A PAL picture has 19,656 cycles, an NTSC one 17,095 (old NTSC 16,768). DYCP takes half to two thirds of it.

## When to draw

The VIC reads the character set while it shows the band. Change a strip while the beam is in it, and that picture
shows half the old letter and half the new one. So the program draws **after the beam has left the band, and must
be done before it comes back**. With the band at lines 115 to 162, that leaves 264 lines on PAL, but only 215 on
NTSC: about 14,000 cycles, minus the bad lines of the rows below and above.

That is the real budget, and the example taught it the hard way, step by step:

- The first version computed letters and heights in Rust (an index with `%` and a sine of parabolas per column):
  8,300 cycles before drawing. With the drawing, a loop took 4.4 pictures.
- Two character sets came next: draw into the hidden one while the VIC shows the other, and the drawing may take
  a whole picture. On NTSC a loop still took two pictures (14,700 cycles of drawing plus 4,100 of Rust before it).
  And each set is redrawn only every second picture, so its letters move twice as far, with twice as much to clear.
  Back to one set, and to making the work smaller.
- `fx::sample` in assembly, the message with its first 40 letters repeated at its end (40 letters from any place
  without copying), the KERNAL's 60 Hz tick off (`irq::install(); irq::set_kernal_tick(false)`), and the next
  letters and heights prepared *while* the band is shown (that doesn't touch the character set).
- **A gentle wave is a fast wave.** When the scroll text moves on by a column, every column gets the next letter at
  once, and its height jumps by a column's angle plus a picture's. With 16 angle steps a column, that is up to 9
  lines: pictures of up to 12,715 cycles. With 8 steps a column and 3 a picture, 11,496 at most.
- The test `schedule` runs the example's loop (screen on, 160 pictures, three machines). With the gentle wave, the
  routine as it was then still ended in lines 116 (NTSC) and 121 (old NTSC, 15 pictures of 160), inside the band.
  So the routine got faster: the column in X, `absolute,X` for heights, text and places, 660 to 850 cycles less.
  Now the drawing ends at line 54 of the next picture on PAL, 100 and 105 on the NTSC machines, before 115 every
  time.

## Waves: `fx::sine` and `fx::sample`

Every effect that waves needs a sine table. `fx::sine(middle, amplitude)` makes 256 entries while compiling, from
a quarter wave in 16 bits; a `static` costs 256 bytes and no time. `fx::sample(table, angle, step, out)` fills
`out[k] = table[angle + k × step]`: the 40 heights of a DYCP band in 1,107 cycles (assembly, 25 to 26 cycles a
value; the same loop in Rust took 3,058).

The example anchors the wave to the screen, not to the letters: column `c` gets the angle `phase − fine + 8 c`,
where `fine` is the fine scrolling's dots. So the wave stands still while the letters slide through it.

## What it costs, what it needs

| | `fx::Dycp` |
|---|---|
| processor time | 9,000 to 14,000 cycles a picture (above) |
| exact cycle | no; no interrupt at all |
| memory | its character set (2 KB, where the VIC can see it), a font in RAM (at `$xx00`), 50 bytes of state |
| the rest of the screen | shows the band's characters: give it a character no column uses (255, cleared), or switch the character set with a raster split |

## PAL and NTSC

The drawing is the same; only the time between two bands differs. The schedule test runs on all three machines.

## Try it

- `dycp` (example of `c64-fx`): a rainbow scroll text on a wave.
- The picture test `fx_dycp`: each column at `(7 c) % 41` lines, checked dot by dot on the three machines.
