# ADR 0059: `cargo c64 build` finds how deep the stack can get, and warns

Status: accepted (2026-12-15)

## The question

Compiled Rust keeps the local variables of each function in a frame on its own stack (the "soft stack", pointer in
`__rc0`/`__rc1`). It begins at `$D000` and grows down, towards the end of the program's variables (`__heap_start`). The
linker only checks that the program ends below `$CC00`, and `c64::run` the same at the start (`mem::STACK_RESERVE`, 1 KB).
Nothing checks how much stack the program really needs. In S7b two databases of 47 KB overwrote their own variables
with the stack and reported nonsense ("drives have the numbers 8 to 30"); in S7c the example `record_shelf` has a 3,388-byte
frame in `main` alone, against 1 KB that the report showed as "stack". PROGRESS.md had "`cargo c64 build` should warn" open.

## Options

1. **A larger fixed reserve.** Costs every program memory, and still says nothing about the program that needs more.
2. **Measure at run time** (paint the free memory, look how far the stack came, as `tests_small!(stack = ..)` does). Only
   tells what that run did, after it ran, and only where nothing else uses the painted memory.
3. **A guard checked by an interrupt.** Late, needs c64-irq in every program, and an overwritten variable is already lost.
4. **Find the depth in the finished program**: the compiler knows each function's frame; the machine code shows who calls
   whom. Add the frames up along the deepest way, before the program runs.

## Decision

Option 4 (`cargo-c64/src/stack.rs`), with option 2 as its test.

- `-Z emit-stack-sizes` in `c64-rs/.cargo/config.toml` (and so in every `cargo c64` project): rust-mos writes each
  function's frame into `.stack_sizes` (a 2-byte address and the size as ULEB128). The section isn't loaded; all 158
  programs of the SDK are byte for byte the same with and without it. With `--small` it goes through the assembly text and
  stays.
- From `_start` on, every `JSR` and `JMP` to another function is followed. A `JMP` into compiled code is a tail call (its
  frame is gone before); into assembly or a piece that `--small` took out, it counts as a call. Start-up code without a size
  runs on into the next piece. Code in the ROM counts nothing (it uses only the processor's stack); interrupt handlers have
  stacks of their own (ADR 0040).
- **Calls through pointers** (`JSR __call_indir`): they can reach the functions in the program's tables (vtables, the tests
  of a test program, `.init_array`) and those whose address is loaded (`LDA #<f` right before `LDX #>f`) in a function that
  can lead to the call, through any number of callers. Assembly that is given an address in a register (`c64_data_try`'s
  `JMP (__rc6)`) reaches what its direct callers load. In compiled code `JMP ($xx)` is the jump table of a `match`;
  `c64_kernal_call`'s jumps into the ROM. The first version took "every function whose address is taken anywhere" and
  found 3,846 bytes for `record_shelf` through a KERNAL call that could "call" a test; now it is 3,734.
- **Recursion**: named in the report. Not counted as such: a way round through a pointer (formatting a value inside
  another), through a panic (the error screen draws with the same functions), or through assembly pieces only (they use
  no frames). The first version named 152 of 157 programs recursive; now none is.
- The report gets a line `Stack: up to N bytes deep` with the three largest frames on that way, and draws the stack in the
  memory table as deep as it can get. **A warning** (not an error: it is the deepest the program *could* go) when that is
  more than the room between the variables and `$D000`, or, in a program that claims memory, more than the 1 KB `claim`
  leaves. It names the largest local variables and what to do.

## Consequences

- Tested: unit tests for each rule (frames along calls, tail calls, pointers from tables and from loads, given pointers,
  jump tables, start-up code, a subroutine inside a function, recursion, the ROM); the warnings and the memory table in
  `report.rs`. In VICE, `c64rs-stack_measured` (three frames of 300, 400 and 500 bytes, the last called through a pointer)
  measures 1,228 bytes, and the analysis says 1,228. Without following pointers it says 728, and the case fails, as it
  must. Every test program that measures its stack is compared: the measurement may never exceed the analysis
  (`data_browse`: 595 measured, at most 777, the difference a panic message from the deepest place, which the run didn't need).
- Programs of the SDK now: the deepest are the database tests and `record_shelf` (3,734 of 3,760 bytes of room). No warning
  for any example.
- Not counted: the processor's own stack in page 1 (return addresses, saved registers; 256 bytes, shared with the KERNAL),
  and assembly that uses the soft stack itself (none in the SDK does). A call through a pointer that the program builds in
  another way (arithmetic on addresses) would be missed.
- The bound can be too high where a pointer could reach a deep function that it never does in practice. The warning says
  when a pointer is on the way.
