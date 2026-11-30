# roms/ (git-ignored except this file)

ROM images are copyrighted (Commodore, today Cloanto) and are **never committed**.
`cargo xtask build` takes them from here and puts them on the image's `/roms`.

Expected files (names as used by VICE 3.10):

| File | ROM | Source |
|---|---|---|
| `kernal-901227-03.bin` | C64 KERNAL rev. 3 | `vice/data/C64/` or assembled from `c64-rom-src/` |
| `basic-901226-01.bin` | C64 BASIC V2 | `vice/data/C64/` or assembled from `c64-rom-src/` |
| `chargen-901225-01.bin` | C64 character generator | `vice/data/C64/` |
| `dos1541-325302-01+901229-05.bin` | 1541 DOS (VICE default) | `vice/data/DRIVES/` |
| `dos1541ii-251968-03.bin` | 1541-II DOS | `vice/data/DRIVES/` or assembled from `1541-rom-src/` |

The build checks every file against the known checksums of the original Commodore
revisions (the list goes into `docs/resources.md` in Phase 0).
