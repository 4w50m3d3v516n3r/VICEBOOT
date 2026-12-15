# ADR 0063: the sprite multiplexer: plan in the main program, write in a short interrupt, prove with a late counter

Status: accepted (2026-12-15)

## The question

SPEC §6 and the Step 2 acceptance demo need a sprite multiplexer in `c64-fx`: more than 8 sprites in one picture,
together with music, a loader and other raster entries. How does it decide what it can show, how does its interrupt
find the lines, and how do we know it is never late?

## Decision

**Up to 32 virtual sprites** (`fx::MULTIPLEXED`), set with `fx::Multiplexer` (`move_to`, `set_shape`,
`set_color`, `hide`) and shown with `show()`. The interrupt is a direct entry, `fx::multiplexer(end)`, at line 8;
it writes no sprite from line `end` on.

**`show()` does all the thinking** (`c64_fx_mux_update`):
- an insertion sort that starts from the last picture's order;
- round-robin mapping (the n-th sprite by Y on hardware sprite n mod 8);
- a model of the interrupt's timing that works out where each write begins, and leaves out a sprite that
  would come too late;
- a copy of everything the interrupt writes, `$D010` included, into the buffer that isn't shown.

The interrupt takes the new buffer at the top of the next picture, so a picture never mixes two states.

**The model is a worst case in lines**, not cycles: 8 sprites on every line (44 cycles of 63 for the processor) and
one line more for each bad line. A write that falls through to the next one takes 2 lines (`FALL`), one that waits for
its line 3 (`SLOW`), Y must be written 2 lines ahead (`AHEAD`). Whether a bad line lies in those lines is worked out
from YSCROLL each time (26 cycles): a table of 256 bytes, made again when YSCROLL changed, cost 9,250 cycles, a whole
picture for a vertical scroller.

**The interrupt only copies.** Eight unrolled blocks, one per hardware sprite, write Y first and then pointer, X,
`$D010` and colour. They then go on to the next sprite. When it is far away, the routine asks for an interrupt
of its own 5 lines (`LEAD`) before it is due, through a new short way in `c64-irq` (`c64_irq_again`,
`c64_irq_finish`, about 70 cycles instead of 180). When it is near, the routine waits in a loop.

**Every write checks itself.** It reads the line before writing Y and counts in `late()` if it was too late. The tests
assert 0 on PAL and both NTSC machines, for rows, columns, a random swarm and an entry below the multiplexer. Breaking the
model by one line gives 34 to 58 late writes: the counter works.

**The assembler is checked too.** llvm-mos assembled `sty abs,x` (a mode the 6502 lacks) as an illegal opcode. All
`build.rs` of `c64-rs` now disassemble their objects and stop at unknown opcodes.

## Not chosen

- **Sprites in the interrupt by cycle counting** (tables of when each line has which sprites): exact, but any Y change
  changes the cycles, and with music and a loader nothing is fixed.
- **One interrupt per sprite through the raster table**: measured 3 to 6 lines late with sprites; rows of 8 would need
  60 lines.
- **Sorting in the interrupt**: Cadaver's article sorts in the main program too; the interrupt's time is what limits
  density.
- **A line-exact model of the interrupt** (which line each write ends on, from the cycles): tried first; the CPU history
  showed waits of 150 cycles where it counted 79, because of sprite and bad-line cycles it couldn't know. The worst-case
  rules are simpler and safe.
- **More than 32 sprites**: possible with bigger buffers, but the planning costs about 260 cycles per sprite, and
  rows of 8 need 41 lines anyway: 32 fill the screen.
- **Checking a flag at the start of every raster interrupt** for the short way: 6 cycles for every program, and it
  moved the colours of `Raster::new` entries in five example pictures. `c64_irq_again` puts a `jmp` over the first
  bytes of the raster way instead, and `c64_irq_finish` (or the next `set_rasters`) puts them back: 16 bytes in every
  program with a raster table, no cycle.

## Measured

`show()` for 32 sprites: 9,671 cycles (screen off), 10,308 (on), 23,001 for a reversed order. Left for the main
program: 97.6 % with nothing to show, 68 % (PAL) and 62 % (NTSC) with 32 sprites in rows of 8, the sprites' DMA
included. `shop`, the 2-drive example built with `--small`, was 2 bytes over its memory with the first version of
the short way (a saved copy of the bytes and a flag): the constants instead of the copy made room.

## Consequences

- S8e: `fx::Multiplexer`, `fx::multiplexer`, `fx::MULTIPLEXED`, `Shapes::pointer` (c64-gfx), `c64_irq_again` and
  `c64_irq_finish` (c64-irq, for effects). Page `docs/effects/multiplexer.md`, test `fx_mux` (three machines),
  picture test `fx_mux`, example `swarm`.
- What fits: rows of 8 from 41 lines apart, a column from 4 lines from sprite to sprite. What doesn't fit flickers.
- An effect that waits inside its interrupt delays the entries after it: they belong below `end`.
- Not yet: double width/height and multicolour per virtual sprite, priorities, and a sort order other than Y.
