# ADR 0047: c64lib `text`: a scrolling view of a map made of tiles

Date: 2026-12-13 · Status: accepted · Step 2, SPEC §6 (`c64lib-*`)

## Context

c64lib's `text` (0.5.0, MIT) has 52 entries: nine for text and numbers, the others for maps of
2 × 2 characters that scroll. The latter are parts: a program calls one for the screen, one for the
colours and one for the new column, each at the right moment, with two screens in turn. c64lib has
the public ones only for scrolling to the left.

## Decision

- **Text goes into `c64::screen`**: `print_hex`, `codes` (text as screen codes, also in constants),
  `draw_block`, and `Scroller` for a line of running text, by characters or by dots.
- **The crate `c64lib-text`** has the maps: `c64::tiles` with `Tile`, `Tiles`, `Map` and `View`. A
  program says where it wants to be, `view.scroll_to(x, y)` in dots, and `View` does the rest in all
  eight directions: both screens, the colours, the new row and column, the edge of the map, one
  picture for each call. `map_from_text` and `shape::tile` let you draw map and tiles as text.
- **A panel** (`with_panel`) for points and lives, with two ready-made raster functions.
- `sprite_pos` and `tile_at` turn places of the map into places on the screen and into tiles.

Alternative: c64lib's parts as functions. They would be faster to port, but the hard part, the
order and the moment, would be left to the beginner.

## How it works

- **The characters** move on the second screen. That takes about a whole picture, so `View` does it in
  advance while it waits for the beam, in four parts, for the place where the movement will lead. If
  the player turns around, it begins again.
- **The colours** have only one memory and must move between two pictures. c64lib's idea: both halves
  of a tile have the same colour, so only every second column or row changes. `View` moves them row by
  row from the top, ahead of the raster beam.
- The loops are hand-written 6502 code, and so is fetching a row of the map: with that in
  Rust a step to the side was ready 276 raster lines after the map's end, now it is after 181. Cycles in x64sc, screen off:

| | cycles (a PAL picture has 19,656) |
|---|---|
| 1,000 characters to the other screen | 11,248 |
| colours to the side, without the new column | 6,491 |
| colours up or down | 8,970 |
| colours diagonally | 13,704 |

A version that moves the colours in blocks of six rows needed 13,402 cycles for a diagonal step. It
was dropped: hardly faster, and the first rows were ready later.

## What it can do

Measured by `machine_tiles` on three machines. A new place in every picture is possible for steps of
up to 4 dots to one side and 2 diagonally on PAL, 2 to one side on NTSC. On NTSC a diagonal movement
shows about every eighth picture twice on the oldest chip (64 × 262). Moving the colours diagonally
takes nearly the whole picture there, so the lowest rows can be late. This is in the documentation of
`scroll_to`.

## What c64lib 0.5.0 does differently

Its code, run in x64sc:

- `outTextXYC` and `outNumberXYC` add the place to an address inside their own code and never reset
  it: the second text at (4, 3) goes to offset 248, not 124. In row 0 the loop runs 256 times: offset
  10,244, not 4.
- `_t2_decodeScreenRight` and `_t2_decodeColorRight`, half a tile down, write one character to row 0
  of the screen even if the map begins further down, and fill the other rows without the offset.

Only read, not run: `_t2_shiftColorRamTopRight` calls the routine for top left.

Nothing was reported to c64lib; that is the owner's decision.

## Limits

- Tiles have 2 × 2 characters and one colour. Multicolour characters work as they do for the VIC
  (`vic::set_mode`), but nothing tests it yet.
- A map can't change while the program runs (a door that opens). To be decided with the game
  skeleton of S9.
- With a panel the map moves up and down by 8 dots at a time: smooth movement would need a change of
  `$D011` in the middle of the picture, which is something for `c64-fx`.
- Sprites take time from the processor, which was not measured here.
- x64sc only, no real C64.
