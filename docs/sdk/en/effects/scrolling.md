# Hardware scrolling: fine steps by the VIC, whole characters by copying, colours ahead of the beam

[`c64::tiles::View`] (crate [`c64lib-text`](../../../../c64-rs/c64lib-text)) · code: [`c64-rs/c64lib-text/src/tiles.rs`](../../../../c64-rs/c64lib-text/src/tiles.rs), [`c64lib-text/asm/tiles.s`](../../../../c64-rs/c64lib-text/asm/tiles.s) ·
tests: `c64rs-text_tiles`, `c64rs-text_tiles_scroll`, `c64rs-text_tiles_sprite`, `c64rs-machine_tiles` · examples [`world_map`](../../../../c64-rs/c64lib-text/examples/world_map.rs), [`side_scroller`](../../../../c64-rs/c64lib-text/examples/side_scroller.rs) · decision: [ADR 0047](../../../adr/0047-c64lib-text.md) ·
the other way: [AGSP](agsp.md)

![The example `world_map`: an island much bigger than the screen, in every direction](../../../../c64-rs/c64lib-text/examples/world_map.png)

## What you see

A world much bigger than the screen, built from tiles of 2 × 2 characters, scrolls in all eight directions,
smoothly, dot by dot, 50 pictures a second. Every scrolling game of the C64 does this, and every one of them
fights the same two problems: the VIC moves its picture only by up to 7 dots, and colours have only one memory.
This page explains how `tiles::View` solves both, the classic way, without the risks of [VSP](vsp.md).

## Up to 7 dots: the VIC

The VIC has two "fine scrolling" registers: XSCROLL (`$D016`, bits 0–2) and YSCROLL (`$D011`, bits 0–2). Each
moves the whole picture 0 to 7 dots right or down. To make room for the characters that move in at the edges,
the VIC can narrow its window: 38 columns instead of 40 (`$D016` bit 3 off), 24 rows instead of 25 (`$D011` bit
3 off). The border then covers the edge where a new column or row appears.

For a map that moves right by `x` dots, XSCROLL is `7 − (x & 7)`: at 0 the picture sits 7 dots to the right, at
7 it has moved all the way left. **With 38 columns and XSCROLL = 7 − dots, column 39 is hidden whole**: the new
column can be written there before anybody sees it (tested with a sprite dot meeting a map dot, `text_tiles_sprite`).

## The 8th dot: move every character

After 7 dots, the fine scrolling goes back to 0 and every character must move one place: 1000 bytes. Our
hand-written loop takes **11,248 cycles** for them, more than half a PAL picture (19,656 cycles), and with bad lines
and the KERNAL's interrupt about 13,000. Copying them while the VIC shows them would tear the picture in two.

So there are **two screens**. The VIC shows one, the program moves the characters onto the other, and at the
right moment one write to `$D018` swaps them. `View` doesn't even wait for the 8th dot: it moves the characters
in advance, in four parts, while it waits for the beam anyway, toward the place where the movement leads. If the
player turns around, it begins again.

## The colours: one memory, a race with the beam

The colour RAM (`$D800`–`$DBFF`) can't be swapped: there is only one. Its 1000 colours must move **between two
pictures**, in the time the VIC doesn't read them. Nobody has 13,000 cycles there.

The trick, from c64lib: **both halves of a tile have the same colour**. Moving the map by one character to the
side, only every second column of colours changes; the others are equal to their neighbour already. That halves
the work. And `View` doesn't wait for the border: it moves the colours **row by row from the top, right behind
the swap**, ahead of the raster beam. The beam needs 8 lines for a row of text, about 500 cycles; a routine that
needs less per row is never overtaken.

Measured in x64sc, screen off (ADR 0047):

| | cycles (a PAL picture has 19,656) |
|---|---|
| 1,000 characters to the other screen | 11,248 |
| colours to the side, without the new column | 6,491 |
| colours up or down | 8,970 |
| colours diagonally | 13,704 |

`machine_tiles` measures what that allows on the three machines: a new place in every picture for steps of up to
4 dots to one side and 2 diagonally on PAL, 2 to one side on NTSC. On the oldest NTSC chip (64 cycles × 262 lines)
a diagonal movement shows about every eighth picture twice: the colours take nearly the whole picture there.

## This way or AGSP?

| | `tiles::View` (copy) | `fx::agsp` (VSP) |
|---|---|---|
| per step of a character | 1000 characters, about 500 colours (side) | 22 or 40 characters and colours |
| screens | two (`$D018` swap) | one, of 1024 characters |
| time | 11,248 cycles of characters per character step, spread over the pictures before it; 6,491 to 13,704 of colours in the picture of the step | lines 34 to 75 + fine, in every picture |
| top of the screen | free (a panel with points and lives) | black from line 51 (55 with 24 rows) to 74 + fine |
| risk | none | **memory corruption on some machines** ([VSP](vsp.md)) |
| tiles | 2 × 2, one colour each | anything |

For a game that must never lose its data, copying is the safe way. For a demo, or a game whose maker accepts the
risk and protects the fragile bytes, AGSP leaves the processor most of its time.

## Try it

- `world_map` (example of `c64lib-text`): a world of tiles, steered with the joystick.
- `side_scroller`: a scroller with two rows for the score that stand still.
- `wander` (example of `c64-fx`): the same kind of world with AGSP.
