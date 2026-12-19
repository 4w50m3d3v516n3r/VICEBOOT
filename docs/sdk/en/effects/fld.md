# FLD and line crunch: rows of text that move without moving

[`c64::fx::fld`], [`c64::fx::line_crunch`] · code: [`c64-rs/c64-fx/asm/fld.s`](../../../../c64-rs/c64-fx/asm/fld.s) · test: `c64rs-fx_fld`, picture tests
`fx_fld` and `fx_crunch`, examples [`bounce`](../../../../c64-rs/c64-fx/examples/bounce.rs) and [`roll`](../../../../c64-rs/c64-fx/examples/roll.rs) · decision: [ADR 0065](../../../adr/0065-fld.md)

![The example `bounce`: a logo bounces on a gap of empty lines, and the text below it stands still](../../../../c64-rs/c64-fx/examples/bounce.png)

## What you see

A logo that bounces up and down, 50 times a second, smoothly, while the text below it stands still. On a
machine that moves 1 MHz worth of bytes, shifting a whole screen line by line would eat most of the frame.
These two tricks don't move a single byte. They tell the VIC-II *where* to begin its rows of text, and the
VIC does the rest:

- **FLD**, "Flexible Line Distance", opens a gap: for as many lines as you like the VIC begins no row,
  and everything below comes that much later. The screen moves **down**.
- **Line crunch** squeezes rows of text into one line each: the rows below come up 7 lines per crunched row,
  and the screen shows what lies further on in its memory. The screen moves **up**.

Both come from Christian Bauer's article on the VIC-II, sections 3.14.2 (FLD) and 3.14.4 (line crunch). The
VIC's rules behind them are in section 3.7; VICE implements them in `vice/src/viciisc/vicii-cycle.c`
(`check_badline`), which is where the details below were checked.

## How the VIC begins a row

The VIC shows text in rows of 8 lines. It doesn't count rows: it looks at every line from 48 to 247 and asks
one question, *do the lowest three bits of this line equal YSCROLL* (`$D011`, bits 0–2)? If yes, the line is a
**bad line**, and a new row begins:

| when (our cycle; Bauer's is one more) | what the VIC does in a bad line |
|---|---|
| any cycle with the condition true | goes into *display state*: it shows graphics, and its counter `VC` counts the 40 characters of the line |
| 11 | asks the processor for the bus (BA low): it needs it from cycle 14 on |
| 13 | sets its row counter `RC` to 0: the first of the row's 8 lines |
| 14–53 | reads the row's 40 characters and their colours (the processor waits) |
| 58 | `RC` is 7? Then the row is over: idle state, and `VCBASE` (where the next row begins) moves 40 on |

With YSCROLL at 3, the usual value, the rows begin at lines 51, 59, 67 ... 243: 25 rows.

## FLD: a scrolling that never fits

Change YSCROLL in every line so that it never equals the line's lowest bits, and no row begins. The row that
was being shown ends after its 8 lines, then the VIC is idle: it shows the background colour and, in black, the
dots of the last byte of its 16 KB (`$3FFF` in the first bank; in bitmap mode everything is black). When you stop,
YSCROLL is set to fit the next line, and the next row begins there, with exactly the characters that would have
come anyway. They come later, that's all.

Our routine doesn't need an exact cycle for that, and that makes it robust. It reads the line `r` from `$D012`
and writes YSCROLL = `(r + 3) & 7`. That value fits neither `r` nor `r + 1` nor `r + 2`. Its write lands at
most 14 cycles after the read (19 more if the VIC fetches sprites in between), and the loop writes again 21
cycles later: no line ever meets a value that fits it. Sprites, NTSC machines with their 64 or 65 cycles a line,
a late interrupt: none of them matters. The last line of the gap gets `(last + 1) & 7`, and the rows go on.

One thing must be exact: no write may reach the gap's first line too late. If that line would be a bad line, a
value that fits it for even one cycle puts the VIC into display state, and that is a crunch, not a gap (see
below). So the loop starts in the line before, as soon as `$D012` shows it. Its interrupt comes 8 lines before
the gap: we tried 4 first, and the routine arrived after the bad line it was meant to prevent (in the picture test
the gap came one row late, lines 101 to 105 instead of 93 to 105). 8 lines, as for the other direct entries, give
it room.

## Line crunch: begin a row, then take it back

Now the reverse: let YSCROLL fit at the beginning of the line, so that the VIC goes into display state, and make
it not fit any more **before cycle 11**, before the VIC asks for the bus. What happens:

- The VIC is in display state: it shows a line, and `VC` counts 40 characters.
- It never set `RC` to 0 (that would have been in cycle 13): `RC` is still 7 from the row before.
- In cycle 58 `RC` is 7: the row is over, and `VCBASE` moves 40 characters on.

A whole row has gone by in one line. Do it again in the next line, and the next: each crunched line skips a row.
After `rows` of them, YSCROLL fits the next line properly, and an ordinary row begins there, `rows` rows further
on in the screen's memory. The VIC reads no characters in a crunched line (it never takes the bus), so it shows
the last line of the previous row's characters, the "pile" Bauer describes. We hide it: the crunched lines are
written in an invalid mode (ECM and bitmap at once), in which the VIC shows only black. The old mode comes back in
cycle 61 of the last crunched line, in the right border.

This one is exact. **Measured in VICE on PAL, NTSC and old NTSC**, with the write moved one cycle at a time:

| the write of `$D011` lands in our cycle | result |
|---|---|
| −1 (the line before) | no row begins in the line: a gap of one line, not a crunch |
| 0 to 11 | crunch |
| 12 and later | an ordinary row (the VIC has asked for the bus and set `RC` to 0) |

The routine writes in **cycle 6**, in the middle. Its loop takes exactly one line: `sta $d011` plus 13 cycles,
then `N - 23` cycles in a "slide" (a run of `cmp #$c9` bytes, entered as far from its end as needed; each byte
costs a cycle), and a `jmp` back. `N` is 63, 64 or 65, from the stable timer's measurement. The picture test
`fx_crunch` crunches 20 rows: a loop one cycle too short would drift out of the 12-cycle window after 7 lines,
one cycle too long after 6. Both controls were run and fail as predicted.

## What it costs, what it needs

| | FLD | line crunch |
|---|---|---|
| processor time | from 8 lines before the gap to its end | from 8 lines before to the last crunched line |
| exact cycle | no; no stable timer either | yes; `irq::start_stable_timer` |
| sprites | allowed | none in the crunched lines and the line before |
| `line` | 16 to 247; best a row's first line (51, 59 ...) | a row's first line, 48 to 247 (else nothing happens) |

`fx_fld`'s `time_left` measures a gap of 150 lines from line 51: 483 per mille of an ordinary text screen's time
is left on PAL (counted: 507), 377 and 374 on the NTSC machines (counted: 409). The rest is the interrupt's.

**Both leave YSCROLL changed** for the rest of the picture: the rows below the gap or the crunch must go on every 8
lines from where they begin. So the next picture would begin with that value, too. Put it back below line 247,
where no row can begin any more: `copper::scroll_y(258, 3)` in the table, or the main program after
`vic::wait_line(251)`. `bounce` needs neither: its two gaps add up to 40 lines, a multiple of 8.

**An FLD gap can't follow a crunch directly**, nor the other way round: each is a direct entry, whose interrupt
comes 8 lines before its line, while the one before still runs. That is why `roll` combines the crunch with
YSCROLL itself: crunching `r` rows moves the text up `7 r` lines, and the first row's line, 48 to 54, adds −3 to
+3 more; lines 48 to 50 are hidden by the border.

## PAL and NTSC

The lines are the same on all three machines: bad lines are possible from 48 to 247 everywhere. Only the crunch's
loop knows the machine, through its slide. The picture tests run on PAL, NTSC and old NTSC and show the same
lines on each.

## Try it

- `bounce`: a logo with a gap above and one below it, `40 − gap` lines; the text below it stands still.
- `roll`: the screen rolls up line by line, 0 to 161 lines and back; a gap at the bottom hides what lies beyond
  the screen's 1000 characters (the sprite pointers, then the screen's beginning again).
