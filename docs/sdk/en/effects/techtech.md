# Tech-tech: every line of a logo at its own place

[`c64::fx::TechTech`], [`fx::tech_tech`], [`fx::tech_tech_late`], [`fx::TECH_TECH_LINES`] · code: [`c64-rs/c64-fx/asm/techtech.s`](../../../../c64-rs/c64-fx/asm/techtech.s),
[`c64-rs/c64-fx/src/techtech.rs`](../../../../c64-rs/c64-fx/src/techtech.rs) · tests: `c64rs-fx_techtech`, `c64rs-fx_techtech_band`, picture tests `fx_techtech`
and `fx_techtech_end` · example [`tech_tech`](../../../../c64-rs/c64-fx/examples/tech_tech.rs) · decision: [ADR 0070](../../../adr/0070-tech-tech.md)

![The example `tech_tech`: "C64" in balls, every line swaying on its own](../../../../c64-rs/c64-fx/examples/tech_tech.png)

## What you see

A big logo that sways like a flag in the wind: every line of it slides to the side on its own, the top one way,
the middle the other, and the wave runs through it 50 times a second. Tech-tech is one of the oldest demo effects,
and one of the most surprising, because the logo is made of *characters*: the screen holds codes, not dots, and
they don't move at all.

The references: Pasi 'Albert' Ojala's article in [C=Hacking #7](https://codebase.c64.org/doku.php?id=magazines:chacking7)
(1991), with character sets, and Compyx's [tech-tech with an FLI routine](https://codebase.c64.org/doku.php?id=base:techtech_fli)
(2016), with 14 screens and a bad line in every line. We read both; the code here is our own and takes Albert's way.

## Two registers in every line

**The fine scrolling.** `$D016`'s lowest three bits push the whole picture 0 to 7 dots to the right. Write it in
every line, and every line has its own push: that is [`copper::wave`](../../../../c64-rs/c64lib-copper64/src/copper.rs).
Eight dots are not much of a wave.

**The character set.** For more, the trick is in *when* the VIC reads what. It reads a row's 40 codes only in the
row's first line, the *bad line*, and keeps them. But it reads the **dots** of each character in every line, from
the character set that `$D018` names at that moment. So if the set changes from one line to the next, the same
codes show other dots. Put the logo into several sets, each one 8 dots (one character) further right than the
last, and a line of the logo moves by 8 dots when its set changes. Set and fine scrolling together: a line can
stand at 0 to 63 dots with 8 sets.

The screen gets codes of its own for the logo: in a row, `width + sets - 1` codes side by side, because the logo
in the last set reaches that far. Code 0 is empty. So the logo uses `rows × (width + sets - 1)` codes, 255 at
most: 8 rows of 24 with 8 sets, 6 rows of 35. In each set that is the first `8 × (1 + codes)` bytes; if it is
1 KB or less, the screen can live in the second half of a set, and 8 sets and the screen fit into the VIC's 16 KB.

## The routine: 22 cycles a line

The two writes must come before the VIC reads the line's first dots, in cycle 15. The routine writes `$D016` in
cycle 2 and `$D018` in cycle 10. In a bad line that is just in time: from cycle 11 to 53 the VIC has the
processor, and a write still goes through at cycle 10. After the VIC's cycles the routine writes the next line's
values at once (cycles 2 and 6 of that line on PAL, 0 and 4 on NTSC), without waiting.

Between the lines it waits as [copper's lists](../../../../c64-rs/c64lib-copper64/asm/copper.s) do: it reads the timer
that `irq::start_stable_timer` runs and slides to cycle N − 1, so a line that started a few cycles late costs
nothing in the next one. Copper's loop needs 36 cycles for its own work in a line, because it counts: the lines
left, and the lines to the next bad one. The tech-tech counts nothing:

- **Bits 6 and 7 of `$D016` mean nothing to the VIC**, so the table can carry them. Bit 6 marks a bad line, bit 7
  the line after the band.
- So a line is `stx $d016`, `lda`, `sta $d018`, `iny`, `ldx` the next value, `cpx #$40`, `bcs`: **22 cycles**, and
  the wait. What is left of the 63, sprites may take (below).
- The line after the band gets the old values of both registers, with bit 7, from the same table. It stands there
  twice: after a bad line the routine writes the next line's values without asking, and if the bad line was the
  last of the band, that next line is the one after it.

**Where the bad lines are** depends on where the band is and on the vertical scrolling. The routine works it out
when its interrupt comes and says so in two bytes; `set` marks the bad lines in the buffer it fills next and
writes those two bytes into it as a tag. The routine checks the tag: if it doesn't fit (in the first picture
after `show`, or after the vertical scrolling has changed), it leaves that picture alone, and the next one is
right. A first version marked the lines in the interrupt itself and needed too long: on PAL it wasn't ready in
time.

**Two buffers.** `set` fills the buffer that the routine doesn't read, names it, and the routine takes it when
its interrupt comes. Before it fills the other one again, `set` waits until the routine has taken the last: so it
also waits for the picture, once a picture, like `vic::wait_frames(1)`. The values come from a table of the 64
places that `show` writes: 33 cycles a line in a little 6502 loop (`c64_fx_techtech_fill`). **48 lines take 1,928
cycles, 120 lines 4,304** (`c64rs-fx_techtech`); a version in Rust took 4,855 and 11,695, and a band of 120 lines
then ran at 25 pictures a second.

## Timing, measured

The interrupt comes 13 lines before the band; from there to the end of the band the processor is the routine's.
Copper's lists come 11 lines early; with them the routine reached its wait too late on PAL when the band began
right after a bad line: the picture test `fx_techtech_end` showed the band's first line at place 0 and its second
half-right. With 13: 0 wrong dots on all three machines.

`fx::tech_tech_late` counts the pictures in which the band began late or ended in the wrong line. All
measurements are 40 pictures with new places before each (`c64rs-fx_techtech_band`):

| band | PAL | NTSC | old NTSC |
|---|---|---|---|
| first line a bad one, the line after it one too (115, 48 lines) | 0 late | 0 | 0 |
| after a bad line, last line a bad one (116, 40 lines) | 0 | 0 | 0 |
| 120 lines (100 to 219) | 0 | 0 | 0 |
| at the bottom (240 to 250), at the top (30 to 50), one line | 0 | 0 | 0 |
| held up by another entry (the positive control) | 40 of 40 | 40 of 40 | 39 of 39 |

And the pictures, in the picture tests (logo of 6 × 30 in 4 sets, places `sine(15, 15)[6i]`): **0 wrong dots**
of 64,000 on PAL, NTSC and old NTSC, for both bands. The band one line off, as a control, gives 3,912 and 2,837.

## Sprites take their cycles

Each sprite drawn in a line takes 2 cycles of it, and the VIC asks for the bus 3 cycles before a group: sprites 0
to 2 at the end of a line, 3 to 7 at its beginning, just where the routine writes. Late pictures of 40, with the
sprites in lines 110 to 151:

| sprites | PAL | NTSC | old NTSC |
|---|---|---|---|
| any one of them | 0 | 0 | 0 |
| sprite 5, 6 or 7, in the bad line just before a band (116) | 27 | 0 | 0 |
| 0-1, 3-4, 0+7, 0-2, 3-5 | 0, if the band doesn't begin right after a bad line with them | 0 | 0 |
| 0-3 | 40 | 0 | 0 |
| all 8 | 40 | 40 | 40 |

In a bad line just before the band, `c64_beam_wait` counts on the VIC taking 43 cycles; with a sprite's it takes
more. So: **keep sprites out of the band and the two lines before it**; one sprite in the band's lines is fine
where no bad line with it comes right before the band. With more, the left edge of some lines can come late even
when the picture isn't counted as late.

## Using it

```rust
# const SETS: [u16; 7] = [0xC000, 0xC800, 0xD000, 0xD800, 0xE000, 0xE800, 0xF000];
# const SCREEN: u16 = 0xF800;
# static FONT: [u8; 16] = [0; 16];
# static LOGO: [u8; 192] = [0; 192];
# static WAVE: [u8; 256] = fx::sine(28, 27);
# let mut places = [0u8; 64];
# let mut angle = 0u8;
static LIST: Copper<1> = Copper::new([fx::tech_tech(115, 64)]); // rows 8 to 15
let mut tech = fx::TechTech::new(&SETS, SCREEN);                // 1 to 8 sets, one bank
tech.show(&FONT, &LOGO, 24, 8, 5);                               // logo of 24 × 8 codes at row 8, column 5
VideoLayout::text(SCREEN, SETS[0]).apply();                      // outside the band: place 0
LIST.start();
loop {
    fx::sample(&WAVE, angle, 2, &mut places);                    // 0 to reach() - 1
    tech.set(&places);                                           // waits for the picture
    angle = angle.wrapping_add(2);
}
```

- The band's lines should be the logo's: `fx::tech_tech(51 + 8 * row, 8 * rows)` with the vertical scrolling at 3.
  One band at a time: the tables are the routine's.
- `places` has one entry per line of the band. With fewer, the lines below keep earlier places.
- The colours come from the colour RAM; `show` takes `$D016`'s 38/40 columns and multicolour as they are.
- `set` waits for the band; without the entry running, the second call waits forever: `ready()` says whether it
  would wait.
- `show` writes the sets with `mem::ram_copy_in`, also under the chips and the KERNAL: about 270,000 cycles for
  8 sets of a logo of 4 rows of 24. Do it once.

## Try it

`cargo xtask c64 tech_tech` builds the example: "C64" in balls, one for each dot of the C64's own letters, in 7
sets (56 dots of reach), on half a sine wave that runs through it. Change the `2` in `fx::sample` to 4 and the
logo twists into italics; to 1 and it bends like a reed.
