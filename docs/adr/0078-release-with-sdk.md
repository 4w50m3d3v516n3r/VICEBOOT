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
   linker), offers to fetch the compiler for the C64 (about 700 MB to download) at once, and takes everything away again
   (`--uninstall`). Running it again installs a newer version over an older one.
4. **`cargo-c64` finds the SDK where it is installed**: `C64_SDK` if set, else `../c64-rs` beside its own program
   file, else (built in this repository) the repository's `c64-rs`. The installed folder keeps the repository's names
   (`c64-rs` without its test programs, `cargo-c64` with the templates, `docs/effects`, `acceptance`, and `doc` for
   the HTML documentation), so the README's links work and the three acceptance projects build as they are.
5. **Tested in the pipeline** (`release-sdk-linux`, `release-sdk-windows`, `xtask/src/sdkrelease.rs`): the Linux
   installer into an empty home folder, the Windows installer on this PC (through WSL, with other names for `PATH`
   and the entry of installed apps, so the user's stay untouched). Each must build its own test program; then a new
   game from `cargo c64 new` and the acceptance game, both from the installed SDK (the new project's `Cargo.toml` must
   point there); then `uninstall` must leave nothing, on Windows neither folder nor registry entries. That the
   programs run is shown by the cases that build the same sources from the repository (`c64rs-template-*`,
   `c64rs-acceptance-*`).

## Alternatives

- **Only a zip and a text "copy this there"**: not an installer, and `PATH` by hand is where newcomers give up.
- **NSIS, Inno Setup, WiX or MSI**: the usual Windows installers, but new tools to install in the build, Windows-only,
  and a second language for what our own Rust program does in a few hundred lines, tested like the rest.
- **`cargo install` from crates.io**: needs a public registry release of every crate; possible later, not instead.
- **The compiler inside the installer**: about 700 MB more per release, and twice (Linux, Windows); `cargo-c64` already
  fetches and checks it (SHA-256) on first use.

## Addendum 1 (2026-12-21): the documentation is checked before every release

Owner: "add a new rule, to check the documentation before each release and the quality of the documentation needs
to be understandable by newbies from the go in english and german."

**Why.** v0.2.0 went out with a complete API reference (the tests make sure of that), but its guide said nothing about
the release's new parts: REU and GeoRAM, the RAM disk, the terminal look. They were added after the release was
built. The tests check that the documentation exists, compiles and links. They can't check that the guide covers
what is new, or that a newcomer understands it. A feature that isn't in the guide is one that newcomers don't find.

**The check**, before `cargo xtask release`:

1. **Complete.** Everything new since the last tag (`git log <last tag>..HEAD`) is described:
   - in the API documentation, with a sample;
   - in the guide (`docs/sdk/en/*.md`), where a reader looks for it;
   - in the overview tables of `docs/sdk/en/index.md` and `c64-rs/README.md`.

   All of it in English and in German (`docs/sdk/de/`).
2. **Understandable from the start, in both languages.** Read every page and API entry that changed as a newcomer to
   the C64 and to Rust would:
   - every term is explained where it first appears, or links to where it is;
   - a crate opens with what it is for ("New to the C64?");
   - the first example works as it stands;
   - sentences are short and plain;
   - numbers are measured, not guessed.

   The German says the same as the English, not less, and addresses the reader with "Sie".
3. **Tested.** `c64rs-doc-snippets`, `c64rs-docs`, `c64rs-doc-samples`, `c64rs-doc-pictures`, `c64rs-site`,
   `c64rs-site-js` and `c64rs-site-browser` pass. They are part of the full suite.
4. **In the release, and recorded.** Fixes are committed before the release is built, so that the installers carry
   them. `PROGRESS.md` records the check under the release: what was missing, and what was fixed.
