# ADR 0076: rust-mos-sync 1.100 instead of rust-mos 1.87, on Linux and on Windows

Status: accepted (2026-12-17). The owner approved rust-mos-sync's release v1.100.1-mos.2, made for this switch, and said
"you continue with your work".

## The question

ADR 0036 chose the prebuilt rust-mos 1.87.0-dev (mrk-its, last commit 2025-03-10) with llvm-mos-sdk v23.4.0, for
Linux only: Windows users had to go through WSL2. Its alternatives kept "build rust-mos from source against the current
llvm-mos" as the fallback. That fallback now exists as a maintained project: **rust-mos-sync**
(`github.com/4w50m3d3v516n3r/rust-mos-sync`, a fork of `sbechet/rust-mos-sync`), Rust 1.100.1 with LLVM-MOS 23,
released for Linux and, since 2026-12-16, for Windows (`x86_64-pc-windows-msvc`). Do we switch, and how does
`cargo c64` install it?

## What we checked (2026-12-16)

- All 140 test programs built on Windows with rust-mos-sync 1.100.1 and the llvm-mos SDK v23.2.0, in 16 s, about 13 %
  smaller (`c64_screen`: 19,839 bytes, 22,766 with 1.87), and ran in our x64sc next to the same programs built with
  1.87: 135 ended the same way, 5 not. Three were toolchain bugs, fixed in rust-mos-sync by the session that maintains
  it: float comparisons (`CmpResult`, patch 0011), garbage from `write!` after the first `fmt::Arguments` at an odd
  address (patch 0013), and the warning about `static-stack` (patch 0012). Two were ours: `sound_sidtune_ram` counted
  from inside a frame, `sys_mem` needed 21.4 M cycles against a limit of 20 M (both fixed in 8b75188). c64-notes has
  the details.
- Rust 1.100 warns about function casts to numbers and `memcpy` declared without `c_void`; the SDK is free of both,
  and still builds with 1.87.
- From cargo 1.100 on, the linker's `.elf` is in `build/<package>/<hash>/out/` (`find_elf`, d7672eb).
- On Windows the SDK's platform drivers are `.bat` files, and a stable compiler needs `RUSTC_BOOTSTRAP=1` for `-Z` and
  `build-std`.
- `cargo c64 new` + `cargo c64 build` on Windows, with nothing installed but rustup's Rust: the tool downloads,
  checks and unpacks v1.100.1-mos.2 (2 minutes here), then builds the program (15,335 bytes, 23 s, no warnings).
  `--small` builds it as well (10,852 bytes), and `cargo c64 run` starts it in VICE for Windows.
- The quick suite with mos.2 found two more changes of Rust 1.100 (`docs/c64-notes.md`):
  `panic_immediate_abort` is a panic strategy now, no longer a feature of `core` (58 cases: `--small` and the
  examples built that way), and functions get v0 names by default, which `cargo c64 debug`, `test` and the size
  report don't read (3 cases).

## Decision

1. **Toolchain: rust-mos-sync, release `v1.100.1-mos.2`**, with the llvm-mos SDK **v23.2.0**, the one that release
   was built and tested against (our 1.87 used v23.4.0). One archive each (`rust-mos-stable-<host>.tar.xz`, with
   `rust-src`; `llvm-mos-linux.tar.xz` / `llvm-mos-windows.7z`), SHA-256 pinned in `cargo-c64/src/toolchain.rs` and
   compared with the digests GitHub publishes.
2. **Linux and Windows** (x86-64). `cargo c64` installs into `~/.cache/viceboot/mos/<release>/` (Linux) or
   `%LOCALAPPDATA%\viceboot\mos\<release>\` (Windows): a folder per release, so a change of release never breaks the
   one in use until the new one is complete, and going back costs no download. Nothing system-wide, no rustup link,
   no change to `PATH`. Downloads with `curl`, unpacking with `tar`: both part of Windows 10 and 11 (Windows'
   own, from `System32`; Git's `tar` can't read `.7z` and takes `C:` for a computer). The checksum is computed in
   the tool itself (Windows has no `sha256sum`).
3. **`Toolchain::cargo()` sets everything a stable compiler needs**: `RUSTC` (rustup's own `rustc` never comes in
   between), `RUSTC_BOOTSTRAP=1`, and the linker with its full path (`CARGO_TARGET_MOS_UNKNOWN_NONE_LINKER`; for
   projects outside `c64-rs`, also as a `--config` after the settings file, which would otherwise win). The build
   scripts of the SDK call `mos-c64-clang.bat` on Windows.
4. **Rust 1.100's two changes are followed, not fought.** Without error texts (`--small`) is now
   `panic = "immediate-abort"` (cargo's `-Z panic-immediate-abort`). Function names stay in the old form
   (`-C symbol-mangling-version=legacy` in `c64-rs/.cargo/config.toml`): every reader of names in `cargo-c64` and the
   tests knows that form, and `legacy` is still there in 1.100. Teaching the readers v0 is the way out if it goes.
   1.100's code is about 5 % bigger for code-heavy programs, so `--small` also passes `-inline-threshold=0` to LLVM
   (the best of the settings measured, `docs/c64-notes.md`), and the acceptance shop keeps less room for its stack
   (ADR 0077).
5. **On Windows, `cargo c64 run` leaves VICE as it does under Linux**: in a process group of its own (Ctrl-C is not
   for it), and without our output handles, so that a pipe reading the tool ends with the tool.
6. **The tests stay on Linux** (`cargo xtask`, our x64sc, ADR 0036). On Windows `cargo-c64`'s own tests run, and a
   new project is built and started by hand before a release.

## Alternatives

- **Stay with 1.87.0-dev.** Known and tested for six months, but unmaintained, Linux-only and LLVM 20. Its programs
  that print numbers are bigger (the old `core`), its code-heavy ones about 5 % smaller (the shop). The bugs found on
  the way to 1.100 were fixed within hours where the compiler is maintained.
- **Both, 1.87 as the default.** Two toolchains to test for every change, for no gain once 1.100 passes the suite.
- **The newest llvm-mos SDK (v23.4.0) with 1.100.** Not what rust-mos-sync tests its release with; the SDK's LLVM
  must read the compiler's bitcode, and a mismatch shows only in the linker. We follow its release.
- **rustup's `toolchain link`** (rust-mos-sync's own install scripts). Changes the user's rustup setup and needs
  rustup; our tool needs neither and doesn't touch what the user has.
- **WSL2 only on Windows, as before.** One more installation for every Windows user, and VICE for Windows had to be
  reached through `wslpath`.

## Consequences

- The first `cargo c64` on a PC downloads about 650 MB (Linux) or 730 MB (Windows) instead of 300 MB.
- Rust 1.100 can show new warnings in users' code (the two lints above).
- A new release of rust-mos-sync means: new hashes in `toolchain.rs`, the full suite (`cargo xtask test qemu`), and a
  build on Windows.

## Addendum 1 (2026-12-18): release v1.100.1-mos.4

rust-mos-sync's next release has the same Rust tree and llvm-mos SDK, and one more LLVM patch (0005): values defined
before a loop are no longer held in A, X or Y for the whole loop (`-C llvm-args=-mos-widen-loop-regs=false` switches
it off). Its author measured 2,990 bytes less over the 140 test programs and `sys_mem` 8 % faster. We follow it:
`toolchain.rs` pins its two archives (SHA-256 from the release's `.sha256` files, the same as GitHub's digests).

What it found here was ours, not the compiler's. The code moved, and two things that depended on where code lies
showed up:

- `fx_afli`'s picture: a `beq` in `fli.s` crossed a page (4 cycles instead of 3), and line 52 lost its FLI. Cured in
  the assembly so that it can't depend on placement any more (docs/c64-notes.md, "A taken branch across a page").
- `fx_sides`: its limit for "on time" (6 lines) counted the line of a read 12 cycles into the handler; the handler
  starts in line 246, cycle 37 to 51, with mos.2 as with mos.4. The limit is 7 now, with the measurement beside it.

And the pictures of things that move, as with every compiler change.

## Addendum 2 (2026-12-19): release v1.100.1-mos.5

Again the same Rust tree and llvm-mos SDK (v23.2.0), and two more LLVM patches: 0006 drops a compare that repeats one
whose flags are still there, 0007 gives a loop's exit the counter after its increment (no second copy of it). We follow
it: `toolchain.rs` pins its two archives (SHA-256 `1f313ef9…b0bb` for Linux, `14a95b18…e089` for Windows, the same as
GitHub's digests and the release's `.sha256` files).

What it changed here: programs a little smaller (`free_memory` has 40 bytes more, `title_under_kernal` ends at
`$3BCA` instead of `$3BF0`), and so the pictures of 9 examples and the `demo` template, each looked at: moments of things
that move, numbers about the program, the trembling half of `stable_split` (its stable half is the same to the pixel), and
in the `demo` template a bar's colour that now changes before the line begins (the old picture had a few wrong pixels
there). `sys_mem`'s "move down" of 1,000 bytes takes 17,815 cycles: its array now crosses a page; `memmove` itself is
unchanged, the limit is 19,000. The `--small` run passes (353 of 353). One acceptance case failed once in the full run:
a race of the test, not of the compiler (it read the demo's text at `$0400` before the part had started; it now waits for
the sprites).
