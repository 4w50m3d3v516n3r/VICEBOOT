# ADR 0073: Vectors: lines in a character canvas by columns, 3D with tables of squares

Status: accepted (2026-12-16)

## The question

SPEC §6 lists fast lines for vector graphics. How should the SDK draw lines into a character set or bitmap
fast enough for a wireframe object at 25 pictures a second, on PAL and NTSC? And how does a program turn and
project the object's points, on a processor without multiplication, when Rust's own multiplication (with the
overflow checks this SDK keeps on) costs several hundred cycles?

`c64-gfx` already draws lines (`Canvas::line`, ADR 0050), into a whole hires or multicolour bitmap, for any pen,
under the KERNAL, clipped to the picture: general, and 72 to 94 cycles a dot (320 dots in 23,000 and 30,200
cycles). That is not a vector routine.

References (read 2026-12-16 on Codebase64, codebase.c64.org and codebase64.com): Bitbreaker's vector filler
(`base:filling_the_vectors`) steps along its polygons' edges with `sbc dy : bcs : adc dx`, unrolled,
self-modifying; his sprite vectors (`base:spritevectors`) use fixed point instead. His article on lines
(`base:lines`, found later the same day: a first search had tried names that don't exist) draws steep lines
in 23 cycles a dot (absolute addresses written into code per column) and collects the dots of flat lines in a
register, to write each byte once; JackAsser's "seriously fast multiplication" is the table of squares of
`fx::mul`. Bresenham's integer form: Wikipedia.

## Decision

**`fx::Lines`: a canvas of `columns × rows` characters numbered down the columns** (code `c × rows + r`), so a
column of characters is one strip of bytes: a step down is `iny`, a step right within a byte the next bit.
At most 255 characters (code 255 stays blank for the rest of the screen), 32 columns.

- **Bresenham unrolled, a code per dot of a byte**, the error in X, the carry kept set between dots: flat lines
  23 cycles a dot, 27 with a step; steep lines 27 and 31; straight down 18.
- **The end of a flat line is an `RTS` written into its last column's code** (a `NOP` after each dot there),
  so nothing counts per dot. **Steep lines run Y up to 0** with the pointer set lower by as much: the end is one
  `beq`. A first version compared Y with the end (`cpy`): 30 and 23 cycles.
- **`edges(points, edges)`**: a wireframe in one call. The checks in assembly (the largest of each byte of a
  list of pairs, 31 cycles a pair; Rust's loops cost 140 an edge), a loop in assembly: 314 cycles an edge
  besides its dots. `line` for single lines (430).
- **`clear`**: the canvas's pages in one loop, `sta page,y` per page, 5.6 cycles a byte. Small loops whose speed
  matters sit in sections aligned so that they don't cross a page (a taken branch to another page costs a
  cycle: measured 256 more for a clear, 119 more for a straight line).

**3D: `fx::mul`, `fx::Matrix`, `fx::Projection`, all with tables of squares.**

- `mul(a, b)`: `a × b = f(a + b) − f(a − b)`, `f(x) = x² / 4`, 2 KB of tables, the operand's low byte as the
  table address's low byte: exact, 61 to 69 cycles.
- `Matrix::turn(x, y, z)`: 9 entries, 127 = 1. Its 14 products are `a × b / 127`: `g(a + b) − g(a − b)` with
  `g(x) = round(x² / 508)`, a 1 KB table, within 1: 1,155 cycles. In Rust with `mul` it took 3,785; with
  products divided by 128 and rounded down, its rows came out 3 % short.
- `Projection::new(distance, middle)`: a `const fn`, a table of `128 × d / (d + z)`. `project` writes the turn's
  entries into its code once, then a product per coordinate is one lookup: 764 cycles a point.

**The example `vectors`**: a cube in a 12 × 12 canvas, two canvases in two character sets switched in `$D018`
below the screen. Hidden faces from the turn itself (a face shows when its turned normal's z is below
−22/200 × 127) and a table of the edges for each of the 27 sets of faces, made at compile time: about 500
cycles. `fx_cube` runs all 256 rounds of its cycle: at most 31,937 cycles on old NTSC, of 33,536.

## Alternatives

- **A bitmap** (`c64-gfx`'s `Canvas`): 8,000 bytes to clear instead of 1,152, its rows 320 bytes apart; the
  character canvas is what demos use for objects in the middle of the screen.
- **Codes across the rows** (the screen's usual order): a step down is 8 bytes within a character, then a jump
  of a whole row of characters; no `iny`.
- **A counter for the end of a line**: `dex : beq` per dot, 5 cycles more on every dot.
- **Fixed point instead of Bresenham** (as the sprite vectors): one addition per dot, but a division per line to
  find the slope.
- **A canvas of 13 × 13** for the example: missed two old NTSC pictures by 10 cycles (six pages to clear).
- **Hidden faces on the screen** (the sign of `(b − a) × (c − a)` for each face): exact for any convex object,
  but 7,880 cycles in Rust, more than the lines it saved. The turn's normals give the same answer for a cube
  centred in the turn, in perspective too.
- **Products of the turn with `mul` and a division by 127**: exact to the rounding, three times slower.

## Consequences

- Lines can't be erased one by one (they are ORed in); `clear` the canvas. Places off the canvas make `edges`
  panic: the caller keeps the object small enough for its nearest point.
- 3 KB of tables for the 3D part (linked only when used), about 1.5 KB of code and tables for the lines.
- The routines write into themselves: not reentrant, not from an interrupt while the main program draws.
- Turns are about 1 % accurate: each picture's turn should come from the angles, not from adding small turns.
