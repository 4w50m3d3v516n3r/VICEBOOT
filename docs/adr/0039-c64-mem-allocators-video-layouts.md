# ADR 0039: `c64-mem`: zero page by the linker, claimed blocks, arena, optional heap, VIC layouts

Date: 2026-12-12 · Status: accepted · Step 2, S3b (SPEC §6 `c64-mem`)

## Decisions

1. **Zero-page allocator = the linker.** `zero_page! { static X: u8 = 0; }`
   puts a `ZeroPage<T>` into the section `.zp.data`. llvm-mos then uses
   2-byte zero-page instructions (checked in the disassembly: `ldx $23`), the
   start-up code copies the start values, and a program that asks for too much
   doesn't link (`section … will not fit in region 'zp': overflowed by …`).
   The region is $22–$8F, 110 bytes; compiler and library use a few of
   them (14 in a small test program). The KERNAL's $90–$FF stays untouched.
   Access is by copy (`get`/`set`), no `static mut`.
2. **RAM is handed out as `Block`s**, which can't be copied: `claim(len)`
   takes it from the RAM after the program (leaving `STACK_RESERVE`, 1024
   bytes, for the soft stack), `claim_under_kernal()` gives $E000–$FFF9 once
   and only while the KERNAL is out. So two allocators can't get the same
   RAM without `unsafe`.
3. **`Arena`**: a bump allocator with borrow-checked `reset(&mut self)`, and
   `alloc_aligned` for what the VIC needs aligned.
4. **`Heap`**: first fit, holes sorted by address and merged, no header per
   allocation, sizes rounded up to 4 bytes. Opt-in by naming it as the
   `#[global_allocator]`; without that nothing of it is linked. `alloc` is
   now built along with `core` (`build-std`).
5. **`VideoLayout`**: VIC bank, screen, and characters or bitmap as absolute
   addresses; alignment, bank and character-ROM conflicts are `const` panics,
   so compile errors for layouts in a `const`. `copy_char_rom` copies a
   character set to RAM.
6. **Stack high-water mark**: `paint_stack()` / `stack_used()`.

## Alternatives

- *Own zero-page allocator in a macro or build script*: would have to know
  what compiler and library use. The linker does.
- *llvm-mos's C `malloc`* or an existing allocator crate for the heap: not
  tried. The own heap is about 100 lines, takes its RAM from a `Block` and
  reports free and largest sizes.
- *A `heap` cargo feature*: not needed, unused code isn't linked.

## Found while testing

- **`with()` overwrote the IRQ/NMI vectors of a program that runs without the
  KERNAL** (ADR 0038 version). It now writes them only if it switches the
  KERNAL out itself.
- **An NMI while I/O was switched out was never acknowledged**: the handler
  read the RAM under CIA 2, the NMI line stayed low, and no further NMI could
  come. Both handlers now switch I/O in while they acknowledge (37 and 43
  cycles). With the old handler put back, the new test fails. The KERNAL's own
  handler has the same problem in `Config::CharKernal` (documented; the
  crate uses `Config::Char`).
- **A 50 KB test program silently overwrote itself**: 904 bytes were left for
  the soft stack, the test needed over 1200. The test harness now refuses
  programs that leave less than 2 KB. Measured: `report()` with all its
  formatting needs 329 bytes of stack.
- **`alloc` costs code**: a `BTreeMap` with three entries added about 12 KB
  to the heap test, which then didn't fit the C64; it is not in the test.
  Marking the allocator `#[inline(never)]` and using assertions without
  formatting took the rest from about 55 KB to 31 KB (not measured
  separately). The allocator itself is 1.3 KB.

## Tests (x64sc)

`mem_alloc` (5), `mem_heap` (4: `Box`/`Vec`/`String`; 300 random allocations
and frees with fill bytes, alignments up to 64 and a sum check after each
step; full heap, merging), `mem_video` (4: the VIC really reads screen,
character set and sprite data from RAM under the KERNAL and under I/O, shown by
a sprite collision, with a control), `mem_report` (2). `copy_char_rom`: 35,641
cycles for 2048 bytes (17.4 per byte with the VIC's bad lines).

The link error for a full zero page was checked by hand (110 extra bytes), not
by an automated test.

## Open

- A build-time memory map report (from the linked program, with zero page and
  sizes per crate) and code or data placed at $E000: `cargo-c64` (S4).
- `c64-irq` (S3c).
