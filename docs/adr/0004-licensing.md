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

## Addendum 1 (2026-12-07): root `LICENSE`

The GitHub repo (ADR 0033) started with an MIT `LICENSE` at the root, which contradicted decision 1.
Owner decision: GPL. The root `LICENSE` is now the GNU GPL version 2 text
(https://www.gnu.org/licenses/gpl-2.0.txt, fetched 2026-12-07; it differs from `vice/COPYING` only in
FSF's address and wording updates). It covers our code under `GPL-2.0-or-later`, as every
`Cargo.toml` already declares; `vice/` keeps VICE's own `COPYING`, vendored third-party code
(`kernel/vendor/`) keeps its own license files. Decision 2 (the Step 2 SDK may be licensed
separately) is unchanged.

## Addendum 2 (2026-12-11): the Step 2 SDK is MIT OR Apache-2.0

Owner decision (ADR 0036): everything under `c64-rs/` is licensed **MIT OR Apache-2.0**, with
`c64-rs/LICENSE-MIT` and `c64-rs/LICENSE-APACHE`. Programs built with the SDK link its code into
their `.prg`; under the GPL they would all have to be GPL. The OS (kernel, xtask, userland,
`shared/`, the VICE port) stays GPL-2.0-or-later. Code taken from mos-hardware (Apache-2.0),
c64lib (MIT) or c64ref (BSD-2-Clause) keeps its notices.
