# AGSP: the screen begins anywhere, and scrolls in every direction

[`c64::fx::agsp`] · code: [`c64-rs/c64-fx/asm/agsp.s`](../../../../c64-rs/c64-fx/asm/agsp.s) · test: `c64rs-fx_vsp`, picture test `fx_agsp` · example
[`wander`](../../../../c64-rs/c64-fx/examples/wander.rs) · decision: [ADR 0066](../../../adr/0066-vsp-agsp.md) · built from [FLD and line crunch](fld.md) and [VSP](vsp.md)

![The example `wander`: a world of 64 × 64 characters glides by in every direction, and the screen is never copied](../../../../c64-rs/c64-fx/examples/wander.png)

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
| 34 | the interrupt; the routine prepares its values (its 14 lines of lead, measured: its entry runs from line 37, the code of the gap from 41, 6 lines to spare) |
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
screen moves one character, the characters coming in at one side are those going out at the other, one row
away. The program writes them, and then everything must change at once: the start, the fine scrolling down
(both in the entry) and the fine scrolling sideways (`$D016`). Changed in the middle of a picture, the picture is
torn, and the screen jumps by 8 pixels for one picture.

The time between two pictures is short: from line 247 to the entry in line 34, 99 lines on PAL, only 50 on NTSC.
`wander`'s first version did all its work there, and when a row and a column came in at once it took 233 lines
and ended at line 168 to 222 of the next picture: the screen flickered on its way (measured, test `fx_wander`).
The way out is to write each new character where the picture on the screen doesn't show it:

| the screen moves | the new characters | where they are in the picture on the screen | written |
|---|---|---|---|
| up (`start − 40`) | row 0 | out of sight, below the 22 rows | before the change |
| down (`start + 40`) | row 21 | out of sight, below the 22 rows | before the change |
| left (`start − 1`) | column 0 | column 39, which 38 columns always hide | before the change |
| right (`start + 1`) | column 39 | column 0, of which 38 columns still show 1 to 8 pixels | **after** the change: it is column 39 then |

38 columns show the pixels 31 to 334 (40 columns: 24 to 343): column 0, at 24 + XSCROLL, keeps 1 to 8 pixels,
column 39 none. A step right and up at once: row 0 without its column 39, which the column after the change
writes.

So the main loop computes the next picture and writes its new characters while this one is shown, waits for line
250, and changes the start, `fine` and XSCROLL together (build the entry, `fx::agsp(start, fine)`, before waiting;
`Copper::set` then takes about 600 cycles). That leaves the whole picture for the work, minus the entry's lines.

## Try it

- `wander` (example of `c64-fx`): a world of rooms glides around in a figure of eight, smoothly, at up to 4
  pixels a picture.
- The picture test `fx_agsp`: the screen begins at character 517, one line lower (`fine` 1).
