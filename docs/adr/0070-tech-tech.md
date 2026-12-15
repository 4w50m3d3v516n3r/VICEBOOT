# ADR 0070: Tech-tech with character sets, flags in the line table, 13 lines of lead

Status: accepted (2026-12-15)

## The question

SPEC §6 lists tech-tech: a logo whose lines each move to the side on their own. The fine scrolling (`$D016`) gives
0 to 7 dots per line (`copper::wave`); a tech-tech needs more. How, how far, and with what timing on PAL and NTSC?

References read (not built or run): Albert's article in C=Hacking #7 (1991, character sets) and Compyx's tech-tech
with an FLI routine (Codebase64, 2016: 14 screens, `$D011` forcing a bad line in every line).

## Decision

**Character sets, as Albert does.** The VIC reads a row's codes only in its bad line, but the dots of each
character in every line, from the set `$D018` names then. `fx::TechTech::show` writes the logo into 1 to 8 sets,
set k with the logo k characters further right, and the logo's own codes (`width + sets - 1` per row, code 0
empty) into the screen. The entry `fx::tech_tech(line, lines)` writes `$D016` (cycle 2) and `$D018` (cycle 10) in
every line of the band: 0 to `8 × sets - 1` dots.

**A table with flags instead of counters.** Bits 6 and 7 of `$D016` mean nothing to the VIC: bit 6 marks a bad
line, bit 7 the line after the band. A line costs 22 cycles plus copper's timer wait, instead of the 36 of copper's
LIST, which counts lines left and lines to the next bad one. The routine computes where the bad lines are when its
interrupt comes and publishes it; `set` marks them in the buffer it fills next and tags the buffer with it; a buffer
whose tag doesn't fit is not shown (one picture after `show` or after a change of the vertical scrolling).

**Two buffers; `set` waits.** `set(places)` fills the buffer the routine doesn't read, by a 6502 loop over a table
of the 64 places (33 cycles a line), and waits first until the routine has taken the last one: once a picture.

**13 lines of lead.** The interrupt comes 13 lines before the band; with copper's 11 the routine reached
`c64_beam_wait` too late on PAL for a band right after a bad line (picture test: its first line at place 0). A late
start or a wrong end line counts in `fx::tech_tech_late`, once per picture.

## Alternatives

- **FLI screens (Compyx).** 14 screens, a bad line forced in every line: 112 dots of reach, but 40 cycles of every
  line go to the VIC, the FLI bug hides 3 columns, and the screens cost 14 KB. Character sets reach 64 dots with
  the processor free between the lines' writes.
- **Copper's LIST loop as it is** (36 cycles and counters). Built first; it works without sprites, but its 36
  cycles and the wait leave a PAL line little for sprites (copper's docs allow one). The flags save 14 cycles a
  line (counted from the code, not measured against it).
- **Marking the bad lines in the interrupt every picture.** Built: about 24 cycles per bad line before the band;
  with 120 lines and a bad line in the lead it wasn't ready in time on PAL (all pictures late in the test).
- **`set` in Rust.** Built: about 100 cycles a line (4,855 for 48 lines); a band of 120 lines then ran at 25
  pictures a second. The 6502 loop: 1,928 and 4,304 cycles for 48 and 120 lines.
- **One sprite or more anywhere.** Not possible with this timing: each sprite takes 2 cycles plus 3 for its group,
  and in a bad line just before the band `c64_beam_wait` counts on exactly 43 cycles of the VIC. Measured and
  documented instead (`docs/effects/techtech.md`): one sprite is fine except sprites 5 to 7 in that bad line on PAL.

## Consequences

- One band at a time (the tables are global); `places` must have as many entries as the band has lines.
- The processor is the routine's from 13 lines before the band to its end; `set` waits for the picture.
- `show` costs about 270,000 cycles for 8 sets (once). `TechTech::show` is 2.9 KB of code, `new` 1.3 KB (with
  their checks).
- Tests: `c64rs-fx_techtech` (sets and screen against a model, tables, marks, tag, times), `c64rs-fx_techtech_band`
  (six bands, sprites, the late control), picture tests `fx_techtech` and `fx_techtech_end` (0 wrong dots on three
  machines; the band one line off as a control: 3,912 and 2,837).
