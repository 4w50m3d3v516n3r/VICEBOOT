# Rotozoomer: a floor of tiles that turns and swoops

[`c64::fx::Rotozoomer`] · code: [`c64-rs/c64-fx/asm/roto.s`](../../../../c64-rs/c64-fx/asm/roto.s), [`c64-rs/c64-fx/src/roto.rs`](../../../../c64-rs/c64-fx/src/roto.rs) · test: `c64rs-fx_roto`,
picture test `fx_roto` · example [`rotozoomer`](../../../../c64-rs/c64-fx/examples/rotozoomer.rs) · decision: [ADR 0072](../../../adr/0072-rotozoomer.md)

![The example `rotozoomer`: a chessboard with rings that spins and swoops](../../../../c64-rs/c64-fx/examples/rotozoomer.png)

## What you see

A pattern of tiles that spins like a record and rushes towards you, then away again, in one smooth motion. On
the Amiga and the PC of the early nineties the rotozoomer was the effect that showed a machine could do
arithmetic fast. The C64 has no pixels to spare for it, but it has 1,000 character cells, and a cell is a fine
pixel when it is big and chunky.

Each cell of the screen asks: which point of the texture lies under me, if the texture is turned by this angle
and scaled by this much? Then it shows that texel. Done honestly for each cell, that's two multiplications and
two additions per cell, far too slow. Done cleverly, it is two additions.

There is no rotozoomer on Codebase64 (its index of demo effects has none; `base:rotozoomer` and `base:rotator`
don't exist, checked 2026-12-16), so the design here is our own, built from the plasma's code writing
(ADR 0071).

## Two additions a cell

Walk one cell to the right on the screen, and the point in the texture moves by the same step every time:
`(du, dv) = scale × (cos a, sin a)`. Walk one row down, and it moves by the same step turned by 90 degrees:
`(-dv, du)`. So the texture point of the cell in row `r`, column `c` is

```text
(u, v) = start(r) + c × (du, dv)
```

`c × (du, dv)` is the same for every row: two tables of 40 entries, `XU` and `XV`, filled once a picture.
`start(r)` changes from row to row by one addition. A cell is then two additions and a lookup.

**Positions are bytes.** The texture is 16 × 16 texels, and a position is a byte in 4.4 fixed point: the high
4 bits the texel, the low 4 bits sixteenths of one. A byte wraps at 256, the texture at 16 texels: the same,
so the tiles repeat in every direction without a single compare. The texel's index is `(v & $F0) | (u >> 4)`,
and a table of 256 `x >> 4` (`NIB`) saves the four shifts:

```text
lda XU+c         ; 4
adc ustart       ; 3
tax              ; 2
lda XV+c         ; 4
adc vstart       ; 3
and #$f0         ; 2
ora NIB,x        ; 4
tax              ; 2
lda TEX,x        ; 4
sta base+c,y     ; 5  33 cycles
```

No `CLC` between the additions: a carry adds a sixteenth of a texel to the next sum. Nobody sees it, and the
test's model counts it.

**Code for 6 rows at once.** As with the plasma, `new` writes the code for the cells, every address in the
instructions. A cell is 23 bytes, a full screen would be 23,000. But `sta base+c,y` with Y = 40 × (row mod 6)
lets one routine write 6 rows: 5 routines for 25 rows, and a driver that sets Y, calls the right routine and
adds the row step (60 cycles a row). A full screen is 6,214 bytes.

**The steps.** `draw(angle, step, u, v)` takes the sine and cosine from `fx::sine`, multiplies them by the
step in assembly (8 × 8 bits, shifting and adding), fills `XU` and `XV` (59 cycles a column), and finds the
top left cell from the middle one with the tables themselves: the way back from the middle is `XU[hc]`,
`XV[hr]` and so on. Only their high bytes are kept, so the middle is off by at most 2/16 of a texel, and
nothing else needs a multiplication. In Rust, the same arithmetic cost 2,700 cycles a picture; now all that
isn't cells costs about 1,050.

## Measured

`c64rs-fx_roto`, on PAL, NTSC and old NTSC: every cell as the model says for six areas (one cell, one and
several groups of 6 rows, 39 × 13 off the corner, the colour RAM) with random textures, angles, steps and
places; at 0 and 90 degrees each cell shows exactly the texel it should. Time, without the picture:

| cells | `draw` | `new` |
|---|---|---|
| 40 × 25 | 37,920 cycles | 95,287 |
| 40 × 20 | 31,000 | 78,437 |
| 32 × 20 | 25,248 | 69,083 |

A full screen takes nearly two pictures on PAL, more on NTSC: a rotozoomer draws into a screen that the VIC
doesn't show and shows it when it's done. The example's loop, 40 × 18 cells, two screens in turn, took at most
29,692 cycles (PAL), 30,163 (NTSC) and 30,208 (old NTSC) with the picture on: two pictures each, 25 and 30
pictures a second, with 3,300 cycles or more to spare. With 40 × 20 cells old NTSC had only 296 left, too few
for an example.

## Using it

```rust
# const SCREEN: u16 = 0x8000;
# const AREA: mem::Region = mem::Region { start: 0xA000, len: 0x1000 };
# static TILE: [u8; 256] = [0; 256];
# let (angle, step, u, v) = (0u8, 16u8, 0x80u8, 0x80u8);
let mut roto = fx::Rotozoomer::new(SCREEN + 3 * 40, 40, 18, AREA); // AREA: Rotozoomer::needs bytes
roto.texture().copy_from_slice(&TILE);                             // 16 × 16, texel (u, v) at 16 v + u
roto.draw(angle, step, u, v);                                      // step 16: a texel a cell
```

- `step` is how far a cell moves in the texture, in sixteenths of a texel, 1 to 127. Below 16 the texture is
  bigger than the screen's cells (zoomed in); above it, cells skip texels, and from about 32 on the pattern
  turns to noise.
- The angle turns against the clock as the screen shows it; 256 is a full turn.
- For double buffering, two rotozoomers, each with its screen and its area (the example).
- The texture's bytes are what is written: screen codes, or colours for the colour RAM.

## Try it

`cargo xtask c64 rotozoomer` builds the example: a chessboard of blue and light blue with a white ring on
each tile, spinning and swooping, in multicolour with a character set of four solid blocks. Make the texture
your own: any 16 × 16 picture in four colours tiles the floor.
