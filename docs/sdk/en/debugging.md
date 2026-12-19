# Finding mistakes

On a C64 of 1985, a mistake meant a frozen screen and switching it off. With this SDK, the program tells you what
went wrong and where; you can stop it and look into its memory; and tests run on a C64 while you get on with
something else.

## When a program stops

Rust checks what C programs don't: an array index that is too high, a number that overflows, a `None` that was
expected to be something. Instead of writing over memory that belongs to something else, the program stops and
says what happened, and in which line:

![The error screen](../../../c64-rs/c64/examples/error_screen.png)

```rust
let scores = [100, 250, 75];
let mut sum = 0u16;
// The mistake: there are scores 0, 1 and 2, but no score 3.
for i in 0..=3 {
    sum += scores[i];
}
```

[error_screen](../../../c64-rs/c64/examples/error_screen.rs) makes this mistake on purpose. The texts for the
messages travel along in the program; `cargo c64 build --small` leaves them out, and the program then names the
address instead ([memory](memory.md#a-smaller-program)).

## Stop and look

[`breakpoint`] marks a place:

```rust
let score = 41 + 1;
breakpoint(); // what is in the memory now?
println!("{score}");
```

`cargo c64 debug` starts the program in VICE and stops there, in VICE's **monitor**: a window where you see the
processor's registers and the memory, and can go on an instruction at a time. Started in any other way, the program
just goes on; the breakpoint costs 12 cycles.

On a VICEBOOT machine, `cargo c64 debug --target <address>` brings the monitor into your terminal, and knows the
names of your functions and variables:

```text
  c               go on, until the next stop (the Return key stops at once)
  s [n]           one instruction, or n of them
  n               one instruction; a called function counts as one
  f               go on until this function returns
  b <where>       stop there: a function's name or an address ($C000)
  w <where>       stop when the program writes to this variable or address
  r               the processor's registers
  l [where]       show instructions
  m <where> [n]   show n bytes of the memory, or a variable
  set <where> <byte>...    write bytes
  screen          the text on the C64's screen
  q               leave; the program goes on
```

The compiler keeps many variables only in the processor's registers, or works them out in advance. To find one in
the memory, make it a `static`, or print it.

## Tests that run on the C64

A test is a function that stops with a message when something is wrong, as `assert!` and `assert_eq!` do.
`cargo c64 test --new rules` makes the first file, `tests/rules.rs`:

```rust
#![no_std]
#![no_main]

fn adds() {
    assert_eq!(2 + 2, 4);
}

fn looks_at_the_screen() {
    c64::screen::clear();
    c64_test::log!("the cursor is at {:?}\n", c64::screen::cursor());
    assert_eq!(c64::screen::cursor(), (0, 0));
}

c64_test::tests!(adds, looks_at_the_screen);
```

`cargo c64 test` runs every file in `tests/` in VICE, at full speed and without a window, and says which passed.
Each file is a C64 program of its own, so it starts on a freshly switched-on machine; inside a file the tests run
one after the other. [`c64_test::log!`] writes into `cargo c64 test`'s output, not on the C64's screen. A test that
never ends is stopped after 60 seconds of C64 time (`--seconds` to change it).

Put the functions you want to test into `src/lib.rs` and make them `pub`: then both `src/main.rs` and the tests use
them. Two more things only the PC can see: [`c64_test::expect_sid_writes`] (which notes went to the SID) and
[`c64_test::expect_file`] (is the file really on the disk?). The SDK itself is tested this way, with 144 test
programs, many of them on PAL and NTSC machines.

## Good to know

- **Compare texts with `assert!(a == b)`** in tests, not with `assert_eq!`: to show two texts in quotation marks,
  Rust brings tables for all the world's alphabets, about 20 KB.
- **A program that hangs** usually waits for something that never comes: a raster line that the machine doesn't
  have (above 262 on NTSC), or an interrupt handler that takes longer than a picture ([interrupts](interrupts.md)).
  `cargo c64 debug`, then Return in the terminal or Alt+H in VICE, shows where it is.
- **A program that does strange things** after it worked: look at `cargo c64 build`'s list. A stack that grows into
  the variables is the usual cause, and the build warns about it ([memory](memory.md#the-stack)).
- **PAL and NTSC**: VICE starts as a PAL C64. Try your program as an NTSC one too: *Settings*, *Model*, or
  `x64sc -ntsc`.
