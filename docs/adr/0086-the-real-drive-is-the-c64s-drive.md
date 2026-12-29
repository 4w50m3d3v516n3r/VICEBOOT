# ADR 0086: the real drive is the C64's drive; nothing is read that nobody asked for

Status: accepted, 2026-12-29 (Phase 11.1f, after the owner's sixth try on real hardware). A new rule of the
owner's: "We need to get rid of reading the whole disk into memory. It needs to go. Mount the drive and use it.
Fully compatible. Running all functions like reading, writing, formatting ... you name it. From a user perspective
this is very annoying. We need a direct interface to the drive through VICE. With all the goodies like speeders and
everything else."

Changes ADR 0084 (the emulated 1541 on the real floppy is now the second way, not the first) and ADR 0085 (its
reading ahead of the whole floppy is off unless asked for). Part of the rule cannot be met; the section "What
cannot be done" says which and why (CLAUDE.md, rule 6).

## The question

The sixth try worked without a hang: the directory came, a game loaded. And it was annoying. The floppy was read
for **835 seconds** by itself (679 blocks at 1216 ms: the fast way of ADR 0085 was refused, see below), the drive's
motor ran for a quarter of an hour, and to change the floppy one had to go through the menu twice. The picture of a
disk in memory is a copy, and a copy has to be made, kept in step and thrown away. The owner wants what a C64 has:
a drive on a cable.

## Decision

### 1. The real drive is drive 8, and the menu says so first

F12 → *Real floppy drive (USB)* → *Use the real drive as drive 8* switches VICE's unit 8 to its "real device"
(`realdevice.c`, there since Phase 11.1c): every LISTEN, TALK, OPEN, CLOSE and byte of the KERNAL goes to the drive
through `/dev/iec0`. The drive's own DOS does the work. So everything it can do works without a line of ours:
formatting, validating, relative files, block and memory commands, a 1571 or 1581 as well as a 1541. Nothing is
read ahead, nothing is cached beyond the piece being fetched, and a floppy is changed as at a C64. The choice is
saved with VICE's settings.

KERNAL traps are switched on with it (`TrapDevice8`): the C64's own KERNAL is answered at once instead of bit by
bit on the emulated cable. The bus device stays on for everything else.

### 2. A layer that makes VICE's calls possible for an XU1541 (`iecbridge::direct`)

VICE asks for every byte with a call of its own. A ZoomFloppy can serve that. The owner's XU1541 cannot:

- It loses bytes when a USB request reaches it while bytes move (ADR 0084, addendum 1), so every request needs
  silence, 3 ms a byte: 256 one-byte requests would be far slower than one of 256 bytes, and each carries the risk.
- Its firmware marks the last byte of every write request with EOI. A byte sent alone is always "the last": a SAVE
  byte by byte would give the drive a file of one-byte pieces, each ending the transfer.
- A TALK to a drive that is still at work hangs the adapter for good (ADR 0085).

So between `/dev/iec0` and the adapter the kernel keeps what the C64 has open and turns the calls into requests
the adapter can do: bytes to the drive are collected until UNLISTEN, bytes from it are fetched ahead in pieces and
handed out one by one, a TALK is only sent when a byte is wanted and after the drive was seen ready, and what was
fetched is thrown away when a command may have made it stale. docs/protocols/iec-bridge.md ("The bytes on their
way") has the rules one by one. For adapters that cannot show the bus's lines (the xum1541 driver today) the layer
passes every call on unchanged.

The pieces follow the 1541's own rhythm, read from its ROM: it stops for 20 to 220 ms at the first bytes of every
block of a file (it reads the next block ahead, `dblbuf` in `tst2.s`), and every 32 bytes in a directory. A
request that spans such a stop would end early in the adapter's eyes; so a piece ends with the block, and the first
request after it is given 300 ms more before the kernel asks for its result.

When bytes are lost all the same, a file that can be read again is: closed, opened by its name, read up to where
the C64 was. The C64 notices a pause, not an error. A found flaw on the way: after lost bytes the adapter could
answer "zero bytes, no end", which the driver took for a talker that is late and asked again, handing out the
*following* bytes as if none were missing (a silent shift in a loaded program). Zero bytes from a talker that was
seen ready is an error now.

A drive at a long job (formatting: a minute and a half) holds the bus; the adapter's firmware gives up after 20 s.
For the C64's calls the kernel sends the LISTEN again, up to twelve times (four minutes), instead of resetting the
bus under the drive's hands.

### 3. The emulated 1541 on the floppy reads what is asked for, not the disk

It stays, as the second entry of the menu, for the one thing the first way cannot do: programs with their own
fast loader. But it no longer reads the floppy by itself. A block VICE asks for comes, and the rest of its track
(VICE's drive converts whole tracks, patch `0009`); track 18 is fetched at the open. The drive is kept in the fast
way's loop for 30 s after the last block, then left at rest. `real.ahead` on the kernel's command line brings the
reading ahead of ADR 0085 back for whoever wants it (and the tests of that code keep running with it).

Reading now and then for as long as a disk is in use brings a danger the whole-disk copy did not have: **a floppy
changed in between would be mixed into the first one's blocks**, a picture of a disk that never existed. So before a
block is read after a pause of 2 s, block 18/0 is read and compared, as before a write (ADR 0085, addendum). If it
is another floppy, nothing more is read: the C64 gets read errors, the menu says what to do.

### 3a. A key for a changed floppy: F11

The owner, the same day: "Assign a key, to indicate disk change, a shortcut." On the second way a changed floppy
needs telling: the kernel cannot see it, and VICE's drive holds the tracks it converted. Until now that took two
menu entries. Now F11 (F12 for whoever made F11 the menu's key) does it while the C64 runs, for the game that asks
for its second disk: VICE lets go of the floppy and takes the one in the drive, a message says so, RETURN closes
it. The menu has the same as *New floppy is in (F11)*. On the first way the key only says that nothing is to do:
the drive notices by itself.

A fixed key, not a setting: one key less to explain, and F9 to F12 are the only keys of a PC keyboard the C64 does
not have. A message that must be confirmed, not a silent action: a key that changes which disk the C64 sees should
show that it did, and what became of the blocks the C64 had written.

### 4. Why the fast way was refused in the sixth try, and what was done

`Turbo::start` accepted a drive only if `$FF40` of its ROM read `AA AA` (1540 and first 1541). OpenCBM's list
(`lib/detect.c`) has eight signatures for drives that run the 1541 programs: also the 1541-II (`0F F0`), the 1541C
(`18 CD`), and ROMs with DolphinDOS, SpeedDOS, Professional DOS, JiffyDOS and 64'er DOS. All eight are accepted
now, and the log says which of the three conditions failed, with the two bytes (`Turbo::unfit`). Which ROM the
owner's drive has is not known yet: the next log tells.

## What cannot be done

**"With all the goodies like speeders": not against the real drive, over USB, with any change to VICE.**

A speeder (a cartridge, JiffyDOS, a game's loader) is a second protocol on the same three wires. It sends two bits
at a time in windows of some ten microseconds, timed by the C64's processor against the drive's, both counting
cycles. In VICEBOOT the C64's processor is emulated on the PC, and the wires are behind a USB adapter. One bit
would have to travel: emulator → kernel → USB transfer (a millisecond at best; a request to the owner's XU1541, a
low-speed USB device, took 5 ms and more in the sixth try) → an 8-bit controller that bit-bangs the cable in software → and back. The
window is a hundred times shorter than the fastest answer, and the jitter is many windows wide. A cycle-exact IEC
bridge over USB does not exist, and CLAUDE.md states it as a hard constraint ("USB bridges are never cycle-exact").

The closest things that work, and are done:

| What the owner wants | What delivers it |
|---|---|
| mount the drive and use it, no waiting for a copy | the real drive as drive 8 (1 and 2 above) |
| reading, writing, formatting, every DOS function | the same: the drive's own DOS does them |
| a game or demo with its own fast loader | the emulated 1541 on the floppy: the loader runs cycle-exactly against VICE's drive, the blocks come from the floppy, track by track (3) |
| blocks faster than the serial bus | the fast transfer for blocks (ADR 0085) on an XU1541 with one 1541, now for eight ROMs (4) |
| a speeder cartridge or JiffyDOS in the C64 talking to the real drive | **not possible** |

Considered and not built now: **a speeder of our own for the first way.** With the KERNAL trap on, a LOAD is one
call in VICE; it could upload drive code and fetch the file's blocks with the `s2` transfer, following the file's
chain, several times as fast as the serial bus. It would need the same conditions as the fast way (XU1541, one
1541, no other drive), must give way to every other command, and leave the drive as found. The fast way has not
moved one block on real hardware yet. Building a second user on top of it before that would be building on an
assumption; it is the next step once a log shows the fast way working.

## Alternatives

- **Keep the copy, make it faster.** The fast way would bring a floppy in two minutes instead of fourteen. Still a
  copy, still a menu step for every floppy, still the motor running by itself. Not what was asked.
- **Send VICE's calls to the XU1541 unchanged.** Wrong on that adapter: files of one-byte pieces, lost bytes, the
  hang. Measured in the earlier tries.
- **Change VICE instead of the kernel** (let `realdevice.c` collect and fetch ahead). The same logic in C, inside
  GPL code we keep close to upstream, and untestable on the PC; `iecbridge` runs the layer in 67 host tests against
  a simulated drive that stops where a 1541 does.
- **Read ahead within a file in the emulated mode** (follow the chain of the file VICE reads). VICE asks for
  tracks, not files; the track is the unit it waits for. Left as it is.

## What it costs

- **Speed:** a block of 254 bytes takes about a second on the first way (simulated: 1088 ms with a drive that
  sends a byte in 2 ms and stops 150 ms a block; **measured afterwards on the owner's XU1541, addendum 1: 1.1 s**).
  A C64 takes 0.6 s. The adapter's 3 ms of silence a byte is the cost; it can come down once a real drive's pace is
  measured.
- **The emulator stands still** while a request is out: VICE waits in the call. During a LOAD the C64 would wait
  for the drive anyway; a program that plays music while it loads through the KERNAL will stutter.
- **On the second way a new track stops the C64**: 25 s with the drive's own commands (21 blocks at 1.2 s,
  measured per block), about 4 s with the fast way (worked out). The copy hid that behind its quarter of an hour.

## How it is tested

- `host-iecbridge` (67 tests): the layer against a simulated XU1541 and a drive with the 1541's stops: a program
  byte by byte, a directory, a `GET#` loop with an UNTALK after each byte, SAVE, a missing drive, the message and
  commands, blocks through a `#` buffer, a format of 90 s, lost bytes recovered, the bus used by someone else in the middle of a LOAD, an adapter without lines. A
  positive control shows that the simulated drive really breaks a plain long read.
- `ktest-viceiec`: VICE with drive 8 on the simulated XU1541, with and without KERNAL traps: the test program of
  11.1c (109 calls to the adapter instead of 2712, nothing lost), and a fresh floppy: format, SAVE, VERIFY, rename,
  read, initialise, with no bus reset while the drive formats.
- `ktest-vicereal`: only the tracks asked for are read (19 blocks at the open, 21 more for a block of track 1,
  nothing after), the fast way's loop survives between two tracks, a floppy changed in between is not read from;
  the menu's six entries pressed by a key script, the real drive picked while the emulated one holds the floppy;
  F11 pressed while the C64 runs, through the kernel's input queue as a real key comes.

**Not tested when this was written: a real adapter.** The simulated adapter behaves as its firmware's source
reads. The numbers above say which are measured and which worked out. Addendum 1 has the first run on hardware.

## Open

- A record of a relative file longer than 128 bytes is split into two requests and gets an EOI in the middle on an
  XU1541 (its buffer and its EOI rule). A relative file opened by its bare name counts as a file until a `P` comes.
- The ZoomFloppy path is unchanged (one call per byte) and still untried on hardware.
- A floppy changed on the second way is taken over when the user says so (F11), not by itself: the kernel would
  have to ask the drive for its disk-change flag (`$1C`) now and then, and VICE would have to act on it.
- A write that misses the floppy on the second way is still silent for the C64 (ADR 0085).
- The speeder of our own for LOAD (above).

## Addendum 1 (2026-12-29): the seventh try on hardware, and release v0.3.0

The owner ran the image of commit 9be9073 with the XU1541 (firmware 1.18) and a 1541: "It works."

What the log shows (`iec: drive 8, channel N closed: ...`, one line for every file):

| What | Bytes | Time | |
|---|---|---|---|
| a directory, twice | 160 | 1499 ms, 1199 ms | |
| a program of 87 blocks | 22,105 | 95,876 ms | 1.10 s a block, 230 bytes a second |
| a command on channel 15 | 9 to the drive | 121 ms | the log does not say which |
| a directory, twice | 64 | 815 ms, 738 ms | a floppy without files |

Over all of it: 0 files opened again after lost bytes, 0 reads lost, 0 writes refused. The simulation had said
1088 ms a block.

**What the log does not show:** a SAVE, a format, the emulated 1541 with the fast way, F11 with the emulated 1541
(F11 was pressed once, with the real drive as drive 8, where it only says that nothing is to do). They were
"simulated only" in the documentation of v0.3.0.

**The owner afterwards, the same day:** "I did the save, it worked, I did the F11, it worked." The SAVE is now
listed as run on hardware, on the owner's word: no log of it is here (the log is saved now and then, so the
end of a session can be missing from it). F11 was pressed with the real drive as drive 8 only (asked, and the
owner said yes; it is what the log shows): there it answers that nothing is to do. Still open on hardware: F11
with the emulated 1541, a format, and the fast way.

**Found in VICE's log, fixed before the release:** 22,612 lines `VSync: Sync reset`, 400 KB for one session.
VICE's `realdevice.c` asks for a sync reset after every call to the real drive, which is right, and `vsync.c`
logs every one; with a call per byte that is a line per byte, written to the boot stick. Patch
`vice-port/patches/0010-quiet-sync-reset.patch` makes the line a verbose message. The alternative, not asking
for the reset, would let VICE try to catch up the time the drive took: wrong.

**Release v0.3.0** carries this to users: the READMEs (English and German) explain both ways with the measured
speed, what is tested on hardware and what is not, and the commands for a floppy for those new to a C64; the SDK
guide says which parts of the SDK work on which way.
