# ADR 0075: Step 2's acceptance: three projects, a second drive over the network, checks a machine can make

Status: accepted (2026-12-16)

## The question

SPEC §6 ends Step 2 with: "a demo (stable raster + multiplexer + open borders + FLI picture loaded with an IRQ
loader + music), a game skeleton, and the 2-drive business demo app all build with one command each, deploy over
the network to VICEBOOT [...], and run." ADR 0036 put the network part into QEMU (automated) plus one run on the
owner's real PC; VirtualBox is not required. How are the three made, how does a program that needs two drives
get its second disk over the network, and what shows automatically that each one runs?

## Decision

### Three projects as a user makes them

`acceptance/demo`, `acceptance/game`, `acceptance/shop`: ordinary `cargo c64` projects (as `cargo c64 new` makes
them, with a path dependency on `c64-rs/c64`), each built with one `cargo c64 build` and started with one
`cargo c64 run [--target <address>]`. Everything they need is in their `Cargo.toml`.

- **demo** (`c64::demo`, ADR 0074), three parts on the music's clock: a stable copper bar, eight balls through the
  opened upper and lower borders and a stable colour scroll; the aurora FLI picture, loaded with the IRQ loader
  while the first part runs; 32 balls on 8 sprites (the multiplexer) above a bar, the side borders open below.
  The tune is aurora's, built for $B800 (`tools/make_sid.py`).
- **game** ("Skyward"): the skeleton of an action game: title with a tune, a computer pilot when nobody presses
  fire (the arcades' attract mode), the game (scrolling tile map with a panel, ship, two shots, saucers in
  waves, collisions by boxes and by the map's tiles, lives, score, effects), game over with the best score.
- **shop**: c64-ui's example `shop` as a project of its own: one database on two drives, records in 8, indexes in
  9.

### What `cargo c64` learnt for them

- A file's **`part = [from, to]`**: only these bytes of a file go on the disk (the aurora picture as two files: its
  dots go straight to $E000, the rest into memory the program claims).
- **`small = true`** in `[package.metadata.c64]`: always built as with `--small` (the demo is 32 KB with it; with the
  texts of error messages about 50 KB, 4,689 bytes more than fit below its stack and the picture at $C000).
- A file's **`drive = 9`** and **`[[package.metadata.c64.disks]]`** (`drive`, `disk-name`, `disk-id`): disks for
  drives 9 to 11, also empty ones. `cargo c64 build --d64` writes `<name>-9.d64` beside `<name>.d64`.
- **`cargo c64 run` sends the program straight into memory and the disks into their drives** (before: the disk,
  loaded with the KERNAL: 32 to 48 KB take 80 to 120 seconds at the C64's speed). `--d64` still loads from drive 8,
  as on a C64. In VICE on the PC: `-autostartprgmode 1` (otherwise VICE may put the program on a disk of its own in
  drive 8) and `-drive9type 1541 -drive9truedrive -9 <disk>`.

### Two VICE patches

- **0005 `ATTACH_IMAGE` (0xdf)** for the binary monitor: unit, then the image. As 0004's `AUTOSTART_IMAGE` it
  writes the image into a temporary file of its own (one for each unit, removed when the next comes) and calls
  `file_system_attach_disk`. The drive is switched on before with the monitor's existing `RESOURCE_SET`
  (`Drive9Type` = 1541). Alternatives: extending 0004 with a unit (changes a command others may already use);
  the text monitor's `attach` (needs a file on the VICEBOOT machine); a disk image with two programs' files in
  one drive (not what the app is about).
- **0006 `DISPLAY_GET`**: VICE 3.10 allocates 4 bytes too few for its answer (it forgets the 4 bytes of the
  buffer's length): it writes 4 bytes behind the end of the allocated memory and leaves the picture's last 4 dots
  out. Found when the shop's check read the first picture. The client accepts the short answer of an unpatched
  VICE (the 4 dots are bottom border).

### Two changes in `c64-fx`

- **`Fli::without_dots(head)`**: a picture whose dots the program (the loader) has put at $E000 itself; only the
  head (9,474 or 8,194 bytes) has to be in memory.
- **`Fli::show` copies a page at a time**: one 8 KB copy blocked interrupts for 2.6 pictures, and the music
  stumbled. Now interrupts wait at most 4,100 cycles; the whole copy takes 430,000 cycles instead of 334,000
  (once per picture, while the screen is dark). Test `fx_fli_irq` (three machines): an interrupt in each picture
  while `show` copies; with the old copy 5 to 7 of 16 to 20 (positive control, run once).

### The checks (`xtask/src/acceptance.rs`)

The same function runs against our x64sc on the PC (`c64rs-acceptance-linux`) and against a whole VICEBOOT
machine in QEMU, over its network card (`c64rs-acceptance-viceboot-bios`). Each project is built with
`cargo c64 build` and sent with `cargo c64 run --target`; then, through the binary monitor:

- demo: part 1's text, then part 3's text (it comes only after 2,200 moments of the music and after the picture
  came from the disk; if loading fails, the demo stops), then all eight sprites on and moving.
- game: the title (read from the screen the VIC shows: $DD00 and $D018), the computer pilot's panel, a score other
  than 0, then fire (a joystick the monitor can move, `JoyPort2Device` 37) starts a game with 3 lives.
- shop: the picture inside the borders (`DISPLAY_GET`) equal to `acceptance/shop/articles.png`, compared by colour
  numbers, not by colours (another VICE may have another palette). The picture only comes after the database put
  its first records on both drives; with drive 9 missing, the shop says so in a window.

Not checked automatically: what the music sounds like, and the pictures of demo and game while they move (the
picture tests of their effects cover those). Looked at by hand: pictures of all three parts of the demo and of the
game (title, computer pilot, score 700); the lateness counters of the FLI entry and the multiplexer stayed 0 in
part 3 with the music playing (read from memory, debug code since removed).

## Consequences

- VICEBOOT images built from now on can receive disks for drives 8 to 11; v0.1.0 can't (the error says so).
- A real PC: the owner runs `cargo c64 run --target <its address>` for the three once (ADR 0036).
- `cargo c64 test --target` still starts a test program's disk with `AUTOSTART_IMAGE` (unchanged); its other
  drives get their disks the new way.
