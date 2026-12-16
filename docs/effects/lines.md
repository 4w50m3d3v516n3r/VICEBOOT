# Vectors: fast lines and 3D

`c64::fx::Lines`, `fx::Matrix`, `fx::Projection`, `fx::mul` · code: `c64-rs/c64-fx/asm/lines.s`,
`c64-rs/c64-fx/asm/vectors.s`, `c64-rs/c64-fx/src/lines.rs`, `c64-rs/c64-fx/src/vectors.rs` · tests:
`c64rs-fx_lines`, `c64rs-fx_vectors`, `c64rs-fx_cube`, picture test `fx_lines` · example `vectors` ·
decision: ADR 0073

## What you see

A cube made of thin lines tumbles in the middle of the screen, in perspective: the side nearest to you is
bigger, and you only see the faces that look at you, so it seems solid. Wireframe objects like this were the
pride of C64 demos from the late eighties on, long before the machine was supposed to do 3D at all. Each picture,
the program turns 8 corners in space, puts them on the screen, works out which faces are visible and draws
their edges, 25 times a second.

Two things make that possible: lines that cost a couple of dozen cycles a dot, and 3D arithmetic without
multiplying in the usual way, because a 6502 can't multiply at all.

## A canvas of characters

A line needs a bitmap: dots you can set one by one. A character set is one, 8 bytes a character, and it can be
small. `Lines` takes `columns × rows` characters of a character set and numbers them **down the columns**:
column `c`, row `r` is code `c × rows + r`. Then the bytes of one column of characters follow each other in
memory, 8 × rows of them, and the byte with dot (x, y) is at

```text
column_start[x / 8] + y          bit 7 - (x % 8)
```

So one step down is `iny`, and one step to the right within a byte is just the next bit. `show` writes the codes
into a screen; code 255 stays blank for the rest of it. A canvas is at most 255 characters: 16 × 15 (128 × 120
dots), 32 × 7 (256 × 56), 12 × 12 for the example.

## Bresenham, unrolled

To draw from (x1, y1) to (x2, y2) with `dx ≥ dy` (a flat line), go one dot to the right each time, and keep an
error that starts at `dx / 2`. Each dot takes `dy` away; when it would go below 0, step one line down (or up)
and give `dx` back. No multiplication, no division, only bytes (Wikipedia's "Bresenham's line algorithm"
derives it). On the 6502 the error lives in X, and each of the 8 dots of a byte has its own code, so the dot's
bit is a constant:

```text
lda (column),y   ; 5
ora #%00100000   ; 2  this dot
sta (column),y   ; 6
txa              ; 2
sbc dy           ; 3  error - dy (the carry is set)
bcs +            ; 3  still ≥ 0: same line
adc dx           ; 3  + dx: the carry is set again
iny              ; 2  one line down (dey for up)
+ tax            ; 2  23 cycles a dot, 27 with a step
```

That is the line's last column. The end of the line costs nothing per dot: that code has one byte more after
each dot, a `NOP`, and the routine writes an `RTS` into the place after the line's last dot (and takes the one
of the line before away).

**The columns before the last collect their dots**, as Bitbreaker does it (Codebase64, `base:lines`): why read,
OR and write a byte eight times, when it can be written once? The error lives in A, and each dot is only a test:

```text
sbc dy           ; 3  error - dy
bcc step_s_k     ; 2  below 0: a step after this dot
```

5 cycles a dot. The code knows which dot each test is for, and where the run of dots in this byte began: there
is a chain of tests for each first dot `s` (8 + 7 + … + 1 = 36 tests). A step jumps to a little block that loads
the run's mask (dots `s` to `k`, a constant), ORs it into the byte once, steps Y, and already tests the next dot,
with both changes of the error in one addition (`+ dx − dy`). When a line steps after every dot, it stays in that
chain of blocks: 24 cycles a dot. A byte without a step to its end costs 44 cycles to write and to take the next
column. A flat line: 10.5 cycles a dot instead of 23; at 45 degrees 27.4 instead of 30.4.

Steep lines (`dy > dx`) run down, one line each dot, and step to the side now and then. Here the end is a line,
not a place in the code, so Y runs up to 0: the pointer is set lower by as much, and the end is one `beq`
(27 cycles a dot, 31 with a step). Straight down has a loop of its own, 18 cycles a dot. All lines are drawn
from left to right (flat) or top to bottom (steep), so a line has the same dots in both directions.

Bitbreaker's vector filler on Codebase64 (`base:filling_the_vectors`) steps along the edges of its polygons
the same way: `sbc dy : bcs : adc dx`, unrolled, with self-modifying code. His steep lines take 23 cycles a dot,
with the column's address written into the code; for a canvas of any size that means rewriting 16 addresses at
each new column (about 70 cycles against 4 saved a dot): by that count it only pays for lines steeper than
about 65 degrees, so ours stay at 27.

**What a line costs besides its dots** is its setup, about 210 cycles: the differences, which code, where to
put the `RTS`. Through `line` from Rust it is 537: Rust's call and checks, and the box below. `edges` draws a
whole wireframe in one call: points `[x, y]` and edges `[a, b]` between them. Little assembly routines check
them all at once (the largest point number of the edges, 31 cycles an edge; the box of the points, 43 a point;
Rust's own loop took 140 an edge), and an assembly loop draws each edge: 324 cycles an edge besides its dots.

**Clearing only what was drawn.** Each canvas has a box round the points of its lines since the last clear
(kept by the assembly for its character set). `clear` wipes that box, row by row, from the bottom up: a store
`sta column,y` for each of the 32 columns (their addresses written in when the canvas is chosen), entered at
the box's first column, with a `JMP` to the row's end written after its last: 5 cycles a byte and 12 a row.
The cube's box is often half the canvas. `clear_all` zeros the whole canvas, 5.6 cycles a byte: `sta page,y`
for each page in one loop. Codebase64 (`base:filling_the_vectors`) says plainly that clearing the whole buffer
"brainlessly" is fastest for filled vectors, where most of it is drawn; for lines the box wins.

## Multiplying without multiplying

3D needs products: turning a point is 9 of them. The 6502 has no multiplication, and Rust's own, with the
overflow checks this SDK keeps on, costs several hundred cycles. The old trick is a table of squares:

```text
a × b = f(a + b) − f(a − b)        with f(x) = x² / 4
```

Both squares have the same remainder when divided by 4, so the result is exact. `f` is a table of 512 entries
(2 KB with the high bytes): four lookups instead of eight rounds of shifting. Writing `a` into the low byte of
the table address (`lda squares+a,x` with b in X) even does the addition for free. `fx::mul(a, b)` is that, for
signed bytes: 61 to 69 cycles.

**A turn** (`fx::Matrix::turn(x, y, z)`) is 9 numbers, 127 standing for 1, from 3 angles: 14 products of sines
and cosines. Those are products of two values of the same kind, `a × b / 127`, and that has a table of its own:
`g(a + b) − g(a − b)` with `g(x) = x² / 508`, one byte per entry, within 1 of the exact value. 1,155 cycles for
the whole turn. (The same in Rust took 3,785.)

**Projecting** (`fx::Projection::project`) turns a list of points and puts them on the canvas in perspective:
`middle + x × d / (d + z)`, with the eye `d` in front of the middle. The division is a table too, made by the
compiler from `d` (`Projection::new` is a `const fn`). The turn's 9 entries are written into the code once per
call, so each product costs one lookup: 764 cycles a point.

## Hidden faces

A face of the cube looks at you when it points towards your eye. Its direction, turned, is a column of the
turn's matrix, so its z is just an entry: with the eye 200 in front and the face 22 from the middle, the face
shows when that z is below −22/200 of 127, about −14. That gives one of 27 sets of faces, and a table made at
compile time holds the edges to draw for each: 4 to 9 instead of 12, for about 500 cycles. The first version
tested each face on the screen with two products, and Rust's loops made it cost 7,880 cycles, more than the
lines it saved.

## Measured

`c64rs-fx_lines`, `c64rs-fx_vectors` and `c64rs-fx_cube`, on PAL, NTSC and old NTSC.

- **Every byte right:** 1,020 lines (fixed ones in every direction, random ones, short ones, shapes of 30
  edges) on five canvases (one character, 256 dots wide, columns that cross pages), against a model of the
  algorithm: 0 wrong bytes; nothing written after the canvas.
- **`clear` wipes the box and nothing else**: 50 boxes of lines and shapes on the five canvases, up to the
  last of 32 columns, the canvas full of $FF before each clear: 0 wrong bytes.
- **All 65,536 products** of `mul` (checked with additions only: `a × (b + 1) = a × b + a`).
- **Turns** exactly as their formula; rows within 1.4 % of their length and 1 degree of a right angle.
- **Projections** exactly as the model, near (eye 20 away), far (30,000) and the table's ends.

Time, without the picture (`fx_lines`, `fx_vectors`):

| | cycles |
|---|---|
| a flat line of 128 dots, through `line` | 2,030 (3,828 writing each dot) |
| 120 dots at 45 degrees | 3,926 (4,147) |
| 120 dots straight down | 2,734 |
| 120 dots steep (63 steps) | 4,239 |
| 256 flat dots | 3,372 (7,198) |
| a call of `line`, besides its dots | 537 |
| an edge, besides its dots | 324 |
| `clear`, a box of 4 columns of 10 dots | 558 |
| `clear`, 1,920 bytes | 11,278 |
| `clear_all`, 2 KB | 11,606 |
| `mul` (with the call from Rust) | 108 |
| `Matrix::turn` | 1,155 |
| `project`, 8 points | 7,060 (764 each) |

**The example's loop** (`fx_cube`), every one of its 256 rounds (then the angles repeat), with the picture on:
turn, corners, faces, clear, edges into the hidden canvas. It must fit two pictures, with time to wait for line
251 and switch:

| | the most work | two pictures |
|---|---|---|
| PAL | 31,370 | 39,312 |
| NTSC | 31,851 | 34,190 |
| old NTSC | 31,937 | 33,536 |

A canvas of 13 × 13 missed old NTSC by 10 cycles: six pages to clear instead of four and a half. The example
uses 12 × 12, with the same cube.

## Using it

```rust
use c64::prelude::*;

static VIEW: fx::Projection = fx::Projection::new(200, [48, 48]);
const CUBE: [[i8; 3]; 8] = [/* corners */];
const EDGES: [[u8; 2]; 12] = [/* pairs of corners */];

let mut canvas = fx::Lines::new(0x8800, 12, 12);   // 96 × 96 dots, character set at $8800
canvas.show(0x8400, 6, 14);
let mut points = [[0u8; 2]; 8];
VIEW.project(&fx::Matrix::turn(a, b, 0), &CUBE, &mut points);
canvas.clear();
canvas.edges(&points, &EDGES);
```

Draw into one canvas while the VIC shows another (two character sets, the same codes on the screen), and switch
`$D018` below the screen: the example `vectors` does exactly that.

## Limits

- 255 characters a canvas, 32 columns, 25 rows; lines are ORed in (no erasing single lines; `clear` the box).
- Points for `project` no further than 127 from the middle (73 in each direction); places that fall off the
  canvas make `edges` panic: keep the shape small enough for its nearest point.
- The routines write into themselves: not reentrant, not from an interrupt while the main program draws.
- Turns are accurate to about 1 %: fine for the eye, not for adding up thousands of small turns (start each
  picture's turn from the angles, as the example does).
