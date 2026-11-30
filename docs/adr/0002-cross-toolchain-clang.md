# ADR 0002: Cross C/C++ toolchain is clang/LLVM, not x86_64-elf-gcc

Status: accepted, 2026-11-30 (Phase 0). Gets revisited when VICE is first cross-built (Phase 8/9).

## Decision

Compile VICE, picolibc and the C++ runtime subset with **clang/lld 18 (Ubuntu 24.04 packages)**
targeting `x86_64-unknown-none-elf`, using our own sysroot (picolibc + our headers).

## Why

- clang is a cross compiler out of the box (`--target=`), so there's no need to build binutils + gcc from source.
- Same LLVM family as rustc. LTO across Rust and C is possible later, and `ld.lld` links both.
- The Ubuntu package is reproducible and documented in SETUP.md.

## Alternatives

- **x86_64-elf-gcc** built from source: proven for hobby OSes, but adds a long build step to the
  setup. We keep it as the fallback if VICE or reSID hits a clang-specific problem.

## Consequences

- C++ for reSID needs libc++abi-free `operator new/delete` and `-fno-exceptions -fno-rtti` where
  possible. Details in the Phase 8 ADR.
- `nasm` is installed but not used. Limine makes a real-mode stub unnecessary for now. Whether the SMP
  AP trampoline needs it gets decided in Phase 2.
