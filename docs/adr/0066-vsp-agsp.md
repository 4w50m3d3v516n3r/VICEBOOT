# ADR 0066: VSP and AGSP in the SDK, with their memory risk documented, not hidden

Status: accepted (2026-12-15)

## The question

SPEC §6 lists VSP ("DMA delay") among the effects of `c64-fx`, with the instruction to document its crash risk on
some machines, and AGSP. VSP moves the screen sideways by whole characters without copying it; on some C64s it
corrupts RAM. Should the SDK offer it at all, in what form, and how does AGSP combine it with FLD and line crunch?

## Decision

**`fx::vsp(chars)`: a direct entry for the line above the first row (47 + YSCROLL).** It makes the line a bad line
in our cycle 53 − `chars` (0 to 39): the screen begins `chars` characters further on. Measured on PAL, NTSC and old
NTSC: cycle 14 + k gives 39 − k, 53 gives 0, 54 and later nothing; all 25 rows checked character by character. The
line shows black (ECM and bitmap at once); the old mode comes back in cycle 59. With YSCROLL 0 (no line above the
first row) or `chars` 0 it does nothing.

**`fx::agsp(start, fine)`: gap, crunch and VSP in one routine, in that order**, from line 48 to 74 + `fine`; the
first row at line 75 + `fine`. `start / 40` crunched lines, then one VSP line for `start % 40`. VSP must be last:
measured with it first, `r` crunched lines moved the screen by `max(1, r − 7)` rows, because the VIC stays in display
state after the VSP line (its old mode comes back in cycle 59, after the VIC's decision in 58). A start that is a
multiple of 40 does no VSP at all: the write is one that fits no line. VICE with `-VICIIvspbug` logs no VSP for them.
Measured on all three machines for starts 0, 39, 40, 77, 517, 1000, 1023.

**The risk is documented where a programmer meets it, not solved.** Åkesson's analysis ("Safe VSP", 2013) shows that
only the bytes at `$xx07`, `$xx0F` ... `$xxFF` of each page can be hit, and that it depends on the machine and even
on the power-on. VICE's emulation (`-VICIIvspbug`) stopped our picture test's VSP after 6 and 22 pictures on two of
six emulated machines. The documentation of `fx::vsp`, `fx::agsp`, the crate, the README and `docs/effects/vsp.md`
says so in bold and explains the protections demos use. The SDK can't apply them itself: compiled Rust code and data
lie at fragile addresses everywhere.

## Alternatives

- **Leave VSP out.** SPEC asks for it, and it is a classic of demos and games; the risk is real but rare, and a demo
  maker can judge it if told. Hiding the trick doesn't protect anybody who writes it by hand instead.
- **Protect memory automatically**: lay out the program so that every fragile byte holds `$EA`, or check and restore
  them. That would need the linker to place every function and datum around 32 addresses per page: a large cost for
  all programs, and Rust's code generator can't be told to keep 8-byte patterns.
- **Choose the "channel"** (old YSCROLL xor new) per machine, measured with VSP Lab. The emulation knows channels; no
  source shows that a channel stays safe on a real machine. Recorded in `docs/effects/vsp.md` as an idea, not built.
- **AGSP as a table of three entries** (gap, crunch, VSP). Direct entries need their lead lines, and one can't begin
  while the one before runs; one routine has its lines to the cycle.
- **AGSP with the first row at line 51** (as many games do, with a smaller range). 25 crunch lines need room: 75 is
  the first line from which every start of 0 to 1023 works; with 24 rows the program shows 21 to 22 rows of text.

## Consequences

- `fx::vsp` costs lines 40 to the VSP line; `fx::agsp` lines 34 to 75 + `fine` (855 per mille of an ordinary text
  screen's time is left on PAL, 825 and 824 on the NTSC machines). No sprites in their lines.
- `wander` shows AGSP as games use it: a 64 × 64 world, edges written after each picture, smooth in both directions.
- The test program `fx_vsp` checks the modes left, the late counters and the time; the picture tests `fx_vsp` and
  `fx_agsp` check the characters on all three machines. The VSP risk itself is not in the suite: VICE's emulation of it
  is random per power-on. Its run with `-VICIIvspbug -seed n` is in `docs/effects/vsp.md`.
