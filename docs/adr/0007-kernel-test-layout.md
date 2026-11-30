# ADR 0007: Kernel = library + one test binary per subsystem; expected panics; HOLD marker

Status: accepted, 2026-11-30 (Phase 2a). Extends ADR 0005.

## Decision

1. `kernel/src/lib.rs` is the kernel. `src/main.rs` (the boot entry) and every
   `kernel/tests/<subsystem>.rs` link it. Each test file is its own bootable test binary (SPEC §4:
   "one test binary per subsystem"). `xtask test qemu` finds them through
   `cargo test --no-run --message-format=json` and boots each under BIOS and UEFI as
   `ktest-<name>-<fw>`.
2. The panic handler lives in the library. A test can call `testing::expect_panic("substring")`;
   if the next panic contains it **and** `panic_screen::verify_drawn()` finds the panic screen on
   the framebuffer, the run passes. That's how exception handlers are tested (`panic_page_fault`,
   `panic_invalid_opcode`): one expected panic per binary, because a panic ends the run.
3. **Hold protocol:** a kernel that keeps its picture up prints `VICEBOOT-RESULT: PASS` and then
   `VICEBOOT-HOLD`. The QEMU harness only takes a screenshot (and sends QMP `quit`) after seeing
   `VICEBOOT-HOLD`. Binaries that exit via `isa-debug-exit` don't print it, which removes the race
   between "PASS seen" and "QEMU already gone" (observed once: QMP connection reset).
4. Every test binary prints the boot report too, so the harness can check loader version and
   firmware type for every run, not just for the boot cases.

## Alternatives

- Single unit-test binary inside the kernel crate (Phase 0/1): can't test panics and grows into one big run. Replaced.
- `should_panic` via a different panic handler per binary: needs a non-library panic handler in
  every test file. The flag in the library is simpler and also checks the panic screen.
