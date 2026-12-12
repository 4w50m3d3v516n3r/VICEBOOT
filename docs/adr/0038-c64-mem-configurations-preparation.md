# ADR 0038: `c64-mem`: memory configurations, a preparation step before `main`, 6502 assembly through a build script

Date: 2026-12-12 · Status: accepted · Step 2, S3 (first part; SPEC §6 `c64-mem`)

## Context

The owner asked for "a preparation step, where we can switch out BASIC ROM
for example to free memory for our programs".

What a c64-rs program gets today, without any step of ours: the llvm-mos
C64 start-up (`unmap-basic.o`, `.init.010`) already sets `$01` = $36, BASIC
out. The program has RAM from $0801 to $CFFF (about 50 KB, the soft stack
grows down from $D000). More RAM needs the KERNAL out ($E000–$FFFF, 8 KB)
or I/O out ($D000–$DFFF, 4 KB). Both have consequences:

- KERNAL out: no KERNAL calls, no keyboard scan, no jiffy clock, and the
  CPU's IRQ/NMI vectors ($FFFA–$FFFF) come from RAM: an interrupt with
  garbage there crashes the machine.
- I/O out: no VIC, SID, CIA, colour RAM, and the test log (CIA 2) is lost.

rust-mos has no inline assembly and no interrupt calling convention
(`--print calling-conventions` has none for MOS), ADR 0037.

## Decision

1. **6502 assembly through a build script.** `c64-mem/build.rs` assembles
   `asm/*.s` with `mos-c64-clang -c` and archives them with `llvm-ar` into a
   static library linked into the program (`links = "c64mem"`). Symbols are
   called from Rust as `extern "C"` (llvm-mos C convention: 8-bit argument and
   result in A). Cycle counts are comments in the `.s` files. `c64-irq` and
   later crates use the same pattern.
2. **Typed configurations.** `Config` names the 7 distinct values of `$01`
   bits 0–2 (`BasicIoKernal` $37, `IoKernal` $36 = start-up, `Io` $35,
   `AllRam` $34, `BasicCharKernal`, `CharKernal`, `Char`); `a000()`,
   `d000()`, `e000()` say what the CPU sees, computed from the bits.
3. **Safe switching:** `with(config, f)` blocks IRQs (`sei`, assembly),
   switches, runs `f`, switches back, restores the I flag. With the KERNAL out
   it first points the RAM vectors at handlers that acknowledge and return
   (NMIs can't be blocked). Configurations with BASIC ROM check that the
   program ends below $A000 and panic otherwise. `switch` stays `unsafe`.
4. **The preparation step:** `c64_mem::prepare!(Config::Io)` in the program
   puts a function pointer into the C runtime's `.init_array` (called after
   the soft stack and BSS are set up, before `main`) and one into
   `.fini_array` (after `main` returns). `prepare` switches; without the
   KERNAL it also switches CIA 1's interrupts off and installs the RAM
   vectors. `finish` restores the start-up configuration and the KERNAL's
   60 Hz IRQ, so returning to BASIC works.
5. **RAM under ROM and I/O:** `ram_read`, `ram_write`, `ram_copy_out`,
   `ram_copy_in` switch as needed; `RAM_UNDER_BASIC`, `RAM_UNDER_IO`,
   `RAM_UNDER_KERNAL` (without the 6 vector bytes) name the regions;
   `free_ram` and `report` give the memory map (what lives where, what is
   free) at run time.

## Alternatives

- **Preparation as an `.init.NNN` assembly fragment** (like `unmap-basic.o`):
  runs earlier, but each configuration needs its own object and a symbol
  reference to pull it out of the archive; the `.init_array` function is
  plain Rust, can check the program size and needs one macro. Chosen
  `.init_array`.
- **Preparation chosen at build time (Cargo metadata, link script):**
  needed for *placing code and data* at $E000 (load into low RAM, copy up at
  start: the PRG can't span $D000–$DFFF, a load would write into I/O). That
  is a link-script change for `cargo-c64` (S4); this ADR only frees the RAM
  for the program's own use (buffers, data, the heap).
- **Machine code as byte arrays** instead of `.s` files for `sei`/`cli` and
  the handlers: no build script, but unreadable and no cycle comments.

## Tests (x64sc, `c64rs-*` cases)

- `mem_config` (6): the configuration table against *Mapping the C64*,
  character ROM through `with`, IRQs blocked inside `with` and back after
  (jiffy clock), RAM under the VIC and SID written and read without touching
  the chips, RAM under the KERNAL, free RAM and report.
- `mem_basic` (4, a small program that ends below $A000): BASIC ROM through
  `with` and `switch` (cold start vector $E394), RAM back afterwards.
- `mem_prepared` (7, `prepare!(Config::Io)`): `$01` is $x5 when `main`
  starts, one entry each in init/fini arrays, RAM at $E000–$FFF9 read and
  written directly, vectors point at the handlers, jiffy clock stopped,
  a raster IRQ every frame is acknowledged by the handler (control: without
  it the latch stays set), a CIA 2 NMI is acknowledged (control: masked, the
  flag stays), `finish` brings KERNAL and its IRQ back. Its report:
  16,188 bytes free (8,002 + 8,186) for a 43 KB test program.

## Findings

- A test bug (`$E000 + $2000` wrapped to `$0000`, writing the CPU port's
  direction register) crashed the program far away from the cause.
  **Overflow checks are now on** in the c64-rs workspace profiles; they found
  a real underflow in `report` right away. Cost: 1–9 KB per test program.
- Test programs are 20–50 KB, mostly `core::fmt` (`{:?}` in assertions,
  panic messages); `report` alone is 5 KB. The largest (`mem_config`) leaves
  about 1 KB for the soft stack: test programs must stay split per area.

## Consequences

- With `Config::Io` a program has $0801–$CFFF plus $E000–$FFF9, but its
  code and initialised data still have to fit below $D000; placing them at
  $E000 comes with the link script in `cargo-c64` (S4).
- Without the KERNAL, interrupts of the program's own need `c64-irq` (the
  RAM vector at $FFFE, an assembly entry that saves the registers llvm-mos
  uses before calling Rust).

## Addendum 1 (2026-12-12)

Two defects fixed in S3b (ADR 0039): `with` no longer rewrites the RAM vectors
of a program that already runs without the KERNAL, and both handlers switch I/O
in while they acknowledge, so an NMI during `Config::AllRam` isn't lost.
