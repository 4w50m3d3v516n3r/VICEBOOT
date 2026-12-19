# The sprite multiplexer

[`c64::fx::Multiplexer`], [`c64::fx::multiplexer`] · code: [`c64-rs/c64-fx/asm/mux.s`](../../../../c64-rs/c64-fx/asm/mux.s) · test: `c64rs-fx_mux`,
picture test `fx_mux`, example [`swarm`](../../../../c64-rs/c64-fx/examples/swarm.rs) · decision: [ADR 0063](../../../adr/0063-multiplexer.md)

![The example `swarm`: 32 balls on the VIC's 8 sprites](../../../../c64-rs/c64-fx/examples/swarm.png)

## What you see

The VIC-II has eight sprites. Games of the 1980s show thirty bullets, enemies and explosions at a time, and
demos fill the screen with balls. There is no hidden ninth sprite. Each of the eight is used several times
in one picture: once the VIC has finished drawing a sprite, the program moves it further down, and the VIC
draws it again there. A program that does this for many sprites is a *multiplexer*.

```rust
static TABLE: [Raster; 1] = [fx::multiplexer(256)];
# static BALL: [[u8; 63]; 1] = [[0xFF; 63]];
# let ball = Shapes::load(&BALL);
# let (x, y) = ([0i16; 32], [0i16; 32]);

let mut sprites = fx::Multiplexer::new();
for n in 0..32 {
    sprites.set_shape(n, ball, 0);
    sprites.move_to(n, x[n as usize], y[n as usize]);
}
irq::start_stable_timer(); // the multiplexer's entry waits for its cycle with the stable timer
irq::set_rasters(&TABLE);
loop {
    // move them ...
    sprites.show(); // they appear in the next picture
    vic::wait_frames(1);
}
```

Up to 32 sprites (`fx::MULTIPLEXED`), with their own place, shape and colour. Not supported: double width
or height and multicolour per sprite. Those are the VIC's registers for all eight, and you set them
yourself.

## How the VIC draws a sprite

Christian Bauer's article on the VIC-II (section 3.8) describes it, and our tests measured it on x64sc:

- In **cycle 55** of every line the VIC compares each sprite's Y with the beam's line (its lower 8 bits).
  When they are equal, the sprite starts: from the next line on, **lines Y + 1 to Y + 21**, it fetches three
  bytes of the shape in each line and draws them.
- It fetches the **sprite pointer** (which shape: `screen + $3F8 + n`) at the end of every line, from cycle
  58 on. **X, colour and `$D010`** count from the first line drawn.
- While the sprite is drawn, a new Y changes nothing. A new pointer, X or colour takes effect at once, in
  the middle of the sprite.

So hardware sprite 0 can draw a second sprite once the first is over, from line Y_old + 22 on. The program
must write the new Y before the VIC compares it, in line Y_new − 1 at the latest. The shape, X and colour
have to be written by then too. Our routine writes Y first: the old sprite is over, so the new Y is safe
from the first moment, and the other values follow within the same line.

## Sorting and the hardware sprites

`show()` sorts the sprites by Y and gives sprite 1, 9, 17 and 25 of that order to hardware sprite 0, sprite
2, 10, 18 and 26 to hardware sprite 1, and so on. The 9th sprite thus waits for the 1st, the one 8 places
above it. That is the classic round-robin plan: a column of sprites shares all eight, and a row of 8 takes
eight different ones.

The sort is an insertion sort that keeps the order of the last picture (Ocean's trick, described by Lasse
Öörni). Sprites move only a little from picture to picture, so each is compared about once: 55 cycles. A
sprite that is hidden (`hide`, or outside what the VIC can show) gets Y 255 and goes to the end.

`show()` fills one of two buffers while the interrupt reads the other. The next picture's interrupt takes
the new one at its top; until then, the old picture stays.

## The interrupt

`fx::multiplexer(end)` is a direct entry of `c64-irq` (ADR 0062) at line 8. It writes the first 8
sprites from line 14 on, all in a row. For the others it asks for an interrupt of its own a few lines
before each one is due. The short way (`c64_irq_again`, about 70 cycles in) skips the raster table.
Between interrupts the main program runs. When the next sprite is due within 5 lines (`LEAD`), the routine
waits for it in place instead.

```
write:  ldx $d012     ; the line, for the check below
        lda sy,y / sta $d001+2*n        ; Y: 12 cycles in
        lda sptr,y / sta $07f8+n        ; the shape
        lda sx,y / sta $d000+2*n        ; X
        lda sd010,y / sta $d010         ; bit 8 of all X: worked out by show()
        lda scol,y / sta $d027+n        ; the colour
        ; late? (the line read above >= Y)
        ; the next one: due now → its block; due soon → wait; later → an interrupt
```

Eight such blocks, one for each hardware sprite, follow each other in memory. After the 8th sprite of the
order, the 9th falls through from block 7 to block 0. Everything a block writes was worked out by `show()`, including the X bit-8 register
`$D010`, which holds bit 8 of *all* eight X positions. The interrupt only copies.

Each write counts itself in `late()` when the line it read before Y is already Y or later. A correct
program never sees anything but 0 there; the tests check it for every picture.

## Cycle budget: why sprites are left out

With 8 sprites in a line the VIC takes 19 of its 63 cycles (PAL), and the processor gets about 44. In a
bad line with sprites, it gets about 1. Our block takes 79 cycles from write to write when the next one is
due, and 107 when it has to look for the line first. So two lines per sprite, or three, plus one for a bad
line.

`show()` plans the picture with exactly this worst case. For each sprite it works out the line where its
write begins and leaves out a sprite that would come too late. The rules (`asm/mux.s`):

| | lines |
|---|---|
| first write of a picture | line 14 |
| next write when its line has come (it falls through) | + 2 (`FALL`) |
| next write that waits for its line | its line, but at least + 3 (`SLOW`) |
| a bad line in between | + 1 |
| Y in time when the write begins | 2 lines before Y (`AHEAD`) |
| an interrupt for a write | 5 lines before (`LEAD`): the KERNAL's interrupt can be in the way for 100 cycles |

What fits, measured on all three machines (`c64rs-fx_mux`, every line of the 8 between two bad lines):

- **Rows of 8**: complete from **41 lines** apart. 22 lines for the row above, 8 × 2 lines to write, a bad
  line, 2 lines ahead.
- **A column**: complete from **4 lines** from sprite to sprite, 32 lines from one to the 8th below.
- **Nine in one line**: 8 shown. The 9th is left out, as on any C64.

A sprite left out is gone for one picture. If it is left out in every other picture, it flickers. Where
too many meet, the lowest ones flicker.

The model errs on the safe side, and the tests check that it is right:

- **Proof that the rules hold**: one line less for `FALL` (2 → 1) gives 34 to 58 late writes in
  `rows_sweep`. One line less for `SLOW` (3 → 2) puts the entry after the multiplexer 2 lines later than
  allowed. With the rules as they are, all tests have `late() == 0` on PAL and both NTSC machines.

## What it costs

`show()`, measured with CIA 2's timers (test `cost`, without the VIC's cycles), 32 sprites:

| | cycles |
|---|---|
| order as in the last picture, screen off | 9,671 |
| the same, screen on (bad lines in the plan) | 10,308 |
| another YSCROLL (a scroller changes it in every picture) | 10,354 |
| order reversed (the sort's worst case) | 23,001 |

About 55 cycles per sprite for the sort, 260 for the plan and the copy. That is half a picture: call
`show()` once per picture, and leave the other half for the game.

The interrupt, as the share of time left for the main program (test `time_left`: how far it counts in 50
pictures, compared with a table without the multiplexer):

| | PAL | NTSC | old NTSC |
|---|---|---|---|
| multiplexer, nothing to show | 97.6 % | 97.3 % | 97.2 % |
| 32 sprites in 4 rows of 8 | 68.2 % | 62.8 % | 62.2 % |

The second row includes what the VIC takes for drawing the sprites, which every program with sprites pays.
The interrupt waits in place for writes less than 5 lines apart; for rows of 8 that is most of them.

**Bad lines without a table.** A first version kept a table of 256 bytes, "lines from here to the next bad
line", made again when YSCROLL changed: 9,250 cycles each time, a whole picture for a scroller. Now the
plan works it out: from line L the next line whose number & 7 = YSCROLL is L + ((YSCROLL − L) & 7), and
the rules span at most 4 lines, so only that one line can be in them (26 cycles).

## Together with other entries

`fx::multiplexer(end)` writes sprites up to line `end` (40 to 256). A sprite that would need a write
from `end` on is left out. Below `end` the table can have entries of its own. The test
`end_and_next_entry` has a panel at line 160 below a multiplexer that ends at 150, and the panel's entry
starts at most 6 lines late. While the multiplexer waits for a sprite, nothing else runs: put
time-critical entries below `end`.

Music in the same picture is an entry of its own, below `end` too.

## PAL and NTSC

The cycles of a line differ (63, 64, 65), but the VIC fetches sprites at the same cycles counted from
the start of the line, and the rules above are for the slowest case. The tests run on all three machines
and give the same results.

## Sources

- Christian Bauer, "The MOS 6567/6569 video controller (VIC-II) and its application in the Commodore 64",
  sections 3.6.3 (timing of a line), 3.8 (sprites): <https://cebix.net/VIC-Article.txt>
- Lasse Öörni (Cadaver), "Sprite multiplexing", Covert Bitops rants: the insertion sort that keeps the last
  order, the reject rule, double buffering: <https://cadaver.github.io/rants/sprite.html>
- Our measurements: `c64-rs/tests/src/bin/fx_mux.rs`, `docs/c64-notes.md` (VIC-II, 6502 and timing)
