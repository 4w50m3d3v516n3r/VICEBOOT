# Design: an "advanced IEC bridge" for fast loaders (proposal, nothing built)

SPEC §11.1 asks for this as a design only: a bridge "where the MCU executes known fastloader protocols
locally", and an honest estimate of whether it is worth building. This document gives the design,
an alternative that reaches more programs for less work, and a recommendation. The owner decides
(QUESTIONS.md Q10).

> **The owner's decision (2026-12-28):** neither as written, but a middle layer: VICE's emulated
> drive runs everything, and only its disk comes from the real floppy, block by block with the
> drive's ordinary commands, only as far as the emulated head needs it. That is design A without
> the copy in advance and without new transfer protocols. It is built: ADR 0084, and
> [iec-bridge.md, "The real floppy in VICE's own drive"](iec-bridge.md#the-real-floppy-in-vices-own-drive).
> Design A's fast transfers can still come later, to read the blocks faster. The rest of this
> document is the proposal as it was.

Read [iec-bridge.md](iec-bridge.md) first: it explains the words (IEC bus, KERNAL, LISTEN/TALK, ATN,
EOI) and the bridge as it is built today.

## Why today's bridge can't run a fast loader

Most games and demos don't load through the KERNAL. They bring their own **fast loader**, in two
halves:

1. **Drive code**: a few hundred bytes of 6502 code the C64 writes into the drive's memory with `M-W`
   and starts with `M-E`. It reads the disk itself.
2. **A wire protocol**: C64 code and drive code wiggle the CLK and DATA lines of the cable in their
   own pattern, with tight timing, to move the bytes faster than the KERNAL can.

Half 1 is ordinary command-channel traffic, so it passes today's bridge like any command. Half 2 is
the problem. How tight it is, measured on our own loader (`c64-loader`, ADR 0061): the C64 makes one
clock edge per bit, the drive answers each edge **within 13 µs**, and the C64 reads DATA 20 cycles
(20 µs) after its edge. A USB transfer is scheduled in frames of 1 ms (full speed) or 125 µs
microframes (high speed), and an answer needs a round trip: at best ten times too slow **per bit**,
for 8 × 254 bits per block. Each bit's edge comes from the emulated C64 in VICE, and the answer
must be there before its next instruction looks. VICE could stop the emulated C64 for every bit until
the answer arrives (it does that per byte for the KERNAL today), but then the C64 would run at a
hundredth of its speed, with the picture and the music stuttering, and loaders that count cycles would
still see the wrong times.

What helps: **between blocks, loaders wait.** The drive needs 50 to 60 ms to read a block
through its DOS (*measured*, c64-notes "Serial bus and 1541"), and loaders with their own GCR
decoding still wait for the disk to turn. Both sides hold a handshake line meanwhile. Latency is
fatal per bit, and free per block.

## Design B: the adapter speaks the loader's wire protocol (the SPEC's idea)

Split the wire protocol in the middle and put a buffer there:

```
 emulated C64 (VICE)          VICEBOOT                adapter MCU                 real 1541
 loader's C64 half  ◄─────►  VICE model of the    ◄──USB──►  engine for the   ◄─cable─►  loader's drive
 (unchanged)        cycles   loader's DRIVE half    blocks     loader's C64 half  µs      code (unchanged)
                             answers from a buffer             makes the edges itself
```

- **The real drive runs the loader's own drive code**, uploaded by the C64 program through the normal
  bridge. It reads the real disk, so even disk checks of copy protections run where they belong.
- **The adapter's microcontroller plays the C64's half** of that loader's wire protocol on the cable,
  with real timing: it makes the clock edges itself, collects a whole block, and sends it over USB.
- **VICE plays the drive's half** to the emulated C64, cycle-exactly in emulated time, from the
  blocks that arrive. While its buffer is empty it holds the line that means "not ready yet", as the
  real drive would while the disk turns. The emulated C64 waits as it always waits; nothing stalls
  VICE, and the USB time hides in the drive's own time.
- **Requests flow the other way:** the C64 half sends a file name or a track and sector to the drive
  over the same wire protocol. VICE's model receives those bytes from the emulated C64 and forwards
  them to the adapter, which sends them on in the loader's pattern.
- **Recognising a loader:** VICEBOOT sees every `M-W` going to the drive, since it carries them. A
  checksum of the uploaded drive code names the loader (or not: then nothing changes, and the
  loader hangs as it does today).
- **Where it plugs into VICE:** VICE already has a device that answers the emulated C64's bus lines
  cycle by cycle (`src/serial/serial-iec-device.c`, used for `BusDevice8`; today it understands only
  the KERNAL's protocol). The models would sit next to it.

### Each loader needs four pieces

| Piece | Where | Written in |
|---|---|---|
| Signature of its drive code | VICEBOOT | data |
| Engine for its C64 half, with the cable timing | adapter firmware | C, timing-critical |
| Model of its drive half, cycle-exact | VICE (our patch) | C |
| Test: the loader in VICE against a simulated drive, and once on hardware | pipeline + owner | |

### Worked example: our own loader

`c64-loader` (ADR 0061) is the easiest case there is. The C64 makes every edge (the engine can
clock as fast as the drive answers, 13 µs per bit), it never uses ATN, and both sides handshake
between blocks. The engine collects a block in about 2,032 edges × ~20 µs ≈ 41 ms. VICE's model then
answers the emulated loader's edges from the buffer. While the emulated C64 takes in block *n*, the
adapter already fetches block *n+1*, so the speed should come close to the 791 B/s the loader reaches
against VICE's emulated drive. That's an estimate; it would need measuring.

### What it takes besides the loaders

- **Own firmware on the adapter.** The ZoomFloppy's firmware (xum1541, GPL-2.0-or-later) has no room
  for this; it would be a fork, flashed by the user. OpenCBM on a PC accepts only firmware version 7
  (ADR 0031 addendum 1), so the fork would have to say 7 and keep every OpenCBM command working, or
  the user loses OpenCBM. Or this waits for our own adapter (Phase 11.0, where SPEC suggests an
  RP2040 with its PIO state machines).
- **A path for the emulated C64's own bus lines.** Today VICE hands the real drive only KERNAL-level
  calls. B needs VICE to watch the CIA 2 port (`$DD00`/`$DD02`) of the emulated C64 when the unit is
  real, recognise the start of a known loader, and switch to its model; and to switch back when the
  loader gives the drive back to the DOS (usually a reset of the drive).
- **Several drives on the bus:** loaders that clock with ATN need the drive alone on the bus (ADR
  0061). Then B needs it too.

### How much it would cover

There isn't "the" fast loader. Demos of today mostly use a handful of loaders (Krill's, Bitfire,
Spindle, Sparkle and others), each with versions; games of the 1980s brought hundreds of their own,
many changed per title, often mixed with protection checks that talk over the wire as well. Each one
needs the four pieces above, timing work on the adapter, and a test on real hardware. Even with ten
loaders done well, most old games still would not load.

**Estimate:** the common parts (VICE's port watching, the recogniser, the firmware fork and the
USB protocol for blocks) are a phase of their own, several weeks. After that each loader takes days
to a week, longer for one whose protocol must first be read from disassembly. Covered after that
work: the programs using those loaders. **Not worth building now.**

## Alternative A: read the disk, then emulate it (recommended)

The SPEC's answer for cartridges is "dump & emulate" by default. The same works for disks, and
covers far more:

1. The adapter reads the whole real disk into an image in VICEBOOT's memory: a **D64** (the 683
   blocks of the files) or, for protected disks, a **G64** (the raw GCR tracks).
2. VICE's own **true drive emulation** runs the program from that image. Every fast loader works,
   because the emulated 1541 runs the loader's drive code cycle by cycle against the emulated C64,
   exactly as it does with any disk image today.

What already exists for this, **in the stock ZoomFloppy firmware** (`xum1541/xum1541_types.h` and
`s1.c`, `s2.c`, `pp.c`, `p2.c`, `nib.c` in OpenCBM's firmware folder, read 2026-12-28): next to the
KERNAL protocol (`XUM1541_CBM`, $10) the firmware has OpenCBM's fast transfers: serial1 ($20),
serial2 ($30), parallel ($40), two-byte parallel ($50) and the parallel nibbler ($60, $70). A 1571
serial nibbler ($80, $90) is defined too, but its capability bit is not among those the firmware
reports (`XUM1541_CAPABILITIES`), so it is probably not there. **The adapter's processor already does
the timing-critical half for these protocols** (so the file names and the constants say; the code of
`s1.c` and the others is not read yet). That is design B, done once for the protocols of a disk copier, instead of for every
game loader. The drive's half is OpenCBM's drive code for those transfers (as `d64copy` and
`nibtools` use it; GPL-2.0-or-later like our kernel; which files exactly, and their licences, is
still to be checked before any use, rule 5).

| | D64 through serial1/serial2 | G64 through the nibbler |
|---|---|---|
| Cable | the normal serial cable | a parallel cable in the drive (XP1541/XP1571) |
| What it copies | the files (blocks) | the raw tracks: most copy protections too |
| Fast loaders afterwards | all, in VICE's emulated drive | all |
| Time to read | to be measured (the KERNAL way would take about 7 minutes at 410 B/s; the fast transfers are much faster) | to be measured |

Limits, said plainly:

- **Reading first.** The user waits once per disk before the program starts.
- **Writing back.** Saved games and high scores land in the image. Writing changed blocks of a D64
  back to the real disk is possible with the same transfers, but must be the user's explicit choice
  (a menu item), never automatic. G64 write-back (raw tracks) is not planned.
- **serial2 and the nibbler toggle ATN**: they need the drive alone on the bus (OpenCBM's xum1541
  README).
- **Protections that a nibbler can't copy into a G64** still fail, as they fail with every copy of
  that disk made on a PC.

Effort: VICEBOOT's side only (the firmware is the stock one): the kernel driver learns the fast READ
protocols (`XUM1541_S1`/`S2`, later `NIB`), a menu item "Read the real disk into drive 8", the image
in memory (or on the stick, if the user wants a copy), and tests against a simulated adapter that
speaks these protocols. About as much as Phase 11.1 was.

## Recommendation

1. **Build A next**, if the owner wants fast loaders from real disks: D64 through serial1 first
   (normal cable), then serial2, then G64 for those with a parallel cable.
2. **Don't build B for game loaders.** It covers few programs for a lot of work spread over three
   code bases, needs custom firmware on the user's adapter, and A already covers those programs.
3. **B for one protocol only, later**, if we build our own adapter (Phase 11.0): our own
   `c64-loader` at both ends, as a proof that the split works and to measure it. Programs made with
   our SDK could then load from a real drive at full speed.

## Facts this rests on

| Fact | Source |
|---|---|
| Drive answers within 13 µs per bit, C64 reads 20 cycles after its edge, handshakes between blocks, no ATN | ADR 0061 (our loader), *tested* |
| 50–60 ms per block through the DOS; 410 B/s through the KERNAL; 791 B/s with `c64-loader` | docs/c64-notes.md, ADR 0061, *measured* |
| USB: 1 ms frames at full speed, 125 µs microframes at high speed | SPEC, note 7 |
| xum1541 protocols $10–$B0, capability bits `CAP_NIB` $02, `CAP_NIB_SRQ` $04 (not in `XUM1541_CAPABILITIES`); files `s1.c` … `nib.c` | OpenCBM `xum1541/xum1541_types.h` and the firmware folder, https://github.com/zeldin/OpenCBM, read 2026-12-28 |
| serial2 and nib need the drive alone on the bus | OpenCBM `xum1541/README.txt` (read as a summary, 2026-12-28) |
| OpenCBM accepts only firmware version 7 | ADR 0031 addendum 1 |
| VICE answers the emulated bus cycle by cycle in `serial-iec-device.c` | read in `vice/src/serial/` |
