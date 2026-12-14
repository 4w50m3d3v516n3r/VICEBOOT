# ADR 0053: `SidTune`: music from music programs

Date: 2026-12-14 · Status: accepted · Step 2, SPEC §6 (`c64-sound`), step S6e

## Context

SPEC asks for "music-player integration (init/play of standard SID tunes at their load address; GoatTracker / SID-Wizard
exports), PSID header parsing". Such a tune is machine code with a player of its own, made for one address. It wants
to be called 50 times per second (or 60, or a multiple), writes to the SID as it likes, and knows nothing of the program.

## Decision

- **`static MUSIC: SidTune = SidTune::new(include_bytes!("music.sid")); MUSIC.play();`** is all. The compiler
  reads the header. What can't play beside a program doesn't compile, and the message says why: RSID, no play routine,
  Compute!'s Sidplayer, PlaySID, more than one SID. `from_prg` takes `.prg` exports (start = init, start + 3 = play).
- **It plays in the background, like our own tunes**, from CIA 1's timer A, with interrupts allowed. The timer runs at the tune's speed;
  a sum of its cycles gives the KERNAL (and our effects) their 60 per second.
- **We recommend `$A000`** for the tune: RAM in every program of ours. Most existing tunes are made for `$1000`, where
  our programs are; `play` then says what is in the way and where there is room.
- **Nothing is overwritten.** `c64-mem` knows where tunes lie (`keep`, hidden): `claim` stops before them, `paint_stack` spares them, pictures of
  `c64-gfx` refuse the place, and a tune refuses the place of a picture, also of one that is hidden at the moment.
- **`with_effects()`** lets our effects borrow a voice: the tune's `sta`, `stx` and `sty` to `$D400`-`$D418` are changed to write into a
  buffer, and the player copies it to the SID without the voices in use.

## Details

- The tune is copied to its address at every `play`: many tunes change themselves.
- The first call runs with interrupts blocked and the zero page saved (`$02`-`$8F`). If the tune has changed something there, the
  program stops with the address in the message, instead of crashing later. Only the first call is checked.
- A tune slower than 60 calls per second gets a timer twice as fast, and every second tick is for it.
- PAL tunes on NTSC machines (and the other way round) are called at their own speed. Their pitch is 4 % off; correcting it would mean
  to change their tables.

## Alternatives

- `MUSIC.tick()` in the main loop, or a raster interrupt: see ADR 0052.
- Moving a tune to another address ourselves: possible for most (`sidreloc` does it, 91 % of the collection by its own account), but it is a
  program of its own for the PC. Perhaps later in `cargo c64`.
- The effects of the trackers' players (start + 6, start + 12): different in each, and their data has to be made in the tracker.
- Catching the writes in the RAM under the chips: needs interrupts blocked for the whole call, and sprite shapes lie there.

## Limits

- **No file written by GoatTracker or SID-Wizard itself was tested.** We have their manuals, and tunes of our own in the same form. Their
  example songs aren't ours to copy.
- `with_effects` doesn't work for players that calculate the SID's address or need two writes to one register in one call.
  Data that looks like such an instruction would be changed, too.
- The address must be free: `$E000` only without the KERNAL, `$D000`-`$DFFF` never.
- Nobody has listened to it. Checked are the registers, pitches and times, on VICE.

## Tests

`machine_sidtune` (PAL, two NTSC): the speed in clock cycles, the KERNAL's beside it, songs, memory, stopping at any moment, the timer
afterwards. `machine_sidtune_effects`: all writes to the SID against VICE's record. `sound_background`: a raster handler
on the same line with and without a tune that takes 60 lines per call. `sound_sidtune_header`, `_memory`, `_ram` (at `$E000`), `_basic`, and three that must
fail; `gfx_keep`. Sixteen deliberate breakages: 11 were found at once, the other five after better tests.

The tests found a real error: a tune stopped within its first 50 ms went on sounding, see "Not 0 isn't busy" in `docs/c64-notes.md`.

The example's tune was recorded for 35 seconds and compared with its score: 60 of 60 notes have the right pitch and time.
