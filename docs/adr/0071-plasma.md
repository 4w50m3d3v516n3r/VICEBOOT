# ADR 0071: Plasma with code written for its area, a shift per row, no CLC

Status: accepted (2026-12-16)

## The question

SPEC §6 lists plasma: values from sums of waves for every cell of an area, 50 times a second. A full screen is
1,000 cells; a picture has 16,768 cycles on old NTSC, minus about 1,000 for the bad lines. How fast can a cell
be, and what does the routine offer beyond one sum?

References read (not built or run): Testicle's plasma of 14 rows of colours (two sines and two counters a cell,
about 30 cycles), his AFLI plasma, and Cruzer's sprite and FLI plasmas, all on Codebase64, none with a licence.

## Decision

**`fx::Plasma`: `v = xs[c + shifts[r]] + ys[r] + cycle`, written as `v` or as `palette[v]`.** `new(target,
columns, rows, palette, area)` writes code without loops into a work area: per row `ldy S+r : lda Y+r : clc :
adc cycle : sta yv : clc` (18 cycles), per cell `lda X+c,y : adc yv : [tax : lda P,x] : sta target+c` (11
cycles, 17 with a palette). The tables live at the start of the area (`xs` at a multiple of 256, so `X+c,y`
crosses no page), and the user fills them with `fx::sample` and the new `fx::sample_add`.

- **The shift per row is free**: Y is the row's index into `xs`, so rows slide against each other and the plasma
  bends diagonally, which a sum of a line wave and a row wave alone can't do.
- **No `CLC` in a cell**: a sum past 255 carries one into the next cell of the row. Invisible in a plasma; 2 of
  11 cycles. Documented, and the test's model includes it.
- **`cycle`** in the row's start: the colours run through the plasma for 3 cycles a row.

Measured (`c64rs-fx_plasma`, three machines): a full screen 11,486 cycles (12,217 with the picture, old NTSC),
17,486 with a palette (18,560); every cell as the model says, for five areas and random tables.

## Alternatives

- **A loop over the cells** (counted, not built: `lda xs,x : adc yv : sta (row),y : inx : iny : cpy : bne`, 22
  cycles a cell, 28 with a palette): twice the time; a full screen of codes would not fit a picture on NTSC. The
  written code costs RAM instead: 8,877 bytes for a full screen, 12,877 with a palette.
- **A character set of 256 shades as the palette** is the user's choice, not the routine's: with codes, the
  routine is 11 cycles and any set works (the example makes one with a dither).
- **Writing screen codes and colours at once** (two lookups and two stores, 25 cycles a cell): 25,000 cycles for
  a full screen, beyond a picture. Two plasmas, each with its own area, can do it for smaller areas.
- **`fx::sample` with the illegal `SBX` for the angle** (4 cycles a value fewer): not done; the SDK's routines
  use documented opcodes, and the sampling is a small part.
- **Double buffering** isn't possible for the colour RAM, and costs a second screen otherwise. Drawing from line
  251 on writes every row between two showings instead (derived from the measured totals; `plasma.md`).

## Consequences

- A work area at a multiple of 256, `Plasma::needs(columns, rows, palette)` bytes; several plasmas side by side.
- `shifts[r] + columns ≤ 256`, not checked in `draw` (it would cost a loop over the rows); beyond it the cells
  read the palette's page.
- Through a palette, a full screen fits a picture only on PAL.
- Tests: `c64rs-fx_plasma` (cells against the model, the area and the code's first bytes, `sample_add`, times,
  the example's loop: at most 15,455 of 16,768 cycles), picture test `fx_plasma` (two plasmas, colour RAM and
  codes).
