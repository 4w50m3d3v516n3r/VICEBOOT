# ADR 0074: A demo framework: parts with Spindle's lifecycle, two interrupt-counted clocks

Status: accepted (2026-12-16)

## The question

SPEC §6 ends its list of effects with "Music + effect timing integration, part sequencing (a 'demo framework':
parts, transitions, loader calls)". The SDK has the effects (`c64-fx`), a loader that works while interrupts run
(`c64-loader`, ADR 0061), and a music player on CIA 1's timer (`c64-sound`, ADRs 0052, 0053). What joins them
into a demo, so that a part loads while the one before still shows, and the parts change on the beat?

## Decision

A module `c64::demo` in the `c64` crate (it needs the loader, the sound and the interrupts, which only `c64`
has together):

- **`trait Part`** with the steps of Spindle's lifecycle (lft's *Spindle Operator's Handbook*, part II):
  `prepare(loader)` while the part before still shows; `start` with interrupts blocked (Spindle's `setup`; the
  part's raster table there replaces Spindle's `interrupt`); `runs()`, `run` (Spindle's `main`); `fade`
  (`fadeout`, called until it returns true); `stop` (`cleanup`). All but `start` have defaults.
- **`enum Until`**: `Space`, `Frames(n)`, `Music(moment)`, `Done` (Spindle's script conditions `space`, `-`,
  `address = value`, `stay`, with `Music` instead of an address). `run` returning true ends any part.
- **`run(&mut [Step], Option<&mut Loader>)`**: the next part's `prepare` right after a part's `start`, or after
  its fade if it `runs()` (as Spindle: it loads during parts without `main`, and minimises loading during parts
  with one).
- **`irq::frames()`**: the raster entry code counts the rounds of the table, after the handler of its last entry
  (17 cycles after each ordinary handler, 8 more after the last; 9 after a direct one at the frame's end). Counted before the
  handler, the 9 cycles made every table's last entry late: `fx_sides` failed, five example pictures moved.
- **`sound::music_time()`**: the player counts the tune's play calls, 12 cycles a call, in sections of its own so
  that the player's code keeps its places; 0 at `play`.
- **Transitions**: `demo::darker` (Pepto's luminance table), `demo::Blank` (screen off, its own raster entry).

## Alternatives

- **Spindle's or Bitfire's framework itself.** Both link parts that are separate programs with their own code,
  loaded from disk with a script processed on the PC (Spindle's `pefchain`, Bitfire's `link_*` macros). A Rust
  program is one binary; its parts are values of types. Taken: the lifecycle and the conditions; not taken: loading
  code, memory declarations, the script tool.
- **Waiting for an address in the player** (Spindle's `address = value`). Its own manual calls it brittle: a
  slow load lets the player change the address a second time, and the demo hangs. A counter that only grows is
  passed safely: `Until::Music` waits for *at least* its moment.
- **Spindle's interlock** (the player pauses at a sync point until the demo is ready). Needs a cooperating
  player, and the music stops; we shorten the late part instead and keep the music going.
- **Frames counted by waiting for a raster line in the main program.** Misses frames while `prepare` loads or
  `run` draws. Measured: `irq::frames` counts 7 for 7 frames of a busy main program.
- **Blocking interrupts to read the two-byte counters.** The runner asks again and again; each `sei` would
  delay a raster entry. Read high, low, high again instead.
- **Music called from a raster line** (Bitfire: "once per frame", or an NMI at line $FF). The SDK's player runs
  on CIA 1's timer at the tune's speed, so a PAL tune keeps its speed on NTSC; changing that is outside this ADR.
- **Trait objects or a macro that writes the sequence out.** `&mut dyn Part` keeps `run` one function for all
  demos, at the price of calls through a table: a few cycles per step, nothing per frame.

## Consequences

- Measured on PAL, NTSC and old NTSC (`c64rs-loader_demo`, 7 tests): Spindle's order of steps; `Frames(10)` 10
  frames; 50 frames counted as 50; 100 moments of a PAL tune in 1,965,328 / 2,040,080 cycles (expected 1,965,600 /
  2,040,400); `Until::Music` late by 0; space held from before ignored until let go; a file loaded in `prepare`
  while the part before ran its interrupts; `Blank`; `darker` against Pepto's table.
- Example `little_demo`: bars, the sunset loaded meanwhile (two files: the dots straight to $E000), its fade, the
  end; looked at in five pictures from 9 to 38 million cycles. It taught the memory lesson in `docs/effects/demo.md`:
  43 KB of program leave no room for a 10 KB buffer and a tune at $A000.
- Every ordinary raster entry pays 17 cycles after its handler (corrected from "about 14": the instructions'
  own counts add up to 17, checked in the disassembly, 2026-12-19) for `irq::frames`, every `SidTune` 12 per
  play call.
- No memory declarations: two parts that need the same memory need a `Blank` between them, by the author's
  judgement.
