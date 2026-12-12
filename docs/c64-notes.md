# C64 notes: what this project has learned

Working knowledge for writing the C64 SDK (`c64-rs/`). Read it before writing
6502 code or SDK code; add to it when something new is learned.

**Rules for an entry:** one fact, what follows from it, and where it comes from.
*Tested* = a test or measurement of ours in x64sc shows it. *Known* = general
C64 knowledge, not checked by a test here. A wrong entry is corrected, not
left standing. x64sc is an emulator: nothing here has been confirmed on a
real C64 yet.

## VIC-II

- **Three machines, three line lengths.** PAL 63 cycles × 312 lines, NTSC 65 ×
  263, the oldest NTSC VIC 64 × 262. Measure, don't assume (`start_stable_timer`).
  *Tested* (`irq_stable`).
- **`$D012` restarts at 0 twice**: after line 255 and at the end of the frame. A
  wait with "less than" can then last a whole frame. Wait only while the target
  is a few lines ahead. *Tested* (ADR 0041).
- **`$D012` shows line 0 one cycle later** than it shows other lines. Don't take
  cycle-exact samples across the end of the frame. *Known*; samples off by one
  on NTSC fit it (ADR 0041).
- **`$D011` bit 7 is two things**: bit 8 of the beam's line when read, bit 8 of
  the compare line when written. Read-change-write moves the raster interrupt by
  256 lines. Use `c64_irq::modify_control1`. *Tested* (`irq_raster`).
- **Unused bits of `$D019` and `$D01A` read as 1.** Mask them before comparing
  with 0. *Tested* (ADR 0040: a fast path that was never taken).
- **A bad line takes about 40 cycles** from the CPU; it moves the code after it by
  the same amount every frame. *Tested* for "the same every frame" (`irq_stable`).

## CIA

- **A timer never shows 0.** Started with N it has a period of N + 1 cycles and
  shows N for two cycles. One of the two is ambiguous for cycle-exact code.
  *Tested* (ADR 0041: one start in 63 was a cycle early).
- **Reading `$DC0D`/`$DD0D` acknowledges everything** in it. Read once, keep the
  value. *Known*.
- **An NMI whose source isn't acknowledged blocks all later ones.** With I/O
  switched out, the handler has to switch it in first. *Tested* (`mem_alloc`).

## 6502 and timing

- **A raster interrupt starts up to 7 cycles late** (the interrupted
  instruction), and later if other code blocks interrupts. *Tested*: ordinary
  entries vary by 5 to 25 cycles in `irq_stable`.
- **A taken branch across a page costs a cycle more.** Put timed loops and clock
  slides inside one page with `.p2align`, and look at the disassembly.
  *Known*; done for all timed code.
- **A poll loop of L cycles sees an event 0 to L − 1 cycles late.** L samples whose
  distance, modulo L, is constant and shares no factor with L see every case
  once. L = 7 is a prime, so nearly every distance works. *Tested* (ADR 0041).
- **`jmp ($xxFF)` takes the high byte from `$xx00`**, not from the next page. Put vectors
  at even addresses (`.p2align 1`). It shows only when the program happens to have the
  wrong size: ours passed every test, then hung after an unrelated change. *Tested*
  (ADR 0042, `irq_raster`).
- **Dividing:** with a divisor below 256 the remainder fits into A (25 to 32 cycles per
  bit); with a larger one the quotient has only 8 bits, so 8 steps are enough. Check
  "dividend smaller than divisor" first, it is frequent. After `rol`, a set carry means
  the remainder is larger than any divisor: subtract without comparing. *Tested*
  (`sys_div`).
- **The KERNAL's interrupt entry takes 29 cycles** (`$FF48` to `jmp ($0314)`),
  after the CPU's 7. Counted from the ROM source.

## rust-mos and llvm-mos

- **No interrupt calling convention, no inline assembly.** 6502 code lives in `.s`
  files; interrupt entries are assembly that saves A, X, Y and `__rc2`–`__rc19`
  and switches the soft stack (ADR 0040). *Tested* (`irq_stress`).
- **Static stack frames must be off** (`-C target-feature=-static-stack`), else a
  function used by both the program and a handler overwrites its own variables.
  Even `memcpy` did. *Tested*.
- **C calling convention**: 8-bit argument and result in A, next in X; 16-bit in A
  (low) and X (high); pointers in `__rc2/3`, `__rc4/5`. A function may change
  `__rc2`–`__rc19`; it must leave `__rc20`–`__rc31` as they were.
- **`.include "imag.inc"`** in `.s` files, else `__rc*` are assembled as 16-bit
  addresses.
- **`compiler_fence` doesn't compile.** Values shared with a handler must be
  volatile (`ZeroPage`); more than one byte is read inside `critical`. *Tested*.
- **`core::fmt` is big**: test programs with it have 11 to 44 KB; a `BTreeMap` adds
  about 12 KB. One `assert_eq!` on an array or a slice index that can fail is enough to
  pull in number formatting. Where size counts: `get()` instead of `[]`, fixed messages.
  *Tested* (ADR 0042: 5 KB of 15).
- **`char` costs 32-bit arithmetic.** Go through text as bytes. *Tested* (2 KB).
- **Replacing a runtime function** (`__udivhi3`, `memcpy`): a weak symbol in a library
  that comes first wins over compiler_builtins and llvm-mos. Never call such a symbol by
  name from your own assembly, use a local label: the linker may have taken another one,
  which leaves its results elsewhere. *Tested* (ADR 0042).
- **A build script that lists `asm/*.s` must also watch the folder**
  (`cargo:rerun-if-changed=asm`), else a new file is silently not built. *Tested*.
- **Returning to BASIC** needs `save-basic.o` (its zero page) and `exit-return`; by
  default llvm-mos ends in a loop. *Tested* (`back_to_basic`).
- **rust-mos can't compile `core` with `opt-level = 3`** (128-bit remainder). Use the
  workspace's profile. *Tested*.

## Testing on the C64

- **Show that the test can fail.** Run it once without the protection it checks.
  Three of four first versions in ADR 0040 passed without it.
- **Use a control in the same run**: `irq_stable` has ordinary entries that must
  jitter, else the measurement proves nothing.
- **Sweep the phase.** Timing errors hide in 1 of 63 positions; one pass is luck.
- **Watch for 8-bit wraps in the check itself**: 256 lines late looks like 0 lines
  late, and line 256 of the next frame like line 256 of this one.
- **Compare pictures.** A test asks only what its author thought of; the picture of an
  example showed the `jmp ($xxFF)` bug that all interrupt tests had missed.
- **x64sc for pictures:** `-speed 1000`, not `-warp` (it skips frames by the PC's
  clock). For the SID record (`-sounddev dump`) the other way round. *Tested*.
- **A heavy handler starves the main program**: `wait_frames` then misses frames.
- **Keep 2 KB for the stack**: a test with two 600-byte buffers overwrote itself.
