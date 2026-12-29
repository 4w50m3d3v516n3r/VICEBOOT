# VICEBOOT

**A PC that boots straight into a Commodore 64.** VICEBOOT is a small operating system for
x86-64 PCs that starts the [VICE](https://vice-emu.sourceforge.io) C64 emulator (x64sc) directly
from a USB stick: no Windows, no Linux, no installation. About two seconds after power-on you see
`READY.` and can type on the PC keyboard as on a C64.

*Deutsche Fassung: [README.de.md](README.de.md)*

![The C64 start screen on VICEBOOT](docs/images/c64-ready.png)

*Two seconds after power-on: the C64 start screen (screenshots from the automated tests, QEMU at
1280×800).*

> **Important: VICEBOOT does not include the Commodore ROMs.** You copy them yourself from the
> free VICE download for Windows onto the stick. That takes about five minutes and is described
> step by step in [step 2](#step-2-copy-the-c64-roms-from-vice-for-windows-onto-the-stick).

## Status

This is an early release (`v0.2.0`). It works on the PCs it was tested on, but many PCs have not
been tried yet.

Works today:

- boots on UEFI PCs and on old-style BIOS PCs (CSM), from a USB stick;
- VICE x64sc in real time with sound (Intel HD Audio), PC keyboard, USB gamepads as joysticks,
  USB mouse as 1351 mouse;
- the settings menu on **F12**, in C64 style: drives, cartridges, joysticks, video, sound,
  machine model, network, snapshots, a file browser that starts programs and disk images;
- settings, snapshots, saved disks, printer output and logs are stored on the stick;
- network over Ethernet (Intel, Realtek, virtio, USB adapters with CDC ECM): WiC64, RS232 over TCP,
  VICE's remote monitor.
  The binary monitor is **on** from the start, so that `cargo c64 run --target` reaches the machine.
  It has no password: anyone in your network can change the C64 and write files on the stick. In a
  network you don't trust, switch it off in F12 → Network → *Binary monitor* (the setting stays).

![The F12 settings menu](docs/images/settings-menu.png)

*The settings menu on F12.*

New and not yet tried with real hardware: your own 1541 floppy drive and its disks on a ZoomFloppy
USB adapter, fast loaders included ([below](#a-real-floppy-drive)). Not yet: other C64 hardware on USB (cartridges), Wi-Fi, USB sound
cards.
Tested machines: [docs/hardware-compat.md](docs/hardware-compat.md).

## What you need

- A 64-bit PC (x86-64) whose firmware can boot from USB. **Secure Boot must be off.**
- A USB stick of at least 256 MB. **Writing VICEBOOT erases everything on it.**
- A Windows PC to prepare the stick (Linux works too, see below).
- An Ethernet cable if you want network features (optional).

## Quick start

1. Download `viceboot-v0.2.0.zip` from the release page and unpack it.
2. Write `viceboot-v0.2.0.img` to the USB stick with [Rufus](https://rufus.ie).
3. Download VICE for Windows and copy its folders `C64` and `DRIVES` into the folder `roms` on
   the stick.
4. Boot the PC from the stick.

The steps in detail:

## Step 1: Write the image to the USB stick

1. Download `viceboot-v0.2.0.zip` from the release page (*Assets*) and unpack it
   (right-click → *Extract All*). It contains `viceboot-v0.2.0.img`.
2. Download Rufus from <https://rufus.ie> (the portable version is fine) and start it.
3. *Device*: select your USB stick. Check the drive letter and size carefully: this drive will
   be erased.
4. *Boot selection*: **SELECT** → `viceboot-v0.2.0.img`. If Rufus asks how to write the image,
   choose **"Write in DD Image mode"**.
5. **START**, confirm the warning, wait until Rufus says *READY*.

Instead of Rufus you can use [balenaEtcher](https://etcher.balena.io) ("Flash from file" → the
`.img` → the stick → "Flash!"). On Linux: `sudo dd if=viceboot-v0.2.0.img of=/dev/sdX bs=4M
conv=fsync status=progress` (`/dev/sdX` is the whole stick, not a partition).

Afterwards Windows shows the stick as a drive named **VICEBOOT**. Open it: you see the folders
`boot`, `EFI`, `roms`, `config`, `disks`, `logs`, `output` and a few text files. The `roms`
folder is still empty.

## Step 2: Copy the C64 ROMs from VICE for Windows onto the stick

A C64 needs three programs from Commodore's ROM chips: the **KERNAL**, **BASIC** and the
**character set**. The 1541 floppy drive needs its own ROM. These files are copyrighted
(Commodore, today Cloanto), so VICEBOOT cannot ship them. VICE for Windows comes with all of
them, and you copy them from there.

1. **Download VICE for Windows.** Open <https://vice-emu.sourceforge.io>, go to *Download* →
   *Binary distributions* → *Windows* and download **VICE 3.10 (64bit GTK3)**: the file
   `GTK3VICE-3.10-win64.zip` (about 47 MB). The SDL2 version (`SDL2VICE-3.10-win64.zip`) works
   just as well.
2. **Unpack it.** Right-click the zip → *Extract All* → *Extract*. You get a folder
   `GTK3VICE-3.10-win64`.
3. **Open that folder.** It contains, among others, the folders `bin`, `C64`, `DRIVES`, `C128`,
   `VIC20` ... You need only **`C64`** and **`DRIVES`**.
4. **Copy both folders into the folder `roms` on the stick.** Select `C64` and `DRIVES`
   (Ctrl-click), *Copy*, open the stick's `roms` folder, *Paste*.
5. **Check:** on the stick you now have

   ```text
   VICEBOOT (stick)
   └── roms
       ├── C64
       │   ├── basic-901226-01.bin
       │   ├── chargen-901225-01.bin
       │   ├── kernal-901227-03.bin
       │   └── ... (more files: palettes, keyboard maps, other ROM versions)
       └── DRIVES
           ├── dos1541-325302-01+901229-05.bin
           ├── dos1541ii-251968-03.bin
           └── ... (other drives)
   ```

6. **Eject the stick safely** (Explorer: right-click the drive → *Eject*), so that Windows finishes
   writing.

Good to know:

- You can copy the whole folder `GTK3VICE-3.10-win64` into `roms` instead: VICEBOOT finds the
  ROMs in sub-folders too. Copying single files also works: the three C64 files and
  `dos1541-325302-01+901229-05.bin` directly into `roms` are enough.
- VICEBOOT recognises the ROMs by their **content** (checksum), not by their name. A file with
  a VICE ROM's name but different content (another revision, a damaged copy) is not used, and
  the start screen names it.
- The other files in these folders (palettes, keyboard maps, ...) are ignored; VICEBOOT has its own.
- Your own ROMs (for example JiffyDOS) work too: put them into `roms\C64` or `roms\DRIVES` and
  select them in F12 → *Machine* → *ROM files*.
- The ROMs are read from the stick at every start. The stick needs no other change.
- Other sources: the VICE source archive `vice-3.10.tar.gz` contains the same files in
  `data/C64` and `data/DRIVES`. Some Linux distributions' VICE packages come **without** ROMs.

**If the ROMs are missing**, VICEBOOT shows a blue screen *VICEBOOT: CANNOT START VICE* that names
the missing files and repeats these steps in English and German. Copy the folders, then start
the PC from the stick again.

![The screen when the ROMs are missing](docs/images/no-roms.png)

## Step 3: Boot the PC from the stick

1. Plug in the stick (and the Ethernet cable if you like) and switch the PC on.
2. Open the boot menu: usually **F12**, **F11**, **F8** or **Esc** right after power-on (it
   depends on the PC). Choose the USB stick (on UEFI PCs the entry starting with *UEFI:*).
3. If the PC refuses: enter the firmware setup (usually **Del** or **F2**) and switch **Secure
   Boot off**. Old PCs without UEFI need *CSM* / *Legacy boot* on.

After about two seconds you see the C64 start screen with `READY.`.

If the PC has no network card that VICEBOOT supports, two lines appear at the bottom for 10 seconds:
*No network card detected: WiC64, RS232/TCP, monitors won't work.* Everything else works normally.

![The notice on a PC without a network card](docs/images/no-network-card.png)

## Using VICEBOOT

| PC key | C64 / VICEBOOT |
|---|---|
| **F12** | settings menu (cursor keys, Return, Esc = back) |
| Esc | RUN/STOP |
| Page Up | RESTORE |
| Left Ctrl | C= (Commodore key) |
| Tab | CTRL |
| Home | CLR/HOME |
| Backspace | INST/DEL |
| F1–F8 | F1–F8 |

The keys work by **position** (the key next to `1` is always the C64 `←`), as C64 games expect.
F12 → *Keyboard* switches to a symbolic mapping (a key types what is printed on it) and between US
and German keyboards. The full table: [docs/keymap.md](docs/keymap.md).

- **Joysticks:** USB gamepads are C64 joysticks; the first one is in control port 2 (most games
  use port 2). F12 → *Joysticks and gamepads* swaps the ports.
- **Your C64 programs:** copy `.d64`, `.prg`, `.t64`, `.crt` ... into the folder `disks` on the
  stick. Start them with F12 → *File browser (autostart)*.
- **Saving:** settings changed in the menu are saved when you close it (F12 → *Save settings*
  saves at once). Snapshots, saved disks and printer output also go to the stick.
- **Switching off:** just switch the PC off. Wait a few seconds after saving something.
- **Network:** with an Ethernet cable VICEBOOT gets an address from your router (DHCP). A fixed
  address can be set in F12 → *Network*.

### A real floppy drive

Your own 1541 and its floppies work in VICEBOOT. You need a USB adapter for Commodore drives: a
**ZoomFloppy**, or a self-built xum1541 or XU1541. Connect the drive to the adapter with its serial
cable, switch the drive on, and plug the adapter into the PC **before** you start the PC from the
stick: VICEBOOT looks for it once, while it starts.

There are two ways to use it. The first is the one for games and demos.

**The real floppy in VICE's drive.** VICE's emulated 1541 does all the work, fast loaders included;
only the disk in it is your real floppy.

1. Put a floppy into the drive and close its door.
2. F12 → *Real floppy drive (USB)* → *Use the floppy in real drive 8*. A message says that drive 8
   now works on your floppy, or what is missing (no adapter, the drive doesn't answer, no disk).
3. Close the menu and type `LOAD"$",8` and then `LIST` for the directory, or `LOAD"*",8,1` and `RUN`
   for the first program, as on a C64.

Good to know:

- **The whole floppy is read into memory while the C64 runs.** You can type and load at once. The
  drive's light is on and its motor runs until all of the floppy is in memory; what the C64 asks
  for comes first. During that time a program may load in short steps (the C64 waits for the
  blocks that are not there yet); afterwards nothing waits for the real drive any more.
- ***How far is it?*** in the same menu tells how many of the floppy's 683 blocks are in memory
  and whether everything the C64 wrote is on the floppy.
- **How long that takes.** An XU1541 with one 1541 (also 1540 and 1541-II) uses a fast transfer:
  about two minutes for a whole floppy, worked out, not yet measured on a real drive. For it the
  1541 must be the **only drive on the cable**. Everything else (a ZoomFloppy, other drives, two
  drives) reads with the drive's own commands. With an XU1541 that is measured: a second a block,
  twelve minutes for a floppy.
- What the C64 saves, renames or deletes is in memory at once and on the real floppy a moment
  later (VICE hands a track over when its drive moves on to another one). **Choose *Let go of it*
  in the same menu before you take the floppy out or switch the PC off:** it waits until
  everything is on the floppy. The drive's light goes out a few seconds later.
- A write-protected floppy stays untouched: the C64 gets `WRITE PROTECT ON`.
- After you change the floppy, choose *Let go of it* and then *Use the floppy in real drive 8*
  again. A floppy you take again is recognised and not read a second time. If you forget it, the
  C64 still sees the old floppy, but nothing is written onto the new one: VICEBOOT looks at the
  floppy before it writes. **The C64 itself does not report that** (its SAVE ends without an
  error); *How far is it?* and *Let go of it* tell you that something did not reach a floppy.
- Blocks the drive can't read count as empty. Copy protections that work with such blocks fail.
- The long way does the same: F12 → *Disk drives* → *Attach disk image to drive 8*, go up (`..`) to
  the top, open `real` and pick `drive8.d64`.
- If loading ends with an error or with garbage: VICEBOOT tries each block three times and gives a
  disk up after two blocks that failed every time. *Let go of it*, check the cable and the floppy,
  and use it again. If the menu then says that the drive doesn't answer, pull the adapter's plug
  out of the PC and put it back in, switch the drive off and on, and start the PC from the stick
  again. The file `logs/kernel.log` on the stick says what happened (lines starting with `real:`
  and `iec`).
- Don't switch the drive off while its light is on.

**The real drive on the C64's bus.** The C64 talks to the real drive itself, byte by byte, as without
an emulator: about as fast as a 1541 without a speeder (not measured yet), and **no fast loaders**.

1. F12 → *Disk drives* → *Drive 8 settings* → *Drive 8 type* → *Real drive*. Close the menu.
2. Type `LOAD"$",8` and then `LIST`: that is the directory of the real disk. `LOAD"NAME",8` and
   `RUN` start a program from it.
3. A program started from the file browser puts its own disk into drive 8, in place of the real
   drive. F12 → *Disk drives* → *Detach disk image from drive 8* brings the real drive back.

For both:

- If `real` is missing, or drive 8 shows the files of the stick's `output` folder instead, VICEBOOT
  found no adapter: check F12 → *System info* → *Hardware and drivers* for a line starting with
  `iec:`.
- **How far this is tested:** with simulated adapters, in every test run. With a real XU1541 and a
  1541: a game loaded from the real floppy, at a second a block. The fast transfer and the reading
  in the background are new since then and no real adapter has confirmed them yet. A real
  ZoomFloppy has not been tried at all. All details:
  [docs/protocols/iec-bridge.md](docs/protocols/iec-bridge.md).

### The folders on the stick

| Folder | What's in it |
|---|---|
| `roms` | the Commodore ROMs you copied (step 2) |
| `disks` | your C64 files; disks and files the C64 saves |
| `config` | settings (`vice\.config\vice\vicerc`, `network.conf`), snapshots |
| `logs` | `vice.log`, `kernel.log`, `crash.txt` (please send them with a bug report) |
| `output` | printer output |
| `boot`, `EFI` | the system itself: **don't change** |

## When something doesn't work

- **Blue screen "CANNOT START VICE":** the ROMs are missing or damaged. See
  [step 2](#step-2-copy-the-c64-roms-from-vice-for-windows-onto-the-stick).
- **The PC doesn't start from the stick:** Secure Boot must be off; pick the stick in the boot
  menu; try the other entry (UEFI / non-UEFI) of the same stick.
- **Black screen:** after 8 seconds VICEBOOT shows a blue screen "boot stalled" with details; take a
  photo. The release also contains `viceboot-v0.2.0-debug.zip`: the same system, but it shows its
  log on screen while starting. Write that image the same way (and copy the ROMs again).

  ![The debug image's start log](docs/images/debug-log.png)

- **Bug reports:** the files in `logs` on the stick, the PC model and a photo of the screen help
  most.

More details for real PCs: [docs/usb-stick.md](docs/usb-stick.md).

## Writing your own C64 programs: the SDK

Every release also brings the **C64 SDK for Rust**: write programs, games and demos for the C64 in
Rust, build them with one command, and start them in VICE on your PC or on a VICEBOOT machine over
the network (`cargo c64 run --target <its address>`).

1. Install **Rust** from [rustup.rs](https://rustup.rs). On Windows its installer offers
   Microsoft's C++ build tools, which Rust needs there: say yes.
2. Download the SDK's installer from the release page and start it:
   - Windows: `c64-sdk-<version>-windows-setup.exe` (a double click). Windows may warn that the
     program is unknown: *More info* → *Run anyway*. It installs for you alone, without
     administrator rights, into `%LOCALAPPDATA%\Programs\c64-sdk`, and is under *Installed apps*
     to remove it again.
   - Linux: `chmod +x c64-sdk-<version>-linux-setup`, then `./c64-sdk-<version>-linux-setup`. It
     installs into `~/.local/share/c64-sdk`, with `cargo-c64` in `~/.local/bin`.

   It offers to fetch the compiler for the C64 at once (about 700 MB, once) and builds a small
   program to show that everything works.
3. In a new terminal:

   ```sh
   cargo c64 new my-game --template game
   cd my-game
   cargo c64 run
   ```

The introduction, with pictures of the four templates, is `c64-rs/README.md` in the installed
folder; the documentation, in English and German, is `doc/index.html` there.

## Building from source

VICEBOOT is built on Windows 11 with WSL2 (Ubuntu 24.04): [SETUP.md](SETUP.md). Put the ROM
files into `roms/` (see [roms/README.md](roms/README.md)) for development images, then
`cargo xtask build`. `cargo xtask release v0.2.0` makes the release images **without** ROMs, and
`cargo xtask test qemu` runs the test suite. Design decisions are in [docs/adr/](docs/adr/),
progress in [PROGRESS.md](PROGRESS.md).

## License

VICEBOOT is free software under the GNU General Public License, version 2 or later
([LICENSE](LICENSE)). It contains VICE (GPL-2.0-or-later) and other free software; their licenses
are in `THIRD-PARTY-NOTICES.txt` on the stick.

The Commodore 64 ROMs are **not** part of VICEBOOT and are not covered by its license. They are
copyrighted by their owners (Commodore, today Cloanto). VICEBOOT only reads the files you copied
onto your own stick.

Commodore and Commodore 64 are trademarks of their respective owners. VICEBOOT is not affiliated
with them or with the VICE team.
