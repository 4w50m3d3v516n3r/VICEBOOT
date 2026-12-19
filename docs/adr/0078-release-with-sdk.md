# ADR 0078: every release carries the SDK, with an installer, and the images

Status: accepted, 2026-12-19 (owner: "New rule: A new release always includes the SDK (an installer for the sdk as
well) and the images.")

## Context

Release v0.1.0 (ADR 0035) had only the VICEBOOT images. The SDK (`c64-rs/`, the tool `cargo-c64/`) could only be
had from this repository, which is private, with `cargo install --path cargo-c64`; and the tool finds the SDK through
the folder it was built in (`env!("CARGO_MANIFEST_DIR")` in `cargo-c64/src/new.rs`), so it can't be moved.

## Decision

1. **A release is images and SDK together.** `cargo xtask release <version>` makes both, or nothing. The images stay
   as in ADR 0035 (without ROMs).
2. **The SDK in a release**: the crates of `c64-rs` with their examples and documentation (the built HTML), the
   templates, README and licences, and `cargo-c64` built for Linux (x86-64) and Windows (x86-64). Not in it: the
   test programs of this repository, anything of `roms/`. The ROM guard of ADR 0035 searches the SDK's files too.
3. **The installer** is a program of ours, `c64-sdk-setup` (Rust, one file for Windows, one for Linux, the SDK packed
   inside). It installs for the user alone, without administrator rights: Windows
   `%LOCALAPPDATA%\Programs\c64-sdk`, its `bin` added to the user's `PATH`; Linux `~/.local/share/c64-sdk` and
   `~/.local/bin/cargo-c64`. It says what it needs and doesn't find (Rust from rustup.rs, which on Windows brings the
   linker), offers to fetch the compiler for the C64 (about 550 MB) at once, and takes everything away again
   (`--uninstall`). Running it again installs a newer version over an older one.
4. **`cargo-c64` finds the SDK where it is installed**: `C64_SDK` if set, else `../sdk` beside its own program file,
   else (built in this repository) the repository's `c64-rs`.
5. **Tested in the pipeline**: the Linux installer into an empty home folder, then `cargo c64 new`, `build`, the
   program in our x64sc, `--uninstall` leaves nothing; the Windows installer the same on this PC (when the pipeline
   runs on Windows with WSL).

## Alternatives

- **Only a zip and a text "copy this there"**: not an installer, and `PATH` by hand is where newcomers give up.
- **NSIS, Inno Setup, WiX or MSI**: the usual Windows installers, but new tools to install in the build, Windows-only,
  and a second language for what our own Rust program does in a few hundred lines, tested like the rest.
- **`cargo install` from crates.io**: needs a public registry release of every crate; possible later, not instead.
- **The compiler inside the installer**: 550 MB more per release, and twice (Linux, Windows); `cargo-c64` already
  fetches and checks it (SHA-256) on first use.
