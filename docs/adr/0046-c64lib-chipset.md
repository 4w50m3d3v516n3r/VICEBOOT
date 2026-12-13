# ADR 0046: c64lib `chipset`: modes, sprites as text, moving characters

Date: 2026-12-13 · Status: accepted · Step 2, SPEC §6 (`c64lib-*`)

## Context

Of the 166 entries of c64lib's `chipset` (0.5.0, MIT) most are names for registers and their
bits. The SDK has had those since S1, with types. `docs/c64lib-coverage.md` has the list.

## Decision

No crate of its own: what was missing goes where people look for it.

- **`vic::Mode` and `vic::set_mode`**: the five modes by name. The other bits of the two
  registers stay.
- **`irq::set_mode`** does the same while raster interrupts run. Bit 7 of `$D011` means
  something else when it is written, so a plain read and write moves the next interrupt by
  256 lines. Half picture, half text needs exactly this; the example `picture_and_text` shows it.
- **`shape::sprite`, `shape::multicolor_sprite`**: 21 rows of text in the source.
  **`shape::rotate_right`, `left`, `down`, `up`** move the dots of a character (example
  `waterfall`). c64lib has two of the four directions.
- **`screen::cell(column, row)`**, usable in constants, and checked.
- **`vic::FIRST_LINE`, `LAST_LINE`, `PAL_LINES`, `NTSC_LINES`.**
- `detectNtsc` is `kernal::is_pal`, which existed: the KERNAL has looked when the C64 was
  switched on. The new test `machine_c64lib` compares it with the raster beam on three machines.

Both `set_mode` change one register after the other. For a moment a forbidden combination can
be on, which shows black; `wait_frames` before it hides that.

## How it is tested

Registers alone would only show that we write what we think is right. `chipset_modes` asks the
VIC: a sprite collides with foreground dots only, and which dots are foreground depends on the
mode. Four patterns tell all five modes apart. The same trick measures the first and the last
line of the screen: 51 and 250.

## What c64lib 0.5.0 does differently

Its code, run in x64sc:

- `locateSpriteX` sets the ninth bit of the position, but never clears it: from 257 to 5 gives
  261.
- `irqExit`, when it takes the line from memory, changes that memory (`ror rasterLine+1`). The
  first interrupt for line 300 comes at 300, all later ones at 44.

Nothing was reported to c64lib; that is the owner's decision.

## Limits

x64sc only, no real C64. The pictures of the multicolour modes are tested by collision, not yet
by an example; those come with `c64-gfx`.
