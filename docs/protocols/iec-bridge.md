# The IEC bridge: real Commodore drives on VICEBOOT

A real 1541 on the desk, its grey DIN cable in a little USB box, and the C64 in VICE reading its
directory: that is what this bridge does. It follows the PC programs that have done it for years
(OpenCBM with a ZoomFloppy), so the same hardware works on both. This document is the reference:
what goes over USB, what the kernel offers VICE, what works and, just as important, what cannot.

There are two ways to use a real drive, and this document describes both:

- **The real drive as the C64's drive 8** (`/dev/iec0`, the usual way since
  [ADR 0086](../adr/0086-the-real-drive-is-the-c64s-drive.md)): the C64 in VICE talks to the drive
  itself, through the KERNAL. The drive's own DOS answers: loading, saving, formatting, every
  command it has. Nothing is read ahead, floppies are changed freely. No fast loaders.
- **The real floppy in VICE's own drive** (`/real/drive8.d64`, [below](#the-real-floppy-in-vices-own-drive)):
  for programs with their own fast loader. VICE's emulated 1541 does everything; only the blocks of
  its disk come from the real floppy, track by track as its head comes to them.

Decisions and their reasons: [ADR 0031](../adr/0031-iec-bridge-xum1541.md),
[ADR 0084](../adr/0084-real-disk-behind-emulated-drive.md),
[ADR 0085](../adr/0085-real-disk-read-ahead-and-fast-blocks.md) and
[ADR 0086](../adr/0086-the-real-drive-is-the-c64s-drive.md). Code: `shared/iecbridge` (both protocols,
the bytes on their way (`direct`), single blocks, simulated adapters), `kernel/src/usb/iec.rs` (the driver), `kernel/src/user/dev.rs`
(`/dev/iec0`), `kernel/src/fs/realfs.rs` (`/real`), `vice-port/vbui/opencbm_vb.c` (VICE's side of the
first way), `vice-port/patches/0009-lazy-slow-disk-images.patch` (the second).

## Words used here

- **IEC bus** (or *serial bus*): the cable between a C64 and its disk drives and printers, a round
  6-pin DIN plug. A serial version of the IEEE-488 bus of Commodore's PETs, which the international
  standard IEC 625 also describes: hence the name.
- **KERNAL**: the C64's operating system in ROM. Its routines `LISTEN`, `TALK`, `CIOUT`, `ACPTR`
  and friends drive that bus; BASIC's `LOAD`, `OPEN` and `GET#` use them.
- **LISTEN / TALK**: the C64 tells a device (printers are 4 and 5, drives 8 and up) to receive
  bytes, or to send them.
  UNLISTEN and UNTALK end that. Every drive command is such an exchange.
- **Secondary address**: the channel inside a drive, 0 to 15. 0 loads, 1 saves, 15 is the command
  and error channel, the others are for files you `OPEN`.
- **ATN** (attention): a line the C64 pulls while it sends such addresses, so every device listens.
- **EOI** (end or identify): the mark on the last byte of a file.
- **ZoomFloppy, xum1541, XU1541**: small USB boxes with a microcontroller that speaks this bus.

## What it is, in one picture

```
 C64 program in VICE                 e.g. LOAD"$",8
   │  KERNAL: LISTEN, TALK, bytes
 VICE: bus device / KERNAL traps     src/serial/serial-iec-device.c, serial-trap.c
   │
 VICE: real device                   src/serial/realdevice.c  (one byte per call)
   │  13 OpenCBM functions
 opencbm_vb.c                        vice-port/vbui/  →  ioctl on /dev/iec0
   │
 VICEBOOT kernel                     user/dev.rs → usb/iec.rs → iecbridge
   │  USB (xHCI)
 Adapter: ZoomFloppy / xum1541       its processor does the bit timing on the cable
   or XU1541
   │  IEC cable (DIN-6)
 1541, 1571, 1581 …
```

The important line is the one between VICE and the adapter: everything above it happens at the
level of the C64's KERNAL, **whole bytes**, not wire signals. The adapter's own processor makes the
clock and data edges on the cable. That is why it works over USB at all, and also why some things
can never work (see [the limit](#the-limit-what-cannot-work)).

## The adapters

| Adapter | USB ID | Recognised by | Firmware | Tested with |
|---|---|---|---|---|
| ZoomFloppy (a board with the xum1541 firmware) | `16d0:0504` | product text contains "xum1541" | version 7 or newer | simulated adapter; **real one: not yet** (QUESTIONS.md Q9) |
| xum1541 (self-built) | `16d0:0504` | as above | as above | as above |
| XU1541 (ATmega8, hobbyist) | `0403:c632` | product text is exactly "xu1541" | minor version 8 or newer (as OpenCBM checks), not in boot loader mode | simulated adapter; **the owner's real one (firmware 1.18) with a 1541: works** (seventh try: as the C64's drive 8, directories and a LOAD of 87 blocks at 1.1 s a block, nothing lost; fifth try: a game loaded through the emulated 1541); the fast way has not run on it yet (PROGRESS.md, 11.1f) |

VICEBOOT looks for an adapter **once, while it starts** (`usb::init`): plug it in, with the drive
on the cable, before switching the PC on. One adapter at a time: the first one found is `/dev/iec0`,
a second one gets a line in the log ("is not used"). The kernel log and F12 → System info → Hardware
and drivers say what was found: `iec: <the adapter's product name>, firmware 7: a drive answers`, or
"no drive answers yet (switched off?)".

## On the USB cable

Both protocols are taken from OpenCBM's sources (firmware and host plugins; ADR 0031 addendum 1
lists the files). No OpenCBM code is copied; the numbers are facts of the protocol.

### xum1541 / ZoomFloppy

Control requests (class, to the device):

| Request | Number | Data |
|---|---|---|
| `INIT` | 1 | IN, 8 bytes: firmware version, capabilities, state. Also resets the bus and stalls both bulk endpoints (the host clears them). |
| `RESET` | 2 | resets the drives; answers when they are back, about 1.2 s |
| `SHUTDOWN` | 3 | before the adapter is let go |

Everything else is a bulk command of 4 bytes on the OUT endpoint (the driver takes the endpoint
numbers from the descriptors):

| Command | Bytes | Then |
|---|---|---|
| `WRITE` | `09, $10 \| flags, length lo, length hi` | the data on OUT; then 3 status bytes on IN: state (1 busy: read it again, 2 ready, 3 error), bytes put on the bus (lo, hi) |
| `READ` | `08, $10, length lo, length hi` | the data on IN, **no status**; a short packet ends it |
| `GET_EOI` | `23, 0, 0, 0` | the 3 status bytes; the value is 1 if the last byte read came with EOI |

Flags of `WRITE`: 1 = the bytes are a TALK address (the adapter then turns the bus around), 2 = send
them under ATN. LISTEN, TALK, OPEN, CLOSE, UNLISTEN and UNTALK are all `WRITE` with ATN, for
example LISTEN 8 with secondary address 15 is `09 12 02 00` followed by `28 6F`.

A tape drive on the adapter switches its firmware to tape mode (state bit `$20`): VICEBOOT refuses
the adapter then, with a line in the log.

### XU1541

Everything is a control request, because the ATmega8 cannot answer USB while it moves a bit on the
cable. Whatever touches the bus is asked for first; the adapter does it after the request, in its
main loop, and `GET_RESULT` (13) fetches the outcome. **The driver leaves the adapter alone while it
works** ("The XU1541 is left alone" below says why): it waits in silence for as long as the bytes
need, and only then asks.

| Request | Number | Value / data |
|---|---|---|
| `INFO` | 0 | IN: version major, minor, capabilities (16 bit; `$4000` = boot loader runs), then the boot loader's version major, minor (odd major = AVR-USB, even = USBtiny) |
| `READ` | 1 | IN, after `REQUEST_READ` (12) and state 2 |
| `WRITE` | 2 | OUT, at most 128 bytes; the result is the number taken |
| `TALK`, `LISTEN`, `UNTALK`, `UNLISTEN`, `OPEN`, `CLOSE` | 3, 4, 5, 6, 7, 8 | value `secondary << 8 \| device`; result state 6, result 0 = fine |
| `RESET` | 9 | |
| `GET_EOI` | 10 | |
| `GET_RESULT` | 13 | state, result |
| `IEC_POLL` | 16 | IN, 1 byte, answered at once: the lines that are low (DATA 1, CLK 2, ATN 4) |
| `IEC_SETRELEASE` | 18 | at once: value low byte = lines to pull low, high byte = lines to let go |
| `S2` | 33 | the fast transfer, inside the request: value 2 = write (OUT), 1 = read (IN); **index = number of bytes**, at most 128. The firmware waits for the drive without a time limit |

### Time limits

| Wait | xum1541 | XU1541 |
|---|---|---|
| a control request | 3 s | 1 s; the question for a result 6 ms, then a pause of 25 ms; a bus reset 4 s |
| a command that only addresses the bus | 1 s | — |
| silence before the first question | — | 5 ms for an address; 3 ms + 2 ms a byte sent; 3 ms + 3 ms a byte received (more once a read was cut short, up to 6 ms) |
| a drive that works (seek, directory, error recovery) | 120 s | 25 s (the firmware itself gives up after 20 s) |

After a time limit the driver resets the bus (`INIT` on the xum1541) and the call fails with
`ETIMEDOUT`; the next call works again. A drive that is busy for long (formatting takes about 80 s)
stops VICE's picture and sound for that time, as it stops a PC program with OpenCBM.

## `/dev/iec0`

The file exists while an adapter is plugged in. Every call holds the adapter's lock. Opening it is
not limited to one program (ADR 0031 planned that, but `open` cannot refuse with `EBUSY` today): two
programs at once would take turns call by call, and confuse the drive. On VICEBOOT only VICE opens
it. Numbers from `kernel/src/user/dev.rs`:

| ioctl | Number | Argument | Result |
|---|---|---|---|
| `VB_IOC_IEC_INFO` | `0x5642_0040` | 4 bytes out | kind (1 xum1541/ZoomFloppy, 2 XU1541), firmware major, minor, 1 if a drive answered |
| `VB_IOC_IEC_LISTEN` | `0x5642_0041` | `device \| secondary << 8` | 0 |
| `VB_IOC_IEC_TALK` | `0x5642_0042` | same | 0 |
| `VB_IOC_IEC_OPEN` | `0x5642_0043` | same | 0 |
| `VB_IOC_IEC_CLOSE` | `0x5642_0044` | same | 0 |
| `VB_IOC_IEC_UNLISTEN` | `0x5642_0045` | — | 0 |
| `VB_IOC_IEC_UNTALK` | `0x5642_0046` | — | 0 |
| `VB_IOC_IEC_WRITE` | `0x5642_0047` | `struct vb_buf` | bytes the drive took |
| `VB_IOC_IEC_READ` | `0x5642_0048` | `struct vb_buf` | bytes read |
| `VB_IOC_IEC_EOI` | `0x5642_0049` | — | 1 if the last byte read came with EOI |
| `VB_IOC_IEC_RESET` | `0x5642_004A` | — | 0 |

Errors: `ENXIO` no drive answered, `ENODEV` the adapter is gone (the kernel notices it at the next
call; it has no unplug events), `ETIMEDOUT` the drive did not finish and the bus was reset.

## In VICE

VICE has supported real drives through OpenCBM for a long time (`src/serial/realdevice.c`). It needs
13 functions of OpenCBM's library: VICEBOOT provides them in `opencbm_vb.c`, each one ioctl, and hands
them to VICE through `vice-port/arch/shared/dynlib.c`, because VICEBOOT's VICE is one static program
that cannot load a library.

- **Switching drive 8 over:** F12 → *Real floppy drive (USB)* → *Use the real drive as drive 8*
  (`direct_on_callback` in `vice-port/vbui/vbui_main.c`). It lets go of a floppy the emulated 1541
  holds, looks whether the drive answers, and sets `BusDevice8=1`, `TrapDevice8=1`,
  `Drive8TrueEmulation=0` and `FileSystemDevice8=2`. *Back to VICE's own drive 8* sets the four
  back to VICE's defaults. The settings are saved when the menu closes, so the choice holds after
  the next start.
- **KERNAL traps as well as the bus device:** with the C64's own KERNAL, VICE answers its serial
  routines at once (`serial-trap.c`) instead of bit by bit on the emulated cable. A program that
  drives the cable itself with the standard protocol, or another KERNAL, meets the bus device
  (`serial-iec-device.c`). Both end in the same calls.
- **Any unit, the long way:** F12 → Disk drives → Drive 8 settings → Drive 8 type → *Real drive*.
  That sets `BusDevice8=1`, `FileSystemDevice8=2` and true drive emulation off (the last with our
  patch `0008`). From the command line: `-busdevice8 -devicebackend8 2 +drive8truedrive`.
- **Unit numbers:** VICE's unit 8 talks to the real drive with number 8 on the cable, unit 9 to
  number 9, and so on.
- **Without an adapter** VICE cannot open it and falls back to its file-system device: the unit
  answers as a folder ("Falling back to fs device" in `vice.log`).
- **VICE moves one byte per call.** Every `GET#` of a BASIC program is a TALK, one byte and an
  UNTALK. On an XU1541 the kernel turns that into requests the adapter can do: the next section
  but one.
- **Autostart from the file browser** in VICE's default mode puts a `.prg` on a disk image in unit 8
  first. That image answers instead of the real drive until it is detached (Disk drives → Detach
  disk image from drive 8); patch `0007` makes the detach give the real drive back. Read in VICE's
  code, **not tested yet**.

Two VICE bugs had to be fixed on the way (patches in `vice-port/patches/`, both meant for upstream):
`0007` (an attached or tried disk image cut the real drive off for good) and `0008` (the menu left
the emulated 1541 answering).

## A directory, call by call

What VICE asks of the adapter for `OPEN2,8,0,"$"` and the first `GET#2` of a BASIC program, as the
call trace of `ktest-viceiec` prints it:

```
OPEN 8,0        LISTEN 8 with OPEN and secondary address 0, under ATN
WRITE [24]      the name: "$"
UNLISTEN        the drive opens the file
TALK 8,0        the drive becomes the talker
READ 1 [01]     the first byte: the directory's load address starts with $01 ...
EOI false       ... and it is not the last byte
UNTALK
TALK 8,0        the next GET#2
READ 1 [04]     ... $0401, the start of BASIC on a PET (LOAD"$",8 puts it at $0801 instead)
EOI false
UNTALK
```

and so on, TALK, READ, EOI, UNTALK, for each of the 111 bytes. A BASIC loop of `GET#` therefore costs
four calls to the adapter per byte, each one or more USB transfers. LOAD is cheaper: one TALK, then READ
and EOI for each byte (`realdevice.c` asks for EOI after every byte).

That is what a ZoomFloppy gets, whose firmware does a byte in hardware time. An XU1541 gets
something else for the same program:

## The bytes on their way: `iecbridge::direct`

An XU1541 times every bit in software, and a USB request that reaches it while bytes move costs
bytes (ADR 0084, addendum 1). It also marks the last byte of **every** write request as the end
(EOI; `xu1541/firmware/xu1541.c`): a file sent to it one byte per request would arrive at the drive
as a row of one-byte records. So VICE's calls can't go to it one by one. Between `/dev/iec0` and
the adapter sits a layer that keeps the C64's view and changes what the adapter is asked
(`shared/iecbridge/src/direct.rs`; it does nothing for an adapter that cannot show the bus's lines,
which today means: nothing for a ZoomFloppy).

```
  VICE: one call per byte            direct: what the drive has open         XU1541: few requests
  ─────────────────────────          ─────────────────────────────           ────────────────────
  OPEN 8,0  WRITE "$"  UNLISTEN  ─►  name kept: "$", a directory         ─►  OPEN, one WRITE, UNLISTEN
  TALK 8,0                       ─►  nothing yet (the drive is told
                                     when a byte is wanted)
  READ 1                         ─►  fetch a piece: is the drive there   ─►  LISTEN 15 + look at DATA,
                                     and done? then TALK and one READ        UNLISTEN, TALK, READ 32
  EOI, UNTALK, TALK, READ 1 ...  ─►  from the bytes fetched              ─►  nothing
```

- **Bytes to the drive are collected** until UNLISTEN (or 128 of them, the adapter's buffer) and go
  as one request: its last byte is the one that should carry EOI. A command, a file name and each
  `PRINT#` end with UNLISTEN, so the records of a relative file stay what the program made them.
- **Bytes from the drive are fetched ahead**, in pieces, and handed out one by one. An UNTALK and a
  TALK between two bytes of a `GET#` loop cost nothing: the drive stays the talker until something
  else is said on the bus (109 calls to the adapter instead of 2712 for the test program of
  `ktest-viceiec`).
- **The pieces end where a 1541 stops.** The drive sends a byte with its interrupts off and lets
  them run for a moment between two bytes (`ser.talk.s`). Its disk jobs run in that interrupt. At
  the first bytes of every block of a file it reads the next block ahead (`dblbuf` in `tst2.s`) and
  stops for as long as that block needs to come round: 20 to 220 ms, where the adapter allows a
  byte 3 ms. So a piece ends with the block (254 bytes, two requests of at most 127), and the first
  request of the next block gets 300 ms more silence before the kernel asks for its result. A
  directory stops every 32 bytes instead, where an entry begins, so its pieces are 32 bytes, and
  the kernel watches the drive's CLK line (`IEC_POLL`, no transfer runs then) until the drive is
  ready to send before it asks for the next.
- **What is fetched ahead is thrown away when it may be stale**: a write to the same channel, a
  `P` (position) for it, `U1`/`B-R`/`M-R` for a `#` channel's buffer, any command for channel 15's
  message. A file being read keeps its bytes through every other command, as the drive does.
- **Is the drive there?** After a LISTEN the layer waits 2 ms and reads the lines: a drive that was
  addressed holds DATA low. No drive: the C64 gets DEVICE NOT PRESENT at once. A LISTEN for a
  channel that is not open for writing is let go of by a 1541 without an error (`ilerr` in
  `ser.listn.s`), so "nobody" is only believed from a line that has shown a listener before.
- **A TALK never goes to a drive that is still at work**: the adapter's firmware waits for it
  without a time limit and hangs for good (ADR 0085). An empty LISTEN comes first, which waits for
  the drive up to 20 s in the firmware, up to twelve times for the C64 (`Bridge::patience`): four
  minutes, where formatting takes one and a half. The bus is not reset meanwhile.
- **Someone else on the bus** (the kernel asks whether a drive is there when the menu wants to
  know): afterwards no drive talks or listens any more. The layer is told (`Direct::interrupted`,
  from `usb::iec::with`) and sends the TALK again before the next piece; the drive goes on with the
  next byte. Without that a LOAD ended short and without an error (the test's control shows it).
- **Bytes that were lost all the same** (a read that ends short without EOI): the file is closed,
  opened again by its name and read up to where the C64 was. Twice at most; then the C64 gets the
  read error. Not for a file opened for writing, a relative file or a `#` channel, whose state a
  second OPEN would change.

The log (`logs/kernel.log`) gets a line when a file is closed: `iec: drive 8, channel 0 closed:
5082 bytes from the drive and 6 to it since the last such line, the drive took 21764 ms for them
...`, and the last 48 calls to the adapter when one fails.

Open ends, known: a record of a relative file longer than 128 bytes is split into two requests and
gets an EOI in the middle on an XU1541. A relative file opened by its bare name counts as a file
until the first `P` comes for it.

## The limit: what cannot work

This bridge works at the **KERNAL level**: LISTEN, TALK, OPEN, CLOSE and bytes with EOI. Anything
that needs exact timing between the C64 and the drive does **not** work, and cannot over USB: a
USB transfer takes a millisecond or more, a bit on the IEC cable a few microseconds.

| Use | Works? | Why | Tested |
|---|---|---|---|
| `LOAD"$",8`, `LOAD"name",8` | yes | KERNAL calls | simulated adapters through VICE (`ktest-viceiec`); **a real XU1541 and 1541** (seventh try) |
| `SAVE`, `VERIFY` | yes | KERNAL calls | simulated XU1541 through VICE (`ktest-viceiec`, with and without KERNAL traps); SAVE on **a real XU1541 and 1541** (the owner's report, 2026-12-29) |
| `OPEN`, `GET#`, `INPUT#`, `PRINT#` with SEQ and PRG files | yes | KERNAL calls | simulated |
| Command channel (`OPEN15,8,15`): status, `S:` scratch, `R:`, `C:`, `N:`, `I`, `V` | yes | ordinary channel traffic | status, scratch, `N:` (a format of 90 s), `R:`, `I`: simulated; `C:`, `V`: not yet |
| `M-R`, `M-W`, `U1`/`U2`, `B-P` (sector access) | yes | ordinary channel traffic | `M-R`/`M-W` in the host tests; through VICE: not yet |
| REL files | expected yes | KERNAL calls | not yet |
| 1571, 1581, SD2IEC, other IEC drives | expected yes, at their normal speed | the same bus | not yet |
| Programs that only use the KERNAL to load (most BASIC programs, many tools) | yes | KERNAL calls | not yet with real ones |
| Fast loaders of games and demos (IRQ loaders, "Krill", custom transfer code) | **no** | their own bit timing on the cable | — |
| Speeder cartridges and ROMs (Action Replay, Final Cartridge, JiffyDOS) | **no** fast mode | they replace the KERNAL's bit timing on the cable, which never reaches the real drive here. Whether each one falls back to normal speed or fails is not known yet | not yet |
| `M-E` with drive code that talks back over the cable | **no** | custom bus protocol | — |
| Copy protections that check the drive's timing, nibblers (half tracks, GCR) | **no** | need the drive's raw disk access and exact timing | — |
| Burst mode of 1571/1581, parallel cables | **no** | other wires or timing | — |

Speed with an XU1541: **1.1 s for a block of 254 bytes, measured** (seventh try, the owner's
XU1541 and 1541, 2026-12-29): a program of 22,105 bytes, 87 blocks, in 95.9 s, 230 bytes a second;
a directory of 160 bytes in 1.2 to 1.5 s. Not one file was opened again, no read was lost, no
write refused. A C64 takes 0.6 s a block. The simulated drive (2 ms a byte, 150 ms for the block
it reads ahead) had given 1088 ms a block: the simulation was right to 2 %. The emulator stands
still while a request is out: VICE waits inside the call.

**Why the speeders of the request cannot be had on this way** (owner, 2026-12-29: "with all the
goodies like speeders"): a speeder is a second protocol on the same wires, two bits at a time in
windows of some ten microseconds, timed by the C64's processor against the drive's. Between the
emulated C64 and the real drive lie two USB transfers and an 8-bit controller that bit-bangs the
cable: a millisecond at best, with a jitter many times the window. No change to VICE helps; the
limit is the wire. What can be had instead: the drive's own DOS at the KERNAL's speed (this way),
and every fast loader against the emulated 1541 with the floppy's blocks under it (the next
section; with the fast transfer for blocks that an XU1541 and a 1541 have). A speeder of our own
for LOAD on this way (drive code and the `s2` transfer under the KERNAL trap) would be possible
and is not built: first the fast transfer must prove itself on a real drive. ADR 0086 has the
reasoning. (The ideas that came before: [iec-bridge-advanced.md](iec-bridge-advanced.md).)

## The real floppy in VICE's own drive

Fast loaders can't cross USB, so they don't have to: VICE's **emulated** 1541 runs the DOS and every
fast loader, cycle-exactly against the emulated C64, as it does with any disk image. Only the disk
under its head comes from the real drive, block by block. Rename, scratch and SAVE need nothing of
their own either: the emulated DOS does them by writing blocks (the directory, the BAM, the file's
blocks), and those go to the real floppy.

```
  emulated C64 ◄── fast loader, cycle-exact ──► emulated 1541 (VICE)
                                                    │ GCR tracks, made from blocks
                                              /real/drive8.d64 (kernel)
                                                    │ U1 / B-P + U2, one block each
                                              ZoomFloppy ──── real 1541 with your floppy
```

**The file.** While an adapter is there, the kernel shows the folder `/real` with one file per drive
that answers: `drive8.d64`, `drive9.d64` ... Each is a D64 of 174,848 bytes, the 683 blocks of a 1541
disk one after the other. What the question for a drive gave is kept for 4 seconds: a file browser
asks for the folder and then for every file in it.

**In the menu:** F12 → *Real floppy drive (USB)* → *Emulated 1541 on the floppy* attaches
`/real/drive8.d64` to VICE's drive 8 in one step and says what is wrong if it can't (no adapter, no
answer from the drive, no disk). *How far is it?* shows `/real/status.txt`: how many of the 683
blocks are in memory, whether the drive reads right now, and whether everything the C64 wrote is on
the floppy. *Let go of the floppy* detaches it, which waits until everything is written, and says
so if a block did not get there.

**A new floppy: F11** (owner, 2026-12-29: "a key to indicate disk change"; F12 if F11 is the
menu's key; also the menu entry *New floppy is in (F11)*). The kernel cannot see a floppy being
changed, and VICE's drive holds tracks it has converted. So the user says it: VICE detaches the
disk and attaches it again (`real_changed_callback` in `vice-port/vbui/vbui_main.c`), while the C64
stands still for that moment. The kernel compares block 18/0 at the open and starts afresh for
another floppy; VICE's drive sees the change as it does when a disk image is exchanged, write-protect
sensor included, which is what a loader waits for after "insert disk 2". What the C64 had written
and what had not reached the old floppy is not written to the new one, and the message says so.
The key goes from the kernel's input queue as a host key (`VB_EV_HOSTKEY`: a key the C64 does not
have) to `vsyncarch.c`, which opens that one menu entry (`vbui_open_item`).

**Reading** a block costs three steps on the bus, on a channel opened with the name `#`:

| Step | Bytes | What the drive does |
|---|---|---|
| command `U1:2,0,18,1` on channel 15 | LISTEN 8, `$6F`, the text, UNLISTEN | reads track 18, sector 1 into the channel's buffer; the pointer to 0, the end at 255 (`ublkrd` in `1541-rom-src/block.s`) |
| its message on channel 15 | TALK 8, `$6F`, `00, OK,00,00` + RETURN, UNTALK | says whether it worked, e.g. `21,READ ERROR,18,01` |
| the block on channel 2 | TALK 8, `$62`, 256 bytes (EOI on the last), UNTALK | only if it worked: after an error the drive left `U1` before it set the pointer |

`U1` and not the older `B-R`: `B-R` takes the block's first byte as the number of bytes to send.

**Writing** a block: `B-P:2,0` (the pointer to 0), the 256 bytes on channel 2, `U2:2,0,t,s`, the
message.

**Track by track, and every block once** (ADR 0085, changed by ADR 0086):

- **Only what VICE asks for is read** (owner's rule, 2026-12-29). A block VICE waits for comes
  first, and the rest of its track with it, on another CPU: VICE's drive converts whole tracks
  (patch `0009`). Track 18 is fetched when the disk is opened. Nothing else is read; what was read
  stays in memory while the disk is open. The drive is kept in the fast way's loop for 30 s after
  the last block (`WARM_NS`: starting the fast way costs seconds), then left as it was found.
  The kernel command-line word `real.ahead` brings the old way back: the whole floppy is read
  into memory, the tracks around VICE's first.
- **Another floppy in between** would now be mixed into the first one's blocks. Before a block is
  read after a pause of 2 s, block 18/0 is read and compared; if it is another, nothing more is
  read, the C64 gets read errors for blocks that are not in memory, and `status.txt` says what to
  do.
- **The fast way.** An XU1541 with one 1541 reads blocks with two small programs in the drive
  (OpenCBM's `s2.a65` and `turboread1541.a65`, unchanged) and the adapter's `s2` transfer: two bits
  a step, the PC clocking with ATN, the drive answering with CLK, nothing timed. The programs are
  sent with `M-W`, read back with `M-R`, and started with `U4:`. The kernel calls the adapter's `s2`
  routines only when the drive shows on the CLK line that it is ready (the firmware would wait for
  ever otherwise), and asks for the blocks in the order they pass the head. It needs the drive to be
  the only one on the cable (ATN is the clock, and every drive answers ATN). When it fails twice,
  or isn't possible, blocks come with `U1`, in the background all the same.
- A write changes the block in memory and returns; the kernel sends it to the floppy right behind
  (leaving the fast way for it), before it reads anything more ahead. Only blocks that differ from
  what was read are sent. VICE writes a whole track back each time its emulated head leaves a track
  it wrote to; usually one or two of its blocks really changed. Closing the file waits until every
  block is on the floppy.
- VICE opens a disk four times when it starts a program from it. The kernel keeps the drive for 5 s
  after a close (reading on), and a floppy whose BAM (block 18/0) is still the same keeps its blocks
  in memory: an open costs one block.
- VICE converts a track of a slow file into its own format only when the emulated head first comes to
  it (patch 0009); for other disk images it converts all of them when they are attached, as before.
  The emulator waits meanwhile, so no program, however exactly it counts cycles, sees the delay.
- stdio reads 1 KB behind each block VICE asks for; the kernel answers with a short read rather than
  fetch blocks nobody asked for.

Measured with the test program below: 60 blocks of the floppy for a LOAD, drive code, a rename, a
scratch and a new file (one block for VICE's look at the file, then tracks 18, 19 and 17; the head
visits track 19 at power-on). Without patch 0009 VICE read all 683 first. How long a block takes on a
real 1541 with `U1` is **measured with the owner's XU1541** (2026-12-29, 143 blocks): 1045 ms, of
which 51 ms the command, about 300 ms the drive's job, 53 ms its message and 788 ms the 256 bytes. The
fast way is **not measured yet**; the simulation, which assumes 450 µs a byte, gives 166 ms a block
and under two minutes for a floppy.

**Safety of your floppy:**

- A block the drive can't read reads as zeros and is **never written back**: VICE only has zeros for
  it, and writing them would destroy it, for instance a copy protection's deliberately damaged block.
- A write-protected floppy (the notch covered: bit 4 of the drive's `$1C00`, read with `M-R`, the
  drive's own test in `lcc.wrt.s`) is opened read-only. VICE then treats the disk as protected, and
  the C64 gets `26,WRITE PROTECT ON` at once, as from a real drive.
- While `/real` has a drive's floppy open, `/dev/iec0` refuses that drive and any bus reset (EBUSY),
  so the two ways never mix their channels on one drive. On an adapter that can do the fast way it
  refuses everything but `INFO`: nothing else may be said on the bus while ATN is a clock.
- **Another floppy is never written to.** Before a block is written after 2 s without a block from
  or to the disk, block 18/0 is read and compared with what this floppy has there. If it differs (the
  floppy was changed while the drive rested) or no disk is there, nothing is written, and *How far
  is it?* says to let go of the floppy and use it anew. VICE gets a write error for its file and
  only logs it (`fsimage-dxx.c`): **the C64 does not hear of it**, its SAVE has ended long before.
- VICE writes tracks back when its head moves on, when the disk is detached and when VICE ends, and
  the kernel sends them on a moment later: let go of the disk (which waits for that) before you
  take the floppy out or switch off. Blocks that could not be written are named in the log, in
  capitals.

**Limits:** D64 only, 35 tracks of a 1541 (no 40-track disks, no 1571/1581 yet). No error bytes: a
block the drive can't read is an empty block to the emulated drive, and protections that test for
read errors or for details of the real tracks fail. A floppy changed while its file is open isn't
noticed: let go of the disk and take it again (the BAM then tells the two apart). Until then the C64
sees the old one; nothing of it is written onto the new one (above). The fast way is
for the 1540, 1541 and 1541-II on an XU1541; a ZoomFloppy reads with `U1`.

**Which drives are there.** Every drive that is switched on acknowledges every byte sent under ATN,
whatever number it is for, so a LISTEN can't tell whether drive 9 exists. And a TALK to a drive that
isn't there waits for it forever: an XU1541 then stops answering USB until it is unplugged. So `/real`
asks each number with a command as data, `M-R` of two bytes at `$FF40` (as OpenCBM's
`cbm_identify`): a drive that isn't there takes no byte of it, and only a drive that took it is asked
to talk.

**The RETURN after `M-R`.** The drive sends the bytes asked for, then a RETURN with EOI, as at the end
of every message on channel 15 (`geterc` in `1541-rom-src/tst4.s`). Reading only the bytes leaves the
RETURN, and the next message read is just that.

**The XU1541 is left alone while it works.** Its USB is done in software (AVR-USB), in an interrupt
routine that runs for every USB packet, and the serial bus is done by the same processor with
nothing but its own timing. Two things follow, both read from its firmware:

- A question that arrives while bytes move steals time from them: a pause between two bytes grows
  into an end-of-message sign, or the adapter loses its place in a byte. The transfer then ends
  early or wrong.
- The adapter keeps one received request until its main loop takes it, and the main loop is away
  while it works the bus. A question the adapter took and the kernel then gave up on stays there,
  and every later request fails at once with a USB transaction error until the bus work is over.
  Such an error "after 0 ms" therefore means "still at work".

So the kernel waits in silence for the time the bytes need (2 ms a byte sent, 3 ms a byte received),
asks once with a window of 6 ms, and after "not yet", a timeout or a transaction error pauses 25 ms
before it asks again. A read that ends early without EOI is an error, and the driver gives the bytes
of later reads more time. The firmware also gives up a read after 1 s without a talker, with no
bytes and no EOI: such a read is asked again, up to 25 s.

**A TALK never waits for the drive.** When a byte under ATN fails, the XU1541's firmware still runs a
TALK's turnaround and waits there for the drive, with no time limit and without looking at USB again:
the adapter is dead until its plug is pulled. A byte fails when a question from USB reaches the
adapter at the moment a busy drive becomes ready. This hung the owner's adapter once in 146 blocks.
So after a block command the kernel waits for the drive with an empty LISTEN (LISTEN 8/15, UNLISTEN;
the drive's DOS ignores it), sends a LISTEN again when it fails, and only then asks the drive to
talk.

**When a block fails on the way** (USB, the adapter, the bus; not a message of the drive), the drive
may be in the middle of sending or receiving. `/real` then sends UNTALK and UNLISTEN, closes all of
the drive's channels (a CLOSE of channel 15 does that on a 1541), opens `#` again and tries the block
again, up to three times; the same after `70, NO CHANNEL` (the drive was switched off and on). Two
blocks in a row that fail every try, or a time limit that runs out while the channel is opened anew
(the drive holds the bus and doesn't answer), and the disk is given up: all its blocks fail at once from then
on, instead of stopping the C64 for half a minute each. Detaching and attaching starts afresh.

**What the log says** (F12 → System info → Kernel log, and `logs/kernel.log` on the stick):

| Line | Meaning |
|---|---|
| `iec: XU1541, firmware 1.18, boot loader 1.21 (USB code: AVR-USB); what it says it can do: 0x..., the fast transfer for blocks included` | the adapter as found |
| `real: drive 8: answers` / `no answer` | what the question for the drive gave |
| `real: drive 8: disk opened to read in 1200 ms` | a disk is in the drive; `: the same disk as before, ...` if its blocks were kept |
| `real: drive 8: the fast way is on: its programs were sent and checked in 2600 ms` | the drive runs our two programs |
| `real: drive 8: no fast way here (...)` | blocks come with `U1` |
| `real: drive 8: the first block (18/1) came in 180 ms, the fast way` | the first block is through |
| `real: drive 8: the whole disk is in memory, 115 s after it was opened: ...` | how many blocks came which way, the time of one, and how long VICE waited |
| `real: drive 8: the fast way: block 5/3: Timeout; the bus is reset` | the fast way failed; it is tried once more, then `U1` |
| `real: drive 8: reading block 18/1: Protocol (try 1 of 3)` | a block failed on the way and is tried again |
| `iec.trace: ...` | the last 48 calls to the adapter before a failure: time, call, result, duration |
| `iec.stats: ...` | the driver's counts: operations, questions, how often the first question was early, refused requests, resets, the time given to a byte |
| `real: drive 8: THE FLOPPY IN THE DRIVE IS NOT THE ONE THAT WAS READ (...)` | a floppy was changed without F11; nothing was written to it |
| `real: drive 8: disk closed with 683 of its 683 blocks in memory; read: ...` | the numbers of the whole session, blocks written too |
| `real: drive 8: the fast way was started 2 times (...); 1 blocks were missed by a turn, its aim is 2 blocks ahead now` | the fast way's own numbers |

## How it is tested

| Case | What |
|---|---|
| `host-iecbridge` | 67 host tests (12 of them for `direct`: the bus used by someone else in the middle of a LOAD, a program byte by byte, a directory, a `GET#` loop, SAVE, a missing drive, commands, a `#` buffer, a format of 90 s, lost bytes read again, an adapter without lines, and a control that the simulated drive breaks a plain long read): the bytes on the wire against lists from OpenCBM's host code; LOAD, directory, SAVE, commands, `M-R`/`M-W`, two drives, a missing file, timeouts, a pulled adapter, old firmware, tape mode, boot loader; both adapters against one simulated drive. Single blocks: every block of a disk, a write, a read error and the block after it, illegal blocks, no disk, no channel, a covered notch; a D64 directory. The simulated XU1541 has a clock and minds being asked while bytes move: no request may reach it then (a whole track read), a drive slower than assumed costs a try or two and is then given more time, a result that never comes ends in a reset. It hangs for good when a TALK waits for a drive's job and is asked about at the wrong moment: no block read may do that. The fast way: a whole disk with every byte compared, the blocks in the order they pass the head, read errors, no disk, a wrong byte in the drive's memory, a drive switched off or whose program dies (the adapter must not hang), another adapter, another drive, two drives |
| `ktest-iec-bios`/`-uefi` | a C program on VICEBOOT through `/dev/iec0` and the OpenCBM functions: no adapter, simulated xum1541, simulated XU1541, a stuck drive; its output compared line by line with `iecbridge::sim::testdisk::transcript` |
| `ktest-viceiec-bios`/`-uefi` | VICE with unit 8 on the real drive and a BASIC program (directory, LOAD with checksum, SEQ file, scratch, error channel): both adapters, the saved settings, the menu, KERNAL traps, and two cases without an adapter; each also checks that the adapter was asked. The simulated XU1541's drive stops where a 1541 does: nothing may be lost or fetched twice, and the bytes must have come in pieces. A fresh floppy (`c64media::iec_direct_prg`): format (90 s, without a bus reset), SAVE, VERIFY, rename, read, initialise, with and without KERNAL traps |
| `ktest-vicereal-bios`/`-uefi` | VICE's emulated 1541 on `/real/drive8.d64` of a simulated ZoomFloppy (`c64media::real_prg`): LOAD with checksum, drive code that reads a block through the job queue as fast loaders do, rename, scratch, a new file, then the simulated floppy's directory and files checked; no more than 60 blocks read; a program autostarted from the floppy; a write-protected floppy (the rename gets 26, nothing written); one user per drive; every block read once per open. With a simulated XU1541: a program autostarted from the floppy with no request while bytes moved; a slow drive whose blocks all arrive after retries; a drive that fails every try is given up after two blocks. The fast way and the worker on another CPU: VICE's whole test again with reading ahead and writing behind, the whole disk into memory with nobody asking, a disk opened again (one block), the fast way failing in the middle (the rest comes with `U1`), a drive switched off (also in the middle of the fast way: nothing is sent to it then, the adapter would wait for ever), the status file, a floppy changed while the drive rests (nothing is written to it). Since ADR 0086: only the tracks asked for are read (19 blocks at the open, 21 for a block of track 1, nothing after), the fast way's loop is kept between two tracks, a floppy changed in between is not read from; the menu's six entries pressed by a key script, their messages read from the screen, the real drive picked while the emulated one holds the floppy; F11 pressed while the C64 runs, with another floppy in the drive: VICE takes the new one, its directory track is read, nothing is written to it |

Not covered by any test: the xHCI side of the driver and a real adapter, because QEMU has no
xum1541 or XU1541. The simulated XU1541 behaves as its firmware's source reads, not as measured: only
the owner's adapter can confirm the timing (11.1f).
