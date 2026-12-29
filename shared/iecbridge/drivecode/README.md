# Code that runs in the 1541 (Phase 11.1f, ADR 0085)

Two small 6502 programs that VICEBOOT loads into a real 1541's memory to read its blocks quickly
through an XU1541:

| File | In the drive at | What it does |
|---|---|---|
| `s2.a65` | `$0700` | moves bytes two bits at a time, each pair confirmed by the other side: DATA carries the bit, the PC clocks with ATN, the drive answers with CLK. Nothing depends on time, so a USB adapter that is slow or interrupted loses nothing |
| `turboread1541.a65` | `$0500` | waits for a track and a sector, reads the block with the ROM's own routine (copied to `$0400`), sends a status byte and the 256 bytes; track 0 ends it |

Both files are **copied unchanged from OpenCBM** (`opencbm/libd64copy/`, commit named in
`docs/resources.md`), where d64copy has used them for more than twenty years. Their licence is the
3-clause BSD licence in their headers (Michael Klein 1999; Joe Forster/STA 1994-2004), which fits
this project's GPL-2.0-or-later. `THIRD-PARTY-NOTICES.txt` on the stick names them.

`../src/drivecode.rs` holds their bytes. Make it again, in WSL, from the repository:

    python3 tools/make_drivecode.py

It runs `xa` (Ubuntu package `xa65`), the assembler OpenCBM uses. `cargo test -p iecbridge`
checks the entry points the Rust side relies on.
