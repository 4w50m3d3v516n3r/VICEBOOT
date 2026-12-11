# ADR 0037: `c64-sys` is our own crate, not mos-hardware

Date: 2026-12-12 · Status: accepted · Step 2, S1 (SPEC §6)

## Context

SPEC §6 asks to build on mlund/mos-hardware (C64 register definitions for
rust-mos) and to "either depend on it, contribute to it, or explain why you
diverge". We checked it with our toolchain (rust-mos 1.87.0-dev, llvm-mos-sdk
v23.4.0, ADR 0036) on 2026-12-12:

| Version | Result |
|---|---|
| crates.io 0.4.0 (2024-03-03, SHA-256 `a42eeee4…559a`, MIT OR Apache-2.0) | Needs `home` pinned below 0.5.12 (MSRV 1.88) and `cc` pinned to 1.0.x (today's `cc` rejects the target `mos-c64` in its build script); then **9 compile errors** in its pre-generated KERNAL/MEGA65 bindings (`u32` vs `u16`) and `extern crate alloc` |
| GitHub main `425eb7df` (2025-08-22), feature `c64` only | Build script fails: it calls `bindgen` unconditionally, but `bindgen` is only enabled by the `mega65` feature |
| GitHub main, default features | Build script fails compiling its C file `irq.c` for `mos-c64` |

Its design, read from the source: register blocks are `#[repr(C, packed)]`
structs of `volatile_register::RW<T>` reached through `*const` pointers, so
every write is `unsafe`; `bitflags` 1; a C file compiled by `cc` for the
raster IRQ; MEGA65 and Commander X16 support in the same crate, with
`bindgen` and `cc` as build dependencies. Its README says the registers are
incomplete.

## Decision

`c64-rs/c64-sys` is written from scratch (register map from *Mapping the
Commodore 64* via c64ref, KERNAL/BASIC ROM sources and VICE's chip code):

- A register is a `const` value holding its address (`reg::RW<T>`, `RO<T>`,
  `WO<T>`, groups `RWArray<T, I>` / `WOArray<T, I>` indexed by enums such as
  `vic::Sprite`, `sid::Voice`, so an index is never out of range). Every
  access is one `read_volatile`/`write_volatile` on the address; no `&`
  reference to I/O memory is made (LLVM may read through a reference at any
  time, and on the C64 a read can acknowledge CIA interrupts or clear VIC
  collision latches).
- Access is safe except where it can break the program: the CPU port
  (`cpu::set_port`, `set_ddr`) and constructing a register for an arbitrary
  address (`RW::at`) are `unsafe`.
- Values are typed: `vic::Color`, `bitflags` 2 types for bit registers
  (`Control1`, `Interrupts`, `CiaInterrupts`, `VoiceControl`, ...), small
  value types (`MemoryPointers`, `Tod`).
- Helpers only where the hardware needs care: 9-bit raster line and sprite
  X, timer reads (high, low, high again), TOD latching order, alarm vs. clock,
  VIC bank through CIA 2.
- No dependencies besides `bitflags` (no build script, no C).

We don't contribute upstream for now: making mos-hardware build here means
reworking its build script and bindings, and the API (unsafe writes through
packed structs) is the part we want different. Reporting the build failures
upstream is an outward action for the owner to decide (not done).

## Findings while building it (they shape S3)

- **Zero-cost holds** for constant registers: `vic::CONTROL1.modify(..)`
  compiles to `lda $d011 / ... / sta $d011`, `CIA2.interrupts()` to
  `ldx $dd0d` (checked in the disassembly of the test programs). Only one
  c64-sys function survives as its own symbol (`wait_line`, `#[inline(never)]`).
- **rust-mos has no inline assembly** (`asm!`: "inline assembly is unsupported
  on this target"). The hand-written 6502 code SPEC requires (stable raster,
  IRQ cores, loaders, decrunchers) will be `.s` files assembled by llvm-mos
  clang in a build script and linked into the program. To be built in S3.
- **Compiled Rust is slow and uneven**: one pass of a polling loop with
  16-bit compares costs about 100–130 cycles (≈2 raster lines), a `%` on a
  `u16` is a software division (hundreds of cycles). `vic::wait_line`
  therefore returns 0–2 lines late; tests read hardware first and calculate
  afterwards. Line-exact timing is left to assembly (S3).
- The llvm-mos C64 start-up banks BASIC out (`$01` = $36, RAM $0801–$CFFF,
  soft stack from $D000 down) and selects the lower/upper-case character set
  (`$D018` = $17). Programs above ~38 KB reach $A000; tests that bank BASIC in
  check that the program ends below it.

## Tests

Six test programs in `c64-rs/tests/src/bin/` (`sys_reg`, `sys_vic`,
`sys_sid`, `sys_cia`, `sys_cpu`, `harness*`), run in x64sc by
`cargo xtask test` (`c64rs-*` cases). Ways the hardware is made observable:

- VIC: read-back, raster compare latch, light pen triggered through CIA 1
  PB4 (VICE wires it like the real C64), sprite–sprite and sprite–background
  collisions with a drawn sprite and character.
- SID: write-only registers checked through VICE's SID write dump
  (`-sounddev dump`; the program logs `expect-sid:` lines, the runner
  compares, positive control `harness_sidfail`); voice 3 through OSC3 and
  ENV3 (TEST bit, sawtooth, pulse width, noise, envelope levels).
- CIA: one-shot and chained timers, TOD clock and alarm against frame
  counts, serial port, interrupt mask through the KERNAL's jiffy clock, and
  the timer read checked against a naive read that the same check catches.
- CPU port: BASIC ROM and character ROM switched in (ROM bytes from the
  901226-01/901225-01 images), RAM under ROM, LORAM as input reading 1.
- `c64rs-api-tested`: every public function and register of the SDK crates
  appears in a test program (102 of 102).

## Consequences

- One more crate to maintain, but no dependency that breaks with the
  toolchain we are frozen on (ADR 0036).
- `c64-sys` doesn't cover MEGA65/X16; out of scope (SPEC: C64).
- Typed memory configurations, IRQ-safe banking and raster interrupts are
  `c64-mem` / `c64-irq` (S3), on top of these registers.
