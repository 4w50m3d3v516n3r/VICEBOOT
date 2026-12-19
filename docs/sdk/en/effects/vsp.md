# VSP: the screen begins further on, and nothing moves

[`c64::fx::vsp`] · code: [`c64-rs/c64-fx/asm/vsp.s`](../../../../c64-rs/c64-fx/asm/vsp.s) · test: `c64rs-fx_vsp`, picture test `fx_vsp` · decision: [ADR 0066](../../../adr/0066-vsp-agsp.md) ·
with crunch and gap: [AGSP](agsp.md)

![The picture test `fx_vsp`: the screen begins further on](../../../../c64-rs/tests/examples/fx_vsp.png)

## What you see

The whole screen moves sideways by whole characters: every row slides to the left, what falls off its left end
comes in at the right end of the row above, and the colours move with the characters. To scroll a screen by one
character the usual way, a program copies 1000 bytes of characters and 1000 of colours: about 20,000 cycles, a
whole picture's time. VSP copies **nothing**. It tells the VIC-II to begin its screen `chars` characters further on
in memory, in one write to `$D011`, landed in the right one of 40 cycles. This is "Variable Screen Position", the
trick behind some of the fastest scrolling games of the C64.

It also has a dark side, which this page explains in full: on some C64s it corrupts memory.

## The trick: DMA delay

Christian Bauer's article on the VIC-II calls it "DMA delay" (section 3.14.6). Recall how the VIC begins a row of
text (see [FLD](fld.md) for the full table): in a *bad line*, a line whose lowest three bits equal YSCROLL, the VIC
goes into display state, asks the processor for the bus in cycle 11, and reads the row's 40 characters in cycles 14
to 53, counting each one in its counter `VC`. At the end of the row, when its row counter `RC` is 7, the next row
begins at `VCBASE = VC`.

Now make a line a bad line **in the middle**: the VIC is idle, and in cycle 14 + k YSCROLL suddenly fits.

- The VIC goes into display state at once and asks for the bus. From then on it reads characters, to cycle 53 as
  always, but it began late: only 40 − k reads, and `VC` counts only 40 − k.
- It did not set `RC` to 0 (that happens in cycle 13 only), so `RC` is still 7 from the last row. In cycle 58
  the row is over, and `VCBASE` takes `VC`.

The next row begins 40 − k characters further on, and every row after it, too. The screen has moved; not a byte
was copied.

Our routine does it in the line just above the first row (47 + YSCROLL, 50 with the usual 3), which is never a
visible row: it shows black (the routine writes an invalid mode, ECM and bitmap at once, in its cycle 2, and puts
the old mode back in cycle 59). The first row then begins as an ordinary bad line one line later, at the new
place.

**Measured in VICE** on PAL, NTSC and old NTSC, with the write moved one cycle at a time (all 25 rows checked
character by character against the expected place in memory, including the wrap after character 1023):

| the write of `$D011` lands in our cycle | the screen begins at character |
|---|---|
| 13 and earlier | (an ordinary bad line: nothing moves) |
| 14 | 39 |
| 14 + k | 39 − k |
| 52 | 1 |
| 53 | 0 (the VIC goes into display state, but too late to read anything) |
| 54 and later | no effect |

So `fx::vsp(chars)` writes in cycle 53 − chars. A slide (a run of `cmp #$c9`, entered as far from its end as
needed) gets it there to the cycle; after the write, the processor waits for the bus until cycle 54, whatever
`chars` was (measured: our routine's next instruction always starts in cycle 54).

## The dark side: VSP can corrupt memory

For two decades sceners whispered that VSP "crashes some machines". In 2013 Linus Åkesson found out why
([Safe VSP](https://linusakesson.net/scene/safevsp/index.php)):

- While the VIC is idle, it fetches from address `$3FFF` of its bank: all its address lines are high, the
  low byte is `$FF`.
- When the line suddenly becomes a bad line, the VIC switches to the address of a character. The DRAM takes the
  low byte of an address as its row. If it changes from `$FF` to a value ending in `111` just as the DRAM latches
  the row (RAS), bits 3 to 7 are caught half-way, metastable, and the DRAM **opens several rows at once**: rows
  whose addresses end in `111`.
- When the rows close again, each stores back whatever the sense amplifiers held: bits of one row land in
  another.

The result: **in each page of RAM, the bytes at `$xx07`, `$xx0F`, `$xx17`, ... `$xxFF`** (the "fragile" bytes,
32 per page) can take bits from each other. Other bytes are never touched. It is not the refresh, and choosing
another VIC bank doesn't protect anything: all of RAM is at risk.

Whether it happens depends on the machine: its VIC revision, its RAM chips, its temperature, and even the phase of
its colour clock, which is set anew at each power-on. Åkesson: "on many machines the critical situation simply
doesn't occur". On others it happens often. VSP Lab (lft, 2013, [csdb 120810](https://csdb.dk/release/?id=120810))
measures a machine for an hour; its users report rare errors that differ from machine to machine and from power-on
to power-on.

### Seen in VICE

VICE emulates this (`vicii_handle_vsp_bug` in `vice/src/viciisc/`), if started with **`-VICIIvspbug`**. It picks,
per power-on, which "channels" (old YSCROLL xor new, 0 to 7) are safe on this machine,
logs the first 100 VSP lines, and corrupts fragile bits on the unsafe channels. Our routine switches YSCROLL from
3 to 2 (`3 xor 2 = 1`: channel 1); VICE logs `fx::vsp(13)` as `VSP Bug: Line: 2/50  Cycle: 41  Channel: 1`
(VICE counts the cycles of a line from 1: its 41 is our 40 = 53 − 13).

We ran the picture test with `-VICIIvspbug` on six emulated machines (`-seed 1` to `6`). Where channel 1 was safe
(four machines), it ran without a fault as long as VICE logged (100 VSP lines). **On the other two, the corruption hit the program: VSP stopped after 6 and
after 22 pictures**, and the screen showed character 0 at the top again.

To see it yourself: start a program that uses `fx::vsp` in VICE's x64sc with `-VICIIvspbug -seed 2` and watch
VICE's log: it names each VSP line and whether its channel is risky (`*`); the corruption itself it doesn't log. Seeds 2 and 5 were the failing machines in our VICE;
another VICE version may pick other channels for them.

### How demos protect themselves

Åkesson's paper gives the ways, all of them about the fragile bytes, since nothing else can be hit:

1. **Make every fragile byte of a page equal** (to each other): then a bit taken from another fragile byte is the
   same bit. Code can be laid out so that `$xx07`, `$xx0F` ... all hold the same opcode, for example `$EA` (`nop`).
2. **Skip them**: put `$80` (a 2-byte `nop #imm` on the 6510) before them, so that the code never depends on them.
3. **Keep nothing of worth there**, or keep a safe copy and restore it.

The SDK does none of these for you: compiled Rust code and its data lie everywhere. So `fx::vsp` and `fx::agsp`
are for **demos**, where a rare glitch on a rare machine is a known risk of the art form. A program whose data
must survive (a game's save, a word processor) should not use them, or should keep its data away from the fragile
addresses and check it.

There is one more possible protection, which we have *not* tried: the channel. The routine could switch YSCROLL
with other bits (from 6 to 2, say: channel 4) by writing another value before the trigger, and a machine measured
with VSP Lab could be told its safe channels. Nothing in the sources shows that a channel is safe for good on a
real machine, so this stays an idea.

## What it costs, what it needs

| | `fx::vsp` |
|---|---|
| processor time | from line 40 (8 lines before 48) to the VSP line, 50 with YSCROLL 3 |
| exact cycle | yes; `irq::start_stable_timer` (`Copper::start` starts it) |
| sprites | none in lines 40 to the VSP line |
| YSCROLL | 1 to 7 (0: no line above the first row, the entry does nothing); left as it was |
| late pictures | `fx::vsp_late()` counts pictures in which the interrupt came too late (they show without VSP) |

## PAL and NTSC

Bad lines and their cycles are the same on all three machines; only the line is longer (63, 64, 65 cycles), and
the routine waits for its line's start with the stable timer, which knows. The table above was measured on all
three.

## Try it

- The picture test `fx_vsp`: a screen whose 1024 bytes hold the characters 0 to 39 again and again; with
  `fx::vsp(13)` every row begins with M, the 14th, and the colours move along.
- [AGSP](agsp.md) and its example `wander`: VSP together with crunch and gap, to begin the screen anywhere.
