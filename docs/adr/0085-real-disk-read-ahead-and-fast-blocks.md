> **Changed by ADR 0086 (2026-12-29):** the whole floppy is no longer read ahead by itself (owner's rule). Blocks
> come track by track as VICE asks for them; `real.ahead` on the kernel's command line brings this ADR's reading
> ahead back. The fast way, the worker on another CPU and the writing behind stand as described.

# ADR 0085: the real disk is read ahead in the background, the fast way where that is possible

Status: accepted, 2026-12-29 (Phase 11.1f, after the owner's fifth try on real hardware). Two new rules of the
owner's, the same day: "We need to make access to the drive work as it would work connected to the C64 directly"
and "Seamless loading, saving, fast loads need to be possible. If for this the VICE code needs to be changed, so be
it."

## The question

ADR 0084 works on the owner's hardware (an XU1541 with one 1541): a game loaded from the real floppy. But it
"takes forever" and "loaded in chunks". The log says why:

- A block took **1045 ms** (143 blocks in 149 s). VICE takes whole tracks, so the C64 stood still for 20 to 22 s
  each time its drive's head came to a new track.
- One block, taken apart: 51 ms for the `U1` command, 291 to 301 ms until the drive had read the block, 53 ms for
  its message, and **788 ms for the 256 bytes**. The bytes are slow because the XU1541 times every bit in software
  and must not be asked anything over USB meanwhile (ADR 0084, addendum 1); we give each byte 3 ms of silence.
- And in the second session **the adapter hung for good** (`talk 8/15 Timeout! 25516ms`, then every request failed
  at once). Its firmware waits without a time limit when a TALK goes wrong (docs/c64-notes.md, "Fifth try").

How does the real drive become as good as one on the C64's own port: no waiting, no hang, saving that just works?

## Decision

Four things, in this order of importance.

### 1. A TALK never waits for the drive

The hang comes from a TALK that reaches the drive while it is still at a job: the adapter waits for the drive, we
ask for the result every 25 ms, and a question that falls on the moment the drive becomes ready makes the byte under
ATN fail. A LISTEN that fails so is reported; a TALK goes on into its turnaround and waits there for ever
(`cbm_raw_write` in `xu1541/firmware/xu1541.c`).

So after a block command the drive is waited for with an **empty LISTEN** (`blocks::wait_ready`: LISTEN 8/15,
UNLISTEN, which the drive's DOS ignores: `cmdwat` is only set by a byte with EOI, `1541-rom-src/tst2.s`). A LISTEN
that fails after such a wait is sent again (up to three times). Only then comes the TALK for the drive's message,
and it gets 12 ms of silence instead of 5.

### 2. Blocks the fast way

The XU1541's firmware has a transfer that needs no timing at all: `s2`. A byte moves in four steps of two bits; the
bit is on DATA, the PC says "taken, next" by changing ATN, the drive answers by changing CLK. Either side may be as
slow as it likes. USB interrupts cannot spoil it, and no question has to be held back.

It needs a program in the drive that speaks it. We use the two that OpenCBM's d64copy has used for twenty years,
**unchanged**: `s2.a65` (the transfer, at `$0700`) and `turboread1541.a65` (a loop at `$0500`: take a track and a
sector, read the block with the ROM's own routine, send a status byte and 256 bytes; track 0 ends it). They are
3-clause BSD, which fits our GPL-2.0-or-later; sources in `shared/iecbridge/drivecode/`, bytes in
`shared/iecbridge/src/drivecode.rs` (made by `tools/make_drivecode.py` with `xa`), notice in
`THIRD-PARTY-NOTICES.txt`. Writing our own would have meant testing drive code on a drive we do not have.

`iecbridge::turbo` is the PC's side:

- **Start:** the programs are sent with `M-W` and **read back with `M-R` before they are started**: a wrong byte in
  the drive's memory would run. Then `U4:`, and the hand-over on the lines.
- **Read:** track and sector go with `s2`; the drive holds CLK low while it looks for the block and lets go of it
  when the status byte's first bit is on DATA. **That is waited for over single lines, with a time limit of our own
  (15 s)**, and only then is the firmware's `s2` read called: the firmware's own wait has no limit, and a drive
  switched off in the middle would hang the adapter again. For the same reason CLK is looked at before every block
  and before the loop is ended (a drive that is no longer in the loop does not hold it), and after any failure
  the bus is reset instead of ending the loop politely.
- **Which block next:** in the time a block takes to cross USB a dozen others pass the head. Asked for as 0, 1,
  2 ..., each block would have just passed. `turbo::next_sector` asks for the first wanted block that has not
  reached the head yet, reckoned from when the last status byte came. How far ahead to aim depends on the drive
  and on USB; a block that took most of a turn was missed, and the aim moves one block further (`Turbo::lead`).
  That is measured, not assumed.
- **Stop:** track 0, with the last byte sent over single lines (the firmware's routine would wait for a CLK it may
  have missed: d64copy does the same).

The fast way is refused, before anything is changed, unless the adapter says it can (`INFO`'s capability bits), the
drive is a 1540, 1541 or 1541-II (`$FF40` reads `AA AA`: the programs call its ROM by address), and **no second
drive is on the cable** (ATN is the clock here, and every drive answers ATN). If it fails on the way, the bus is
reset and it is tried once more; after the second failure the disk comes with `U1`, as before.

### 3. The whole disk comes into memory in the background

`/real` (`kernel/src/fs/realfs.rs`) no longer reads a block when VICE asks and makes VICE wait. A worker on
**another CPU** reads the disk into memory while the C64 runs:

- a block VICE waits for comes first, and with it the rest of its track (VICE takes whole tracks);
- then the tracks around the one VICE asked for last, nearest first (a file's blocks lie on neighbouring tracks);
- when everything is in memory, the fast way is stopped and the drive left as it was found: no program of ours,
  no channel open, its light off, its motor stopping.

The worker is a chain of short jobs (one block each, `smp::requeue`), so other work for that CPU gets its turn. One
lock stands for the serial bus; VICE's CPU only names the block it waits for and looks into the memory. With one
CPU there is no worker: VICE's CPU reads what it needs, the fast way too.

A disk that is opened again keeps what was read **if its BAM (block 18/0: name, ID, which blocks are used) is still
the same**: VICE opens a disk four times when it starts a program from it (seen in the first test run: the fast
way was started four times), and a user takes the same disk again. That costs one block instead of 683.

And **the drive is kept for 5 s after a close** (`LINGER_NS`): the worker reads on, the drive's program keeps
running, and an open within that time fetches the BAM through the loop that is already there and goes on. Only
then is the drive left as it was found. A disk that changed in those seconds has another BAM and starts afresh.

**What the user sees.** `/real/status.txt` says in a sentence or two how far each disk is ("Drive 8: 412 of 683
blocks are in memory, the drive is reading. All the C64 wrote is on the floppy."), and the menu shows it (*How far
is it?*). *Let go of it* reads it once more and says so in capitals if a changed block did not reach the floppy.

### 4. Writes go to memory, and to the disk right behind

A write changes the block in memory and returns. The worker writes it (`B-P` + `U2`, which means leaving the fast
way first) before it reads anything ahead, so the real disk is seconds behind the C64, not minutes. After a write
the drive stays at its standard commands for 3 s: VICE writes a track back when its drive's head leaves it, a file
is several tracks, and each change of ways costs seconds. Closing the file (*Let go of it*, or attaching something
else) waits until every block is on the disk. Blocks that could not be written are counted and named in the log in
capitals; VICE gets the error at its next write.

### Another floppy is never written to

When all of a disk is in memory the drive stands still and its light is off. That is when one changes the floppy at
a C64, and the kernel does not see it (below, Limits). The emulated drive would go on with the old floppy's blocks,
and the next SAVE would write the old directory and BAM onto the new floppy.

So before a block is written after 2 s without a block from or to the disk (`SAME_DISK_NS`; nobody changes a
floppy in less), the kernel reads block 18/0 with `U1` and compares it with what this floppy has there: what was
read when it was opened, or what was written there last. If it is the same, the block is written (one block's time
more for each SAVE). If not, or if the drive has no disk, **nothing is written**: the changed blocks are counted as
lost, VICE gets a write error, the log says it in capitals, and `status.txt` reads "the floppy in the drive is not
the one that was read. Let go of it and use it anew." What is in memory is still served; nothing more is read.

**The C64 does not hear of it.** VICE's drive has taken the blocks long before they go to the floppy, and VICE
only logs a failed write to its disk file (`fsimage-dxx.c`). The user learns it from *How far is it?* and from
*Let go of it*. Next step: VICE's UI asks for the status now and then and shows a message by itself (with the
change of floppy noticed by itself, Limits).

A copy with the same block 18/0 passes for the same floppy. Reading is not checked this way: a floppy changed
while its disk is still being read mixes blocks of both in memory, which is wrong data for the C64 but no harm to a
floppy, since the look comes before any write.

### What VICE had to change

Nothing more. VICE still sees a D64 file (ADR 0084, patch `0009` for lazy tracks); all of this is below it. The
owner's permission to change VICE is noted for the day it is needed (a disk changed in the real drive, below).

## What it costs

- While a disk is read the fast way, **nothing else may be said on the bus**: `/dev/iec0` refuses everything
  (`usb::iec::bus_taken`) on an adapter that can do it, and `/real` does not ask whether other drives are there
  (it shows those it saw before).
- The drive's motor runs until the disk is in memory: some two minutes for a whole disk, if the estimate below
  holds.
- A disk taken out and another put in **while its file is open** is not noticed (as before). The user lets go of
  the disk and takes it again; the BAM then tells the two apart.
- A block written by the C64 is on the real disk a moment later, not at once. A drive switched off in that moment
  loses it, and the log says so.

## Numbers

Measured on the owner's hardware (try 5, before this ADR): 1045 ms a block; a track 20 to 22 s.

**Not measured on hardware yet:** the fast way. The simulated adapter (`iecbridge::sim::XuDevice`) assumes 450 µs
for a byte of `s2` with its share of USB, and a drive that needs 15 ms from a block's end to its status byte. With
those, `cargo test -p iecbridge` prints: programs sent and checked in 2.6 s, then 166 ms a block, a whole disk in
114 s; asked for in their order the blocks would take 209 ms each. OpenCBM's own figure for `s2` on a parallel-port
cable is 95 s a disk. The kernel logs the real figures (`real: drive 8: the whole disk is in memory ...`, and the
lines at the close); they go into docs/c64-notes.md after the owner's next try.

## Alternatives

- **A fast loader of our own in the drive.** Everything above could be faster with code written for it (GCR sent
  raw and decoded on the PC, as nibtools do). It would be untested drive code on hardware we do not have, and
  nibtools need the parallel cable an XU1541 lacks. OpenCBM's programs are known to work on exactly this adapter.
- **`s1` (one bit a step) or the parallel protocols.** `s2` is the fastest that needs no extra cable.
- **Only the blocks in use (by the BAM).** VICE takes whole tracks, so a track with one used block would still
  stop the C64 for its free ones. The BAM could only change the order, and the order already follows what VICE
  asks for.
- **Reading ahead on VICE's own CPU, a little in every frame.** A block is 0.2 to 1 s of busy waiting; the C64
  would stutter. Another CPU costs VICE nothing.
- **Leaving the bus to `/dev/iec0` for other drives while a disk is read.** Not with ATN as the clock.
- **Writing the fast way too** (`turbowrite1541.a65`). Later: reading is what the user waits for, and a second
  drive program doubles what can go wrong with somebody's disk.

## Limits

- The fast way is for the XU1541 with a 1541 (1540, 1541-II). The ZoomFloppy (xum1541) has faster protocols of
  its own that `iecbridge::xum1541` does not use yet; it reads ahead with `U1`, in the background all the same.
- One CPU: no background (see above).
- **A changed floppy is not noticed by itself.** The user chooses *Let go of it* and *Use the floppy in real
  drive 8*. Forgetting it costs no data on a floppy (above), but the C64 sees the old one until then. Next step:
  ask the resting drive now and then whether its disk was changed (the DOS keeps a flag at `$1C`), and have VICE
  take the disk out and in by itself; the owner allowed changes to VICE for such things.
- What the simulation cannot show: whether the firmware's `s2` really survives our polling of the lines, how long
  the programs' start takes on a real drive, and the real time of a block. The log of the next try will.

## Tests

- `cargo test -p iecbridge`: a whole disk the fast way against the simulated drive and adapter, the order of the
  blocks, errors, a wrong byte in the drive's memory, a drive switched off, a drive program that dies, what is
  refused, and the TALK hang of try 5 (which the simulated adapter now has: 9 of 101 job lengths hang the old way,
  none the new).
- `ktest-vicereal`: VICE on the real disk with the worker on another CPU (reads the fast way, writes behind), the
  whole disk into memory by itself (and what `/real/status.txt` says meanwhile), a disk opened again, the fast way
  failing in the middle, a drive switched off (with the drive's own commands, and in the fast way's loop, where
  nothing may be sent to it any more), a floppy changed while the drive rests, the menu's three entries (pressed
  by a key script, their messages read from the screen), and the tests of ADR 0084 for the standard way.
- `ktest-usb`: control transfers from two CPUs at once (the worker's CPU and VICE's).
