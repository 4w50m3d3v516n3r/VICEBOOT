# Sine scroller: every column of dots at its own height

[`c64::fx::SineScroller`] · code: [`c64-rs/c64-fx/asm/sine.s`](../../../../c64-rs/c64-fx/asm/sine.s) · test: `c64rs-fx_sine`, picture test `fx_sine` · example
[`sine_scroller`](../../../../c64-rs/c64-fx/examples/sine_scroller.rs) · decision: [ADR 0069](../../../adr/0069-sine-scroller.md)

![The example `sine_scroller`: a rainbow text on two waves, every column of dots at its own height](../../../../c64-rs/c64-fx/examples/sine_scroller.png)

## What you see

A line of text that runs along a wave, and the letters *bend* with it: the left edge of an "M" can stand three
lines higher than its right edge, an "O" leans into the slope. Where a [DYCP](dycp.md) lifts whole letters, the
sine scroller gives each of the 320 columns of dots its own height. It is the smooth big brother of the DYCP, and
one of the effects people remember from intros.

Like the DYCP it is a drawing trick, not a timing trick: no register changes at an exact cycle. The work is all
in the drawing, and there is a lot of it.

Codebase64's index of demo effects ([`vic:demo_programming`](https://codebase.c64.org/doku.php?id=vic:demo_programming))
has 1×1 scrollers, the DYCP, tech-tech and much more, but no article on a scroller that waves dot column by dot
column. So this one is designed from the ground up, and measured at every step.

## The band: the DYCP's

The scroller uses the same special screen as the DYCP:

- A **band** of `rows` rows (2 to 6) in which every place shows a different character code. Column `c` holds the
  codes `c × rows` to `c × rows + rows − 1`, one below the other.
- So the dots of one column are **one strip of `8 × rows` bytes** in the character set. Byte `y` is `y` lines
  below the band's top.

In the DYCP a letter's 8 bytes go to byte `h` of its strip. Here each of its 8 **dot columns** has its own height:
dot column `k` of screen column `c` stands `wave[phase + 8 c + k]` lines down. A dot of the letter's row `r` in dot
column `k` is bit `7 − k` of byte `h_k + r` in the strip.

## The first way: runs (measured, then dropped)

The obvious way: neighbouring dot columns at the same height form a *run*, with a mask of their bits. Per column:
find the runs, clear the old place, then for each run copy the letter's 8 bytes, AND them with the run's mask and
OR them into the strip (`lda (font),y : and mask : ora (strip),y : sta (strip),y`, 21 cycles a byte). A column whose
8 dot columns stand at one height is a DYCP column: one copy, no mask.

It is short and needs no memory. It is also slow, and its time grows with the steepness of the wave, because a
steeper wave cuts a letter into more runs, and each run costs all 8 bytes again. Measured (`fx_sine`, 40 columns,
6 rows, screen off), after three improvements (clear only the old place, store the first run instead of ORing it,
skip rows a run's mask leaves empty):

| wave | cycles a picture |
|---|---|
| flat (all at one height) | 20,809 |
| `fx::sine(20, 8)`: gentle | 30,107 to 31,030 |
| `fx::sine(20, 20)` | 42,384 to 44,534 |
| the same in 2-dot steps | 40,212 |
| the same in 4-dot steps | 30,919 |

Too slow even for one picture in two: with the screen on, the example's schedule (below) was late in 51 to 62 of
62 pictures on the NTSC machines, even with the gentle wave.

## The way it is done: a little program for each letter

The trick of the demo coders: don't loop over the letter's bytes, write code that *is* the letter. For each letter
of the text, `SineScroller::new` writes a routine that sets exactly the dots the letter has:

```
ldy wave+k,x          ; for each dot column k with dots: its height (X = phase + 8 c)
lda (strip),y         ; for each of its dots, top to bottom:
ora #%00100000        ;   the dot's bit
sta (strip),y         ;   13 cycles a dot
iny                   ; from row to row
...
rts
```

A capital of the C64's font has about 26 dots: about 420 cycles, **whatever the wave**. No masks, no runs, no AND.
Before it, the column's old place gets zeros (an unrolled `sta (strip),y : dey`, entered at the right place: 8
cycles a byte), and where all 8 dot columns stand at one height the DYCP's copy is faster (13 cycles a byte), so
the drawing takes that.

Where the heights come from: the wave lives in the work area, 256 heights and the first 8 once more (so that no
index wraps), and the letters' code reads it with `ldy wave+k,x`. Two tables of 256 bytes hold the least and the
most height of the 8 dot columns from each index: the old and the new place of a column, without a loop.

**Measured** (`fx_sine`, 40 columns, 6 rows, the C64's font, screen off; the example's motion, 32 pictures):

| wave | cycles a picture | the runs, for comparison |
|---|---|---|
| flat | 16,430 to 16,493 | 20,809 |
| `fx::sine(20, 8)` | 20,250 to 23,771 | 30,107 to 31,030 |
| `fx::sine(20, 20)` | 23,712 to 25,391 | 42,384 to 44,534 |
| twice as steep (two waves over 256 dots) | 24,545 to 26,268 | |
| worst: every dot column jumps from top to bottom | 37,461 | 85,846 |

The worst case isn't a wave any more: every column's 48 bytes must be cleared. For any smooth wave, the time stays
between 16,000 and 27,000 cycles.

## Two character sets, 25 pictures a second

A PAL picture has 19,656 cycles, an NTSC one 17,095 (old NTSC 16,768), and the bad lines of the text take about
1,000 of them. 25,000 cycles don't fit into one. So the scroller has **two character sets**: `draw` writes into the
one the VIC doesn't show, and `flip` swaps them.

The example lets a raster interrupt below the screen (line 252) do the swap: it writes `$D018` (the set) and `$D016`
(the fine scrolling) once a picture is ready **and** two pictures have passed since the last swap. So the scroller
runs at exactly 25 pictures a second, evenly, also when a picture is drawn faster. The test `schedules` runs this
loop with the screen on, on PAL and both NTSC machines, 62 pictures for each of three waves:

| machine | late pictures | lines to spare at the least: `sine(20, 8)` / `sine(20, 20)` / twice as steep |
|---|---|---|
| PAL | 0 | 203 / 186 / 171 |
| NTSC | 0 | 110 / 93 / 79 |
| old NTSC | 0 | 101 / 84 / 70 |

Each set keeps its own record of where each column's dots are, so clearing works although each set is drawn only
every second picture.

## Scrolling and the wave

The text moves sideways with the fine scrolling (`$D016`, 0 to 7 dots) and every 8 dots by a whole letter, as in
any scroll text. The wave belongs to the screen, not to the letters: with the fine scrolling `s`, the letters stand
`s` dots to the right, so `phase = p + s` keeps the wave where it is while the letters run along it. Change `p` to
make the wave travel. The band uses the 38-column mode, so the letters come and go behind the border.

## The work area

`new` needs a work area at a multiple of 256:

| | bytes |
|---|---|
| the least and the most height from each index | 512 |
| each screen code's routine (low and high byte; high 0: no routine, the column stays empty) | 512 |
| the wave and its first 8 heights once more | 264 |
| the letters' code | 160 to 260 for each letter of the C64's font (29 letters: 5,411 bytes) |

The example puts it under the KERNAL (`mem::prepare!(mem::Config::Io)`, `mem::claim_under_kernal()`): 8 KB, enough
for capitals, space and a few signs. Pass the scroll text itself as the letters: each one gets its code once.
`free()` tells what is left. Writing the code takes about 20,000 cycles a letter (29 letters: 640,000, a third of a
second, in assembly: the same in Rust with iterators took 1,670,000 and 2.7 KB of program); `set_wave` about 56,000.

## What it costs, what it needs

| | `fx::SineScroller` |
|---|---|
| processor time | 16,000 to 27,000 cycles a picture for a smooth wave; one picture in two |
| exact cycle | no; the swap belongs below the band |
| memory | two character sets (2 KB each, where the VIC can see them), a font in RAM (at `$xx00`), the work area (1,288 bytes and the letters' code), 190 bytes of state |
| the rest of the screen | shows the band's characters: give it a character no column uses (255, cleared in both sets), or a raster split |

## Mistakes worth not repeating

- **The stack is below `$D000`.** The test first put the work area at `$B000` to `$CBFF`. `mem::check_target` was
  happy, because it looks at the stack pointer of the moment; deeper calls later wrote their stack into the tables.
  The panic message then printed the wave as text. Leave the stack room, or use the RAM under the KERNAL.
- **`8 * c as u8`** with `c` up to 39 overflows (release builds check it): again. `(8 * c) as u8`.

## Try it

- `sine_scroller` (example of `c64-fx`): a rainbow text on two waves, 25 pictures a second.
- The picture test `fx_sine`: dot column `x` at `fx::sine(20, 20)[3 x]`, checked dot by dot in VICE's raw picture on
  the three machines (0 wrong of 64,000; with the wave one step off, 210 wrong).
