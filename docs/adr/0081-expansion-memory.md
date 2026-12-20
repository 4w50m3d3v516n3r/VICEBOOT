# ADR 0081: expansion memory (REU and GeoRAM) as one crate, `c64-expansion`, used by the UIs, overlays and a RAM disk

Status: accepted, 2026-12-20. Owner: "we need bank switching for memory expansions for REUs and GeoRAM. Especially
the GUI functions should be able to map to bank switching. But not only bank switching. We need then a RAM Disk
implementation as well." Asked how the UIs should use an expansion, the owner chose all four:
- what windows cover is saved there;
- panels are kept ready there;
- lists take their data from there;
- code overlays.

The RAM disk has its own ADR (0083), and so does the terminal look of the UI (0082).

## The hardware, in short (sources: docs/resources.md, "Expansion memory"; VICE's `reu.c` and `georam.c`)

**REU** (Commodore 1700: 128 KB, 1764: 256 KB, 1750: 512 KB; clones and the Ultimate up to 16 MB):
- Registers at `$DF00`–`$DF0A`, mirrored every `$20` bytes in `$DF00`–`$DFFF`.
- A DMA controller copies between the C64's memory and its own: C64 → REU, REU → C64, swap, or compare.
- It moves one byte per cycle while the processor waits (the VIC still takes its cycles).
- Status at `$DF00`: bit 4 only says 64K or 256K chips. The size must be found by trying.
- Addresses: 16 bits plus a bank in `$DF06`. A 1764 has no memory in banks 4–7. Everything wraps at 512 KB, except
  the 1700 (128 KB) and the large ones, which wrap at their size.
- DMA reads what the processor would read: for RAM under a ROM, the ROM must be switched off. For RAM under the I/O
  chips the REU's registers vanish too: then the transfer starts with a write to `$FF00` (bit 4 of the command clear).

**GeoRAM** (512 KB; clones up to 4 MB):
- One 256-byte page of it appears at `$DE00`–`$DEFF`.
- `$DFFE` selects the page in a 16 KB block (0–63), `$DFFF` the block. Both are write-only, and wrap at the size.
- No DMA: the processor copies, about 8 to 10 cycles a byte.
- This is real bank switching: code can even run in the window.

## Decision

A new crate `c64-expansion`, in `c64` as `c64::expansion` and in the prelude. One API for both kinds; where they differ
(DMA, the window), the documentation says what each costs.

### Finding it

`expansion::find() -> Option<Expansion>`:
- An REU first: `$DF02`–`$DF05` keep what is written into them.
- Then a GeoRAM: a page keeps two patterns that the open bus can't.
- The size, by bank (REU, 64 KB) or block (GeoRAM, 16 KB):
  - write each bank's number into its first byte, from the highest down;
  - read them back from the lowest up;
  - the first one that doesn't read back is the end.
  - This works for wrapping (1700, 1750), for banks without memory (1764) and for 16 MB.
- **Contents are kept.** The bytes the test writes are read first and put back afterwards, so a RAM disk survives a
  program that only looks.
- Interrupts are off for the few milliseconds of the test.
- `find` is cheap to call again: the result is kept.

### Claiming memory, by name

Several users share one expansion: the UI, a RAM disk, overlays, the program itself.
- The first page of the expansion holds a small catalogue: a signature `C64RS`, then up to 15 entries of name
  (8 bytes), start and length.
- `Expansion::claim(name, len) -> Result<Region, Full>` gives the same `Region` to everyone who asks with that name,
  after a reset too, as long as the power stays on.
- `release(name)` gives it back. Without a catalogue (new or overwritten memory) a fresh one is made.
- Regions are aligned to 256 bytes: one GeoRAM page, the unit of a RAM disk block.

### Moving bytes

A `Region` has offsets from 0, checked against its length. Each method exists once and works for both kinds:
- `read(at, &mut [u8])`, `write(at, &[u8])`;
- `read_ram(at, address, len)`, `write_ram(at, address, len)`: for C64 memory given by its address, including RAM under
  the ROMs and the I/O chips, which the UIs' pictures use;
- `swap(at, address, len)`: native on an REU, in steps of a page on a GeoRAM;
- `fill(at, len, value)`;
- `compare(at, address, len)`.

The inner loops are hand-written 6502 with cycle counts:
- REU: set up the registers, then trigger (direct, or through `$FF00` for RAM under I/O, with interrupts off).
- GeoRAM: unrolled page copies.

Speeds are measured in the tests and written into the docs, not estimated.

### Bank switching

`Banks`: a window of N × 256 bytes in C64 memory, showing one of many equal parts of a region.
- `show(n)` writes the current part back (only if it was marked changed) and fetches part n.
- On an REU that is one DMA each way.
- On a GeoRAM with a window of one page, `Banks::page()` maps the page itself at `$DE00`, with nothing copied: real
  bank switching.

This is the building block of the UI layers, of lists from the expansion and of overlays.

### In the UIs (both looks, ADR 0082)

- **What windows cover.** With an expansion, every menu, box and panel saves what it covers there.
  - Depth: up to 16 instead of one 3 KB layer at `$D400`.
  - Putting a whole 80-column screen back (9,000 bytes) takes about 9,000 cycles with an REU, half a picture.
  - Without an expansion everything works as today.
- **Panels kept ready.** `ui.keep() -> Kept` stores the whole screen, and `ui.show(&kept)` brings it back:
  switching between prepared panels at the speed of the REU.
- **Data for lists.** `expansion::Records<T>`: fixed-size records in a region, appended, read and changed by number.
  `browse` accepts them as well as a database table, so a list of thousands of rows costs no C64 memory.
- **Code overlays.**
  - `cargo c64 build` puts functions marked `#[c64::overlay(n)]` into sections linked at one shared address, and
    writes each overlay as a file on the disk.
  - `expansion::overlays::load()` reads them into the expansion once, at the start.
  - A call through `overlay!(n, f)` copies overlay n in first if it isn't there: with an REU, 4 KB in about 4,000
    cycles.
  - The link-script work in `cargo-c64` is the largest part; it comes last.

### Testing

- The c64rs runner starts x64sc with an expansion chosen by the program's name:
  - `expansion_reu*`: `-reu -reusize` 512, with `_128`, `_256` and `_16m` variants;
  - `expansion_georam*`: `-georam -georamsize` 512, with a `_4m` variant;
  - other programs: none.
- A test with no expansion checks that `find()` says `None`, and that the UIs still work without one.

## Alternatives

- **Two crates, `c64-reu` and `c64-georam`.** Every user (UI, RAM disk, overlays) would then need both, with an
  `enum` of its own. Rejected: one API, documented per kind where they differ.
- **Detecting by the REU's SIZE bit.** It only tells the kind of chips, not the size; a 1764 and a 1750 look the
  same. Rejected.
- **No catalogue: whoever uses the expansion owns all of it.** Then the UI's layers would overwrite a RAM disk.
  Rejected.
- **Supporting other expansions** (SuperCPU, Ramlink, EasyFlash RAM). Out of scope; the `Kind` enum leaves room.

## Addendum 1 (2026-12-20): as built, and measured

Names changed while writing it, to the REU's own words:
- `Region::stash(at, address, len)` (C64 → expansion), `fetch` (expansion → C64), `swap`, `verify`, `fill`, `write`
  and `read` for slices, `stash_io`/`fetch_io` for the colour RAM and other I/O, `part` for a piece of a region,
  `window(page)` for a GeoRAM's page in place.
- `Banks::switch(n)`, `shown`, `changed`, `keep`; a GeoRAM page in place is `Region::window`, not `Banks::page`.

The 6502 parts (`asm/move.s`): the GeoRAM copy loops (14 cycles a byte, 24 under the chips, 15 when a page is crossed),
the swap and compare loops, switching `$01`, and the REU trigger through `$FF00`. The REU's registers are written in
Rust.

Measured, 4 KB at a time, screen off (`expansion_reu`, `expansion_georam`, test `speed`):

| | to start | stash, fetch | under the chips | swap | verify | fill |
|---|---|---|---|---|---|---|
| REU | 720 cycles | 1.1 a byte | 1.1 | 2.2 | 1.1 | 1.3 |
| GeoRAM | 1,460 cycles | 15.8 a byte | 26 | 29 | 16.8 | 11.2 |

So an 80-column screen of 9,000 bytes comes back from an REU in about 10,000 cycles, half a picture, and an overlay of
4 KB in about 5,000. The start was 1,230 cycles for an REU until a rare case moved into a `#[cold]` function
(docs/c64-notes.md); the rest of it is mostly Rust checking the range and computing the place, and can go to assembly
if a UI needs it faster.
