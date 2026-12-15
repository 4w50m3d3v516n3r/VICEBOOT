# ADR 0069: A sine scroller with code generated for each letter, two character sets, 25 pictures a second

Status: accepted (2026-12-15)

## The question

SPEC §6 lists sine scrollers after DYCP and DYSP. A sine scroller is a line of text on a wave in which every column
of dots has its own height, so the letters bend. The DYCP's band (ADR 0067: column c of the band is one strip of
`8 × rows` bytes) works for it too, but the drawing is much more: up to 8 heights per letter instead of one. How do
we draw it, and how fast can it be on PAL and NTSC?

Codebase64's index of demo effects has no article on it (checked: `vic:demo_programming`), so there was no reference
to follow. Both ways below were built and measured.

## Decision

**`fx::SineScroller`: the DYCP's band, and a routine per letter that sets only the letter's dots.** `new` writes, for
each screen code of a given list (the scroll text itself will do), a routine of `ldy wave+k,x` per dot column with
dots and `lda (strip),y : ora #dot : sta (strip),y` per dot, `iny` between rows, `rts`. `draw(text, phase)` clears
each column's old place (an unrolled `sta (strip),y : dey`, entered at the right place) and calls the letter's
routine, or copies the letter's 8 bytes where all 8 dot columns stand at one height (as the DYCP does, 13 cycles a
byte). The heights: dot column k of column c at `wave[phase + 8 c + k]`; tables of the least and the most height of
each 8 indices give the old and new places without a loop.

**Two character sets, one picture in two.** A picture takes 16,000 to 27,000 cycles for a smooth wave (measured:
`fx_sine`), more than a picture of the VIC. `draw` writes into the hidden set, `flip` swaps them. The example swaps
in a raster interrupt below the screen once a picture is ready and two pictures have passed: 25 pictures a second,
evenly. The test runs that schedule with the screen on: 0 late pictures of 62 for three waves on PAL, NTSC and old
NTSC, at least 70 lines to spare.

**A work area at a multiple of 256**: 1,288 bytes of tables (least, most, each code's routine, the wave) and the
letters' code, 160 to 260 bytes each with the C64's font. The code generator and the tables are assembly too
(`c64_fx_sine_letter`, `c64_fx_sine_tables`): 20,000 cycles a letter, 56,000 for a wave.

## Alternatives

- **Runs with masks** (built first, measured): neighbouring dot columns at one height form a run; for each run the
  letter's 8 bytes ANDed with its mask, ORed into the strip. No extra memory. But each run costs the 8 bytes again,
  and a steeper wave has more runs: 30,107 to 31,030 cycles for `sine(20, 8)`, 42,384 to 44,534 for `sine(20, 20)`,
  against 20,250 to 23,771 and 23,712 to 25,391 now. With the screen on, it was late in 51 to 62 of 62 pictures on
  the NTSC machines even with the gentle wave.
- **Code per letter in Rust**: the same output, but 1,670,000 cycles for 29 letters with iterators (850,000 with
  plain loops) and 2.7 KB of program, against 640,000 and about 350 bytes of assembly.
- **50 pictures a second**: not with 40 letters of 8×8 dots; the letters' dots alone (about 26 per capital, 13
  cycles each) take a whole NTSC picture. A narrower band or a smaller font could; a `columns` parameter can come
  when a demo needs it.
- **Coarser columns (2 or 4 dots)**: with runs they were faster (4 dots: 30,919), with code per letter they gain
  nothing, since the cost is per dot. A wave whose heights come in pairs still works and looks coarser.
- **No font for the flat case** (code for it too): 420 cycles instead of about 150 per column; the font copy stays.

## Consequences

- The sine scroller needs memory: two sets of 2 KB, the font, and about 6 to 9 KB of work area for a scroll text's
  letters. The example uses the RAM under the KERNAL.
- `new` takes a third to half a second; letters not in the list show as empty columns.
- The routine writes into its own code: not reentrant, not from an interrupt while the main program draws.
- The schedule (draw, flip, swap in the interrupt) is the example's and the test's; it isn't in the API, because
  demos combine it with their own raster tables.
