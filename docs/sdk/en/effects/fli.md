# FLI and AFLI: a colour for every line

[`c64::fx::Fli`], [`c64::fx::fli`], [`c64::fx::fli_late`] · code: [`c64-rs/c64-fx/asm/fli.s`](../../../../c64-rs/c64-fx/asm/fli.s) · test: `c64rs-fx_fli`,
picture tests `fx_fli` and `fx_afli`, example [`aurora`](../../../../c64-rs/c64-fx/examples/aurora.rs) · the picture's maker: `tools/make_fli.py` · decision: [ADR 0064](../../../adr/0064-fli.md)

![The example `aurora`: northern lights over a lake, with other colours in every line](../../../../c64-rs/c64-fx/examples/aurora.png)

## What you see

A C64 bitmap has its colours by the square. In hires each 8 × 8 dots have two colours. In multicolour, 4 × 8
(double-wide) dots have three of their own plus the background. A blue sky with an orange sunset in the same square
of 8 lines can't be drawn.

FLI ("Flexible Line Interpretation") gives every *line* of the square its own colours. Each
4 × 1 dots have three colours of their own and a background that changes from line to line. In hires (AFLI) each
8 × 1 dots have two. Pictures look as if the C64 had a much finer colour grid.

```rust
# #![no_std]
# #![no_main]
# use c64::prelude::*;
c64::main!(start, stack_top = 0xC000); // the picture needs $C000 to $DFFF

static TABLE: [Raster; 1] = [fx::fli()];

fn start() {
    let file = mem::claim(17_474).into_slice(0);
    // ... load an FLI Graph file (.bml) into it, with the IRQ loader for example ...
    fx::Fli::new(file).show();
    irq::start_stable_timer();
    irq::set_rasters(&TABLE);
}
```

The example [`aurora`](../../../../c64-rs/c64-fx/examples/aurora.rs) does exactly this, and shows northern lights over a lake.

## Where the colours come from

In bitmap mode the VIC finds each square's colours in the **screen** (the 1,000 bytes that hold characters in
text mode): the upper 4 bits are one colour, the lower 4 another. In multicolour the **colour RAM** at `$D800`
gives the third. The VIC reads the screen in a **bad line**, the first line of each row of characters. It
stops the processor for 40 cycles, reads 40 bytes and keeps them in a small store for the next 8 lines (the
"c-accesses", Christian Bauer's article on the VIC-II, section 3.5).

Two facts make FLI possible:

1. A line is a bad line when the lowest 3 bits of the line number equal **YSCROLL**, the lowest 3 bits of
   `$D011`. The program can change YSCROLL in every line. So it can make *every* line a bad line, and the VIC
   then reads 40 new colour bytes in every line.
2. Which screen the VIC reads comes from `$D018`. With 8 screens in memory and a new `$D018` in each line,
   each line of a square gets its colours from a screen of its own.

The dots themselves don't change: the bitmap at `$E000` is read as always. The VIC's **row counter** (RC, 0 to 7),
which picks the line of the 8 bytes of each square, must go on counting. If a bad line restarted it, every line would
show the top line's dots.

## The cycle that does it

Bauer's article (sections 3.7.2 and 3.14.3) has the rule: in the first half of cycle 14 of each line (our cycle 13;
c64-irq counts from 0) the VIC resets RC to 0 if that line is a bad line at that moment. It starts reading colours
(c-accesses) from cycle 15 (our 14) if there is a bad line then.

So the write to `$D011` must land **in the second half of our cycle 13**, the processor's half. When the VIC checks
for RC, the line isn't a bad line yet: RC goes on counting. One cycle later it is a bad line: the VIC reads the
colours.

There is a price. The VIC has to tell the processor 3 cycles in advance that it wants the bus (BA low), but the
decision came only now. So the first three c-accesses happen while the processor still owns the bus, and they read
`$FF`: **light grey** as both screen colours. The colour RAM's 4 bits come through other data lines, which are open
(Bauer, 3.14.6), but not from the cell's own place: some colour. That is the famous **FLI bug**: the
left 24 dots of every line from 52 to 247 show garbage. Only the background is right there. Good FLI pictures draw
only background in those 24 dots (`tools/make_fli.py` does), or cover them with sprites.

We measured it, with the picture test `fx_fli`. Every bitmap byte there has its four colours in order, and every
second line has them the other way round. In each line of a row the screen colours differ. A script reads VICE's
frame dot by dot (without its PAL filter) and checks that each line has its screen, its row of dots, and the bug in
exactly columns 0 to 2:

| write of `$D011` in our cycle | result |
|---|---|
| 12 (one early) | every line shows the dots of row 0 (RC reset), bug only in columns 0 and 1 |
| **13** | **all 200 lines right, bug in columns 0 to 2, on PAL and both NTSC machines** |
| 14 (one late) | bug in columns 0 to 3 |

13 is the only right cycle: the narrowest bug that is possible.

## The routine

`fx::fli()` is a direct entry of the raster table (see `c64-irq/asm/beam.s`). Its interrupt comes at line 43, and
`c64_beam_wait` makes it exact to the cycle in line 50. Line 51 is an ordinary bad line: YSCROLL is 3. In it the
routine only sets screen 0 and the line's background.

Then come **196 blocks, one per line from 52 to 247**, unrolled. Each one writes the next line's background into
`$D021`, its screen `(line − 51) & 7` into `$D018`, and YSCROLL `= line & 7` into `$D011`:

```text
lda #bg   ; 2   background, in the right border of the line before
sta $d021 ; 4
lda #scr  ; 2   screen (line - 51) & 7
sta $d018 ; 4
nop       ; 2
bit $ea   ; 3
lda #$3y  ; 2   bitmap, screen on, 25 rows, YSCROLL
sta $d011 ; 4   lands in cycle 13
```

**The VIC times the loop by itself.** Each block makes a bad line. The VIC stops the processor until our
cycle 54 of that line, whatever the processor was doing. The next block starts there, and its write must come
in cycle 13 of the next line: `N − 54 + 13 = N − 41` cycles later, where N is the cycles per line. The block above
has 23 cycles, its write comes in its last cycle (the 22nd counted from 0), 3 cycles after its last store begins. So
the instructions before that store must take `N − 41 − 3 = N − 44` cycles: **19 on PAL (63 cycles per line), as
above, 20 on the old NTSC (64), 21 on NTSC (65)**. Two of the stores become `sta $d021,x` and
`sta $d018,x` (X = 0, one cycle more, the same 3 bytes). The routine patches them once in the program's first
picture on NTSC. PAL needs no patch, because the blocks as assembled are PAL's.

Lines 248 to 250 can't be bad lines: the VIC makes bad lines only from 48 to 247. **They keep the colours of line
247.** RC still counts on there, so their dots are right. The routine still gives them their own backgrounds,
with three short waits for `$D012`.

### The ninth bit of the raster compare

Bit 7 of `$D011` is not part of the picture. It is bit 8 of the line the next raster interrupt waits for. While the
routine runs, that is the table's next entry, at line 252 or later. The blocks write it as 0. For a next line L ≥ 256,
the compare then means L − 256 (0 to 55). The beam meets 52 to 55 of those during the picture, if L is 308 to 311 (PAL
only): one false interrupt. At line 250 the routine writes bit 8 back and acknowledges the raster interrupt, which
costs 6 cycles.

The first version patched bit 8 into the blocks instead, from the table's next entry. That needed a new patch of all
196 blocks whenever a table with L < 256 followed one with L ≥ 256. The patch ran in the interrupt: 196 × 81 cycles,
about 250 lines, not the "6,000 cycles" its comment estimated. With two tables swapped every two pictures, each swap
made one of the next pictures late on NTSC. The `switching_tables` test found it, and VICE's CPU history (`chis`)
showed why. Now it doesn't matter which table runs.

## The cost

The processor gets only `N − 43` cycles of each picture line, and the routine spends all of them in the
blocks: **lines 43 to 250 belong to FLI**. The main program and other interrupts have the rest of the picture.
Measured with a counting loop (`time_left`), compared with an ordinary bitmap picture:

| machine | lines per picture | left for the main program |
|---|---|---|
| PAL | 312 | 296 ‰ |
| NTSC | 263 | 167 ‰ |
| old NTSC | 262 | 162 ‰ |

Enough for music and a loader. The example `aurora` loads with the loader first and then shows, but both at
once works too. **No sprites in lines 50 to 250**: they would take cycles from the blocks. The next entry of the
table can come from line 252 on. It started 5 or 6 lines after its line in the tests, as any Rust entry does.

When another interrupt holds FLI's up past line 50, that picture is shown without FLI (the colours of every eighth
line). `fx::fli_late()` counts such pictures. The tests assert none in 100 pictures, with entries before and after.

## PAL and NTSC

The same 196 blocks run on all three machines, with 19, 20 or 21 cycles before their last store (above). The lines are the same
on all of them, because the VIC's bad lines are the same: 51 to 250 is the picture everywhere. NTSC has fewer lines
outside it, which is why less time is left there.

## Memory

The VIC sees one bank of 16 KB at a time. The picture needs 8 screens of 1 KB and a bitmap of 8 KB: 16 KB, a whole
bank. We use **bank 3**: screens at `$C000` to `$DFFF` (the RAM under the chips, which the VIC sees and the processor
seldom needs), and the bitmap at `$E000` (under the KERNAL, which the VIC sees as RAM).

Two things stand in the way:

- **The compiler's stack** starts at `$D000` and grows down. A program that shows FLI starts its stack lower:
  `c64::main!(start, stack_top = 0xC000)` (ADR 0064). `cargo c64 build` counts with it, and `show()` panics with that
  advice if the stack still starts at `$D000`.
- **The file is copied.** The loader writes with ordinary stores, so it can't load into `$D000`–`$DFFF`, where the
  processor sees the chips. The file is loaded into claimed memory, and `show()` copies it (430,000 cycles, about
  a third of a second, with the screen off). It copies a page at a time, so interrupts wait at most 4,100 cycles
  and the music plays on (one copy of 8 KB lost 11 of 16 interrupts: test `fx_fli_irq`). So a program with FLI has
  48 KB minus the file (17 KB) minus the picture (16 KB): about **28 KB** for itself, its variables and the stack's
  reserve. `aurora` is 26.7 KB because it prints its errors without Rust's formatting. With `{e}` it was 31.7 KB and
  didn't fit.
- **The dots can come straight from the disk.** `$E000` is below the KERNAL, which the loader *can* write to. Put
  the file on the disk as two parts (`part = [0x2502, 0x4442]` in `Cargo.toml`, the dots; `part = [0, 0x2502]`, the
  rest), load the dots to `$E000` and the head into claimed memory, and show it with `fx::Fli::without_dots(head)`:
  9 KB of claimed memory instead of 17. The acceptance demo (`acceptance/demo`, ADR 0075) does this, during its
  first part.

The two file formats are the ones of the classic editors (codebase64's list of graphics formats, see
`docs/resources.md`). Their own bank is bank 1 (`$4000`); ours is the same plus `$8000`:

| format | length with address | contents |
|---|---|---|
| FLI Graph 2.2 (`.bml`), FLI | 17,474 | `$3B00` 200 backgrounds, `$3C00` colour RAM, `$4000` 8 screens, `$6000` bitmap |
| AFLI-editor 2.0 (`.afl`), AFLI | 16,386 | `$4000` 8 screens, `$6000` bitmap |

`Fli::new` tells them apart by their length.

## AFLI

The same routine with a hires bitmap: each 8 × 1 dots have the two colours of their screen byte, and there is no
colour RAM and no background. It is the better choice for fine lines and photos with sharp edges. FLI is better
for soft colours. The FLI bug shows as light grey in AFLI too (picture test `fx_afli`).

## Not done yet

- **IFLI** (two FLI pictures shifted by one hires dot, swapped every frame, 50 Hz flicker) and **NUFLI** (AFLI plus
  sprites under the picture) are stretch goals of SPEC §6.
- Sprites over the 24 dots of the bug, as some viewers do it: they would cost cycles in the blocks.
- A loader that writes under the I/O area: with it a file could be loaded straight into its place (bank 1 + `$8000`
  is exactly our layout), and a program could keep the 17 KB of the copy.

## Sources

- Christian Bauer, "The MOS 6567/6569 video controller (VIC-II) and its application in the Commodore 64",
  sections 3.5 (bad lines), 3.7.2 (VC and RC), 3.14.3 (FLI), 3.14.6 (the open data lines D8 to D11). Its cycle
  numbers start at 1, ours at 0.
- codebase64, "C64 grafix files specs list v0.03" (groepaz/hitmen): the file formats.
- Our measurements: picture tests `fx_fli` and `fx_afli`, test `c64rs-fx_fli` on PAL and both NTSC machines.
