# ADR 0048: c64lib `copper64`: a list of changes, exact between two lines

Date: 2026-12-13 · Status: accepted · Step 2, SPEC §6 (`c64lib-*`)

## Context

c64lib's `copper64` (0.6.0, MIT) works through a list of 22 kinds of changes at chosen lines of the
picture: colours, bars, modes, memory, scrolling. With our `irq::set_rasters` every colour needed a
function of its own, came 4 to 5 lines late, and trembled.

## Decision

- **`c64::copper`**, crate `c64lib-copper64`: `Copper::new([copper::border(60, Color::Red), ...])`,
  `start`, `stop`, and `set` to replace an entry while the list runs.
- **The entries are ordinary `Raster` entries** of `c64-irq`, of a new kind: "direct". So
  functions (`Raster::new`, `Raster::stable`) go into the same list, and the KERNAL's keyboard,
  timers and music work on. Each entry names its assembly routine, so a program contains only those it
  uses. c64lib needs a list of them, and all have to fit into 256 bytes.
- **The list is checked when the program is compiled**: lines that don't go up or are too close are
  errors that say so. `set` checks while the program runs.
- **The line you write is the line that changes**, from its first visible dot on. In c64lib it is the
  next or the one after it, depending on the entry.
- **After a bar or a wave the old values are back.**

Alternative: an interrupt routine of its own, like c64lib's. Less work in each interrupt, but then a
program couldn't have a copper list and a raster function at the same time.

## How a change gets between two lines

`asm/beam.s`. Right and left border leave about 15 cycles for it. The interrupt comes 8 lines early
(9 or 11 for the longer preparations). The routine waits for the line two before its own, reads the
timer that counts the beam's position (ADR 0041), waits to an exact cycle, and then one line more.
If that line is a bad one, where the VIC takes 43 cycles, it waits 43 cycles less. It can't look
only at the line before: a bad one leaves 11 cycles.

**Lists for every line** look at the timer again in each line. Only the line after a bad one has no time
for that: 20 cycles are left, and fetching, storing and counting need 19.

**Entries that follow closely** are worked through without leaving the interrupt. Without that, the
KERNAL's interrupt could come first and take 90 cycles, and a change came a line late now and then.

## Limits

- 8 lines from one entry to the next, 10 before a list. c64lib's examples go down to 5; for such
  things there are bars.
- While an entry waits, the processor does nothing else: 8 to 9 lines for each of them. Measured: ten
  colours take 31 % of the time (NTSC 38 %), a bar of 100 lines 37 % (NTSC 43 %).
- A new entry with `set` takes about 950 cycles: 280 for the entry (910 before its 8 bytes were built in one
  go), 670 for `set`.
- With one sprite on its lines a wave is still right. With two, the left edge of every eighth line (the
  one after a bad line) comes late, and with more it gets worse. Bars have even less time. Nothing can
  be done about that: the VIC takes the cycles.
- `CIA 2 timer B` is in use, as for `Raster::stable`.
- An NMI in the wrong moment moves that one change.
- x64sc only (PAL, NTSC, the oldest NTSC), no real C64.

## Tests

- `machine_copper_lines`: two sprites watch the left and the right edge for hundreds of pictures. They
  touch something only if a change is early or late. 17 changes at the smallest distance in all
  positions to the bad lines, and all lines of a wave.
- **Picture tests**, new: `c64-rs/tests/examples/copper_*.rs`, compared with stored pictures for each of
  the three machines (`c64rs-picture-*`), because a program can't see its own border colours.
- `machine_copper` (every register; the entry the VIC already waits for gets another line; entries
  that jump around while functions are called), and `copper_fail`.
- Nine deliberate breakages of the assembly, each caught by at least one of these.

## Errors on the way

- The timer was read in cycle 10 of a bad line, one cycle before the VIC stops the processor. The routine
  then was a line too early. Only one of nine pictures showed it. Entries in a chain always start the waiting
  loop at the same cycle, so the sprite test needed an entry that stands alone.
- A line made late by a sprite let the next one begin early, with a timer value the code didn't
  expect, so it didn't wait. The waiting code now covers 30 cycles instead of 14.
- The test for changes in a running list counted wrongly: three `%` made its loop miss whole pictures, and
  that looked like lost calls. Now every picture must have exactly one call, and the test says so if it is
  too slow itself.
- `Copper::set` in Rust held interrupts off for so long that the bars came at wrong places.

## c64lib 0.6.0

Only read, not run: `IRQH_HSCROLL_MAP` has `and #$11111000`, hexadecimal instead of binary; `inc RASTER`
in the stabilization is wrong in line 255 (c64lib has a note about it).
