# ADR 0005: Pinned nightly, kernel as its own workspace, serial result-line test protocol

Status: accepted, 2026-11-30 (Phase 0)

## Decisions

1. **Rust `nightly-2026-11-29`** (rustc 1.102.0-nightly 6181cc4f0), pinned in `rust-toolchain.toml`
   with `rust-src`, `llvm-tools`, `rustfmt`, `clippy` and targets `x86_64-unknown-none`,
   `x86_64-unknown-uefi`. Bumps are deliberate commits. Nightly is needed for
   `custom_test_frameworks`, and later for `build-std` options.
2. **`x86_64-unknown-none` without `build-std`**: the target ships prebuilt `core`/`alloc`. This is
   revisited if we need different codegen for core (e.g. soft-float in kernel, SSE in userland).
3. **`kernel/` is a separate cargo workspace.** It has its own target, `panic = "abort"` profile and
   linker script. The root workspace holds host tools (`xtask`). `xtask` builds the kernel with
   `CARGO_TARGET_DIR` in the WSL cache.
4. **Test protocol**, identical for QEMU and VirtualBox:
   - The kernel prints a boot report (`boot.loader:`, `boot.firmware:`, ...) and ends every run with
     exactly one `VICEBOOT-RESULT: PASS` or `VICEBOOT-RESULT: FAIL <reason>` on COM1.
   - Under QEMU it also writes 0x10/0x11 to `isa-debug-exit` (exit status 33/35).
     VirtualBox has no such device, so the result line is the signal there.
   - The harness checks the exit code **and** the log, including that `boot.firmware` matches the
     firmware it launched. A UEFI case that silently booted via CSM would fail.
   - **Self-check:** `harness-detects-failure` boots a kernel built with `selftest-fail` and requires
     a FAIL. This guards against a harness that passes everything.
5. In-kernel unit tests use `#![custom_test_frameworks]`. Each test binary from
   `cargo test --no-run` gets its own image and runs under BIOS and UEFI. Later phases add one test
   binary per subsystem (SPEC §4).

## Alternatives

- Exit-code-only testing: impossible on VirtualBox, and weaker on QEMU. Rejected.
- `bootimage`/`cargo test` runner integration: tied to rust-osdev/bootloader. Rejected (ADR 0001).
