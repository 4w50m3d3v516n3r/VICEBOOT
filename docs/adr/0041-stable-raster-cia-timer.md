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

- 7 lines of CPU time per stable entry, one CIA timer (`Timer::B2`).
- A bad line or sprites in the line before move the start, by the same cycles
  in every frame (a bad line: 40).
- The handler has to take constant time itself.
- The lines 0–6 and 257–262 can't have a stable entry (the wait compares 8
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
