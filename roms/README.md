# roms/ (git-ignored except this file)

ROM images are copyrighted (Commodore, today Cloanto) and are **never committed**.
`cargo xtask build` and the test suites take them from here and put them into the image's
ramdisk (`/vice/C64`, `/vice/DRIVES`): **development images, never publish them.**

Release images (`cargo xtask release <version>`) carry no ROMs. Their users copy the `C64` and
`DRIVES` folders of VICE for Windows into the folder `roms` **on the stick**, and the kernel
loads them from there (ADR 0035, `README.md` step 2). That works with development images too: ROMs
on the stick come after the built-in ones.

Expected files (names as used by VICE 3.10):

| File | ROM | Source |
|---|---|---|
| `kernal-901227-03.bin` | C64 KERNAL rev. 3 | `vice/data/C64/` or assembled from `c64-rom-src/` |
| `basic-901226-01.bin` | C64 BASIC V2 | `vice/data/C64/` or assembled from `c64-rom-src/` |
| `chargen-901225-01.bin` | C64 character generator | `vice/data/C64/` |
| `dos1541-325302-01+901229-05.bin` | 1541 DOS (VICE default) | `vice/data/DRIVES/` |
| `dos1541ii-251968-03.bin` | 1541-II DOS | `vice/data/DRIVES/` or assembled from `1541-rom-src/` |
| `dos1540-325302+3-01.bin` | 1540 DOS | `vice/data/DRIVES/` |
| `dos1570-315090-01.bin` | 1570 DOS | `vice/data/DRIVES/` |
| `dos1571-310654-05.bin` | 1571 DOS | `vice/data/DRIVES/` |
| `dos1581-318045-02.bin` | 1581 DOS | `vice/data/DRIVES/` |
| `dos2031-901484-03+05.bin` | 2031 (IEEE-488) | `vice/data/DRIVES/` |
| `dos2040-901468-06+07.bin`, `dos3040-901468-11-13.bin`, `dos4040-901468-14-16.bin` | 2040/3040/4040 | `vice/data/DRIVES/` |
| `dos1001-901887+8-01.bin` | 1001/8050/8250 | `vice/data/DRIVES/` |
| `dos9000-300516+7-revC.bin` | D9090/9060 | `vice/data/DRIVES/` |

The drive ROMs after the 1541-II were added on 2026-12-02 (owner approval) so that every
drive type VICE emulates for the C64 can be selected. Not shipped by VICE, so not available:
CMD FD-2000/FD-4000 and CMD HD (`dos2000`, `dos4000`, `dosCMDHD`), the parallel-cable DOS
variants (SpeedDOS, Dolphin DOS, ProfDOS…), JiffyDOS. They work once their files are put
here (owner's own copies). 1551 (Plus/4) and 1571CR (C128) are not needed by x64sc.

The names, sizes and SHA-1 checksums of these files (VICE 3.10) are in `shared/romset`; the
kernel recognises the ROMs on the stick by them.
