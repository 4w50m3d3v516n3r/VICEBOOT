# ADR 0017: Userland: musl libc and a Linux x86-64 system-call subset (instead of picolibc)

Status: accepted, 2026-12-01 (Phase 8). Deviates from SPEC §3 ("picolibc (or newlib), built for our
target with our syscall layer").

## Context

What VICE x64sc needs from the C library (checked in `vice/src`):
- POSIX threads: `main.c` includes `pthread.h` unconditionally and uses a mutex; a second thread
  exists with `USE_VICE_THREAD`;
- BSD sockets (binary monitor on port 6502, network features);
- directory functions, `stat`, time functions, `select`/`poll`;
- C++ for reSID, including `<iostream>`/`<fstream>` (`SID::debugoutput`).

picolibc is a fine embedded libc, but it has no threads, sockets or most of POSIX. With it we would
write and maintain our own POSIX layer and test it against nothing but itself.

## Decision

1. **The kernel implements a subset of the Linux x86-64 system-call interface**: numbers, argument
   order, structures (`struct stat`, `getdents64`, `timespec`, auxv) and error numbers as on Linux.
   It grows with what VICE and the tests need. Anything missing returns `-ENOSYS` and is logged once.
2. **libc = musl 1.2.5** (MIT), built by xtask from the release tarball (GPG-verified once, SHA-256
   pinned) with our clang into a sysroot in the cache. Programs are linked **static, non-PIE**
   (static PIE also loads) with musl's crt files, clang's crtbegin/crtend and compiler-rt builtins.
3. **C++**: LLVM libc++ + libc++abi + libunwind 18.1.3 (the version of our clang; source tarball
   GPG-verified, SHA-256 pinned), built static against musl by xtask (`xtask/src/cxx.rs`), with
   exceptions and RTTI. musl ships no Linux kernel headers; libc++ needs only the futex constants,
   which come from our own 10-line `userland/include/linux/futex.h`.
4. **Process model**: one process at a time (VICE is one process), ring 3 in the lower half of the
   kernel's address space, on the boot CPU. `SYSCALL`/`SYSRET`; the entry stub switches to the CPU's
   TSS RSP0 stack and re-enables interrupts (timer, USB, network keep running during long calls).
   A CPU exception in ring 3 ends the process with 128 + signal (139 for a segfault), like a shell
   reports it, and the kernel carries on. The kernel's GS base (per-CPU data) stays loaded in user
   mode; musl uses FS only (`arch_prctl(ARCH_SET_FS)`). Signals are accepted but not delivered.
   Threads (`clone`, real `futex` waits) come when VICE needs them (Phase 9).
5. stdin is the end of file for now (VICE gets keyboard input through its own driver); stdout and
   stderr go to the kernel log and are captured for the tests.

## Why this is better than the SPEC's plan

- **Testable against a reference**: the same static binary runs on Linux (WSL) and on VICEBOOT.
  xtask records the Linux result; the kernel must produce the same exit status, stdout and stderr,
  byte for byte. A homemade syscall layer under picolibc could only be tested against itself.
- **VICE builds as a Linux program** with few or no patches (its Unix/SDL code paths), instead of
  a port to a new OS.
- musl is small, readable, MIT-licensed and made for static linking; its Linux syscall usage is
  documented by its source.

## Costs

- The kernel must emulate Linux behaviour closely enough (e.g. `getdents64` lists `.` and `..`,
  `TIOCGWINSZ` on the console so stdout is line-buffered, `mremap` → `ENOMEM` so musl falls back).
- musl 1.2.5 has a published fix for CVE-2025-26519 (iconv EUC-KR decoder). VICE doesn't use iconv
  on untrusted input; the patch gets applied when the musl build is next touched.

## Testing

`ktest-user` (QEMU BIOS + UEFI): the programs in `userland/tests/` (stdio/args/env/exit code, file
I/O on FAT32 incl. append/overwrite/truncate/rename/readdir/errno, malloc stress incl. a 64 MiB block
and calloc zeroing, floating point + libm + printf/strtod, clocks and nanosleep, a deliberate
segfault, and C++: virtual calls, RTTI, exceptions through 20 frames, containers, iostream,
fstream, static constructors/destructors) give byte-identical results to Linux. Three crashes in a
row leak no page frames, and a non-ELF file is refused.

`ktest-usernet` (QEMU BIOS + UEFI): `userland/nettests/sockets.c` (TCP client with 64 KiB echo,
getsockname/getpeername, non-blocking connect + poll + SO_ERROR, UDP, connection refused, a server
woken by select + accept) against xtask's host side (`sockhost`), byte-identical to its Linux run
against the same host side on localhost; the host also checks the guest server's answer.

Found by these tests: a self-deadlock in `fcntl(F_GETFL)` on sockets, and lingering connections
being reset at process exit (a server's last reply could be lost). Both fixed.

## Alternatives

- picolibc + own POSIX layer (the SPEC's plan): see Context. Rejected.
- newlib: same gaps as picolibc, heavier. Rejected.
- glibc: static linking discouraged, much larger syscall surface (and LGPL). Rejected.
