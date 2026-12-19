# Vectors: fast lines and 3D

[`c64::fx::Lines`], [`fx::Matrix`], [`fx::Projection`], [`fx::facing`], [`fx::mul`] · code: [`c64-rs/c64-fx/asm/lines.s`](../../../../c64-rs/c64-fx/asm/lines.s),
[`c64-rs/c64-fx/asm/vectors.s`](../../../../c64-rs/c64-fx/asm/vectors.s), [`c64-rs/c64-fx/src/lines.rs`](../../../../c64-rs/c64-fx/src/lines.rs), [`c64-rs/c64-fx/src/vectors.rs`](../../../../c64-rs/c64-fx/src/vectors.rs) · tests:
`c64rs-fx_lines`, `c64rs-fx_vectors`, `c64rs-fx_facing`, `c64rs-fx_cube`, picture test `fx_lines` · example [`vectors`](../../../../c64-rs/c64-fx/examples/vectors.rs) ·
decision: [ADR 0073](../../../adr/0073-vectors.md)

![The example `vectors`: a cube of lines that tumbles in perspective and hides its back faces](../../../../c64-rs/c64-fx/examples/vectors.png)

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
dots), 32 × 7 (256 × 56), 14 × 14 for the example.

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
compiler from `d` (`Projection::new` is a `const fn`). The way of Codebase64's `base:3d_rotation`: the turn's 9
entries are written into the operands of the table lookups once per call, so each product is two lookups with
the coordinate as the index (128 added to it, so that −127 to 127 become 1 to 255):

```text
lda g+127+m,x    ; 4  g(x + m)      m: the entry, written in once per call
sec              ; 2
sbc g+127-m,x    ; 4  − g(x − m): m × x / 127
```

x sits in X and y in Y, so a row is two products and the z product (made first, for all three rows) in 26
cycles. The perspective is one more product, `q × f / 64` with `f` from the table for the turned z, from two
tables of `x² / 256`. 281 cycles a point; a first version with exact 16-bit products and their signs took 764.
The price: each coordinate is a sum of rounded products, so a place can be up to 2 dots from the exact one
(measured: 1.8).

## Hidden faces

A face looks at you when its corners, as drawn on the canvas, go round clockwise: turned away, the same corners
go round the other way. That is the sign of a cross product of two of its edges, `(b − a) × (c − a)`, two
products of differences (Codebase64, `base:backface_culling`). `fx::facing(points, faces)` does it for up to 15
faces in assembly, with exact products from the table of squares while the corners are less than 128 dots apart
(else the differences are halved), and gives a bit for each face: 343 cycles a face. It works for any convex
shape whose faces list their corners clockwise as seen from outside, in perspective too, and agrees with what
is drawn, since it looks at the drawn corners.

The example turns the bits into the edges to draw with a table made at compile time: 64 sets of faces, 4 to 9
edges instead of 12. A first version tested the faces in Rust: 7,880 cycles, more than the lines it saved. A
second looked at the turn instead (a face's direction, turned, is a column of the matrix), about 500 cycles,
but only for a cube centred in its turn, and with a threshold that had to be worked out for each view.

## Measured

`c64rs-fx_lines`, `c64rs-fx_vectors` and `c64rs-fx_cube`, on PAL, NTSC and old NTSC.

- **Every byte right:** 1,020 lines (fixed ones in every direction, random ones, short ones, shapes of 30
  edges) on five canvases (one character, 256 dots wide, columns that cross pages), against a model of the
  algorithm: 0 wrong bytes; nothing written after the canvas.
- **`clear` wipes the box and nothing else**: 50 boxes of lines and shapes on the five canvases, up to the
  last of 32 columns, the canvas full of $FF before each clear: 0 wrong bytes.
- **All 65,536 products** of `mul` (checked with additions only: `a × (b + 1) = a × b + a`).
- **Turns** exactly as their formula; rows within 1.4 % of their length and 1 degree of a right angle.
- **Projections** exactly as the model of the table arithmetic, near (eye 20 away), far (30,000) and the
  table's ends; at most 1.8 dots from exact perspective.
- **`facing`** as the sign of the cross product for 295 random faces, small and anywhere on 256 × 256 (halved),
  and fixed ones (clockwise, the other way round, three corners in a row).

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
| `project`, 8 points | 3,140 (281 each; 764 before) |
| `facing`, 6 faces | 2,190 (343 each) |

**The example's loop** (`fx_cube`), every one of its 256 rounds (then the angles repeat), with the picture on:
turn, corners, faces, clear, edges into the hidden canvas. It must fit two pictures, with time to wait for line
251 and switch:

| | the most work | two pictures |
|---|---|---|
| PAL | 28,702 | 39,312 |
| NTSC | 29,172 | 34,190 |
| old NTSC | 29,252 | 33,536 |

At most: turn and corners 4,478, faces 2,675, clear 8,248, edges 13,982. The first version (every dot written,
the whole canvas cleared, products with their signs, hidden faces from the turn) needed 31,937 cycles on old NTSC
for a cube of 22 in a canvas of 12 × 12; a canvas of 13 × 13 missed by 10 cycles. This one draws a cube of 26 in
14 × 14 (112 × 112 dots), with 4,000 cycles to spare.

## Using it

```rust
use c64::prelude::*;

static VIEW: fx::Projection = fx::Projection::new(200, [56, 56]);
const CUBE: [[i8; 3]; 8] = [
    [-26, -26, -26], [26, -26, -26], [-26, 26, -26], [26, 26, -26],
    [-26, -26, 26], [26, -26, 26], [-26, 26, 26], [26, 26, 26],
];
// Three corners of each face, clockwise as seen from outside.
const FACES: [[u8; 3]; 6] = [[0, 2, 6], [1, 5, 7], [0, 4, 5], [2, 3, 7], [0, 1, 3], [4, 6, 7]];
// The edges for each set of faces that look at the eye: the example `vectors` makes them at compile time.
static SHOWN: [([[u8; 2]; 12], u8); 64] = edges_for_faces();
# const fn edges_for_faces() -> [([[u8; 2]; 12], u8); 64] { [([[0; 2]; 12], 0); 64] }
# let (a, b) = (0u8, 0u8);

let mut canvas = fx::Lines::new(0x8800, 14, 14);   // 112 × 112 dots, character set at $8800
canvas.show(0x8400, 5, 13);
let mut points = [[0u8; 2]; 8];
VIEW.project(&fx::Matrix::turn(a, b, 0), &CUBE, &mut points);
let (edges, n) = &SHOWN[fx::facing(&points, &FACES) as usize];
canvas.clear();
canvas.edges(&points, &edges[..*n as usize]);
```

Draw into one canvas while the VIC shows another (two character sets, the same codes on the screen), and switch
`$D018` below the screen: the example `vectors` does exactly that.

## Limits

- 255 characters a canvas, 32 columns, 25 rows; lines are ORed in (no erasing single lines; `clear` the box).
- Points for `project` no further than 120 from the middle (69 in each direction); places that fall off the
  canvas make `edges` panic: keep the shape small enough for its nearest point.
- The routines write into themselves: not reentrant, not from an interrupt while the main program draws.
- Turns are accurate to about 1 %: fine for the eye, not for adding up thousands of small turns (start each
  picture's turn from the angles, as the example does).
