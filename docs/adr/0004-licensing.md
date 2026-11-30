# ADR 0004: Licensing: our crates are GPL-2.0-or-later; ROMs and unclear material stay out

Status: accepted, 2026-11-30 (Phase 0). The public/private question is open (QUESTIONS.md Q4).

## Decision

1. **OS crates (`kernel`, `xtask`, `userland`) are `GPL-2.0-or-later`.** The bootable image combines
   our kernel and VICE (GPL-2.0-or-later, `vice/COPYING`) into one distributed work. A GPL-compatible
   license for our part avoids any doubt about whether the image may be distributed at all, and
   "or later" stays compatible with VICE.
2. **The Step 2 SDK (`c64-rs`) can be licensed separately** (e.g. MIT OR Apache-2.0), because it
   doesn't link with VICE and its output runs on the C64. That decision is made at the start of Step 2.
3. Third-party components that ship inside the image must have licenses compatible with that:
   Limine (BSD-2-Clause, notices shipped in `/boot/limine/`), `limine` crate (MIT OR Apache-2.0),
   later picolibc (BSD-style), smoltcp (0BSD). Each gets recorded in `docs/resources.md`.
4. **Never in git:** ROM images (Commodore/Cloanto; this includes the 104 `.bin` files in
   `vice/data/`), and reference material whose license is unclear (schematics, *IEC Disected*,
   1351 manual, `ui-inspiration/`). The mist64 ROM-source repos have no license file and are
   included as **submodules (links)**, never vendored.

## Consequences

- Releasing an image means offering the complete corresponding source (our repo + VICE + patches).
  `xtask` will gain a `source-bundle` step before the first public release (Phase 12).
- ROMs are supplied by the user in `roms/`. A public image ships **without ROMs**. Whether
  VICE's bundled ROMs may be redistributed within an image is a legal question for the owner (to be added to QUESTIONS.md before Phase 9).
