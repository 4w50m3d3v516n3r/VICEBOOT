# ADR 0035: ROMs from the stick; release images without ROMs

Status: accepted, 2026-12-11 (owner: "create a release and the required readme.md in English and
German. It is of utmost importance to show the user how to get the ROMs from VICE for Windows and
use them within their image").

## Context

Until now every image carried the Commodore ROMs from `roms/` in its ramdisk (`/vice/C64`,
`/vice/DRIVES`), and the docs said "never publish the images" (ADR 0004). A public release must not
contain the ROMs (copyright: Commodore, today Cloanto). The user has to add them, so the user needs
a way that works without our build tools, ideally on Windows, where most users prepare the stick.

VICE for Windows (`GTK3VICE-3.10-win64.zip`, `SDL2VICE-3.10-win64.zip` from the VICE project on
SourceForge) contains the ROMs: `make-bindist_win32.sh` copies VICE's `data/` folders, ROMs
included, next to `bin\` (`GTK3VICE-3.10-win64\C64`, `...\DRIVES`, `...\C128` ...). The
VICEBOOT stick written from the MBR image (ADR 0022) is a FAT32 drive Windows shows.

## Decision

1. **The kernel loads the ROMs from the folder `roms` on the stick** (`kernel/src/romset.rs`),
   before VICE starts. It walks `roms` (3 levels deep, at most 2000 files and 4 MiB of ROMs; files
   first, then `C64`/`DRIVES`, then other folders) and copies each recognised file under VICE's
   name into a RAM filesystem `/romset` (`C64`, `DRIVES`). VICE gets
   `-directory /vice:/romset`: its own data (and a development image's built-in ROMs) first,
   then the stick's.
2. **Recognised by content** (`shared/romset`: name, size and SHA-1 of the 24 ROMs VICE 3.10
   ships for x64sc, `C64` and `DRIVES`). Rules:
   - a file whose SHA-1 is a VICE ROM's is that ROM, under any name and in any folder;
   - in `roms`, `roms\C64` and `roms\DRIVES` only: a file with a VICE ROM's name but other
     content is **damaged** (not used, reported on screen and in the log); another `.bin` there is
     used as it is (own ROMs such as JiffyDOS, selectable in the menu);
   - everything else is ignored. A whole VICE folder copied into `roms` also has `C128`, `PLUS4`,
     `VIC20` ...: their `kernal-*.bin` and `basic-*.bin` are not C64 ROMs (host test
     `a_whole_vice_folder_gives_exactly_the_c64_and_drive_roms`).
3. **Without the three C64 ROMs VICE does not start**: a message screen names the missing (and
   damaged) files and gives the three steps in English and German, pointing to `README.txt` /
   `LIESMICH.txt` on the stick; the kernel log with its `roms:` lines is saved to the stick. A
   missing 1541 ROM is only logged (VICE runs; disk drives don't).
4. **`cargo xtask release <version>`** (`xtask/src/release.rs`) makes the release:
   - a ramdisk with VICE and its non-ROM data only (no ROMs, no test programs, no reference
     frames);
   - the MBR image and the debug MBR image, with `README.txt`, `LIESMICH.txt`, `LICENSE.txt`,
     `THIRD-PARTY-NOTICES.txt` (every licence text of what is in the image: VICE, Limine,
     musl, libc++/libc++abi/libunwind, zlib, curl, Mbed TLS, smoltcp and the kernel's crates from
     `cargo tree`), `VERSION.txt` and `roms\LIES-MICH_READ-ME.txt` on the stick's partition;
   - each image is searched for 32-byte pieces (three per ROM, from inside, at least 16 different
     byte values) of every ROM in `vice/data` and `roms/`; one hit stops the release. The guard has
     its own tests (finds a ROM, and a third of one, at odd offsets; passes $00/$FF runs);
   - zips with `README.md` / `README.de.md`, and `SHA256SUMS`, in `out/release/<version>/`.
5. **README.md / README.de.md** at the repository root (on the stick as `README.txt` /
   `LIESMICH.txt`) explain the ROM step in detail: download, unpack, copy `C64` and `DRIVES` into
   `roms`, check, eject.
6. Development images (`cargo xtask build`, the test suites) still carry the ROMs from `roms/`;
   they stay unpublished.

## Alternatives

- **Users build their own image** with `cargo xtask build`: needs WSL2, Rust and the whole
  toolchain. Not for C64 users.
- **A Windows tool that patches the ROMs into the image** before writing: one more program to
  write, sign and trust; it would also have to understand FAT32 in an image file. Copying two
  folders in Explorer needs nothing.
- **Only loose files `roms\kernal-901227-03.bin` ...**: users would have to pick four files out of
  ~100. Copying the two folders is one action; loose files still work.
- **Recognising by name only**: a wrong revision or a damaged copy would start VICE with a broken
  KERNAL, and the user would not know why. By content, the screen names the file.
- **Reading the ROMs straight from the FAT partition** (`-directory /vice:/vol/boot/roms`): VICE
  would see the user's folder structure (it looks in `<dir>/C64` and `<dir>/DRIVES` only), wrong
  names and damaged files. The copy into `/romset` costs ~400 KiB of RAM and a few milliseconds.

## Consequences

- Release images are publishable (checked at every release). The ROMs come only from the user's
  own copy of VICE.
- The stick must be FAT32 with a `roms` folder: true for the MBR image (Windows shows it). The GPT
  image has no drive letter in Windows; the ISO is read-only. Both are not part of the release.
- Tests: `release-noroms-uefi` (message screen, saved log, files on the stick),
  `release-damaged-uefi` (one flipped bit in the KERNAL is named), `release-vicewin-usb-uefi` (the
  `C64` and `DRIVES` folders as the README says, from a USB stick: all 24 ROMs, the screen as x64sc
  on Linux), `release-wholefolder-bios` (the whole VICE folder copied).
- The `fs.roms:` log line now counts built-in and stick ROMs (it listed a `/roms` folder that no
  longer existed).
