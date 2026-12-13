# ADR 0041: stable raster with a CIA timer, aligned by measurement; no double IRQ in `c64-irq`

Date: 2026-12-12 · Status: accepted · Step 2, S3d (SPEC §6 `c64-irq`)

## Context

A raster interrupt starts 0–7 cycles late (the interrupted instruction), and
later still when other code holds interrupts off. Effects that must hit a cycle
need that removed. SPEC §6 names two methods: double IRQ and CIA timer.

## Decision

**CIA 2 timer B counts one raster line** (63, 64 or 65 cycles), aligned to the
beam. `Raster::stable(line, handler)`: the interrupt comes 7 lines early, the
entry code does its work (saving registers, programming the next line), waits
for the line before `line`, reads the timer and waits the rest of the line in
a "clock slide" (one cycle per byte). The handler's first instruction starts
3 cycles before `$D012` shows `line`.

**Alignment by measurement** (`start_stable_timer`, about 5 frames, once):
128 lines are timed to find the cycles per line, so PAL and NTSC need no
setting. Then 7 samples of "timer value when a new line appears" contain the
exact one (proof in `asm/stable.s`: the poll loop takes 7 cycles, the
distance of the samples is constant and not a multiple of 7), the timer's
period is made longer once by the difference, and a second set of samples
checks the result.

**No double IRQ in `c64-irq`**, unlike the SPEC's wording. It waits for its
second interrupt with IRQs allowed; a CIA 1 interrupt (the KERNAL's, 60 times
per second) arriving in that window delays it, and the frame is unstable. The
timer method keeps IRQs blocked and doesn't have this case. c64lib's double-IRQ
macros come with its port (S5), for programs that have no other interrupts.

## Costs and limits

- 8 lines of CPU time per stable entry (addendum), one CIA timer (`Timer::B2`).
- After a bad line the handler starts one line later, on the same cycle, in every
  frame (addendum). Sprites in the line before can move the start.
- The handler has to take constant time itself.
- The lines 0–7 and 257–263 can't have a stable entry (the wait compares 8
  bits).
- An entry that comes too late (another handler still running) starts on the
  right cycle of a later line.
- An NMI can't be held off. In the wait for the line it only makes the entry
  late; after the timer has been read (the last line) it moves that frame's
  start by the NMI's length. Not tested with NMIs.

## Tests (x64sc)

`irq_stable` (KERNAL in, 4 tests) and `irq_stable_ram` (KERNAL out, 3), each on
PAL (63 × 312), NTSC (65 × 263) and the oldest NTSC VIC (64 × 262):

- 120 frames with a main program of instructions of all lengths, 5 stable
  entries (border, screen, after a bad line, line 256): **0 cycles spread**. Two
  ordinary entries in the same table, the control: 5–6 and 25 cycles.
- The absolute cycle in the line, the same on all machines, after 20 restarts
  from different phases.
- Late entries: 200 frames with a slow handler before the stable entry, of a
  different length each time, across line 255/256 and (PAL) the frame's end: 0
  cycles spread, some lines late.

Not tested: PAL-N (65 × 312), and real C64 hardware. VICE's x64sc is the only
reference here.

## Errors on the way

- Samples with a changing delay don't reach all 7 cases; the alignment worked by
  luck in some runs.
- `$D012` changes one cycle later at line 0: samples across the frame's end were
  off by one on NTSC. They are now taken in lines 8–24.
- A late entry for line 256 or 311 waited up to a whole frame with IRQs blocked:
  `$D012` had restarted at 0 and a plain "less than" never ended. The wait now
  goes on only while the line is 1 to 8 lines ahead.
- A late entry could start one cycle early (1 of 63 timer positions): a CIA
  timer never shows 0, it shows its start value for two cycles. That range of
  values is now read again.
- Loops and the slide depend on page crossings: both are inside one page
  (`.p2align`).

## Addendum 1 (2026-12-13): 8 lines, and what a bad line does

The interrupt now comes 8 lines early, not 7. With 7 there were about 23 cycles to spare in the worst case (last
entry of the table, a bad line on the way; counted, not measured). The new entry kinds of ADR 0048 took
them, and the last entry of the example `stable_split` came a line late. Only the comparison with
its stored picture showed that: the tests above had no entry in that position.

Making the code shorter again was not enough. New test `irq_stable_lines`, stable entries in all 8 positions
to the bad lines, each of them also last in the table, 31 frames each: with 7 lines up to 24 of 248
starts came late on PAL, and now and then one on NTSC; with 8 lines none. The KERNAL's interrupt just before
an entry takes about 90 cycles, which 7 lines never had to spare.

Sprites count, too: in the template `demo` with its eight sprites three of the eight stripes began one or two
lines late (129, 148, 184), and its stored picture showed that as right. With 8 lines they begin where
the program says (128, 146, 182).

Corrected: this ADR said a bad line in the line before moves the start by 40 cycles. Measured
(timer B in the handler's first instruction): it starts on the same cycle, exactly one line later.
