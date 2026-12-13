# ADR 0049: `c64-gfx`: pictures from paint programs

Date: 2026-12-13 · Status: accepted · Step 2, SPEC §6 (`c64-gfx`), step S6a

## Context

SPEC asks for "Koala/Art Studio/Hires image loading and display". The C64's paint programs wrote memory dumps
without any mark of what they are, each with its parts in another order.

## Decision

- **`c64::gfx::Picture`**: `static TOWN: Picture = Picture::new(include_bytes!("town.koa"));` and `TOWN.show();`.
  `new` is a `const fn`: a file that isn't a picture doesn't compile.
- **`gfx::load("town")`** brings one from disk and shows it.
- **Four formats, recognized by the length of the file.** Positions with the two bytes of the load address:

| | bytes | dots | screen | colours | background |
|---|---|---|---|---|---|
| Koala Painter | 10003 (10006) | 2 | 8002 | 9002 | 10002 |
| Advanced Art Studio | 10018 | 2 | 8002 | 9018 | 9003 |
| Art Studio (hires) | 9009 (9002, 9003) | 2 | 8002 | | |
| Doodle (hires) | 9218 (9026, 9217, 9346) | 1026 | 2 | | |

- **The usual place is $C000 and $E000** (`gfx::PLACE`): the dots lie under the KERNAL, where they cost nothing.
  `show_at` and `load_at` take another one.
- **No flicker**: dots and screen are copied while the old picture is still there, then the screen is off while the
  colours (which have only one place) change.

## Details

- While loading, the length isn't known yet, so nothing tells Koala from Advanced Art Studio. The last 1016 bytes
  therefore go into the RAM under the chips at $D800 first. That also keeps the old screen in order until the new
  picture is complete, and for errors it stays.
- Only Doodle begins with the colours, so only it must be known at the start: by its load address, $5C00.
  Other formats may have any address; converters use different ones. **$5C00 is general knowledge, not found in a
  source here**, see below.
- Measured: `show` 0.2 seconds; loading from a 1541 25 to 28 seconds.

Alternatives: a tool that converts pictures into a format of our own (packed, smaller). That comes with `c64-crunch` (S8)
and doesn't replace the simple way: a file from a paint program, used as it is.

## Limits

- Art Studio's file has the colour of the border; it isn't used, because none of the sources confirms its place.
- No FLI, interlace or packed Koala (`.gg`).
- Tested with files made by our tests from the table above, and with no file of an original paint program. No real
  C64.

## Sources

The positions agree in two programs that know nothing of each other: VICE's writers
(`vice/src/gfxoutputdrv/koaladrv.c`, `artstudiodrv.c`; Koala and Art Studio) and RECOIL 6.4.5's readers (all four; GPL,
only read for these numbers).

## Tests

`gfx_picture` (all formats, every byte, the bytes around them; the positions are written down a second time there),
`gfx_picture_fail`, `kernal_disk_picture` (the same from disk, and wrong files); example `sunset`. Three deliberate
breakages were each found.
