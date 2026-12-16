# ADR 0072: A rotozoomer in characters: 4.4 bytes, a routine per 6 rows, the middle from the tables

Status: accepted (2026-12-16)

## The question

SPEC §6 lists a rotozoomer and other charset-based effects: a texture, turned and scaled, filling an area of the
screen, a texel per cell. How fast can a cell be, how much RAM does it cost, and how many pictures a second
does it give on PAL and NTSC?

Codebase64 has no rotozoomer article (its index has none; `base:rotozoomer` and `base:rotator` don't exist,
checked 2026-12-16). The pages it does have (twisters with FLI, 8× character zooms, a disco floor) are other
effects. The design is our own.

## Decision

**`fx::Rotozoomer`: a texture of 16 × 16 texels, positions in 4.4 bytes.** The texel's index is
`(v & $F0) | (u >> 4)`; a byte wraps exactly as the texture does. Per cell
`lda XU+c : adc us : tax : lda XV+c : adc vs : and #$f0 : ora NIB,x : tax : lda TEX,x : sta base+c,y`:
33 cycles. `XU`/`XV` are the columns' steps, filled each picture; the row's start changes by the step turned by
90 degrees (square cells).

- **One routine per 6 rows**, Y = 40 × (row mod 6) in `sta base+c,y`: a full screen 6,214 bytes of code and
  tables instead of 23,000, for 1 cycle a cell (`sta abs,y` takes 5).
- **No `CLC`**: a carry adds 1/16 of a texel to the next sum; in the test's model.
- **The steps in assembly**: an 8 × 8 multiplication per step; the top left cell from the middle with
  `XU[hc]`, `XV[hr]` and so on (high bytes only: the middle off by 2/16 of a texel at most). Rust did the same
  with 16-bit multiplications for 2,700 cycles a picture; now all that isn't cells is about 1,050.
- **One target per rotozoomer**: double buffering with two of them (the example).

Measured (`c64rs-fx_roto`, three machines): every cell as the model says (six areas, random textures, angles,
steps, places), exact texels at 0 and 90 degrees; a full screen 37,920 cycles; the example's 40 × 18 in two
pictures on every machine, 3,300 cycles or more to spare.

## Alternatives

- **Two 16-bit coordinates per cell** (8.8, any texture size): twice the additions and a 16-bit texture address
  per cell (not built).
- **One packed byte for both coordinates** (`v × 16 + u`, one addition): the carry out of u lands in v, and the
  texture shears by a texel wherever u wraps. Rejected.
- **The cells' code unrolled for every row**: 23 bytes a cell, 23,000 for a full screen, 1 cycle a cell faster.
- **A loop over the cells** with `sta (row),y`, Y the column (`iny : cpy : bne` per cell): 41 cycles (counted).
- **The steps and the middle in Rust**: built first, 2,700 cycles a picture; then in assembly with four 16-bit
  multiplications, 1,846, and 40 × 20 still missed two pictures on NTSC by 149 cycles.
- **A 2 × 2 texel per cell** (16 characters of quarter blocks, 80 × 50): four lookups a cell instead of one.
  Not now.

## Consequences

- A 16 × 16 tile, repeated; textures larger than that need another design.
- A full screen takes about two pictures; 40 × 18 fits two pictures on every machine.
- `step` 1 to 127 (the product with the sine must fit 15 bits).
- Tests: `c64rs-fx_roto` (cells, geometry, code bytes, times, the example's loop), picture test `fx_roto`.
