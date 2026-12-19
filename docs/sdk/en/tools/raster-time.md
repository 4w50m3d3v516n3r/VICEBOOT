# Raster time calculator

How many cycles does the processor get between two lines of the picture? The VIC takes some for itself: 43 in each
bad line, where it reads a row of characters, and 2 for each sprite in a line plus 3 to stop the processor. Choose
the lines, the sprites and the machine; the calculator counts, and shows one line cycle by cycle.

![Count the cycles of raster lines](tool:raster-time)

## How it counts

- **A line** has 63 cycles on a PAL C64, 65 on NTSC and 64 on the first NTSC C64s; a picture has 312, 263 or 262
  lines ([the machine](../machine.md#a-lines-63-cycles)).
- **A bad line** is every 8th line from `$30` to `$F7` where the line's lowest three bits equal YSCROLL in `$D011`.
  There the VIC holds the processor from cycle 12 to 54: 3 cycles to stop it, 40 to read 40 characters and their
  colours. With the screen switched off there are none.
- **A sprite** needs 2 cycles in each of its 21 lines (sprites 3 to 7 at the start of the line, 0 to 2 at its end),
  and the VIC stops the processor 3 cycles before. Sprites with neighbouring numbers share those 3 cycles: one sprite
  costs 5, all eight 19.

The cycles are counted as in Christian Bauer's article on the VIC-II. The numbers agree with what the SDK's tests
measured in VICE: 44 of 63 cycles with 8 sprites in a line, about 1 in a bad line with them
([raster time in the notes on the effects](../effects/multiplexer.md#cycle-budget-why-sprites-are-left-out)).
The processor's own instructions decide the rest: it stops only at its next read, so a write can still happen in
the 3 cycles.
