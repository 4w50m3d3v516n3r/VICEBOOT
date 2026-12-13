# ADR 0051: `gfx::Actor`, `Shapes` and `Characters`

Date: 2026-12-13 · Status: accepted · Step 2, SPEC §6 (`c64-gfx`), step S6c

## Context

SPEC asks for "charset and sprite helpers". `c64::vic` and `VideoLayout` can do all of it, but a beginner has to know banks, multiples of
64, the sprite pointers behind the screen, the ninth bit of X, and that the left upper corner is (24, 50). At the usual screen
there is room for three shapes.

## Decision

- **`Shapes::load(&[...])`** finds the place itself: $D000, the RAM under the chips. The VIC sees it, nothing else uses
  it, and it costs the program nothing. 32 shapes, 64 while a picture is on the screen.
- **The text moves along by itself** to $C000, with its characters at $D800 (`gfx::TEXT_PLACE`): screen and sprites must be in the
  same 16 KB. Nobody sees it.
- **`Actor`**: a sprite with coordinates like those of `Canvas`, also outside of the screen; `next_frame` for animations;
  `touches` for collisions.
- **`Characters`**: `set('#', &HEART)`, `get`, whole sets and parts of them.

Pictures, canvas, text, shapes and characters all lie in $C000-$FFFF now, and they work together.

## Details

- **`touches` compares the dots**, on the processor, and doesn't ask the VIC: its register only says that *somebody* touched
  somebody, it is cleared by reading, and it knows about a movement only after the next picture. It reads the shapes in
  the program, not their copies under the chips, so no interrupt has to wait.
- Outside of the screen a sprite is switched off. The VIC's X has 9 bits, so a negative number would show it on the
  right, and differently on PAL and NTSC.
- `gfx::load` puts the end of a file at $D800 for a moment. It stops with a message if shapes are there, and own characters are
  gone afterwards (this is in its documentation).

## Measured (clock cycles)

`move_by` 700, `next_frame` 800; `touches` 700 for two that are far from each other, 4,000 to 7,000 if their rectangles overlap and
no dot does, 12,000 at most with two in multicolor.

## Alternatives

- Reading the VIC's collision register: see above. It stays there for experts, and for collisions with the background.
- Rectangles instead of dots: faster, and unfair in a game.
- Shapes directly behind the program: there the built-in characters ($1000) and the program itself are in the way.

## Limits

- Eight actors at a time. More, with a multiplexer, come with `c64-fx` (S8).
- `touches` doesn't know sprites of double size. No sprites after `Canvas::double`: the second picture is in another bank.
- No files of a certain editor were tested, only their usual structure (64 bytes a sprite, 8 a character, with or
  without load address). No real C64.

## Tests

`gfx_actors`: registers for places at and beyond all borders, memory, and 400 random pairs, with and without multicolor, where `touches` must
say what the VIC's collision register says. `gfx_characters`, `gfx_actors_fail`; picture test `actors_borders` on PAL and two NTSC
machines. Examples `meteors` (a game) and `sea`. Six deliberate breakages were each found.
