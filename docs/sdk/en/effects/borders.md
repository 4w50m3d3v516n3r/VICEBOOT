# Opening the borders

[`c64::fx::open_borders`] · code: [`c64-rs/c64-fx/asm/borders.s`](../../../../c64-rs/c64-fx/asm/borders.s) · test: `c64rs-fx_borders`, picture tests
`fx_borders` and `fx_borders_full`, example [`no_borders`](../../../../c64-rs/c64-fx/examples/no_borders.rs) · decision: [ADR 0062](../../../adr/0062-fx.md)

![The example `no_borders`: balls fly through the border below and above the text](../../../../c64-rs/c64-fx/examples/no_borders.png)

## What you see

The C64 draws a frame around its 320 × 200 dots: the border. Sprites can move into it, and vanish: the
border covers everything. Since the mid-1980s demos have shown sprites there anyway, below the text,
above it, and finally to the left and right of it, on every line of the picture. Nothing about it is a
bug in the emulator or a hardware modification; the VIC-II simply has a switch for its border, and you
can make it miss the moment it should turn the border on.

## How the VIC draws its border

Christian Bauer's article on the VIC-II (section 3.9, "The border unit") describes two flip-flops:

- **The vertical border flip-flop** is set when the beam reaches the *bottom* line, and cleared at the
  *top* line. The bottom line is 251 with 25 rows of text (`RSEL`, bit 3 of `$D011`, is 1) and 247 with
  24 rows; the top line is 51 or 55. The VIC compares in the last cycle of the line and again where
  the left border ends.
- **The main border flip-flop** is set when the beam reaches the *right* edge and cleared at the *left*
  one, but only while the vertical flip-flop isn't set. Right edge: X 344 with 40 columns (`CSEL`,
  bit 3 of `$D016`, is 1), X 335 with 38 columns. Left: 24 or 31.

The comparisons are exact: "the line is 251", not "the line is 251 or more". That is the whole trick.

## Below and above the text

Switch to 24 rows *after* line 247 and *before* line 251. Line 247 has passed, so the 24-row comparison
never matches; at line 251 the VIC compares with 247, and that doesn't match either. The vertical
flip-flop stays clear, the main one is cleared at the left edge of every line: no border, all the way
down and around to the next picture's line 51, where the VIC would clear it anyway.

Then switch back to 25 rows, but not before line 252. The comparison at the *left* border of line 251
also counts: with 25 rows there, the flip-flop is set after all (rule 4 in Bauer's list). Our routine
writes `RSEL = 0` in cycle 0 of line 249 and `RSEL = 1` in line 252, 3 lines apart; the window is
lines 248 to 250 for the first write and 252 to 246 for the second.

`$D011` has a catch: bit 7 is bit 8 of the beam's line when you read it, and bit 8 of the raster
interrupt's line when you write it. The routine writes the bit that `c64-irq` keeps for the next
interrupt (`c64_irq_compare8`), not the one it read.

## Left and right of the text

The same with columns, but the window is one clock cycle wide. The VIC compares X with 335 (38
columns) and 344 (40 columns) in the same line, 9 dots apart; the beam moves 8 dots per cycle. A
change to 38 columns in exactly cycle 55 of the line (Bauer counts it as cycle 56: he begins with 1)
comes after X 335 and before X 344: neither comparison matches, and the border doesn't start in this
line. Back to 40 columns afterwards, and the same again in every line that should have no border.

Two things make that cycle hard to hit:

**The interrupt's jitter.** An interrupt starts 0 to 7 cycles late, depending on the instruction it
interrupts. `c64-irq` measures the beam with CIA 2's timer B, which counts exactly one line (ADR 0041,
`Raster::stable`); its direct entries begin on the same cycle of their line in every picture
(`c64_beam_wait`).

**The sprites.** To draw a sprite, the VIC needs 2 cycles of the bus in every line it shows, for its
three bytes. Sprites 0 to 2 are fetched in cycles 57 to 62, sprites 3 to 7 in cycles 0 to 9 of the
next line. Three cycles before, the VIC pulls BA: from then on, the processor stops at its next read.
So 0 to 19 cycles of a line belong to the VIC, depending on the sprites in it. A loop with a fixed
number of cycles per line would need to know which sprites are where.

Our routine doesn't: in every line it reads the timer again, after the sprites' cycles, and waits the
rest in a "slide" (a run of `cmp #$c9`, one cycle per byte entered later):

```
SYNC    ; lda #N-21 / sec / sbc $dd06 / ... / jmp into the slide: continues in cycle 50
dec $d016       ; 6 cycles: writes the old value in cycle 54, the new one (38 columns) in 55
inc $d016       ; 6 cycles: 40 columns again; after the sprites, if there are any
dex / bne
```

**Why `dec` and not `sta`?** With sprite 0 in the line, BA goes low in cycle 54. A `sta $d016` that
writes in cycle 55 would read its last byte in cycle 54, and stop. A read-modify-write instruction
reads in cycles 50 to 53 and writes twice, in 54 and 55: writes go on for three cycles after BA. The
price: `$D016` has to be `%00x01000` (40 columns, no fine scrolling): `dec` makes `%00x00111`, and `inc`
gives it back. The routine sets it from line 249 to the end and puts the old value back then.

## Cycle budget (PAL, 63 cycles per line)

| | cycles |
|---|---|
| `SYNC` up to the slide | 21 |
| slide | 2 to 31 |
| `dec`, `inc` | 12 |
| `dex`, `bne` | 5 |
| the VIC: 8 sprites | 19 |

With eight sprites in a line the slide takes 5 to 8 cycles; without sprites about 26. The timer
must be read in cycle 3 to 33; counted in `borders.s`, it is read in cycle 7 to 31. The latest is the
first line after line 252 with all eight sprites (the `sty $d011` there); the picture test
`fx_borders_full` has them side by side over the whole width, from line 251 on.

**Proof that the cycle is exact**: with the constant one higher or lower (`sbc #20`, `sbc #22`) the
picture test shows the side borders closed in every line, and the upper and lower ones open.

## No bad lines

Every 8th line of the text (a "bad line") the VIC takes cycles 11 to 53 for the next row of
characters. A `dec` in cycle 50 can't happen there, so the routine opens side borders only from line
251 on, and stops at the next picture's line 47: the first bad line can be 48. Side borders next to the
text need other means (FLD or no bad lines at all), for a later effect.

## PAL and NTSC

The extra cycles of the NTSC VICs (64 per line on the oldest, 65 on the others) come after cycle 55,
so the cycle is the same on all of them. But the timer counts towards the *end* of a line: its
constant is `N - 21` for N cycles per line, from `c64_beam_cycles`, which `irq::start_stable_timer`
writes.

NTSC pictures have 262 or 263 lines: from line 251 to line 47 that is 59 lines, not 109; the routine
stops there by itself. The picture test runs on all three machines.

## What shows in the open border

The vertical flip-flop also switches the graphics off: in the open border the VIC is in its "idle
state" and repeats the byte at `$3FFF` of its 16 KB bank (`$39FF` with extended colour). In text
mode its 1-bits are black dots on the background colour, in bitmap modes everything is black. A demo
puts 0 there, or makes the background black.

A sprite's Y position has 8 bits. On a PAL machine (312 lines) Y 0 to 55 come twice in a picture: a
sprite with Y 10 shows at line 11, above the text, and at line 267, below it. The example
`no_borders` shows 16 balls with 8 sprites.

## Sources

- Christian Bauer, "The MOS 6567/6569 video controller (VIC-II) and its application in the Commodore
  64", sections 3.6.3 (timing of a line), 3.9 (the border unit), 3.14.1 (hyperscreen):
  https://cebix.net/VIC-Article.txt (read only; no licence stated).
- Measured in VICE x64sc (PAL 6569, NTSC 6567R8 and 6567R56A).
