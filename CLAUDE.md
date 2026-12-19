# VICEBOOT: bare-metal Rust OS that boots straight into VICE (x64sc), plus a Rust SDK for the C64

The full specification is in `docs/SPEC.md`. It is NOT auto-loaded (too long).
**At the start of every phase, read the matching section of `docs/SPEC.md` before writing code.**
- Step 1 (OS + VICE + bridges): SPEC §2–§5
- Step 2 (C64 Rust SDK): SPEC §6
- Toolchain: SPEC §3 · Test pipeline: SPEC §4 · Deliverables: SPEC §7

## Where we are
- Current phase: see `PROGRESS.md` (always read it at session start and keep it updated)
- Open questions for the owner: `QUESTIONS.md`
- Decisions: `docs/adr/`
- C64 knowledge (6502, VIC, CIA, rust-mos, testing): `docs/c64-notes.md`

## Non-negotiable rules
1. Never fake progress. No stubs reported as done, no tests that test nothing, no "should work" without running it. Failures stay visible in `PROGRESS.md`.
2. A phase is finished only when its automated test passes in the pipeline (`cargo xtask test qemu`, and `cargo xtask test vbox` where the spec requires it).
3. One ADR in `docs/adr/NNNN-title.md` per significant decision (what, alternatives, why).
4. Small commits after every working sub-step. Never commit ROM binaries or code with unclear licenses.
5. Verify every external URL before relying on it; record source + license in `docs/resources.md`.
6. If a requirement is impossible or a bad idea, say so in an ADR, implement the closest workable alternative, and never pretend the original works.
7. Blocked on a decision only the owner can make (hardware, legal, money)? Write it to `QUESTIONS.md` and continue with unblocked work.
8. Stop for owner review at the end of Step 1 and at the end of Step 2.
9. **Be the C64 assembly expert this SDK needs, and keep getting better** (owner, 2026-12-12). The goal: the best C64 SDK there is, easy to integrate, for apps, games and demos by everyone. Clean, fast, efficient.
   - Before 6502 or SDK work, read `docs/c64-notes.md`. Every new finding, and every mistake worth not repeating, goes in there with its evidence, in the same commit. Knowledge kept only in a conversation is lost.
   - Keep the working state in files (`PROGRESS.md`, ADRs, notes) so that a new or compacted session continues at the same quality. Take such technical measures without being asked.
   - Hand-written 6502: cycle counts in comments, checked against the disassembly; measure speed and size, don't estimate. Reread your own code for edge cases before committing.
   - Write documentation with enthusiasm for the machine and for readers who are new to it: SPEC §6, first ground rule.

## Hard constraints (details in SPEC §2)
- Target: x86-64, UEFI + legacy BIOS via Limine, Secure Boot off.
- Graphics: GOP/VBE framebuffer only, no native GPU drivers.
- Drivers cover a defined support matrix; unsupported hardware degrades gracefully, the machine still boots to the C64.
- Sound (Intel HDA) and USB gamepads are mandatory.
- VICE runs as one ring-3 process on picolibc/newlib; VICE is GPL-2.0.
- USB bridges are never cycle-exact: IEC = xum1541-compatible, KERNAL level; cartridges = dump & emulate (default) + experimental live mode.
- C64 side: rust-mos/llvm-mos; timing-critical code is hand-written 6502 assembly with cycle counts.

## Layout
- `vice/`: VICE source (ported, keep patches minimal and upstreamable)
- `c64-rom-src/`, `1541-rom-src/`, `schematics/`, `docs/` (incl. IEC Disected): reference inputs, read-only
- `roms/`: ROM binaries, git-ignored
- `kernel/`, `xtask/`, `userland/`: the OS
- `c64-rs/`: Step 2 SDK workspace; `cargo-c64/`: its tool for the PC (`cargo c64 new`, `build`, `run`, `debug`, `test`)

## Commands
All `xtask` commands run inside WSL2 (Ubuntu-24.04). From Windows tools, use
`wsl.exe -d Ubuntu-24.04 -e bash -lc 'cd /mnt/f/src/c64power && cargo xtask ...'`
(`-e` avoids a second shell expanding `$vars`; from Git Bash also set `MSYS_NO_PATHCONV=1`).
- `cargo xtask build [--release]`: build bootable images → `out/viceboot-mbr.img` (recommended for sticks: Windows shows its files), `out/viceboot.img` / `.iso` (boots straight into VICE x64sc), plus `out/viceboot-debug.img` / `.iso` (kernel log on screen, for real PCs) `out/viceboot-video.img` (C64 test picture with key controls) and `out/viceboot-input.img` (input events on screen), docs/usb-stick.md. Builds VICE via `xtask/src/vice.rs` (pristine `vice/` + overlay `vice-port/` + patches `vice-port/patches/*.patch`). Images contain the ROMs from `roms/`: never publish them
- **Rule (owner, 2026-12-19, ADR 0078): a release always includes the SDK (with an installer for it) and the images.**
- `cargo xtask release <vX.Y.Z>`: release images **without ROMs** → `out/release/<version>/` (`viceboot-<version>.zip` and `-debug.zip` with the MBR image, README.md/README.de.md, `SHA256SUMS`), and the SDK installers `c64-sdk-<version>-linux-setup` / `-windows-setup.exe` (`c64-sdk-setup/` with the SDK appended, `xtask/src/sdkrelease.rs`; needs Rust for Windows on this PC; refuses uncommitted SDK changes; cases `release-sdk-linux`/`-windows`, area `sdk`); the stick gets README.txt, LIESMICH.txt, LICENSE.txt, THIRD-PARTY-NOTICES.txt and a `roms` folder; users copy VICE for Windows' `C64` and `DRIVES` folders there (ADR 0035). Stops if any ROM piece is in an image
- `cargo c64 new|build|run|debug|test|pack` (tool for users, `cargo-c64`, ADR 0044; from here: `cargo run -p cargo-c64 -- new ...`). `pack` writes `<file>.packed` for `c64::crunch` (ZX0, ADR 0060); the C64 test's packed files in `c64-rs/tests/packed/` are made again with `UPDATE_PACKED=1 cargo test -p cargo-c64 zx0`. `cargo xtask c64 --templates` takes the pictures of its templates again
- `cargo xtask c64 [<example>...] [--doc] [--site] [--doc-pictures] [--pictures]`: the example programs of `c64-rs` → `out/c64/*.prg`; `--doc` its documentation → `out/c64/doc/c64/index.html`; `--site` the documentation site (ADR 0080, `xtask/src/site/`, guide and effect articles in `docs/sdk/en/` (list `GUIDE` in `site/mod.rs`; links as Rust paths: `` [`vic::BORDER`] ``), assets in `docs/sdk/assets/`, German in `docs/sdk/de/`) → `out/c64/site/index.html`, English and German, made from rustdoc's JSON (with hidden items: only those a `#[doc(inline)]` re-export shows count), the guide, the effect articles and the examples; `SITE_JSON=<folder>` uses JSON made before (case `c64rs-site`: every link, anchor and picture leads somewhere, nothing from outside); diagrams in `xtask/src/site/diagrams.rs` (`![caption](diagram:<name>)` in the site's Markdown, `ON_API_PAGES`, the bits of every `bitflags!` type); every example that moves is recorded by our x64sc (`VICEBOOT_FRAMES=<file>` with `_FROM`, `_EVERY`, `_COUNT`) and shown as APNG (cached in `~/.cache/viceboot/c64rs-anim/`); `--doc-pictures` runs every code block marked ```` ```ignore,picture ```` (Markdown: `rust,picture`) as a program and stores what it draws in `c64-rs/doc-pictures/<key>.png`, which the site shows next to it (case `c64rs-doc-pictures`: they still draw that, and no picture is left over; look at new ones before committing); `--pictures` takes the examples' stored pictures again (look at them before committing); `--test-pictures` those of the picture tests
- `cargo xtask qemu [--bios|--uefi] [--iso]`: interactive QEMU run
- `cargo xtask test quick [--area net|usb|audio|vice|user|fs|time|video|input|core|c64|sdk|docs]`: host tests, `boot-uefi-img`, `boot-bios-usb-mbr`, plus the cases of the areas a change touches (without `--area`: derived from `git status`). **Run after every sub-step** (before its commit).
- `cargo xtask test qemu [--jobs N]`: the full headless suite (3 cases at a time by default; timing-sensitive cases run alone afterwards). **Run before a push and at the end of a work block.** Images, logs and screenshots live on the WSL disk (`~/.cache/viceboot/test`); `out/test` keeps `report.md` (with a time breakdown) and the files of failed cases
- `cargo xtask test qemu --small --only c64rs-`: all programs of the SDK with repeated code as subroutines (ADR 0057). **Run after a change of `cargo-c64/src/shrink.rs`.** It checks results, not speed: test programs see `c64_test::SMALL` and skip their promises of speed; pictures of things that move (`OTHER_MOMENT` in `xtask/src/c64examples.rs`) may show another moment (ADR 0057, addendum 1)
- `cargo xtask test vbox`: VirtualBox acceptance tests (BIOS + EFI, img + ISO; throw-away VMs `viceboot-test-*`). **Run before handing an image to the owner for a hardware test.**
- `cargo xtask test all`: everything that runs without real hardware; report in `out/test/report.md`
- Step 2 (`c64-rs/`, ADR 0036): the `c64rs-*` cases build `c64-rs/tests/src/bin/*.rs` with rust-mos-sync (Rust 1.100 for the 6502, ADR 0076; installed by `cargo-c64/src/toolchain.rs` into `~/.cache/viceboot/mos/<release>/`, on Windows `%LOCALAPPDATA%\viceboot`) and run each `.prg` in our x64sc on Linux, as many at a time as there are processors, the longest first: exit code via the debug cartridge (`$D7FF`), log via $D41F into VICE's record of the SID (`~/.cache/viceboot/c64rs-runs/<name>.log`). They run in `test qemu`, `test vbox` and `test all`, and in `test quick` when `c64-rs/` or the two xtask files change (`--area c64`). Programs named `*_fail` (must fail test 2) and `*_sidfail` (must fail the SID write check) are positive controls; `c64rs-api-tested` checks every public SDK function/register is named in a test program; every `c64-rs/*/examples/<name>.rs` must match its picture `<name>.png` (`c64rs-example-*`, side by side as well), `c64-rs/tests/examples/*.rs` are picture tests, compared on PAL and two NTSC machines (`c64rs-picture-*`, ADR 0048), every template of `cargo c64 new` is made, built and started from its disk (`c64rs-template-*`), `cargo c64 run --target` is tried on our x64sc and on VICEBOOT in QEMU (`c64rs-run-*`), the three projects of `acceptance/` (demo, game, two-drive shop) are built with one command each, sent over the network and checked through the monitor, on our x64sc and on VICEBOOT in QEMU (`c64rs-acceptance-*`, ADR 0075; the shop's picture `acceptance/shop/articles.png` is made again by deleting it), `cargo c64 debug` there and with VICE's own monitor (`c64rs-debug-*`), `cargo c64 test` with tests that pass, fail and hang (`c64rs-test-command`), `cargo c64 build --small` (`c64rs-small`), every code block in the docs must compile (`c64rs-doc-snippets`: ```` ```ignore ```` in sources, ```` ```rust ```` in `c64-rs/README.md` and `docs/sdk/*/**.md`), the docs must build without warnings (`c64rs-docs`), every entry of the API must have a sample in its documentation (`c64rs-doc-samples`) (ADR 0042); SID writes are checked via VICE's `-sounddev dump` (`c64_test::expect_sid_writes`); what a program measures of its stack (`tests_small!(stack = N; ..)`) may never be more than `cargo c64 build`'s analysis says (`stack_measured` must match it closely), and no example may get its stack warning (ADR 0059); `C64RS_SEED=<n>` runs them with another VICE `-seed` (a sweep finds what depends on timing), `C64RS_PRG=<file>` runs a build from elsewhere (with its `.elf` beside it) instead of the program of the same name, `C64RS_VICE=<options>` gives x64sc more options (`-moncommands <file>` with `trace exec 8:<address>` watches the drive without changing its timing); programs named `iec_records_decimal*` get a 1541 ROM that makes its decimal-mode mistake 100 times as often; programs named `kernal_disk*` and `iec_*` get fresh 1541 disks in drives 8 to 10 (`iec_kind*`: other kinds of drives), `data_*` empty ones (`data_import`: with text files) and 15 minutes of C64 time, and the runner reads the files they announce (`c64_test::expect_file`) from the images; `irq_stable*`, `machine_*`, `loader_*` and `fx_*` programs run on PAL and two NTSC machines (`-ntsc`, `-ntscold` case suffixes)
- Test programs that need nearly all of the memory: `c64_test::tests_small!` instead of `tests!`, 9 KB smaller (no Rust formatting; `c64-rs/tests/src/data_ok.rs` shows how)
- `host-c64-data`: the source of `c64-data` on the PC, with drives that only exist in memory and can lose their power (`cargo test --manifest-path c64-rs/c64-data/host/Cargo.toml`, from the root; `SEED=1000` for other random steps) (ADR 0055)
- `python3 tools/make_sid.py <source.s> <output.sid> [--address A000] [--songs n] ...` (WSL): a `.sid` file from 6502 assembly, for tests and examples of `c64-sound` (ADR 0053)
- `tools/check-setup.sh` (WSL): toolchain check · `tools/hwprobe.ps1` (Windows): hardware report
- `py tools\rx_blaster.py --bind <this PC's IP> [--loop]` (Windows, another PC on the same LAN): receive acceptance test for a real NIC; `--loop` sends until Ctrl-C (start it before booting; with `cmdline: r8169.matrix` in limine.conf VICEBOOT then runs its r8169 variant matrix); results as `rxtest:` / `r8169.matrix:` lines in the kernel log and in VICE under Network → Receive test (ADR 0025)
- Kernel command-line words for owner tests (`cmdline:` in limine.conf): `nonet` (no network), `igpu.keep` (log the Intel display state, change nothing), `r8169.matrix`, `r8169.boot=plain|twice|link|linux` (Realtek boot start modes; default `twice` on the RTL8168H, `plain` on other chips), `r8169.diag` (full Realtek receive checks; default: 16-byte head only), `test.stall=<step>`, `test.net.dns=A:P`, `test.tsc.khz=<n>` (tests only) (ADRs 0025-0028, 0026 addendum 1)
(Update this list as `xtask` grows.)
