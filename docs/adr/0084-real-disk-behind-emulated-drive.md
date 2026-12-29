> **Since ADR 0086 (2026-12-29)** this is the second way to use a real drive, for programs with their own fast
> loader. The usual way is the real drive as the C64's drive 8.

# ADR 0084: the real disk behind VICE's emulated drive

Status: accepted, 2026-12-28 (Phase 11.1f). Owner, after reading the design document for an "advanced IEC
bridge": "We should think about a middle layer, just like drives included within VICE. A middle layer that just
reads the raw data from the connected USB floppy, and sends the right serial commands to the drive, like read,
write, rename. And all of the other stuff, like fast-loaders, is handled by VICE anyway. Let's make it real."

## The question

The KERNAL-level bridge (ADR 0031) puts the real drive on VICE's bus: its DOS answers, and no fast loader can work,
because their wire protocols need answers within microseconds (docs/protocols/iec-bridge-advanced.md). How can
programs with fast loaders run from a real floppy?

## Decision

**VICE's own emulated 1541 does everything; only its disk is real.** The emulated drive (true drive emulation, as by
default) runs the DOS, every fast loader and every piece of drive code, cycle-exactly against the emulated C64. The
disk under its head is built from the blocks of the real floppy, and the blocks it changes go back to it.

### The layers

1. **`iecbridge::blocks`** (shared, no_std, tested on the host): single blocks with the drive's own commands, on a
   direct-access channel (`OPEN 2,8,2,"#"`): `U1:2,0,t,s` reads a block, `B-P:2,0` + 256 bytes + `U2:2,0,t,s`
   writes one, the drive's message after each. `U1`, not `B-R`: it reads all 256 bytes (`ublkrd` in
   `1541-rom-src/block.s`). After a read error the drive leaves `U1` before it sets its buffer pointer, so the data
   is not read then.
2. **`/real/drive<n>.d64` in the kernel** (`kernel/src/fs/realfs.rs`): a file system mounted while an adapter is
   there, with one D64 file of 174,848 bytes per drive that answers. Reading fetches blocks (kept while the file is
   open); writing sends only the blocks that differ from what was read.
3. **VICE attaches the file like any D64.** It reads and writes D64 images through ordinary file calls
   (`util_fpread`/`util_fpwrite` on `fsimage->fd`), so its core needs no change for this.

**Rename, scratch and SAVE need no command of their own.** The emulated DOS carries them out as block writes to the
directory and the BAM, and those reach the real disk. A layer that passed `R:` or `S:` to the real drive instead would
work only for programs that use the KERNAL, not for drive code.

### Safety of the real disk

- A block the drive could not read reads as zeros and is **never written back**: VICE only has zeros for it, and
  writing them would destroy what is on the disk (for instance a copy protection's deliberately bad block).
- A **write-protected** disk (its notch covered, `$1C00` bit 4 read with `M-R`, as the drive's own `lcc.wrt.s`
  tests it) can't be opened for writing. VICE then opens it read-only, and its emulated drive answers
  `26,WRITE PROTECT ON` to the program, as the real one would. Without this, a program would think it saved, and
  the error would come only when VICE writes the track back.
- While `/real` has a drive's disk open, `/dev/iec0` refuses that drive and any bus reset (EBUSY): the KERNAL-level
  bridge and this layer would mix their channels.

## Alternatives

- **The adapter runs known fast-loader protocols** (SPEC §11.1's "advanced IEC bridge", design B in the design
  document): our own firmware, four pieces per loader, only the loaders done. Not built.
- **Read the whole disk first with the firmware's fast transfers, then emulate** (design A): the same idea as this
  one, all at once. This layer reads with standard commands and only what is needed; the fast transfers can come
  later to make it faster.
- **A file-level layer** (LOAD and OPEN of the emulated C64 passed on by name): no drive code, so no fast loaders.

## Limits

- **Speed is not measured on hardware.** Each block costs a `U1`, the drive's message and 256 bytes through the
  standard protocol; the KERNAL's 410 bytes per second (docs/c64-notes.md) suggest about half a second per block,
  but that is an estimate.
- VICE converts a whole disk into its track format when it attaches one, and its D64 probe first reads every
  byte. Patch 0009 (step c) makes both lazy for slow files: a track is converted when the emulated head first comes
  to it. Measured in `ktest-vicereal`: 60 blocks for the test program instead of 688. The head visits track 19 at
  power-on (VICE: a step to 18.5, also seen on real 1541-II drives), which costs one track more.
- VICE's autostart attaches a disk twice; each open starts with an empty cache, so the blocks are read again
  (80 blocks to autostart the test disk). A cache kept across opens would need a safe sign that the floppy is
  still the same one.
- D64 only: 35 tracks of a 1541 (no 40-track disks, no 1571 or 1581 yet), no error bytes: a block the drive can't
  read is a good block of zeros for the emulated drive. Copy protections that test for read errors or count on
  details of the real tracks fail. (A G64 made from raw tracks would need the nibbler transfers.)
- With several drives on the bus, every drive acknowledges an address, so `/real` may list a drive that isn't there.
  Opening its file then fails.
- A floppy changed while its file is open is not noticed: VICE keeps what it read. Attach the file again after
  changing the disk.

## Addendum 1 (2026-12-29): the XU1541 is left alone while it works, and a failing disk is given up

**What happened.** Four tries on the owner's XU1541 (firmware 1.18) with a 1541 failed (PROGRESS.md, 11.1f). The
fourth read no block at all. Reading the adapter's boot loader, where its main loop and its USB code live, showed
why (docs/c64-notes.md, "Fourth try"): a question that reaches the adapter while bytes move on the serial bus costs
it time it doesn't have, and a question it took and the host gave up on blocks every later request until the bus
work is over.

**Decision.**

- `iecbridge::xu1541`: after a request the driver is silent for the time the bytes need, then asks once (6 ms); after
  "not yet", a timeout or a transaction error it pauses 25 ms. No request during the bytes, ever, if the drive keeps
  the assumed pace (2 ms a byte sent, 3 ms received); a read cut short gives the next ones more time (up to 6 ms a
  byte).
- `/real`: a block that fails on the way is tried three times, with the channel opened anew before each new try
  (`Blocks::recover`). Two blocks in a row that fail every try, or a time limit that runs out while the channel is
  opened anew: the disk is given up and its blocks fail at once.
  Without that, a disk that can't be read stops the C64 for 25 s × 3 tries for each of a track's 21 blocks.
- The kernel keeps the last 48 calls to the adapter and logs them at the first failure (`iec.trace:`), with the
  driver's counts (`iec.stats:`): the next log of a real adapter then shows the timing instead of leaving it to
  reading the firmware.
- **Since ADR 0085** the floppy is read ahead on another CPU and written behind, on an XU1541 the fast way. Reading a
  block only when VICE asks for it, as this ADR describes, is what remains with a single CPU.
- One menu entry attaches the real floppy (F12 → *Real floppy drive (USB)*), with a message for each way it can
  fail. The file browser's path `/real/drive8.d64` stays.

**Alternatives.**

- *Ask at once with a long timeout, as OpenCBM does* (1000 ms): the second try did that; an xHCI controller repeats
  the NAKed request without pause, and most blocks failed.
- *Short questions with pauses from the start* (the third try's driver): the questions fell into the bytes; no block
  came through.
- *The firmware's fast transfers (s1, s2, pp)*: they need drive code and the same USB path, so they don't solve this.
- *Retry without giving up*: simple, but a bad cable then looks like a frozen PC.

**Not known.** Whether a real XU1541 confirms any of this. The simulated one behaves as the source reads
(`iecbridge::sim::XuDevice`: a clock, requests during bytes spoil the transfer). The cost is known: about 1 to 1.5 s
a block, 20 to 30 s for the directory track.
