# ADR 0061: c64-loader: drive code on the DOS's job queue, one bit per CLK edge clocked by the C64

Status: accepted (2026-12-15); the speed estimate was wrong, see "Measured"

## The question

S8 needs a loader that loads files while raster interrupts run: music, effects, a picture being shown. The KERNAL
loads about 400 bytes per second, and its serial routines need answers in fixed times, so long interrupts can break
them. How does our loader work, in the drive and on the bus? (ADR 0060: our own, not Bitfire or Spindle.)

Facts it rests on, from `1541-rom-src/` (assembled with `ca65` for the addresses) and from VICE:
- The drive's interrupt runs the disk controller: `sysirq` (irq.s) calls `lcc` on every timer interrupt. Jobs in
  `jobs` (`$00`-`$05`), their track and sector in `hdrs` (`$06`-`$11`); job 0 works with buffer 0 at `$0300`. A job
  code below `$80` is the result: 1 is OK, 2 to 11 are the errors the DOS reports as 20 to 29 (`tstjob`).
- An ATN from the C64 only sets a flag in the interrupt (`atnirq`: `atnpnd`); the DOS answers it in its main loop,
  which doesn't run while our code runs. But the drive's hardware pulls DATA when ATN comes and ATNA (`$1800` bit 4)
  doesn't match it: every 1541 on the bus, our own and the others.
- The BAM floats between the buffers (`blindx`, "floating bams"): after our code has used buffers, the DOS's picture of
  its memory is wrong.
- CIA 2 port A: a pin whose direction bit (`$DD02`) is "input" reads as 1, and a 1 pulls the bus line (the 7406
  inverts): VICE `ciacore.c`, `CIA_DDRA`: `PRA | ~DDRA`.

## Decision

**In the drive**: 549 bytes of our code, written with `M-W` into `$0500` on, started with `M-E`. It reads
blocks through the job queue (job 0, buffer 0), so the DOS's own GCR decoding and error handling do the reading; it
finds files in the directory itself (exact names, `*` at the end, PRG only, as `file::load`). It never returns to the
DOS: to give the drive back, it jumps through `$FFFC` (a reset, so that the DOS forgets its buffers).

**On the bus: one bit per CLK edge, the C64 makes the edges.** The C64 pulls or releases CLK; the drive answers each
edge with the next bit on DATA within 13 µs (its loop: `bit $1800` / `beq`, 7 cycles; then `stx $1800`); the C64
reads DATA 20 cycles after its edge. Every wait on the C64 is a minimum: an interrupt, a bad line or
sprites only make it later, never too early, so the loader is safe with any interrupt. The drive turns its
interrupts off only while it sends. Between blocks, and for commands, both sides wait for each other's lines (full
handshakes).

The C64 changes CLK and DATA through the direction register `$DD02`, not `$DD00`: then an interrupt may switch the VIC
bank while the loader works. For that, `vic::set_bank` keeps the latch bits of the serial lines only where they are
outputs (`$DD00 & $DD02`), which changes nothing for the KERNAL.

**ATN is not used**, so other drives on the bus stay quiet and keep working once the loader is gone. Two bits per
edge would need ATN as the clock (CLK and DATA both carry data), and every other drive on the bus would pull DATA at
each ATN edge: such loaders need the drive alone on the bus.

### Measured

**The estimate was wrong** (it said: one bit is enough, two blocks per turn, about 2.5 KB per second, six times the
KERNAL). Measured in VICE with true 1541s, `loader_load` test `speed`, a file of 10,003 bytes (40 blocks):

| | PAL | NTSC | old NTSC |
|---|---|---|---|
| `c64::loader` | 791 B/s | 758 B/s | 758 B/s |
| `file::load` (KERNAL) | 365 B/s | 351 B/s | 350 B/s |
| install (M-W of 549 bytes, M-E, handshake) | 3.5 M cycles (3.6 s) | 3.6 M cycles | 3.6 M cycles |
| back to the DOS after `drop` | 1.0 M cycles | 1.0 M cycles | 1.0 M cycles |

Why, measured with a program that counted the C64's cycles per block (waiting for the drive, and the transfer):
- The transfer of 254 bytes takes 60,300 cycles (61 ms); the estimate of 50 ms left out the per-byte loop.
- The DOS needs 50 to 60 ms from the job to a decoded block: the controller looks at the job queue only every 15 ms
  in its timer interrupt, waits for the block's header and the block (25 ms of disk at 300 turns per minute for one
  sector in zone 1), then decodes 325 GCR bytes (`gcrbin`) and checks the sum (`chkblk`).
- A file's next block is 10 sectors on: 95 ms in zone 1 (21 sectors per track), 105 ms in zone 2 (19). Reading plus
  transfer is 110 to 120 ms, so the block has just passed: the drive waits most of a turn for it.

The limit found by shortening the transfer on purpose (the drive sent only part of each block):

| bytes sent per block | transfer | zone 2 (track 19) | zone 1 (track 16) |
|---|---|---|---|
| 1 | - | caught: 103-106 ms per block | caught: 93 ms |
| 128 | 31 ms | caught | caught |
| 190 | 45 ms | caught | missed |
| 254 | 61 ms | missed | missed |

So with interleave 10 a whole block must cross the cable in about 35 ms (zone 1) to load two blocks per turn: about
2 bits per 9 µs, which one bit per edge, at 20 C64 cycles per half step, can't do. Starting the controller earlier
(VIA 2 timer 1 set to run out at once after the job) changed nothing measurable, and was taken out again.

We keep one bit per edge for now: 2.2 times the KERNAL, safe with other drives on the bus, and interrupts of any
length. It is enough for the S8 demo (one picture of 40 blocks in about 13 seconds while the music plays).

**Drives**: 1541, 1541-II, 1570 and 1571 (they work as a 1541 on a C64). `install` refuses others (1581, SD2IEC, ...)
with an error; the program then loads with `file::load`.

**While the loader is installed**, nothing else may use the bus: the KERNAL's ATN would make the drive pull DATA. The
drive code resets itself when it sees ATN, so that the bus works again afterwards, but that call fails.

## Not chosen

- **Reading GCR ourselves** (Krill, Bitfire, Spindle): whole tracks in one turn, much faster, but several times the code
  and our own error handling on real disks. A later step, if the measured speed is too low.
- **Two bits per ATN edge** (Spindle 3.1, MIT): the measurements above say it would load two blocks per turn, about
  2.5 times our speed. But every other 1541 on the bus pulls DATA at each ATN edge, unless it gets a program of its
  own that follows ATN with ATNA (Spindle's `silence.s` does that for 1541/1570/1571; other kinds of drive must be
  switched off). The next step when more speed is needed, with the silencing of other drives.
- **A drive-clocked transfer** (the drive sends in fixed time, the C64 counts cycles): the C64 must not be interrupted
  during a byte, so no interrupts with jitter, no bad lines. That is not an IRQ loader.

## Consequences

- `c64-loader` (`c64::loader`): `Loader::install()`, `load(name, buffer)` (as `file::load`: the same errors, the
  address bytes left out); dropping the `Loader` gives the drive back to the DOS.
- `vic::set_bank` changes as above (a few bytes, test `machine_*` keeps checking it).
- Tests `loader_*` (xtask: drives 8 to 10 with disks; PAL and the two NTSC machines): files of many sizes compared with
  the KERNAL's, while interrupts of changing length run and switch the VIC bank; speed measured; errors; another
  kind of drive.
- Later, measured first: two bits per ATN edge with silenced other drives (above); a different interleave for
  `cargo c64` disks (it helps only programs on disks made by us); a faster install (a small receiver first: the
  3.6 s are mostly the KERNAL's `M-W` of 549 bytes).
