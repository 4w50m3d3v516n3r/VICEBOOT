# Demo effects

The C64 was built in 1982 to show 40 columns of text, 8 sprites and a border. Since then, people have found out
what else its chips can do when a program changes them at the right cycle: colours in every line, sprites in the
border, 32 sprites instead of 8, pictures that scroll without moving a byte. The demo scene has been inventing
tricks for forty years, and it isn't done yet.

Each of these articles explains one trick: what you see, why the VIC can do it at all, how the SDK does it with the
cycles counted, what it costs, and what you can change. Each has a whole example program, and a function in
[`fx`] that you call with a few lines. You don't need to read the articles to use them; you will want to.

New to raster tricks? Read [the machine](../machine.md#the-raster-beam) and [interrupts](../interrupts.md) first.

## Colours and lines

| | |
|---|---|
| ![tech_tech](../../../../c64-rs/c64-fx/examples/tech_tech.png) | **[Tech-tech](techtech.md)**: every line of a logo at its own place, a wave through a picture. |
| ![aurora](../../../../c64-rs/c64-fx/examples/aurora.png) | **[FLI and AFLI](fli.md)**: a picture with other colours in every line, not every eighth. |
| ![plasma](../../../../c64-rs/c64-fx/examples/plasma.png) | **[Plasma](plasma.md)**: clouds of colour that flow, computed a character at a time. |

## Sprites

| | |
|---|---|
| ![swarm](../../../../c64-rs/c64-fx/examples/swarm.png) | **[The multiplexer](multiplexer.md)**: 32 sprites with the VIC's 8, used again further down. |
| ![no_borders](../../../../c64-rs/c64-fx/examples/no_borders.png) | **[Opening the borders](borders.md)**: sprites above and below the screen, where the border was. |
| ![dysp](../../../../c64-rs/c64-fx/examples/dysp.png) | **[DYSP](dysp.md)**: sprites in the side borders too, each at any height. |

## Moving text

| | |
|---|---|
| ![dycp](../../../../c64-rs/c64-fx/examples/dycp.png) | **[DYCP](dycp.md)**: every letter of a scroller at its own height. |
| ![sine_scroller](../../../../c64-rs/c64-fx/examples/sine_scroller.png) | **[Sine scroller](sine.md)**: every column of dots at its own height. |
| ![bounce](../../../../c64-rs/c64-fx/examples/bounce.png) | **[FLD and line crunch](fld.md)**: rows of text that move down and up, without copying a byte. |

## Scrolling

| | |
|---|---|
| ![world_map](../../../../c64-rs/c64lib-text/examples/world_map.png) | **[Hardware scrolling](scrolling.md)**: worlds bigger than the screen, in every direction. |
| ![wander](../../../../c64-rs/c64-fx/examples/wander.png) | **[VSP](vsp.md)**: the screen begins further on, and nothing has to be copied. |
| ![agsp](../../../../c64-rs/tests/examples/fx_agsp.png) | **[AGSP](agsp.md)**: the screen begins anywhere, and scrolls in every direction at full speed. |

## 3D

| | |
|---|---|
| ![vectors](../../../../c64-rs/c64-fx/examples/vectors.png) | **[Vectors](lines.md)**: fast lines, matrices and a cube that turns. |
| ![rotozoomer](../../../../c64-rs/c64-fx/examples/rotozoomer.png) | **[Rotozoomer](rotozoomer.md)**: a floor of tiles that turns and swoops. |

## Putting it together

| | |
|---|---|
| ![little_demo](../../../../c64-rs/c64/examples/little_demo.png) | **[A demo: parts, joins, music](demo.md)**: parts that load while the one before still shows, and change on the beat. |

## Where they come from

Most of these tricks were found in the 1980s and written down later, at [Codebase64](https://codebase.c64.org/) and in
the articles of the people who found them. Each article names its sources; `docs/resources.md` in the repository
lists them all, with their licences. The code here is our own, written from those explanations and measured in
VICE on PAL and NTSC machines.
