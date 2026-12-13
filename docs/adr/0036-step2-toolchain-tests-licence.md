# ADR 0036: Step 2 start: rust-mos toolchain, tests in host x64sc, SDK licence, acceptance target

Status: accepted, 2026-12-11 (owner: "proceed now with the Rust API for the C64"; licence and
acceptance target chosen by the owner the same day).

## Context

SPEC §6 (Step 2): a Rust SDK for the C64 (`c64-rs/`), built with rust-mos/llvm-mos, every public
function tested in headless VICE (`-debugcart` exit codes, `-limitcycles` as timeout), and a
`cargo c64` tool that deploys over the network to VICEBOOT.

Step 1 is not finished: Phase 11 (USB bridges, ADR 0031 still a draft), Phase 12 (polish), 6b (USB
Audio) and 7f (network drivers that need real hardware) are open. CLAUDE.md rule 8 asks for an
owner review at the end of Step 1. **The owner chose to start Step 2 now; those items stay open in
PROGRESS.md and are not reported as done.**

Facts checked 2026-12-11 (`docs/resources.md`):

- **Rust has no upstream 6502 target** (nightly platform-support page: no `mos` row). The only
  route is the fork **rust-mos** (`github.com/mrk-its/rust-mos`, Apache-2.0/MIT). Its last commit
  is from 2025-03-10; its prebuilt release `rust-mos-ubuntu-24.04` (2025-03-11) is **Rust
  1.87.0-dev with LLVM 20** and has the built-in target `mos-unknown-none` (linker `mos-clang`,
  LTO required, panic=abort). The release publishes no checksums; we pin the SHA-256 of what we
  downloaded. The Docker image `mrkits/rust-mos` named in SETUP.md was last updated 2–3 years ago.
- **llvm-mos-sdk** is maintained: v23.4.0 (2026-10-26, `llvm-mos-linux.tar.xz`, SHA-256 published
  and checked), clang 24.0.0git, with `mos-c64-clang` (C64 link script, BASIC `SYS` header, crt).
- **mos-hardware** (Apache-2.0, last commit 2025-08-22) says its registers are incomplete.
  c64ref is BSD-2-Clause, the four c64lib KickAssembler libraries are MIT.

Spike (2026-12-11): rust-mos 1.87 + SDK v23.4.0, a `no_std` program built with
`-Zbuild-std=core` and linker `mos-c64-clang`: a 304-byte `.prg` with BASIC header (`SYS 2061`);
it ran in our own x64sc on Linux (`-debugcart -limitcycles`) and VICE exited with the value the
program wrote to `$D7FF` (129 = 385 mod 256, the sum it computed). The SDK's LLVM 24 links the
LLVM 20 bitcode. The first build compiles `core` and `compiler_builtins` (from
`mrk-its/compiler-builtins`, branch `mos-0.1.148`, pinned in rust-src's lock file) for the 6502
in about 8.5 minutes; later builds reuse them.

## Decision

1. **Toolchain:** the prebuilt rust-mos 1.87.0-dev (`rust-mos-ubuntu-24.04`, `rust` and
   `rust-src` archives, SHA-256 pinned) plus llvm-mos-sdk v23.4.0 (published SHA-256), installed
   by xtask into `~/.cache/viceboot/mos/` in WSL, nothing system-wide, no Docker. Target
   `mos-unknown-none`, linker `mos-c64-clang`, `build-std = ["core"]`.
2. **Tests run in our own x64sc** (the binary VICEBOOT runs, started on Linux as the reference
   runs already do; ADR 0018): `-default -warp -debugcart -limitcycles <n>`, autostart the `.prg`,
   exit code 0 = pass. Each test program checks one area; a failing test leaves its number as the
   exit code and its message on the C64 screen.
3. **Licence of `c64-rs/`: MIT OR Apache-2.0** (owner). Programs built with the SDK can use any
   licence. It allows using mos-hardware (Apache-2.0), c64lib (MIT) and c64ref (BSD-2-Clause)
   with attribution. The OS stays GPL-2.0-or-later (ADR 0004 addendum 2).
4. **Acceptance target (owner):** the network deployment of the demo, the game skeleton and the
   business app is tested automatically against VICEBOOT **in QEMU** and confirmed once by the
   owner on a real PC. VirtualBox is not required (it is secondary, as for Step 1).

## Alternatives

- **Build rust-mos from source** against the current llvm-mos: a newer LLVM, but a Rust
  bootstrap build of hours and an unmaintained fork to rebase ourselves. Kept as the fallback if
  the 1.87 compiler hits a bug we can't work around.
- **The `mrkits/rust-mos` Docker image:** older than the prebuilt release and needs Docker in WSL.
- **C (llvm-mos clang) or assembly instead of Rust:** contradicts SPEC §6.
- **GPL for the SDK:** every program built with it would have to be GPL.

## Consequences

- The compiler is frozen at Rust 1.87 (2025) as long as rust-mos isn't updated; language features
  after 1.87 can't be used in `c64-rs/`.
- `c64-rs/` is its own Cargo workspace (target `mos-unknown-none`), outside the root workspace;
  host-side tools (`cargo-c64`, generators) build with the normal toolchain.
- Timing-critical routines are hand-written 6502 assembly with cycle counts (SPEC §6), assembled
  by the SDK's clang and linked into the Rust code.

**Changed 2026-12-13**: the log no longer goes through the userport printer, but through $D41F into
VICE's record of the SID (ADR 0044 addendum 3).
