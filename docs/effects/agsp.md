# AGSP: the screen begins anywhere, and scrolls in every direction

`c64::fx::agsp` · code: `c64-rs/c64-fx/asm/agsp.s` · test: `c64rs-fx_vsp`, picture test `fx_agsp` · example
`wander` · decision: ADR 0066 · built from [FLD and line crunch](fld.md) and [VSP](vsp.md)

## What you see

A world four times the size of the screen glides by, up, down, sideways, diagonally, smoothly, 50 pictures a
second, and the C64 never copies its screen. "Any Given Screen Position" lets the screen begin at **any of its
1024 characters**. A step of one character to the side moves the start by 1, a step of one row by 40, and
only the characters that come in at the edges must be written: 22 for a step to the side, 40 for a step up or
down, and their colours. A scroller that copies does 1000 characters and 1000 colours per step.

## Three tricks in a row

AGSP is no new trick of the VIC. It combines three that this SDK already has, in a black band of lines above
the first row (from line 48 to 74 + `fine`), in this order:

1. **A gap** ([FLD](fld.md)): lines in which no row begins, from line 48 to just before the crunch.
2. **Line crunch** ([FLD](fld.md)): `start / 40` lines, each of which moves the screen's beginning by 40
   characters, one row.
3. **VSP** ([VSP](vsp.md)): one line, which moves it by the rest, `start % 40` characters.

Then the first row begins at line 75 + `fine`. The gap is as long as the crunch is short, so the first row is
always at the same line, whatever `start` is. With `fine` (0 to 7) the routine moves the first row down by
pixels; with `vic::set_scroll_x` and 38 columns the program moves the screen sideways by pixels. Together:
smooth scrolling in every direction.

The VIC's counters `VC` and `VCBASE` have 10 bits: after character 1023 comes character 0. And the colour RAM
has 1024 places, read at the same counter: **the colours move with the characters** for free, and wrap with them.

## Why VSP must come last

The first version did VSP first, in line 48, and then crunched. It did not work: `r` crunched lines moved the
screen by only `max(1, r − 7)` rows (measured). The reason is in VSP's last cycles. The routine writes the old
mode back in cycle 59, but the VIC asks "is the row over?" in cycle 58: YSCROLL still fits the VSP line then, so
the line is still a bad line, and the VIC stays in display state, with `RC` going from 7 to 0. The next 7 lines
are then an ordinary row (black, in the invalid mode), and a crunch only works when `RC` is 7.

As the last line before the first row, that does no harm: the first row begins with a proper bad line, which
sets `RC` to 0 in cycle 13 anyway.

## The cycles

| line | what the routine does |
|---|---|
| 34 | the interrupt; the routine prepares its values (its 14 lines of lead: it runs from line 37, the gap from 41) |
| 48 to G − 1 | the gap: YSCROLL = `(r + 3) & 7`, which fits no line nearby |
| G to F − 2 | crunch: the write in cycle 6 of each line, a loop of exactly one line through a slide |
| F − 1 | VSP: the write in cycle 13 + v (v = 40 − `start % 40`), after a slide of N − 21 + v cycles |
| F = 75 + `fine` | the old mode (written in cycle 59 of F − 1), the first row |

With `start % 40 = 0` the VSP write fits no line: **no VSP happens**, and with it none of [its risk](vsp.md#the-dark-side-vsp-can-corrupt-memory).
VICE with `-VICIIvspbug` confirms it: for `start` 0 and 40 it logs no VSP line, for 517 it logs them (77 in a run of 6 million cycles).

Why 75? 25 crunched lines and one VSP line take 26 lines, and the gap needs one line (48) before them: the
crunch must begin with a bad line, which the gap's last write prepares. 48 + 1 + 26 = 75.

**Measured in VICE** on PAL, NTSC and old NTSC, each cell of 21 to 22 rows checked against the expected place
(the test screen marks each 40th character with a letter, so that only one start fits): `start` 0, 39, 40, 77,
517, 1000 and 1023, with `fine` 0, 1, 2, 3, 5 and 7: all exact. The test program checks the vertical scrolling
that each `fine` leaves, all eight of them, in 64 pictures that each begin somewhere else.

## What it costs, what it needs

| | `fx::agsp` |
|---|---|
| processor time | lines 34 to 75 + `fine`; `fx_vsp`'s `time_left`: 855 per mille of an ordinary text screen's time is left on PAL, 825 and 824 on NTSC (counted: 865 and 838) |
| exact cycle | yes; `irq::start_stable_timer` (`Copper::start` starts it) |
| sprites | none in the band |
| rows | 22 at most below line 75 + `fine`; best with 24 rows (`ROWS25` off), see below |
| YSCROLL | left at `(75 + fine) & 7` for the rows; the next picture needs no `copper::scroll_y` |
| late pictures | `fx::agsp_late()` counts them; they show the screen from character 0 |

**24 rows, not 25.** No row can begin after line 247. With `fine` 5 to 7 the last row would begin at line 248 to
250; it doesn't, and with 25 rows the VIC shows its idle byte there (`$3FFF` of its bank) until the border
begins at line 251. With 24 rows the border begins at line 247 and hides it; at the top, line 55 instead of 51
is inside the black band anyway.

## Writing the edges

The screen holds 1024 characters, the VIC shows 22 rows of 40 = 880 of them; 144 are out of sight. When the
screen moves one character to the right (`start + 1`), the new right column of row `r` is at
`start + 40 r + 39`: that is where the left column of row `r + 1` was. The program writes the new characters
there **after** the picture is shown and before the next one begins (between line 247 and the interrupt in line
34), so no picture shows half of a step. `wander` does exactly this, with a world of 64 × 64 characters and
their colours in two arrays.

## Try it

- `wander` (example of `c64-fx`): a world of rooms glides around in a figure of eight, smoothly, at up to 4
  pixels a picture.
- The picture test `fx_agsp`: the screen begins at character 517, one line lower (`fine` 1).
